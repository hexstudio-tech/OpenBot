//! Servers on the owner's own computers: which models they have, and downloading new ones.
use super::IDLE;
use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use reqwest::Client;
use serde_json::{Value, json};
use std::time::Duration;

/// Makes Ollama download a model. `on_progress` receives the percentage of the current file.
pub async fn pull(http: &Client, url: &str, model: &str, mut on_progress: impl FnMut(u64)) -> Result<()> {
    let request = http.post(format!("{url}/api/pull")).json(&json!({ "model": model }));
    let response = request.send().await.context("Ollama non risponde")?;
    let mut stream = response.bytes_stream();
    let (mut buffer, mut done, mut shown) = (Vec::new(), false, 0);
    while let Some(chunk) = tokio::time::timeout(IDLE, stream.next()).await.context("lo scaricamento si è fermato")? {
        buffer.extend_from_slice(&chunk.context("scaricamento interrotto: riprova, riparte da dove era")?);
        while let Some(end) = buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=end).collect();
            let event: Value = serde_json::from_slice(&line).unwrap_or_default();
            if let Some(error) = event["error"].as_str() {
                bail!("{error}");
            }
            done |= event["status"] == "success";
            // small files follow the big one: never go back
            if let (Some(total @ 1..), Some(now)) = (event["total"].as_u64(), event["completed"].as_u64())
                && now * 100 / total > shown
            {
                shown = now * 100 / total;
                on_progress(shown);
            }
        }
    }
    if !done {
        bail!(
            "{}",
            if buffer.is_empty() { "scaricamento interrotto".into() } else { String::from_utf8_lossy(&buffer) }
        );
    }
    Ok(())
}

/// Asks a server which models it has. Returns None when nothing answers there.
pub async fn detect(http: &Client, url: &str, api_key: &str) -> Option<Value> {
    let get = |path: &str| {
        let mut request = http.get(format!("{url}{path}")).timeout(Duration::from_secs(4));
        if !api_key.is_empty() {
            request = request.bearer_auth(api_key);
        }
        async move { request.send().await.ok()?.error_for_status().ok()?.json::<Value>().await.ok() }
    };
    // llama.cpp also answers /api/tags, but only Ollama has /api/version
    if get("/api/version").await.is_some_and(|v| v["version"].is_string()) {
        let tags = get("/api/tags").await?;
        let models = tags["models"].as_array()?.iter().map(|m| {
            let capabilities = m["capabilities"].as_array();
            json!({
                "name": m["name"],
                "context": 16384,
                // older Ollama versions do not list capabilities: assume the best
                "tools": capabilities.is_none_or(|c| c.contains(&json!("tools"))),
            })
        });
        return Some(json!({ "name": "Ollama", "kind": "ollama", "url": url, "models": models.collect::<Vec<_>>() }));
    }
    let list = get("/v1/models").await?;
    let data = list["data"].as_array()?;
    let name = match data.first().and_then(|m| m["owned_by"].as_str()) {
        Some("llamacpp") => "llama.cpp",
        Some("vllm") => "vLLM",
        _ => "Server compatibile OpenAI",
    };
    let models = data.iter().map(|m| {
        let context = m["meta"]["n_ctx"].as_u64().or(m["max_model_len"].as_u64()).unwrap_or(8192);
        json!({ "name": m["id"], "context": context, "tools": true })
    });
    Some(json!({ "name": name, "kind": "openai", "url": url, "models": models.collect::<Vec<_>>() }))
}
