//! Programs that run a model and that RustDot starts by itself. They start at the first request, like a
//! computer to wake up, and end after a while: until then the memory of the graphics card stays free.
use crate::{
    api::{ApiError, ApiResult},
    app::{App, Shared, random_token},
    download::{self, File, Progress},
    hardware,
    llm::ModelConfig,
    system,
};
use anyhow::{Context, Result, bail};
use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::process::{Child, Command};

pub const ALL: [&str; 3] = ["llama", "vllm", "airllm"];
const REST: Duration = Duration::from_secs(15 * 60);
// the versions that were tried with this program
const PACKAGES: [(&str, &[&str]); 2] =
    [("vllm", &["vllm==0.34.0"]), ("airllm", &["airllm==4.0.1", "bitsandbytes>=0.45"])];

/// vLLM needs a different option for each family of models to use tools, and AirLLM has no tools at all:
/// with them RustDot writes the tools in the text.
pub fn dialect(engine: &str) -> &'static str {
    if engine == "llama" { "openai" } else { "text" }
}

pub struct Running {
    child: Child,
    /// What it was started with.
    with: (String, String, usize),
    url: String,
    key: String,
    used: Instant,
}

/// The configuration with the address of a program that is ready, started if needed.
pub async fn ready(app: &App, cfg: &ModelConfig, conversation: i64) -> Result<ModelConfig> {
    let mut slot = app.engine.lock().await;
    let with = (cfg.engine.clone(), cfg.model.clone(), cfg.context);
    let good = slot.as_mut().is_some_and(|r| r.with == with && matches!(r.child.try_wait(), Ok(None)));
    if !good {
        *slot = None; // two models together would not fit
        app.note(conversation, "Carico il modello in memoria…");
        let started = start(app, cfg, with).await;
        app.note(conversation, "");
        *slot = Some(started?);
    }
    let running = slot.as_mut().context("motore non avviato")?;
    running.used = Instant::now();
    Ok(ModelConfig { url: running.url.clone(), api_key: running.key.clone(), ..cfg.clone() })
}

async fn start(app: &App, cfg: &ModelConfig, with: (String, String, usize)) -> Result<Running> {
    let model = models(app)?.into_iter().find(|m| m["engine"] == *cfg.engine && m["name"] == *cfg.model);
    let model = model.context("questo modello non è più sul disco: scaricalo di nuovo")?;
    let path = app.dir.join(model["path"].as_str().unwrap_or(""));
    // free now, and nobody else is likely to take it in the next instant
    let port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let key = random_token(); // any web page open on this computer could talk to a server without a key
    let mut command = launch(app, cfg, &path, port, &key)?;
    let log = app.dir.join("engine.log");
    let output = fs::File::create(&log)?;
    command.stdout(output.try_clone()?).stderr(output);
    let mut child = command.spawn().context("il motore del modello non parte")?;
    let url = format!("http://127.0.0.1:{port}");
    // AirLLM rewrites the whole model on disk the first time
    let limit = Duration::from_secs(if cfg.engine == "airllm" { 3600 } else { 900 });
    let begin = Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if child.try_wait()?.is_some() || begin.elapsed() > limit {
            let words = last_lines(&log);
            if words.contains("unknown model architecture") {
                bail!(
                    "questo llama.cpp è più vecchio del modello e non lo conosce. In Impostazioni, Modello, \
                     «Scarica un altro modello» installa la copia aggiornata"
                );
            }
            bail!("il motore del modello si è fermato. Le sue ultime parole: {words}");
        }
        let health = app.http.get(format!("{url}/health")).timeout(Duration::from_secs(5)).send().await;
        if health.is_ok_and(|r| r.status().is_success()) {
            return Ok(Running { child, with, url, key, used: Instant::now() });
        }
    }
}

fn last_lines(log: &std::path::Path) -> String {
    let text = String::from_utf8_lossy(&fs::read(log).unwrap_or_default()).into_owned();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(6)..].join("\n").chars().take(900).collect()
}

