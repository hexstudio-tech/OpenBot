//! Talks to models. Conversations are kept in the OpenAI chat format; each dialect translates them
//! and keeps in `raw` what its server wants back unchanged, such as signed reasoning.
mod anthropic;
mod chat;
mod local;
mod program;
mod responses;
pub mod services;

pub use local::{detect, pull};
pub use program::{kimi_models, status as program_status};

use crate::{app::App, engine, power};
use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use reqwest::{RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ModelConfig {
    /// The dialect: "ollama", "openai" (chat completions), "responses", "anthropic", "text" for models
    /// without tools, or "program" for the owner's own Claude Code or Kimi Code.
    pub kind: String,
    #[serde(default)]
    pub url: String,
    pub model: String,
    pub context: usize,
    #[serde(default)]
    pub api_key: String,
    /// One of `services::ALL`, or empty for a server chosen by address.
    #[serde(default)]
    pub service: String,
    /// How much to reason: "low", "medium", "high", or empty for the model's own default.
    #[serde(default)]
    pub effort: String,
    /// Claude models that decide by themselves when to reason.
    #[serde(default)]
    pub thinking: bool,
    /// Network card of the computer with the model, when it may be asleep.
    #[serde(default)]
    pub mac: String,
    /// One of `engine::ALL` when RustDot itself starts the program with the model.
    #[serde(default)]
    pub engine: String,
}

impl ModelConfig {
    /// Paid or shared services: worth retrying, and they want their reasoning back.
    fn remote(&self) -> bool {
        !self.service.is_empty() || self.url.starts_with("https://")
    }

    /// What `raw` belongs to. Another model cannot read it.
    pub fn signature(&self) -> String {
        format!("{} {}", self.kind, self.model)
    }
}

pub struct Request<'a> {
    pub conversation: i64,
    pub messages: &'a [Value],
    pub tools: &'a [Value],
}

#[derive(Default, Debug)]
pub struct ToolCall {
    /// The model's own name for this call, empty when it has none.
    pub id: String,
    pub name: String,
    /// Raw JSON text: models sometimes produce invalid JSON and must be told.
    pub args: String,
}

#[derive(Default, Debug)]
pub struct Reply {
    pub text: String,
    pub calls: Vec<ToolCall>,
    pub raw: Value,
    pub usage: Usage,
}

/// Tokens of one request. `input` includes `cached`, which is read again at a fraction of the price.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
}

// A cold model on a CPU can take minutes before its first token.
const IDLE: Duration = Duration::from_secs(600);
// From sleep to a server that answers, with a slow disk.
const WAKING: Duration = Duration::from_secs(180);
const AGENT: &str = concat!("rustdot/", env!("CARGO_PKG_VERSION"));
const CUT: &str = "\n\n[La risposta è stata tagliata: ha raggiunto la lunghezza massima.]";

/// Streams a completion. `on_text` receives the whole visible text so far.
pub async fn chat(
    app: &App,
    cfg: &ModelConfig,
    request: &Request<'_>,
    on_text: impl FnMut(&str) + Send,
) -> Result<Reply> {
    let started;
    let cfg = if cfg.engine.is_empty() {
        cfg
    } else {
        started = engine::ready(app, cfg, request.conversation).await?;
        &started
    };
    match cfg.kind.as_str() {
        "text" => program::chat_in_text(app, cfg, request, on_text).await,
        "anthropic" => anthropic::chat(app, cfg, request, on_text).await,
        "responses" => responses::chat(app, cfg, request, on_text).await,
        "program" => program::chat(app, cfg, request, on_text).await,
        _ => chat::chat(app, cfg, request, on_text).await,
    }
}

/// Stable for a conversation, so that services find what they have already processed. Says nothing
/// about the owner.
fn session(app: &App, conversation: i64) -> Result<String> {
    Ok(format!("rustdot-{}-{conversation}", app.host_id()?))
}

