//! Where models come from: Ollama's library, and Hugging Face with the versions prepared by Unsloth and others.
use crate::{
    api::{ApiError, ApiResult, clean_url},
    app::{App, Shared},
    download::{self, File},
    engine, llm,
    oauth::json_or_error,
};
use anyhow::{Context, Result, bail};
use axum::{
    Json,
    extract::{Query, State},
};
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};

async fn get(app: &App, url: Url) -> Result<Value> {
    let request = app.http.get(url).header("user-agent", "rustdot").timeout(Duration::from_secs(20));
    // ollama's registry answers without it too, but with a warning in the body
    let request = request.header("accept", "application/json, application/vnd.docker.distribution.manifest.v2+json");
    json_or_error(request.send().await.context("non riesco a leggere l'elenco dei modelli")?).await
}

#[derive(Deserialize)]
pub struct Search {
    #[serde(default)]
    q: String,
    /// Only this publisher, when not empty.
    #[serde(default)]
    author: String,
    /// "llama" wants GGUF files; the others read the original ones.
    #[serde(default)]
    engine: String,
}

pub async fn search(State(app): State<Shared>, Query(s): Query<Search>) -> ApiResult {
    let gguf = !matches!(s.engine.as_str(), "vllm" | "airllm");
    let mut url = Url::parse(&format!("{}/api/models", app.endpoints.huggingface))?;
    {
        let mut query = url.query_pairs_mut();
        query.extend_pairs([("search", s.q.trim()), ("sort", "downloads"), ("direction", "-1"), ("limit", "40")]);
        query.append_pair("filter", if gguf { "gguf" } else { "safetensors" });
        if !s.author.is_empty() {
            query.append_pair("author", &s.author);
        }
        for field in ["downloads", "gated", "pipeline_tag", if gguf { "gguf" } else { "safetensors" }] {
            query.append_pair("expand[]", field);
        }
    }
    let found = get(&app, url).await?;
    let models: Vec<Value> =
        found.as_array().into_iter().flatten().filter_map(|m| describe(m, gguf)).take(20).collect();
    Ok(Json(json!(models)))
}

/// Only models that chat. The others on the site make images, voices or numbers.
fn describe(m: &Value, gguf: bool) -> Option<Value> {
    let id = m["id"].as_str()?;
    let (author, name) = id.split_once('/')?;
    let info = if gguf { &m["gguf"] } else { &m["safetensors"] };
    let template = info["chat_template"].as_str();
    let chats = matches!(m["pipeline_tag"].as_str(), Some("text-generation" | "image-text-to-text"));
    let gated = !matches!(m["gated"], Value::Null | Value::Bool(false)); // they need an account and a permission
    if gated || (if gguf { template.is_none() } else { !chats }) {
        return None;
    }
    Some(json!({
        "id": id,
        "author": author,
        "name": name.trim_end_matches("-GGUF").trim_end_matches("-gguf"),
        "params": info["total"],
        "context": info["context_length"],
        "tools": template.is_none_or(|t| t.contains("tool")),
        "downloads": m["downloads"],
    }))
}

#[derive(Deserialize)]
pub struct Versions {
    repo: String,
    #[serde(default)]
    engine: String,
}

/// The versions of a model: the same one, more or less compressed.
pub async fn versions(State(app): State<Shared>, Query(v): Query<Versions>) -> ApiResult {
    let files = files(&app, &v.repo).await?;
    if matches!(v.engine.as_str(), "vllm" | "airllm") {
        let files = original(files);
        return Ok(Json(json!([{ "name": "", "size": files.iter().map(|f| f.1).sum::<u64>() }])));
    }
    let mut list: Vec<_> = quants(files).into_iter().map(|(name, f)| (name, f.iter().map(|f| f.1).sum())).collect();
    list.sort_by_key(|v: &(String, u64)| v.1);
    Ok(Json(list.into_iter().map(|(name, size)| json!({ "name": name, "size": size })).collect()))
}

/// Path, size, SHA-256.
type Remote = (String, u64, String);

