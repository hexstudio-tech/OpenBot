use crate::{db::Db, llm::ModelConfig, oauth::Endpoints, tools};
use anyhow::{Result, bail};
use reqwest::Client;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

pub type Shared = Arc<App>;

pub struct App {
    pub db: Db,
    pub dir: PathBuf,
    /// For addresses chosen by the owner.
    pub http: Client,
    /// For addresses chosen by the model: cannot reach private networks.
    pub web: Client,
    pub endpoints: Endpoints,
    pub events: broadcast::Sender<String>,
    pub runs: Mutex<HashMap<i64, Run>>,
    pub oauth_states: Mutex<HashMap<String, (String, Instant)>>,
    pub refreshing: tokio::sync::Mutex<()>,
    /// Failed logins per address, and when the count restarts.
    pub failures: Mutex<HashMap<String, (u32, Instant)>>,
    /// Signed identity for each push service, and when it expires.
    pub push_tokens: Mutex<HashMap<String, (String, i64)>>,
}

#[derive(Default, Clone)]
pub struct Run {
    pub cancel: CancellationToken,
    /// Answer being written, for devices that connect halfway.
    pub live: String,
}

impl App {
    pub fn open(dir: &Path, endpoints: Endpoints) -> Result<Shared> {
        Ok(Arc::new(Self {
            db: Db::open(dir)?,
            dir: dir.to_path_buf(),
            // title case: some proxies placed before llama.cpp mishandle a lowercase "host"
            http: Client::builder().connect_timeout(Duration::from_secs(10)).http1_title_case_headers().build()?,
            web: tools::web::public_client()?,
            endpoints,
            events: broadcast::channel(2048).0,
            runs: Default::default(),
            oauth_states: Default::default(),
            refreshing: Default::default(),
            failures: Default::default(),
            push_tokens: Default::default(),
        }))
    }

    pub fn model(&self) -> Result<Option<ModelConfig>> {
        let Some(sealed) = self.db.setting("model")? else { return Ok(None) };
        Ok(Some(serde_json::from_str(&self.db.decrypt(&sealed)?)?))
    }

    pub fn public_url(&self) -> Result<String> {
        Ok(self.db.setting("public_url")?.unwrap_or_else(|| "http://127.0.0.1:7777".into()))
    }

    /// Tells every open page to reload a conversation, or the lists.
    pub fn changed(&self, conversation: Option<i64>) {
        self.emit(json!({ "type": "changed", "conversation": conversation }));
    }

    pub fn emit(&self, event: Value) {
        self.events.send(event.to_string()).ok(); // fails only when nobody is connected
    }

    pub fn media_path(&self, name: &str) -> Result<PathBuf> {
        if !name.ends_with(".jpg") {
            bail!("foto non valida");
        }
        Ok(self.dir.join("media").join(tools::check_id(name)?))
    }
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// 256 random bits from the operating system's generator, as hexadecimal text.
pub fn random_token() -> String {
    rand::random::<[u8; 32]>().iter().map(|b| format!("{b:02x}")).collect()
}