/// Sends a request, again after a short wait when a service is only busy.
async fn send(app: &App, cfg: &ModelConfig, conversation: i64, request: RequestBuilder) -> Result<Response> {
    let mut request = request.header("user-agent", AGENT);
    if cfg.service == "opencode" {
        request = request.header("x-opencode-session", session(app, conversation)?);
    }
    let place = if cfg.service.is_empty() { cfg.url.as_str() } else { services::name(&cfg.service) };
    let mut wait = 2;
    loop {
        let attempt = request.try_clone().context("richiesta non ripetibile")?.send();
        let attempt =
            tokio::time::timeout(IDLE, attempt).await.context("il modello non ha risposto entro 10 minuti")?;
        let response = match attempt {
            Err(error) if error.is_connect() && !cfg.mac.is_empty() => wake(app, cfg, conversation, &request).await?,
            attempt => attempt.with_context(|| format!("il server del modello non risponde su {place}"))?,
        };
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let told = response.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
        let text = response.text().await.unwrap_or_default();
        let busy = status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
        // a spent allowance is not a busy server: asking again would only annoy it
        let spent = ["usage_limit", "insufficient_quota", "not_eligible"].iter().any(|code| text.contains(code));
        let pause = told.unwrap_or(wait);
        if cfg.remote() && busy && !spent && wait <= 8 && pause <= 30 {
            tokio::time::sleep(Duration::from_secs(pause)).await;
            wait *= 2;
            continue;
        }
        bail!(Refused { status, message: format!("{place} ha risposto {status}: {}", error_message(&text)) });
    }
}

/// The computer with the model is asleep: wakes it and waits for it.
async fn wake(app: &App, cfg: &ModelConfig, conversation: i64, request: &RequestBuilder) -> Result<Response> {
    app.note(conversation, "Sveglio il computer del modello…");
    let start = Instant::now();
    let response = loop {
        // the network may come back while waiting, so a signal that does not leave is not the end
        let signal = power::wake(&cfg.mac, power::home_address(&cfg.url)).await;
        tokio::time::sleep(Duration::from_secs(3)).await;
        match request.try_clone().context("richiesta non ripetibile")?.send().await {
            Err(error) if error.is_connect() && start.elapsed() < WAKING => {}
            other => {
                break other.with_context(|| match signal {
                    Ok(()) => {
                        "il computer del modello non si è svegliato: controlla che il risveglio dalla rete sia attivo"
                            .into()
                    }
                    Err(error) => format!("{error:#}"),
                });
            }
        }
    };
    app.note(conversation, "");
    response
}

/// An answer that is not a completion, with its status for those who can do something about it.
#[derive(Debug)]
struct Refused {
    status: StatusCode,
    message: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Refused {}

/// Calls `on_event` for each JSON line of a stream, with or without the "data:" of server-sent events.
async fn events(response: Response, mut on_event: impl FnMut(Value) -> Result<()>) -> Result<()> {
    let mut stream = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();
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
            if let Ok(event) = serde_json::from_str::<Value>(line.strip_prefix("data:").unwrap_or(line)) {
                on_event(event)?;
            }
        }
        if ended {
            return Ok(());
        }
    }
}

/// Room kept free for the answer, in tokens.
pub fn reply_budget(context: usize) -> usize {
    (context / 4).clamp(512, 8192)
}

fn error_message(body: &str) -> String {
    for (code, text) in services::PLAN_ERRORS {
        if body.contains(code) {
            return text.to_string();
        }
    }
    let parsed: Value = serde_json::from_str(body).unwrap_or_default();
    let parsed = if parsed.is_array() { &parsed[0] } else { &parsed }; // Google wraps it in a list
    let error = &parsed["error"];
    let text = error["message"].as_str().or(error.as_str()).or(parsed["message"].as_str());
    text.or(parsed["detail"].as_str()).unwrap_or(body).chars().take(400).collect()
}

/// The stored pieces of a conversation, as every dialect needs them.
fn text_of(message: &Value) -> &str {
    message["content"].as_str().unwrap_or("")
}

/// (id, name, arguments) of the calls of an assistant message.
fn calls_of(message: &Value) -> impl Iterator<Item = (&str, &str, &str)> {
    message["tool_calls"].as_array().into_iter().flatten().map(|call| {
        let function = &call["function"];
        (
            call["id"].as_str().unwrap_or(""),
            function["name"].as_str().unwrap_or(""),
            function["arguments"].as_str().unwrap_or("{}"),
        )
    })
}

/// What this same model wrote and wants back exactly, if it is still this one.
fn raw_of<'a>(message: &'a Value, cfg: &ModelConfig) -> Option<&'a Value> {
    (message["raw"]["by"] == cfg.signature()).then(|| &message["raw"]["data"])
}

/// (name, description, parameters)
fn tool_parts(tool: &Value) -> (&Value, &Value, &Value) {
    let function = &tool["function"];
    (&function["name"], &function["description"], &function["parameters"])
}
