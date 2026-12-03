//! A fixed address without a domain: Tailscale Funnel. On Linux OpenBot runs its own copy of Tailscale as
//! a normal program, separate from one that may be installed. Elsewhere it uses the installed app.
use super::{Status, update};
use crate::{app::App, system};
use anyhow::{Context, Result, bail};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    process::{Child, Command},
};

const OWN: bool = cfg!(target_os = "linux");
const PACKAGES: &str = "https://pkgs.tailscale.com/stable/";
/// The only ones that Funnel can open.
const PORTS: [u16; 3] = [443, 8443, 10000];
/// Setting with the one in use.
const PORT: &str = "tailscale_port";

pub fn folder(app: &App) -> PathBuf {
    app.dir.join("tailscale")
}

/// False when the owner has to install the app first.
pub fn available() -> bool {
    OWN || installed().is_some()
}

fn installed() -> Option<PathBuf> {
    let usual = [
        "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        r"C:\Program Files\Tailscale\tailscale.exe",
        r"C:\Program Files (x86)\Tailscale\tailscale.exe",
    ];
    system::find("tailscale").or_else(|| usual.iter().map(PathBuf::from).find(|path| path.is_file()))
}

async fn tailscale(app: &App) -> Result<Command> {
    if !OWN {
        return Ok(system::command(installed().context("installa prima Tailscale su questo computer")?));
    }
    let program = system::bin(&app.dir, "tailscale");
    if !program.is_file() || !system::bin(&app.dir, "tailscaled").is_file() {
        download(app).await.context("non riesco a scaricare Tailscale")?;
    }
    let mut command = system::command(program);
    command.arg("--socket").arg(folder(app).join("t.sock"));
    Ok(command)
}

async fn download(app: &App) -> Result<()> {
    let get = async |name: &str| -> Result<Vec<u8>> {
        let response = app.http.get(format!("{PACKAGES}{name}")).send().await?.error_for_status()?;
        Ok(response.bytes().await?.to_vec())
    };
    let list: Value = serde_json::from_slice(&get("?mode=json").await?)?;
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" };
    let name = list["Tarballs"][arch].as_str().context("versione non trovata")?;
    let digest = String::from_utf8(get(&format!("{name}.sha256")).await?)?;
    let archive = get(name).await?;
    if Sha256::digest(&archive).iter().map(|b| format!("{b:02x}")).collect::<String>() != digest.trim() {
        bail!("il file scaricato è diverso da quello pubblicato: riprova");
    }
    system::unpack(&app.dir, &archive, 1, &["tailscale", "tailscaled"]).await
}

async fn status(app: &App) -> Result<Value> {
    let output = tailscale(app).await?.args(["status", "--json"]).output();
    let output = tokio::time::timeout(Duration::from_secs(20), output).await.context("Tailscale non risponde")??;
    // not signed in is an answer too, even if the program considers it a failure
    serde_json::from_slice(&output.stdout)
        .with_context(|| format!("Tailscale: {}", String::from_utf8_lossy(&output.stderr).trim()))
}

/// Runs a command that may ask the owner to open a page, and waits for it to end.
async fn follow(app: &App, mut command: Command) -> Result<()> {
    let mut child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().context("Tailscale non parte")?;
    let (out, err) = (child.stdout.take().context("uscita")?, child.stderr.take().context("uscita")?);
    let (first, second) = tokio::join!(read(app, out), read(app, err));
    let done = child.wait().await?.success();
    update(app, |s| s.login_url.clear());
    if !done {
        bail!("Tailscale: {}", if second.is_empty() { first } else { second });
    }
    Ok(())
}

/// Returns the last line that says something.
async fn read(app: &App, from: impl AsyncRead + Unpin) -> String {
    let (mut lines, mut last) = (BufReader::new(from).lines(), String::new());
    while let Ok(Some(line)) = lines.next_line().await {
        let line = line.trim();
        if line.starts_with("https://login.tailscale.com/") {
            update(app, |s| s.login_url = line.to_string());
        } else if !line.is_empty() {
            last = line.to_string();
        }
    }
    last
}