fn launch(app: &App, cfg: &ModelConfig, model: &std::path::Path, port: u16, key: &str) -> Result<Command> {
    let (port, context) = (port.to_string(), cfg.context.to_string());
    let missing = || format!("{} non è installato: installalo dalle impostazioni del modello", name(&cfg.engine));
    let program = program(app, &cfg.engine).with_context(missing)?;
    let mut command = system::command(program);
    match cfg.engine.as_str() {
        "llama" => {
            // it decides by itself how much of the model goes in the graphics card
            command.arg("-m").arg(model).args(["-c", &context, "-np", "1", "--host", "127.0.0.1", "--port", &port]);
            command.args(["--alias", &cfg.model, "--no-webui"]).env("LLAMA_API_KEY", key);
        }
        "vllm" => {
            command.arg("serve").arg(model).args(["--host", "127.0.0.1", "--port", &port]);
            command.args(["--served-model-name", &cfg.model, "--max-model-len", &context]).env("VLLM_API_KEY", key);
            command.env("VLLM_NO_USAGE_STATS", "1");
        }
        _ => {
            let script = folder(app, "airllm").join("server.py");
            fs::write(&script, include_str!("../packaging/airllm.py"))?;
            command.arg(script).env("RUSTDOT_MODEL", model).env("RUSTDOT_NAME", &cfg.model);
            command.env("RUSTDOT_PORT", port).env("RUSTDOT_KEY", key).env("PYTHONUNBUFFERED", "1");
        }
    }
    command.env("HF_HUB_OFFLINE", "1").env("HF_HUB_DISABLE_TELEMETRY", "1");
    Ok(command)
}

/// Ends the program, unless it still serves `model`.
pub async fn stop(app: &App, model: Option<&ModelConfig>) {
    let mut slot = app.engine.lock().await;
    let same =
        |r: &Running| model.is_some_and(|m| (&m.engine, &m.model, &m.context) == (&r.with.0, &r.with.1, &r.with.2));
    if slot.as_ref().is_some_and(|r| !same(r)) {
        *slot = None; // the program ends with its handle
    }
}

/// Called now and then: a model that nobody uses should not keep the memory.
pub async fn rest(app: &App) {
    if !app.runs.lock().unwrap().is_empty() {
        return;
    }
    if let Ok(mut slot) = app.engine.try_lock()
        && slot.as_ref().is_some_and(|r| r.used.elapsed() > REST)
    {
        *slot = None;
    }
}

fn name(engine: &str) -> &str {
    match engine {
        "llama" => "llama.cpp",
        "vllm" => "vLLM",
        _ => "AirLLM",
    }
}

fn folder(app: &App, engine: &str) -> PathBuf {
    app.dir.join("engines").join(engine)
}

pub fn find_in(folder: &std::path::Path, file: &str) -> Option<PathBuf> {
    let entries: Vec<_> = fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).collect();
    let here = entries.iter().find(|p| p.is_file() && p.file_name().is_some_and(|n| n == file));
    here.cloned().or_else(|| entries.iter().filter(|p| p.is_dir()).find_map(|p| find_in(p, file)))
}

fn python(app: &App, engine: &str) -> PathBuf {
    let env = folder(app, engine).join("env");
    if cfg!(windows) { env.join("Scripts/python.exe") } else { env.join("bin/python") }
}

/// RustDot's own copy, or for llama.cpp the one that the owner already has.
fn program(app: &App, engine: &str) -> Option<PathBuf> {
    let ready = folder(app, engine).join("ready").exists(); // written at the end of the installation
    match engine {
        "llama" => {
            let file = format!("llama-server{}", env::consts::EXE_SUFFIX);
            let own = ready.then(|| find_in(&folder(app, engine), &file)).flatten();
            let built =
                || system::home().ok().map(|h| h.join("llama.cpp/build/bin").join(&file)).filter(|p| p.is_file());
            own.or_else(|| system::find("llama-server")).or_else(built)
        }
        "vllm" => ready.then(|| python(app, engine).with_file_name("vllm")),
        _ => ready.then(|| python(app, engine)),
    }
}

