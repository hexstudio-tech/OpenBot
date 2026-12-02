//! Chat client for local model servers. Ollama uses its native API because only that one accepts
//! `num_ctx`; everything else speaks the OpenAI dialect.
use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    /// "ollama" or "openai"
    pub kind: String,
    pub url: String,
    pub model: String,
    pub context: usize,
    #[serde(default)]
    pub api_key: String,
}

#[derive(Default, Debug)]
pub struct ToolCall {
    pub name: String,
    /// Raw JSON text: models sometimes produce invalid JSON and must be told.
    pub args: String,
}

#[derive(Default, Debug)]
pub struct Reply {
    pub text: String,
    pub calls: Vec<ToolCall>,
}

// A cold model on a CPU can take minutes before its first token.
const IDLE: Duration = Duration::from_secs(600);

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

/// Streams a completion. `on_text` receives the whole visible text so far.
pub async fn chat(
    http: &Client,
    cfg: &ModelConfig,
    messages: &[Value],
    tools: &[Value],
    mut on_text: impl FnMut(&str),
) -> Result<Reply> {
    let ollama = cfg.kind == "ollama";
    let mut body = json!({ "model": cfg.model, "stream": true });
    if !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    let path = if ollama {
        body["messages"] = messages.iter().map(to_ollama).collect();
        // num_predict stops small models that never end their answer
        body["options"] = json!({ "num_ctx": cfg.context, "num_predict": reply_budget(cfg.context) });
        "/api/chat"
    } else {
        body["messages"] = json!(messages);
        "/v1/chat/completions"
    };

    let mut request = http.post(format!("{}{path}", cfg.url)).json(&body);
    if !cfg.api_key.is_empty() {
        request = request.bearer_auth(&cfg.api_key);
    }
    let response = tokio::time::timeout(IDLE, request.send())
        .await
        .context("il modello non ha risposto entro 10 minuti")?
        .with_context(|| format!("il server del modello non risponde su {}", cfg.url))?;
    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        bail!("il server del modello ha risposto {status}: {}", error_message(&text));
    }

    let mut stream = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();
    let mut raw = String::new();
    let mut calls: Vec<ToolCall> = Vec::new();
    loop {
        let chunk = tokio::time::timeout(IDLE, stream.next()).await.context("il modello si è bloccato")?;
        let ended = chunk.is_none();
        match chunk {
            Some(bytes) => buffer.extend_from_slice(&bytes.context("connessione con il modello interrotta")?),
            None => buffer.push(b'\n'),
        }
        while let Some(end) = buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim();
            let data = if ollama { line } else { line.strip_prefix("data:").unwrap_or("").trim() };
            let Ok(event) = serde_json::from_str::<Value>(data) else { continue };
            if !event["error"].is_null() {
                bail!("errore del modello: {}", error_message(data));
            }
            let delta = if ollama { &event["message"] } else { &event["choices"][0]["delta"] };
            if let Some(text) = delta["content"].as_str().filter(|t| !t.is_empty()) {
                raw.push_str(text);
                on_text(visible(&raw));
            }
            for (position, call) in delta["tool_calls"].as_array().into_iter().flatten().enumerate() {
                // OpenAI streams one call in pieces, tied together by `index`; Ollama sends whole calls
                let index = match call["index"].as_u64() {
                    Some(i) if !ollama => i as usize,
                    _ if ollama => calls.len(),
                    _ => position,
                };
                if index >= 64 {
                    bail!("il modello ha chiesto troppe azioni insieme");
                }
                while calls.len() <= index {
                    calls.push(ToolCall::default());
                }
                let function = &call["function"];
                calls[index].name.push_str(function["name"].as_str().unwrap_or(""));
                match &function["arguments"] {
                    Value::String(piece) => calls[index].args.push_str(piece),
                    Value::Null => {}
                    object => calls[index].args = object.to_string(),
                }
            }
        }
        if ended {
            break;
        }
    }
    Ok(Reply { text: visible(&raw).trim().to_string(), calls })
}

/// Room kept free for the answer, in tokens.
pub fn reply_budget(context: usize) -> usize {
    (context / 4).clamp(512, 8192)
}

/// Hides the reasoning that some servers leave inside the answer.
fn visible(raw: &str) -> &str {
    let text = raw.trim_start();
    if let Some(rest) = text.strip_prefix("<think>") {
        return rest.split_once("</think>").map_or("", |(_, answer)| answer.trim_start());
    }
    // the tag may still be arriving
    if !text.is_empty() && "<think>".starts_with(text) { "" } else { text }
}

fn to_ollama(message: &Value) -> Value {
    let mut message = message.clone();
    for call in message.get_mut("tool_calls").and_then(Value::as_array_mut).into_iter().flatten() {
        let args = call["function"]["arguments"].as_str().and_then(|a| serde_json::from_str(a).ok());
        call["function"]["arguments"] = args.unwrap_or_else(|| json!({}));
    }
    message
}

fn error_message(body: &str) -> String {
    let parsed: Value = serde_json::from_str(body).unwrap_or_default();
    let error = &parsed["error"];
    let text = error["message"].as_str().or(error.as_str()).or(parsed["message"].as_str()).unwrap_or(body);
    text.chars().take(400).collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasoning_is_hidden_while_it_streams() {
        for (raw, shown) in [
            ("<th", ""),
            ("<think>dunque", ""),
            ("<think>dunque</think>\n\nCiao", "Ciao"),
            ("< 5 euro", "< 5 euro"),
            ("Ciao", "Ciao"),
        ] {
            assert_eq!(visible(raw), shown, "{raw}");
        }
    }

    #[test]
    fn ollama_gets_arguments_as_objects() {
        let out =
            to_ollama(&json!({"role":"assistant","tool_calls":[{"function":{"name":"x","arguments":"{\"a\":1}"}}]}));
        assert_eq!(out["tool_calls"][0]["function"]["arguments"]["a"], 1);
        assert_eq!(to_ollama(&json!({"role":"user","content":"x"})), json!({"role":"user","content":"x"}));
    }
}
