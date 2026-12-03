//! Voice, all on this computer: what the owner says becomes text to correct, answers are read aloud.
//! The programs are sherpa-onnx's, the models Parakeet (NVIDIA) and Supertonic, all open.
use crate::{
    api::{ApiError, ApiResult},
    app::{App, Shared, random_token},
    download::{self, File},
    engine, system,
};
use anyhow::{Context, Result, bail};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::header,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf, time::Duration};
use tokio::process::Command;

const RELEASES: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
const LIMIT: Duration = Duration::from_secs(180);

/// Folder, path on GitHub, size, SHA-256.
type Package = (&'static str, &'static str, u64, &'static str);

const LISTEN: Package = (
    "listen",
    "asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
    0, // the server says it
    "1495e91b59d7fc53ddca91f3431758ec99f8fa253fdb0e1e851be0f72b14b0f9",
);
const SPEAK: Package = (
    "speak",
    "tts-models/sherpa-onnx-supertonic-3-tts-int8-2026-05-11.tar.bz2",
    0,
    "82fa96f91c4ef8abaae3a14a3f4153facf88bed821d1f7331cec2700f432c427",
);

fn program() -> Option<Package> {
    let (path, size, sha256) = match (env::consts::OS, env::consts::ARCH) {
        ("linux", "x86_64") => (
            "v2.0.3/sherpa-onnx-v2.0.3-linux-x64-shared.tar.bz2",
            29_936_514,
            "615b1bf0140bf09051c15fde6579e48543696352ebd477217d2e69b49d9aec13",
        ),
        ("linux", "aarch64") => (
            "v2.0.3/sherpa-onnx-v2.0.3-linux-aarch64-shared-cpu.tar.bz2",
            29_516_176,
            "c42748225180235bdd4ba10f8c4575b54beb8d5b26a5303bb3051026a0fe4e53",
        ),
        ("macos", _) => (
            "v2.0.3/sherpa-onnx-v2.0.3-osx-universal2-shared.tar.bz2",
            46_933_788,
            "563e084981190996f3f5620000b1c62447182ff01ff39dea1158df9dc4fd229c",
        ),
        ("windows", "x86_64") => (
            "v2.0.3/sherpa-onnx-v2.0.3-win-x64-shared-MT-Release.tar.bz2",
            32_180_449,
            "1d2414ac8921f718ba3188782f80475f525a3d82eeb59cef75ceb9360fbf8182",
        ),
        _ => return None,
    };
    Some(("program", path, size, sha256))
}

fn folder(app: &App, part: &str) -> PathBuf {
    app.dir.join("voice").join(part)
}

fn ready(app: &App, part: &str) -> bool {
    folder(app, "program").join("ready").exists() && folder(app, part).join("ready").exists()
}

pub async fn read(State(app): State<Shared>) -> ApiResult {
    Ok(Json(json!({ "possible": program().is_some(), "listen": ready(&app, "listen"), "speak": ready(&app, "speak") })))
}

pub async fn install(State(app): State<Shared>, Path(part): Path<String>) -> ApiResult {
    let (model, name) = match part.as_str() {
        "listen" => (LISTEN, "Dettatura (Parakeet v3)"),
        "speak" => (SPEAK, "Lettura ad alta voce (Supertonic 3)"),
        _ => return Err(ApiError::bad("Scegli dettatura o lettura")),
    };
    let program = program().ok_or_else(|| ApiError::bad("La voce non è disponibile per questo tipo di computer"))?;
    let about = json!({ "name": name, "from": "GitHub, k2-fsa/sherpa-onnx", "kind": "voice" });
    download::start(&app, about, move |app, progress| async move {
        let missing: Vec<Package> =
            [program, model].into_iter().filter(|p| !folder(&app, p.0).join("ready").exists()).collect();
        let mut files = Vec::new();
        for (part, path, size, sha256) in &missing {
            let url = format!("{RELEASES}/{path}");
            let size = if *size > 0 { *size } else { length(&app, &url).await? };
            files.push(File { url, to: folder(&app, part).join("archive"), size, sha256: sha256.to_string() });
        }
        download::fetch(&app, &progress, &files).await?;
        progress.phase("install", 0);
        for (part, ..) in missing {
            let folder = folder(&app, part);
            let archive = folder.join("archive");
            system::extract(&archive, &folder).await?;
            fs::remove_file(archive)?;
            fs::write(folder.join("ready"), "")?;
        }
        Ok(json!({ "installed": part }))
    })?;
    Ok(Json(Value::Null))
}

async fn length(app: &App, url: &str) -> Result<u64> {
    let response = app.http.head(url).header("user-agent", "rustdot").timeout(Duration::from_secs(20)).send().await?;
    let size =
        response.error_for_status()?.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()?.parse().ok());
    size.context("GitHub non dice quanto è grande il file")
}

pub async fn remove(State(app): State<Shared>) -> ApiResult {
    let folder = app.dir.join("voice");
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    Ok(Json(Value::Null))
}

fn command(app: &App, name: &str) -> Result<Command> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    let path =
        engine::find_in(&folder(app, "program"), &file).with_context(|| format!("manca {name}: reinstalla la voce"))?;
    Ok(system::command(path))
}

