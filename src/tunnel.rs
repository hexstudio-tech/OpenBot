//! The public address, through Cloudflare or Tailscale. RustDot runs Cloudflare's `cloudflared` itself and keeps it alive. Its login
//! lives in RustDot's folder, so other tunnels of the same person are never touched.
use crate::{
    api::{ApiError, ApiResult},
    app::{App, Shared, random_token},
    system,
};
use anyhow::{Context, Result, bail};
use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Mutex,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    sync::oneshot,
    task::AbortHandle,
};

mod tailscale;

#[derive(Default)]
pub struct Tunnel {
    status: Mutex<Status>,
    /// Ending a task also ends its cloudflared.
    running: Mutex<Option<AbortHandle>>,
    login: Mutex<Option<AbortHandle>>,
}

#[derive(Default, Clone, Serialize)]
struct Status {
    online: bool,
    /// The last problem, until the tunnel is online again.
    error: String,
    /// Cloudflare's or Tailscale's page where the owner is expected.
    login_url: String,
}

fn update(app: &App, change: impl FnOnce(&mut Status)) {
    change(&mut app.tunnel.status.lock().unwrap());
    app.changed(None);
}

fn replace(slot: &Mutex<Option<AbortHandle>>, task: Option<AbortHandle>) {
    if let Some(old) = std::mem::replace(&mut *slot.lock().unwrap(), task) {
        old.abort();
    }
}

fn folder(app: &App) -> PathBuf {
    app.dir.join("cloudflare")
}

fn certificate(app: &App) -> PathBuf {
    folder(app).join(".cloudflared/cert.pem")
}

fn credentials(app: &App) -> PathBuf {
    folder(app).join("tunnel.json")
}

fn cloudflared(app: &App, program: &Path) -> Command {
    let mut command = system::command(program);
    // its own home keeps it away from the owner's other tunnels; without PATH it cannot open a browser here
    command.env("HOME", folder(app)).env("USERPROFILE", folder(app)).env("PATH", "").stdout(Stdio::null());
    command.stderr(Stdio::piped()).arg("tunnel");
    command
}

/// One short command. Returns what it printed.
async fn ask(app: &App, args: &[&str]) -> Result<String> {
    let program = system::cloudflared(app).await?;
    let output = cloudflared(app, &program).args(args).stdout(Stdio::piped()).output();
    let output = tokio::time::timeout(Duration::from_secs(60), output).await.context("Cloudflare non risponde")??;
    let text = [output.stdout, output.stderr].concat();
    let text = String::from_utf8_lossy(&text).trim().to_string();
    if !output.status.success() {
        bail!("Cloudflare: {}", text.lines().last().unwrap_or("errore sconosciuto"));
    }
    Ok(text)
}

fn lines(child: &mut Child) -> Result<tokio::io::Lines<BufReader<tokio::process::ChildStderr>>> {
    Ok(BufReader::new(child.stderr.take().context("cloudflared senza uscita")?).lines())
}

/// Starts the login and returns the address of Cloudflare's page. The certificate arrives by itself
/// once the owner has chosen a domain there.
async fn start_login(app: &Shared) -> Result<String> {
    let program = system::cloudflared(app).await?;
    std::fs::create_dir_all(folder(app))?;
    let mut child = cloudflared(app, &program).arg("login").spawn().context("cloudflared non parte")?;
    let mut lines = lines(&mut child)?;
    let (found, url) = oneshot::channel();
    let task_app = app.clone();
    let task = tokio::spawn(async move {
        let (app, mut found, mut last) = (task_app, Some(found), String::new());
        while let Ok(Some(line)) = lines.next_line().await {
            if line.trim().starts_with("https://")
                && let Some(found) = found.take()
            {
                found.send(line.trim().to_string()).ok(); // nobody waits any more: the page was closed
            } else if !line.trim().is_empty() {
                last = line;
            }
        }
        let done = child.wait().await.is_ok_and(|s| s.success()) && certificate(&app).exists();
        update(&app, |s| {
            s.login_url.clear();
            s.error = if done { String::new() } else { format!("Accesso a Cloudflare non riuscito: {last}") };
        });
    });
    replace(&app.tunnel.login, Some(task.abort_handle()));
    let url = tokio::time::timeout(Duration::from_secs(30), url).await.context("Cloudflare non risponde")?;
    let url = url.context("Cloudflare non ha dato la pagina di accesso")?;
    update(app, |s| (s.login_url, s.error) = (url.clone(), String::new()));
    Ok(url)
}

