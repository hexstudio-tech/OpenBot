use anyhow::{Context, Result, anyhow};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use chacha20poly1305::{
    ChaCha20Poly1305, Nonce,
    aead::{Aead, Generate, Key, KeyInit},
};
use rusqlite::{Connection, OptionalExtension, Params, types::ValueRef};
use serde_json::{Map, Value, json};
use std::{
    fs,
    path::Path,
    sync::{Mutex, MutexGuard},
};

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sessions (token_hash TEXT PRIMARY KEY, expires_at INTEGER NOT NULL);
-- kept when the session expires: the notice then asks to log in
CREATE TABLE IF NOT EXISTS push_devices (endpoint TEXT PRIMARY KEY, session TEXT);
CREATE TABLE IF NOT EXISTS automations (
  id INTEGER PRIMARY KEY, title TEXT NOT NULL, prompt TEXT NOT NULL, cron TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1, next_run INTEGER, last_run INTEGER);
CREATE TABLE IF NOT EXISTS conversations (
  id INTEGER PRIMARY KEY, title TEXT NOT NULL,
  -- running | waiting (for an approval) | idle | error
  status TEXT NOT NULL DEFAULT 'idle', error TEXT,
  automation_id INTEGER REFERENCES automations(id) ON DELETE SET NULL,
  created_at INTEGER NOT NULL DEFAULT (unixepoch()), updated_at INTEGER NOT NULL DEFAULT (unixepoch()));
CREATE TABLE IF NOT EXISTS messages (
  id INTEGER PRIMARY KEY,
  conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  role TEXT NOT NULL, content TEXT NOT NULL, attachments TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL DEFAULT (unixepoch()));
CREATE INDEX IF NOT EXISTS messages_conversation ON messages(conversation_id);
CREATE TABLE IF NOT EXISTS tool_calls (
  id INTEGER PRIMARY KEY,
  conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  name TEXT NOT NULL, label TEXT NOT NULL, args TEXT NOT NULL, preview TEXT,
  -- queued -> (pending -> approved) -> running -> done | error | denied
  status TEXT NOT NULL DEFAULT 'queued', result TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch()));
CREATE INDEX IF NOT EXISTS tool_calls_conversation ON tool_calls(conversation_id);
CREATE INDEX IF NOT EXISTS tool_calls_status ON tool_calls(status);
CREATE TABLE IF NOT EXISTS memories (
  id INTEGER PRIMARY KEY, text TEXT NOT NULL, created_at INTEGER NOT NULL DEFAULT (unixepoch()));
CREATE TABLE IF NOT EXISTS accounts (
  id INTEGER PRIMARY KEY, provider TEXT NOT NULL, external_id TEXT NOT NULL, label TEXT NOT NULL,
  tokens TEXT NOT NULL, expires_at INTEGER NOT NULL, error TEXT, UNIQUE(provider, external_id));
CREATE TABLE IF NOT EXISTS mcp_servers (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, url TEXT NOT NULL, token TEXT NOT NULL,
  tools TEXT NOT NULL DEFAULT '[]');
CREATE TABLE IF NOT EXISTS designs (
  id INTEGER PRIMARY KEY, title TEXT NOT NULL, design TEXT NOT NULL, created_at INTEGER NOT NULL DEFAULT (unixepoch()));
CREATE TABLE IF NOT EXISTS skills (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, words TEXT NOT NULL, groups TEXT NOT NULL, text TEXT NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 1);
CREATE TABLE IF NOT EXISTS tool_policies (name TEXT PRIMARY KEY, policy TEXT NOT NULL);
";

/// Added after the first version: older databases get them when they are opened.
const ADDED: [(&str, &str, &str); 12] = [
    // the rules sent with the first request: changing them would cost the whole conversation again
    ("conversations", "system", "TEXT"),
    ("conversations", "groups", "TEXT NOT NULL DEFAULT '[]'"),
    // what the model wants back unchanged
    ("messages", "raw", "TEXT"),
    // 1: the owner pressed a button, and the result is the answer. 2: the model continues from the result
    ("messages", "direct", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "model", "TEXT"),
    ("messages", "input", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "output", "INTEGER NOT NULL DEFAULT 0"),
    ("messages", "cached", "INTEGER NOT NULL DEFAULT 0"),
    // the model's own name for the call
    ("tool_calls", "ref", "TEXT NOT NULL DEFAULT ''"),
    ("automations", "action", "TEXT NOT NULL DEFAULT ''"),
    // runs at its time, then turns itself off
    ("automations", "once", "INTEGER NOT NULL DEFAULT 0"),
    // names of the skills that go with this message
    ("messages", "skills", "TEXT NOT NULL DEFAULT '[]'"),
];