/// Why this engine cannot work here, or nothing.
fn obstacle(engine: &str, maker: &str) -> Option<&'static str> {
    match engine {
        "vllm" if !cfg!(target_os = "linux") => Some("Funziona solo su Linux."),
        "vllm" | "airllm" if maker != "nvidia" => Some("Serve una scheda video NVIDIA."),
        _ => None,
    }
}

pub async fn read(State(app): State<Shared>) -> ApiResult {
    let maker = hardware::detect(&app.dir).await.maker;
    let engines = ALL.map(|id| {
        json!({ "id": id, "name": name(id), "obstacle": obstacle(id, &maker), "installed": program(&app, id).is_some(),
            "own": folder(&app, id).join("ready").exists() })
    });
    let running = app.engine.try_lock().ok().and_then(|slot| slot.as_ref().map(|r| r.with.1.clone()));
    Ok(Json(json!({ "engines": engines, "models": models(&app)?, "running": running })))
}

pub async fn install(State(app): State<Shared>, Path(id): Path<String>) -> ApiResult {
    let id = *ALL.iter().find(|e| **e == id).ok_or_else(|| ApiError::bad("Motore sconosciuto"))?;
    let maker = hardware::detect(&app.dir).await.maker;
    if let Some(why) = obstacle(id, &maker) {
        return Err(ApiError::bad(why));
    }
    let from = if id == "llama" { "GitHub, ggml-org/llama.cpp" } else { "PyPI" };
    let about = json!({ "name": name(id), "from": from, "kind": "program" });
    download::start(&app, about, move |app, progress| async move {
        stop(&app, None).await; // Windows does not replace a running program
        let folder = folder(&app, id);
        fs::remove_dir_all(&folder).ok(); // nothing there the first time
        fs::create_dir_all(&folder)?;
        match id {
            "llama" => install_llama(&app, &progress, &folder, &maker).await?,
            _ => install_python(&app, &progress, &folder, id).await?,
        }
        fs::write(folder.join("ready"), "")?;
        Ok(json!({ "installed": id }))
    })?;
    Ok(Json(Value::Null))
}

/// The build with Vulkan works with every maker and weighs a tenth of the one with CUDA.
async fn install_llama(app: &App, progress: &Progress, folder: &std::path::Path, maker: &str) -> Result<()> {
    const REPOSITORY: &str = "ggml-org/llama.cpp";
    let arm = cfg!(target_arch = "aarch64");
    let arch = if arm { "arm64" } else { "x64" };
    let end = match (env::consts::OS, maker.is_empty()) {
        ("macos", _) => format!("bin-macos-{arch}.tar.gz"),
        ("windows", true) => format!("bin-win-cpu-{arch}.zip"),
        ("windows", false) => format!("bin-win-vulkan-{arch}.zip"),
        (_, true) => format!("bin-ubuntu-{arch}.tar.gz"),
        (_, false) => format!("bin-ubuntu-vulkan-{arch}.tar.gz"),
    };
    // releases carry only the name of the build from which they were made
    let tag = system::download(app, REPOSITORY, "nightly-tag.txt").await?;
    let tag = String::from_utf8(tag)?.trim().to_string();
    let asset = system::asset(app, REPOSITORY, &format!("tags/{tag}"), &format!("llama-{tag}-{end}")).await?;
    let archive = folder.join("archive");
    let file = File { to: archive.clone(), ..asset };
    download::fetch(app, progress, &[file]).await?;
    progress.phase("install", 0);
    system::extract(&archive, folder).await?;
    fs::remove_file(archive)?;
    find_in(folder, &format!("llama-server{}", env::consts::EXE_SUFFIX)).context("nel pacchetto manca llama-server")?;
    Ok(())
}

