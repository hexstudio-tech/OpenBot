//! One download at a time: models, programs, voices. It goes on when the page is closed, counts the
//! bytes that really arrived, and ends as soon as the owner stops it.
use crate::{
    api::ApiResult,
    app::{App, Shared},
};
use anyhow::{Context, Result, bail};
use axum::{Json, extract::State};
use futures_util::StreamExt;
use reqwest::StatusCode;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub struct Job {
    state: Mutex<Value>,
    cancel: Mutex<CancellationToken>,
}

/// Where a job writes how it is going.
#[derive(Clone)]
pub struct Progress {
    app: Shared,
    shown: Arc<Mutex<Option<Instant>>>,
}

impl Progress {
    /// "download", "check" or "install", and how much there is to do: 0 when nobody can tell.
    pub fn phase(&self, name: &str, total: u64) {
        self.set(|state| {
            (state["phase"], state["total"]) = (json!(name), json!(total));
            state["done"] = json!(0);
        });
        self.show(true);
    }

    pub fn done(&self, bytes: u64) {
        self.set(|state| state["done"] = json!(bytes));
        self.show(false);
    }

    fn set(&self, change: impl FnOnce(&mut Value)) {
        change(&mut self.app.job.state.lock().unwrap());
    }

    /// Pages read the whole state again at every event: a few times a second is enough.
    fn show(&self, now: bool) {
        let mut shown = self.shown.lock().unwrap();
        if now || shown.is_none_or(|at| at.elapsed() > Duration::from_millis(300)) {
            *shown = Some(Instant::now());
            self.app.emit(json!({ "type": "download" }));
        }
    }
}

/// Starts `work`. `about` says what it is: name, where it comes from, kind. What `work` returns is for the page.
pub fn start<F>(app: &Shared, about: Value, work: impl FnOnce(Shared, Progress) -> F) -> Result<()>
where
    F: Future<Output = Result<Value>> + Send + 'static,
{
    let cancel = CancellationToken::new();
    {
        let mut state = app.job.state.lock().unwrap();
        if state["running"] == true {
            bail!(
                "sto già scaricando {}: aspetta che finisca, oppure interrompi",
                state["name"].as_str().unwrap_or("")
            );
        }
        *state = about;
        (state["running"], state["phase"], state["done"], state["total"]) =
            (json!(true), json!("download"), json!(0), json!(0));
        *app.job.cancel.lock().unwrap() = cancel.clone();
    }
    let progress = Progress { app: app.clone(), shown: Default::default() };
    let work = work(app.clone(), progress.clone());
    progress.show(true);
    tokio::spawn(async move {
        // dropping the work closes its connections and ends its programs
        let result = tokio::select! {
            result = work => Some(result),
            () = cancel.cancelled() => None,
        };
        progress.set(|state| {
            state["running"] = json!(false);
            match result {
                Some(Ok(value)) => state["result"] = value,
                Some(Err(error)) => state["error"] = json!(format!("{error:#}")),
                None => state["stopped"] = json!(true),
            }
        });
        progress.show(true);
    });
    Ok(())
}

pub async fn state(State(app): State<Shared>) -> ApiResult {
    Ok(Json(app.job.state.lock().unwrap().clone()))
}

/// Stops the download, or forgets how the last one ended.
pub async fn stop(State(app): State<Shared>) -> ApiResult {
    app.job.cancel.lock().unwrap().cancel();
    let mut state = app.job.state.lock().unwrap();
    if state["running"] != true {
        *state = Value::Null;
        app.emit(json!({ "type": "download" }));
    }
    Ok(Json(Value::Null))
}

/// A file to fetch, with its SHA-256 when the source publishes one.
pub struct File {
    pub url: String,
    pub to: PathBuf,
    pub size: u64,
    pub sha256: String,
}