async fn files(app: &App, repo: &str) -> Result<Vec<Remote>> {
    check_repo(repo)?;
    let url = format!("{}/api/models/{repo}/tree/main?recursive=true", app.endpoints.huggingface);
    let tree = get(app, Url::parse(&url)?).await?;
    let tree = tree.as_array().context("Hugging Face non ha dato l'elenco dei file")?;
    let files = tree.iter().filter(|f| f["type"] == "file").filter_map(|f| {
        let path = f["path"].as_str().filter(|p| safe(p))?;
        Some((path.to_string(), f["size"].as_u64()?, f["lfs"]["oid"].as_str().unwrap_or("").to_string()))
    });
    Ok(files.collect())
}

/// "author/name", without anything that could change an address or a folder.
fn check_repo(repo: &str) -> Result<()> {
    if repo.split('/').count() != 2 || !safe(repo) {
        bail!("scrivi il modello come su Hugging Face: autore/nome");
    }
    Ok(())
}

fn safe(path: &str) -> bool {
    path.split('/').all(|part| {
        !part.is_empty()
            && !part.starts_with('.')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    })
}

/// GGUF files by version. Large ones are split in parts, named like "x-Q4_K_M-00001-of-00003.gguf".
fn quants(files: Vec<Remote>) -> BTreeMap<String, Vec<Remote>> {
    let mut all: BTreeMap<String, Vec<Remote>> = BTreeMap::new();
    for file in files {
        let name = file.0.rsplit('/').next().unwrap_or_default().to_string();
        let Some(stem) = name.strip_suffix(".gguf").filter(|n| !n.contains("mmproj") && !n.contains("imatrix")) else {
            continue;
        };
        let stem = match stem.rsplit_once("-of-").and_then(|(a, _)| a.rsplit_once('-')) {
            Some((stem, number)) if number.chars().all(|c| c.is_ascii_digit()) => stem,
            _ => stem,
        };
        // the version is what follows the last dash or dot, with Unsloth's "UD-" before it
        let (rest, quant) = stem.rsplit_once(['-', '.']).unwrap_or(("", stem));
        let quant = if rest.ends_with("-UD") { format!("UD-{quant}") } else { quant.to_string() };
        let known = quant.trim_start_matches("UD-").to_ascii_uppercase();
        if ["Q", "IQ", "TQ", "F16", "F32", "BF16", "MXFP", "NVFP"].iter().any(|start| known.starts_with(start)) {
            all.entry(quant).or_default().push(file);
        }
    }
    all.values_mut().for_each(|files| files.sort());
    all
}

/// What vLLM and AirLLM read: weights, settings and vocabulary.
fn original(files: Vec<Remote>) -> Vec<Remote> {
    let weights = |f: &Remote| f.0.ends_with(".safetensors");
    let wanted = |f: &Remote| {
        weights(f) || [".json", ".txt", ".model", ".jinja", ".tiktoken"].iter().any(|end| f.0.ends_with(end))
    };
    files.into_iter().filter(|f| !f.0.contains('/') && wanted(f)).collect()
}

/// The address with the list of files of a model that Ollama can download.
fn manifest(app: &App, model: &str) -> Result<Url> {
    let (name, tag) = model.rsplit_once(':').filter(|(_, tag)| !tag.contains('/')).unwrap_or((model, "latest"));
    if !safe(name) || !safe(tag) {
        bail!("il nome del modello contiene caratteri non validi");
    }
    let hub = ["hf.co/", "huggingface.co/"].iter().find_map(|start| name.strip_prefix(start));
    let (registry, name) = match hub {
        Some(repo) => (&app.endpoints.huggingface, repo.to_string()),
        None if name.contains('/') => (&app.endpoints.ollama, name.to_string()),
        None => (&app.endpoints.ollama, format!("library/{name}")),
    };
    Ok(Url::parse(&format!("{registry}/v2/{name}/manifests/{tag}"))?)
}

/// Bytes that Ollama will download.
async fn size(app: &App, model: &str) -> Result<u64> {
    let manifest = get(app, manifest(app, model)?).await;
    let manifest = manifest.with_context(|| format!("non trovo il modello «{model}»: controlla il nome"))?;
    let layers = manifest["layers"].as_array().context("elenco dei file non leggibile")?;
    Ok(layers.iter().chain([&manifest["config"]]).filter_map(|l| l["size"].as_u64()).sum())
}

#[derive(Deserialize)]
pub struct Wanted {
    engine: String,
    /// Ollama's address.
    #[serde(default)]
    url: String,
    /// A name of Ollama's library, or "author/name" on Hugging Face.
    model: String,
    #[serde(default)]
    quant: String,
}