/// A separate Python for each engine, so that they cannot spoil each other nor the system's.
async fn install_python(app: &App, progress: &Progress, folder: &std::path::Path, id: &str) -> Result<()> {
    progress.phase("install", 0);
    let uv = system::uv(app).await?;
    let run = async |args: &[&str]| -> Result<()> {
        let mut command = system::command(&uv);
        command
            .args(args)
            .env("UV_PYTHON_INSTALL_DIR", folder.join("python"))
            .env("UV_CACHE_DIR", folder.join("cache"));
        let output = command.output().await.context("uv non parte")?;
        if !output.status.success() {
            let text = String::from_utf8_lossy(&output.stderr).trim().to_string();
            bail!("{}", text.chars().skip(text.chars().count().saturating_sub(700)).collect::<String>());
        }
        Ok(())
    };
    let env = folder.join("env").to_string_lossy().into_owned();
    run(&["venv", "--managed-python", "--python", "3.12", &env]).await?;
    let python = python(app, id).to_string_lossy().into_owned();
    let packages = PACKAGES.iter().find(|p| p.0 == id).context("motore sconosciuto")?.1;
    run(&[&["pip", "install", "--torch-backend", "auto", "--python", &python], packages].concat()).await?;
    Ok(fs::remove_dir_all(folder.join("cache"))?)
}

/// What RustDot downloaded by itself.
pub fn models(app: &App) -> Result<Vec<Value>> {
    let list: Vec<Value> = serde_json::from_str(&app.db.setting("engine_models")?.unwrap_or("[]".into()))?;
    Ok(list.into_iter().filter(|m| m["path"].as_str().is_some_and(|p| app.dir.join(p).exists())).collect())
}

pub fn add_model(app: &App, engine: &str, name: &str, path: &str, size: u64) -> Result<()> {
    let mut list = models(app)?;
    list.retain(|m| m["engine"] != engine || m["name"] != name);
    list.push(json!({ "engine": engine, "name": name, "path": path, "size": size }));
    app.db.set_setting("engine_models", &json!(list).to_string())
}

#[derive(Deserialize)]
pub struct Model {
    engine: String,
    name: String,
}

pub async fn delete_model(State(app): State<Shared>, Json(m): Json<Model>) -> ApiResult {
    let mut list = models(&app)?;
    let is = |v: &Value| v["engine"] == *m.engine && v["name"] == *m.name;
    let found = list.iter().find(|v| is(v)).cloned().ok_or_else(|| ApiError::bad("Questo modello non c'è più"))?;
    stop(&app, None).await;
    list.retain(|v| !is(v));
    app.db.set_setting("engine_models", &json!(list).to_string())?;
    let path = found["path"].as_str().unwrap_or("");
    // the same files can serve two engines
    if !list.iter().any(|v| v["path"] == path) {
        let full = app.dir.join(path);
        let stem = full.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match stem.split_once("-00001-of-") {
            _ if full.is_dir() => fs::remove_dir_all(full)?,
            Some((start, _)) => {
                for entry in fs::read_dir(full.parent().context("percorso non valido")?)?.flatten() {
                    if entry.file_name().to_string_lossy().starts_with(&format!("{start}-0")) {
                        fs::remove_file(entry.path())?;
                    }
                }
            }
            None => fs::remove_file(full)?,
        }
    }
    if app.model()?.is_some_and(|c| c.engine == m.engine && c.model == m.name) {
        app.db.exec("DELETE FROM settings WHERE key = 'model'", [])?;
    }
    app.changed(None);
    Ok(Json(Value::Null))
}

/// Frees the memory now, or the disk too when `id` is an engine.
pub async fn remove(State(app): State<Shared>, Path(id): Path<String>) -> ApiResult {
    stop(&app, None).await;
    if ALL.contains(&id.as_str()) {
        fs::remove_dir_all(folder(&app, &id))?;
    }
    Ok(Json(Value::Null))
}