pub struct Db {
    // shortcut: one connection behind a mutex, switch to a pool if several people ever share an instance
    conn: Mutex<Connection>,
    cipher: ChaCha20Poly1305,
}

impl Db {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir.join("media"))?;
        fs::create_dir_all(dir.join("files"))?;
        // on Windows the user's own folder is already private
        #[cfg(unix)]
        fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        let cipher = ChaCha20Poly1305::new(&load_key(&dir.join("secret.key"))?);
        let conn = Connection::open(dir.join("rustdot.db"))?;
        conn.execute_batch(SCHEMA)?;
        for (table, column, kind) in ADDED {
            let found = "SELECT 1 FROM pragma_table_info(?) WHERE name = ?";
            if conn.query_row(found, [table, column], |_| Ok(())).optional()?.is_none() {
                conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
            }
        }
        Ok(Self { conn: Mutex::new(conn), cipher })
    }

    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn exec(&self, sql: &str, params: impl Params) -> Result<usize> {
        Ok(self.lock().execute(sql, params)?)
    }

    pub fn insert(&self, sql: &str, params: impl Params) -> Result<i64> {
        let conn = self.lock();
        conn.execute(sql, params)?;
        Ok(conn.last_insert_rowid())
    }

    /// Rows as JSON objects keyed by column name.
    pub fn rows(&self, sql: &str, params: impl Params) -> Result<Vec<Value>> {
        let conn = self.lock();
        let mut stmt = conn.prepare_cached(sql)?;
        let names: Vec<String> = stmt.column_names().map(|n| n.to_string()).collect();
        let rows = stmt.query_map(params, |row| {
            let mut object = Map::new();
            for (i, name) in names.iter().enumerate() {
                let value = match row.get_ref(i)? {
                    ValueRef::Integer(n) => json!(n),
                    ValueRef::Real(n) => json!(n),
                    ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    _ => Value::Null,
                };
                object.insert(name.clone(), value);
            }
            Ok(Value::Object(object))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn row(&self, sql: &str, params: impl Params) -> Result<Option<Value>> {
        Ok(self.rows(sql, params)?.into_iter().next())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.lock().query_row("SELECT value FROM settings WHERE key = ?", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.exec("INSERT INTO settings VALUES (?, ?) ON CONFLICT DO UPDATE SET value = excluded.value", [key, value])?;
        Ok(())
    }

    pub fn encrypt(&self, text: &str) -> Result<String> {
        let nonce = Nonce::generate();
        let sealed = self.cipher.encrypt(&nonce, text.as_bytes()).map_err(|_| anyhow!("cifratura non riuscita"))?;
        Ok(B64.encode([nonce.as_slice(), &sealed].concat()))
    }

    pub fn decrypt(&self, text: &str) -> Result<String> {
        let raw = B64.decode(text).context("dato cifrato non valido")?;
        let (nonce, sealed) = raw.split_at_checked(12).context("dato cifrato non valido")?;
        let nonce: [u8; 12] = nonce.try_into()?;
        let plain = self
            .cipher
            .decrypt(&nonce.into(), sealed)
            .map_err(|_| anyhow!("impossibile decifrare: il file secret.key non corrisponde al database"))?;
        Ok(String::from_utf8(plain)?)
    }
}

fn load_key(path: &Path) -> Result<Key<ChaCha20Poly1305>> {
    if !path.exists() {
        let mut options = fs::OpenOptions::new();
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.write(true).create_new(true).open(path)?;
        std::io::Write::write_all(&mut file, &Key::<ChaCha20Poly1305>::generate())?;
    }
    let bytes: [u8; 32] = fs::read(path)?.try_into().map_err(|_| anyhow!("{} è danneggiato", path.display()))?;
    Ok(bytes.into())
}