/// Tailscale's own service, without privileges and without touching the network of the computer.
async fn daemon(app: &App) -> Result<Option<Child>> {
    if !OWN {
        return Ok(None);
    }
    tailscale(app).await?; // downloads it
    std::fs::create_dir_all(folder(app))?;
    let socket = folder(app).join("t.sock");
    // what a previous OpenBot may have left behind, if it was ended abruptly
    let (file, program) = (folder(app).join("pid"), system::bin(&app.dir, "tailscaled"));
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    if !old.is_empty()
        && std::fs::read_link(format!("/proc/{old}/exe")).is_ok_and(|exe| Some(exe) == program.canonicalize().ok())
    {
        system::command("kill").args(["-9", &old]).status().await?;
    }
    std::fs::remove_file(&socket).ok();
    let mut command = system::command(&program);
    command.args(["--tun=userspace-networking", "--port=0", "--statedir"]).arg(folder(app));
    command.arg("--socket").arg(&socket).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = command.spawn().context("Tailscale non parte")?;
    std::fs::write(file, child.id().unwrap_or(0).to_string())?;
    for _ in 0..100 {
        if socket.exists() {
            return Ok(Some(child));
        }
        if let Some(status) = child.try_wait()? {
            bail!("Tailscale si è chiuso subito ({status})");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    bail!("Tailscale non risponde")
}

/// Signs in if needed, opens the address and keeps watching it.
pub async fn run(app: &App) -> Result<()> {
    let _daemon = daemon(app).await?;
    let mut state = status(app).await?;
    for _ in 0..50 {
        if !matches!(state["BackendState"].as_str(), Some("NoState" | "Starting")) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        state = status(app).await?;
    }
    if state["BackendState"] != "Running" {
        let mut up = tailscale(app).await?;
        up.arg("up");
        if OWN {
            up.arg("--hostname=openbot");
        }
        follow(app, up).await?;
        state = status(app).await?;
    }
    let addr = app.addr.get().context("server non avviato")?;
    let target = format!("http://127.0.0.1:{}", addr.port());
    let port = choose_port(app, &shared(app).await?)?;
    let mut funnel = tailscale(app).await?;
    funnel.args(["funnel", "--bg", "--yes", &format!("--https={port}"), &target]);
    follow(app, funnel).await?;
    if state["Self"]["DNSName"].as_str().unwrap_or("").is_empty() {
        state = status(app).await?;
    }
    let name = state["Self"]["DNSName"].as_str().unwrap_or("").trim_end_matches('.');
    if name.is_empty() || !serves(&shared(app).await?, port, &target) {
        bail!("Tailscale non ha aperto l'indirizzo: riprova e accetta Funnel nella pagina che si apre");
    }
    app.db.set_setting(PORT, &port.to_string())?;
    let port = if port == 443 { String::new() } else { format!(":{port}") };
    app.db.set_setting("public_url", &format!("https://{name}{port}"))?;
    let mut misses = 0;
    loop {
        // a moment without connection is not a reason to start again
        let online = status(app).await.is_ok_and(|s| s["BackendState"] == "Running" && s["Self"]["Online"] != false);
        misses = if online { 0 } else { misses + 1 };
        if online != app.tunnel.status.lock().unwrap().online {
            update(app, |s| *s = Status { online, ..Default::default() });
        }
        if misses > 10 {
            bail!("Tailscale è scollegato");
        }
        tokio::time::sleep(Duration::from_secs(if online { 30 } else { 5 })).await;
    }
}

/// What Tailscale is sharing from this computer.
async fn shared(app: &App) -> Result<Value> {
    let output = tailscale(app).await?.args(["funnel", "status", "--json"]).output();
    let output = tokio::time::timeout(Duration::from_secs(20), output).await.context("Tailscale non risponde")??;
    Ok(serde_json::from_slice(&output.stdout).unwrap_or_default())
}

fn serves(shared: &Value, port: u16, target: &str) -> bool {
    shared["Web"].as_object().into_iter().flatten().any(|(host, web)| {
        let proxy = web["Handlers"]["/"]["Proxy"].as_str().unwrap_or("");
        host.ends_with(&format!(":{port}")) && proxy.trim_end_matches('/') == target
    })
}

/// The same as the last time, or the address would change. With the installed app, the owner may
/// already share other things on some ports.
fn choose_port(app: &App, shared: &Value) -> Result<u16> {
    if let Some(port) = app.db.setting(PORT)?.and_then(|p| p.parse().ok()) {
        return Ok(port);
    }
    let free = PORTS.into_iter().find(|port| shared["TCP"][port.to_string()].is_null());
    free.context("su Tailscale sono già occupate tutte le porte di Funnel (443, 8443 e 10000)")
}

/// The installed app would go on by itself. OpenBot's own copy ends with it.
pub async fn close(app: &App) -> Result<()> {
    let Some(port) = app.db.setting(PORT)?.filter(|_| !OWN && installed().is_some()) else { return Ok(()) };
    let output = tailscale(app).await?.args(["funnel", &format!("--https={port}"), "off"]).output();
    // when it was already off it says so, and that is fine
    tokio::time::timeout(Duration::from_secs(20), output).await.context("Tailscale non risponde")??;
    app.db.exec("DELETE FROM settings WHERE key = ?", [PORT])?;
    Ok(())
}

pub async fn forget(app: &App) -> Result<()> {
    close(app).await?;
    if !OWN || !folder(app).exists() {
        return Ok(());
    }
    // best effort: it must be possible to leave even without a connection
    let leave = async {
        let _daemon = daemon(app).await?;
        follow(app, {
            let mut command = tailscale(app).await?;
            command.arg("logout");
            command
        })
        .await
    };
    if !matches!(tokio::time::timeout(Duration::from_secs(30), leave).await, Ok(Ok(()))) {
        eprintln!("questo computer resta nell'elenco di Tailscale: si può togliere da login.tailscale.com");
    }
    app.db.exec("DELETE FROM settings WHERE key = ?", [PORT])?;
    Ok(std::fs::remove_dir_all(folder(app))?)
}