pub async fn fetch(State(app): State<Shared>, Json(w): Json<Wanted>) -> ApiResult {
    let model = w.model.trim().to_string();
    if w.engine == "ollama" {
        let url = clean_url(&w.url)?;
        let total = size(&app, &model).await?;
        let from = if model.starts_with("hf.co/") { "Hugging Face" } else { "Libreria di Ollama" };
        let about = json!({ "name": model, "from": from, "kind": "model" });
        download::start(&app, about, |app, progress| async move {
            progress.phase("download", total);
            llm::pull(&app.http, &url, &model, &progress).await?;
            // the only proof that counts: the server lists it
            let server = llm::detect(&app.http, &url, "").await.context("Ollama non risponde più")?;
            let named = |m: &&Value| m["name"] == *model || m["name"] == format!("{model}:latest");
            let found = server["models"].as_array().into_iter().flatten().find(named);
            let found = found.context("Ollama dice di aver finito, ma il modello non compare nel suo elenco")?;
            Ok(
                json!({ "engine": "", "kind": "ollama", "url": url, "model": found["name"], "context": 16384, "tools": found["tools"] }),
            )
        })?;
        return Ok(Json(Value::Null));
    }
    if !engine::ALL.contains(&w.engine.as_str()) {
        return Err(ApiError::bad("Motore sconosciuto"));
    }
    let remote = files(&app, &model).await?;
    let chosen = match w.engine.as_str() {
        "llama" => quants(remote).remove(&w.quant).context("questa versione non esiste più: aggiorna l'elenco")?,
        _ => original(remote),
    };
    if !chosen.iter().any(|f| f.0.ends_with(".gguf") || f.0.ends_with(".safetensors")) {
        return Err(ApiError::bad("Qui non ci sono file di un modello che questo motore sa leggere"));
    }
    let folder = format!("models/{model}");
    let first = format!("{folder}/{}", chosen[0].0);
    let list: Vec<File> = chosen
        .into_iter()
        .map(|(path, size, sha256)| File {
            url: format!("{}/{model}/resolve/main/{path}", app.endpoints.huggingface),
            to: app.dir.join(&folder).join(path),
            size,
            sha256,
        })
        .collect();
    let name = if w.quant.is_empty() { model.clone() } else { format!("{model}:{}", w.quant) };
    let about = json!({ "name": name, "from": "Hugging Face", "kind": "model" });
    download::start(&app, about, |app, progress| async move {
        download::fetch(&app, &progress, &list).await?;
        let size: u64 = list.iter().map(|f| f.size).sum();
        // llama.cpp opens the first part, the others a folder
        let path = if w.engine == "llama" { first } else { folder };
        engine::add_model(&app, &w.engine, &name, &path, size)?;
        Ok(
            json!({ "engine": w.engine, "kind": engine::dialect(&w.engine), "url": "", "model": name, "context": 16384, "tools": true }),
        )
    })?;
    Ok(Json(Value::Null))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_the_names_of_the_files() {
        let names = [
            "a-Q4_K_M.gguf",
            "a-UD-Q4_K_XL.gguf",
            "UD-Q8_K_XL/a-UD-Q8_K_XL-00002-of-00002.gguf",
            "UD-Q8_K_XL/a-UD-Q8_K_XL-00001-of-00002.gguf",
            "mmproj-F16.gguf",
            "a.Q5_K_S.gguf",
            "imatrix.gguf",
            "README.md",
        ];
        let found = quants(names.iter().map(|n| (n.to_string(), 1, String::new())).collect());
        assert_eq!(found.keys().collect::<Vec<_>>(), ["Q4_K_M", "Q5_K_S", "UD-Q4_K_XL", "UD-Q8_K_XL"]);
        assert!(found["UD-Q8_K_XL"][0].0.ends_with("00001-of-00002.gguf"));
    }

    #[test]
    fn names_cannot_leave_their_folder() {
        for wrong in ["../x", "a/../b", "a/b/c", "a", "a/b?x", "/a", "a/.b"] {
            assert!(check_repo(wrong).is_err(), "{wrong}");
        }
        assert!(check_repo("unsloth/Qwen3.5-9B-GGUF").is_ok());
    }
}