/// Creates the tunnel the first time, then points an address of the owner's domain to it.
async fn reserve(app: &App, name: &str) -> Result<String> {
    let name = name.trim().to_lowercase();
    let valid = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if name.is_empty() || name.len() > 63 || !name.chars().all(valid) || name.starts_with('-') || name.ends_with('-') {
        bail!("il nome può avere solo lettere, numeri e trattini: il dominio lo aggiunge Cloudflare");
    }
    if !certificate(app).exists() {
        bail!("accedi prima a Cloudflare");
    }
    let file = credentials(app);
    if !file.exists() {
        // a new name each time: the account may already have a tunnel called like this
        let tunnel = format!("rustdot-{}", &random_token()[..8]);
        ask(app, &["create", "--credentials-file", &file.to_string_lossy(), &tunnel]).await?;
    }
    // Cloudflare refuses, instead of overwriting, when the address is already used by something else
    let answer = ask(app, &["route", "dns", &tunnel_id(app)?, &name]).await?;
    let host = answer.split_whitespace().find(|word| word.starts_with(&format!("{name}.")));
    Ok(host.with_context(|| format!("Cloudflare non ha confermato l'indirizzo: {answer}"))?.to_string())
}

fn tunnel_id(app: &App) -> Result<String> {
    let file: Value = serde_json::from_slice(&std::fs::read(credentials(app))?)?;
    Ok(file["TunnelID"].as_str().context("credenziali del tunnel non valide")?.to_string())
}

/// Starts what the settings say, or nothing.
pub fn start(app: &Shared) -> Result<()> {
    let mode = app.db.setting("tunnel")?.unwrap_or_default();
    *app.tunnel.status.lock().unwrap() = Status::default();
    let task = matches!(mode.as_str(), "quick" | "fixed" | "tailscale").then(|| {
        let app = app.clone();
        tokio::spawn(async move { keep_alive(&app, &mode).await }).abort_handle()
    });
    replace(&app.tunnel.running, task);
    app.changed(None);
    Ok(())
}

async fn keep_alive(app: &App, mode: &str) {
    let mut wait = 2;
    loop {
        let started = Instant::now();
        let result = if mode == "tailscale" { tailscale::run(app).await } else { run(app, mode == "fixed").await };
        let error = result.err().map(|e| format!("{e:#}")).unwrap_or_default();
        eprintln!("tunnel chiuso: {error}");
        update(app, |s| (s.online, s.error) = (false, error));
        if started.elapsed() > Duration::from_secs(120) {
            wait = 2;
        }
        tokio::time::sleep(Duration::from_secs(wait)).await;
        wait = (wait * 2).min(60);
    }
}