/// Fetches some files, continuing those left halfway, and checks them.
pub async fn fetch(app: &App, progress: &Progress, files: &[File]) -> Result<()> {
    let total = files.iter().map(|f| f.size).sum::<u64>();
    let there = |f: &File| fs::metadata(&f.to).or_else(|_| fs::metadata(part(&f.to))).map_or(0, |m| m.len());
    let missing = total.saturating_sub(files.iter().map(there).sum());
    if let Some(free) = crate::hardware::free_space(&app.dir).await
        && missing + (1 << 30) > free
    {
        bail!("non c'è abbastanza spazio sul disco: servono {} GB, ne restano {}", gb(missing), gb(free));
    }
    progress.phase("download", total);
    let mut before = 0;
    for file in files {
        if !fs::metadata(&file.to).is_ok_and(|m| m.len() == file.size) {
            fetch_one(app, progress, file, before).await.with_context(|| name_of(&file.to))?;
        }
        before += file.size;
        progress.done(before);
    }
    progress.phase("check", total);
    let mut before = 0;
    for file in files.iter().filter(|f| part(&f.to).exists()) {
        check(progress, file, before).await?;
        before += file.size;
    }
    Ok(())
}

fn gb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e9).replace('.', ",")
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn part(path: &Path) -> PathBuf {
    path.with_file_name(format!("{}.part", name_of(path)))
}

async fn fetch_one(app: &App, progress: &Progress, file: &File, before: u64) -> Result<()> {
    let part = part(&file.to);
    fs::create_dir_all(part.parent().context("percorso non valido")?)?;
    let mut failures = 0;
    loop {
        let have = fs::metadata(&part).map_or(0, |m| m.len());
        if file.size > 0 && have == file.size {
            return Ok(());
        }
        match piece(app, progress, file, &part, if have < file.size { have } else { 0 }, before).await {
            Ok(()) => return Ok(()),
            // a line that drops now and then must not lose hours of work
            Err(error) if failures < 5 && error.downcast_ref::<reqwest::Error>().is_none_or(|e| !e.is_status()) => {
                failures += if fs::metadata(&part).map_or(0, |m| m.len()) > have { 0 } else { 1 };
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(error) => return Err(error),
        }
    }
}

async fn piece(app: &App, progress: &Progress, file: &File, part: &Path, have: u64, before: u64) -> Result<()> {
    let mut request = app.http.get(&file.url).header("user-agent", "rustdot");
    if have > 0 {
        request = request.header("range", format!("bytes={have}-"));
    }
    let response = request.send().await?.error_for_status()?;
    let mut have = if response.status() == StatusCode::PARTIAL_CONTENT { have } else { 0 };
    let mut out = fs::OpenOptions::new().create(true).write(true).truncate(have == 0).append(have > 0).open(part)?;
    let mut stream = response.bytes_stream();
    while let Some(chunk) =
        tokio::time::timeout(Duration::from_secs(60), stream.next()).await.context("la connessione si è fermata")?
    {
        let chunk = chunk?;
        out.write_all(&chunk).context("non riesco a scrivere sul disco")?;
        have += chunk.len() as u64;
        progress.done(before + have);
    }
    if file.size > 0 && have != file.size {
        bail!("arrivati {have} byte su {}", file.size);
    }
    Ok(())
}

async fn check(progress: &Progress, file: &File, before: u64) -> Result<()> {
    let (part, to, expected, progress) = (part(&file.to), file.to.clone(), file.sha256.clone(), progress.clone());
    tokio::task::spawn_blocking(move || {
        if !expected.is_empty() {
            let (mut reader, mut hash) = (fs::File::open(&part)?, Sha256::new());
            let (mut buffer, mut read) = (vec![0; 1 << 20], 0);
            loop {
                let n = reader.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                hash.update(&buffer[..n]);
                read += n as u64;
                progress.done(before + read);
            }
            if hash.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>() != expected {
                fs::remove_file(&part)?;
                bail!("{} è arrivato rovinato e l'ho cancellato: riprova", name_of(&to));
            }
        }
        Ok(fs::rename(part, to)?)
    })
    .await?
}