/// A file of a model, wherever its package put it.
fn file(app: &App, part: &str, name: &str) -> Result<String> {
    let found =
        engine::find_in(&folder(app, part), name).with_context(|| format!("manca {name}: reinstalla la voce"))?;
    Ok(found.to_string_lossy().into_owned())
}

// shortcut: the model is loaded again at every use, keep a program running if a second of wait becomes a problem
async fn run(mut command: Command) -> Result<String> {
    let output = tokio::time::timeout(LIMIT, command.output()).await.context("la voce ci mette troppo")??;
    let text = [&output.stdout[..], &output.stderr[..]].concat();
    let text = String::from_utf8_lossy(&text).into_owned();
    if !output.status.success() {
        let end: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).rev().take(3).collect();
        bail!("il programma della voce ha dato errore: {}", end.join(" ").chars().take(400).collect::<String>());
    }
    Ok(text)
}

/// A file that goes away with the request, also when the page stops waiting.
struct Temporary(PathBuf);

impl Temporary {
    fn new(app: &App) -> Self {
        Self(app.dir.join("voice").join(format!("{}.wav", &random_token()[..16])))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        fs::remove_file(&self.0).ok();
    }
}

/// From a WAV file, 16 kHz with one channel, to text.
pub async fn listen(State(app): State<Shared>, body: Bytes) -> ApiResult {
    if !ready(&app, "listen") {
        return Err(ApiError::bad("La dettatura non è installata: la trovi in Impostazioni, Voce"));
    }
    if !body.starts_with(b"RIFF") || body.get(8..12) != Some(b"WAVE") {
        return Err(ApiError::bad("La registrazione non è un file WAV"));
    }
    let audio = Temporary::new(&app);
    fs::write(&audio.0, body)?;
    let mut command = command(&app, "sherpa-onnx-offline")?;
    for part in ["encoder", "decoder", "joiner"] {
        command.arg(format!("--{part}={}", file(&app, "listen", &format!("{part}.int8.onnx"))?));
    }
    command.arg(format!("--tokens={}", file(&app, "listen", "tokens.txt")?));
    command.args(["--model-type=nemo_transducer", "--num-threads=4"]).arg(&audio.0);
    Ok(Json(json!({ "text": transcript(&run(command).await?)? })))
}

/// The program writes one JSON object for each file, among other lines.
fn transcript(output: &str) -> Result<String> {
    let results = output.lines().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok());
    let text = results.filter_map(|r| r["text"].as_str().map(|t| t.trim().to_string())).next_back();
    text.context("il programma della voce non ha dato una trascrizione")
}

#[derive(Deserialize)]
pub struct Speech {
    text: String,
    /// One of the ten voices of the model.
    voice: u8,
    speed: f32,
    lang: String,
}

/// From a short text to a WAV file. The page asks for one piece at a time, so it can start at once.
pub async fn speak(State(app): State<Shared>, Json(s): Json<Speech>) -> Result<Response, ApiError> {
    if !ready(&app, "speak") {
        return Err(ApiError::bad("La lettura ad alta voce non è installata: la trovi in Impostazioni, Voce"));
    }
    // a text that starts with a dash would be an option
    let text = s.text.trim_start_matches(|c: char| !c.is_alphanumeric()).trim();
    if text.is_empty() || text.chars().count() > 1000 {
        return Err(ApiError::bad("Il testo da leggere è vuoto o troppo lungo"));
    }
    if s.voice > 9
        || !(0.5..=2.0).contains(&s.speed)
        || s.lang.len() != 2
        || !s.lang.bytes().all(|b| b.is_ascii_lowercase())
    {
        return Err(ApiError::bad("Voce, velocità o lingua non valide"));
    }
    let audio = Temporary::new(&app);
    let mut command = command(&app, "sherpa-onnx-offline-tts")?;
    for (option, name) in [
        ("duration-predictor", "duration_predictor.int8.onnx"),
        ("text-encoder", "text_encoder.int8.onnx"),
        ("vector-estimator", "vector_estimator.int8.onnx"),
        ("vocoder", "vocoder.int8.onnx"),
        ("tts-json", "tts.json"),
        ("unicode-indexer", "unicode_indexer.bin"),
        ("voice-style", "voice.bin"),
    ] {
        command.arg(format!("--supertonic-{option}={}", file(&app, "speak", name)?));
    }
    command.arg(format!("--sid={}", s.voice)).arg(format!("--speed={}", s.speed)).arg(format!("--lang={}", s.lang));
    command
        .args(["--num-steps=8", "--num-threads=4"])
        .arg(format!("--output-filename={}", audio.0.display()))
        .arg(text);
    run(command).await?;
    let bytes = fs::read(&audio.0).context("il programma della voce non ha prodotto l'audio")?;
    Ok(([(header::CONTENT_TYPE, "audio/wav")], bytes).into_response())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_transcript_is_found_among_other_lines() {
        let output = "OfflineRecognizerConfig(...)\nDone!\na.wav\n{\"lang\": \"\", \"text\": \" Ciao Marta.\", \"tokens\": []}\n----\nnum threads: 4";
        assert_eq!(super::transcript(output).unwrap(), "Ciao Marta.");
        assert!(super::transcript("niente").is_err());
    }
}