async fn run(app: &App, fixed: bool) -> Result<()> {
    let program = system::cloudflared(app).await?;
    let addr = app.addr.get().context("server non avviato")?;
    let mut command = cloudflared(app, &program);
    command.args(["--no-autoupdate", "--url", &format!("http://{addr}")]);
    if fixed {
        command.args(["run", "--credentials-file", &credentials(app).to_string_lossy(), &tunnel_id(app)?]);
    }
    let mut child = command.spawn().context("cloudflared non parte")?;
    let mut lines = lines(&mut child)?;
    let mut connections = HashSet::new();
    let mut problem = String::new();
    while let Some(line) = lines.next_line().await? {
        if !fixed && let Some(url) = quick_address(&line) {
            app.db.set_setting("public_url", url)?;
        }
        let failed = line.contains(" ERR ");
        if let Some(number) = line.split("connIndex=").nth(1).and_then(|rest| rest.split(' ').next()) {
            if line.contains("Registered tunnel connection") {
                connections.insert(number.to_string());
            } else if failed {
                connections.remove(number);
            }
            let online = !connections.is_empty();
            if online != app.tunnel.status.lock().unwrap().online {
                update(app, |s| (s.online, s.error) = (online, String::new()));
            }
        }
        if failed {
            problem = line.split(" ERR ").nth(1).unwrap_or("").to_string();
            // a temporary address is forgotten when the computer sleeps: only a new one helps
            if problem.contains("Tunnel not found") {
                break;
            }
        }
    }
    bail!("{}", if problem.is_empty() { "cloudflared si è fermato" } else { &problem })
}

fn quick_address(line: &str) -> Option<&str> {
    let url = line.split_whitespace().find(|word| word.starts_with("https://"))?;
    (url.ends_with(".trycloudflare.com") && !url.contains("//api.")).then_some(url)
}

pub async fn state(State(app): State<Shared>) -> ApiResult {
    let mut state = json!(*app.tunnel.status.lock().unwrap());
    state["mode"] = json!(app.db.setting("tunnel")?.unwrap_or("off".into()));
    state["logged_in"] = json!(certificate(&app).exists());
    state["url"] = json!(app.public_url()?);
    state["tailscale"] = json!({ "available": tailscale::available(), "known": tailscale::folder(&app).exists() });
    Ok(Json(state))
}

pub async fn login(State(app): State<Shared>) -> ApiResult {
    if certificate(&app).exists() {
        return Err(ApiError::bad("L'accesso a Cloudflare c'è già"));
    }
    Ok(Json(json!({ "url": start_login(&app).await? })))
}

/// Forgets the Cloudflare account, to use another one.
pub async fn logout(State(app): State<Shared>) -> ApiResult {
    app.db.set_setting("tunnel", "off")?;
    start(&app)?;
    replace(&app.tunnel.login, None);
    if credentials(&app).exists() {
        // best effort: the access may have been revoked, and it must be possible to leave anyway
        if let Err(error) = ask(&app, &["delete", "-f", &tunnel_id(&app)?]).await {
            eprintln!("tunnel non eliminato da Cloudflare: {error:#}");
        }
    }
    if folder(&app).exists() {
        std::fs::remove_dir_all(folder(&app))?;
    }
    app.changed(None);
    Ok(Json(Value::Null))
}

/// Forgets the Tailscale account of RustDot's own copy.
pub async fn forget_tailscale(State(app): State<Shared>) -> ApiResult {
    if app.db.setting("tunnel")?.as_deref() == Some("tailscale") {
        app.db.set_setting("tunnel", "off")?;
        start(&app)?;
    }
    tailscale::forget(&app).await?;
    app.changed(None);
    Ok(Json(Value::Null))
}

#[derive(Deserialize)]
pub struct Choice {
    mode: String,
    #[serde(default)]
    name: String,
}

pub async fn choose(State(app): State<Shared>, Json(choice): Json<Choice>) -> ApiResult {
    match choice.mode.as_str() {
        "fixed" => {
            let host = reserve(&app, &choice.name).await?;
            app.db.set_setting("public_url", &format!("https://{host}"))?;
        }
        "off" | "quick" => {}
        "tailscale" if !tailscale::available() => {
            return Err(ApiError::bad("Installa prima Tailscale su questo computer"));
        }
        "tailscale" => {}
        _ => return Err(ApiError::bad("Scelta sconosciuta")),
    }
    let before = app.db.setting("tunnel")?.unwrap_or_default();
    app.db.set_setting("tunnel", &choice.mode)?;
    start(&app)?;
    if before == "tailscale" && choice.mode != "tailscale" {
        tailscale::close(&app).await?;
    }
    Ok(Json(Value::Null))
}
