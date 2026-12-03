//! Minimal MCP client (streamable HTTP, tools only).
use super::{Kind, Tool};
use crate::app::App;
use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use std::time::Duration;

const PROTOCOL: &str = "2025-06-18";

struct Session<'a> {
    http: &'a Client,
    url: &'a str,
    token: &'a str,
    id: Option<String>,
}

impl<'a> Session<'a> {
    async fn open(http: &'a Client, url: &'a str, token: &'a str) -> Result<Self> {
        let mut session = Self { http, url, token, id: None };
        let params = json!({
            "protocolVersion": PROTOCOL, "capabilities": {},
            "clientInfo": { "name": "rustdot", "version": env!("CARGO_PKG_VERSION") },
        });
        session.request("initialize", params).await?;
        let hello = session.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        hello.send().await?.error_for_status()?;
        Ok(session)
    }

    fn post(&self, body: &Value) -> RequestBuilder {
        let mut request = self.http.post(self.url).json(body).timeout(Duration::from_secs(120));
        request = request.header("accept", "application/json, text/event-stream");
        if !self.token.is_empty() {
            request = request.bearer_auth(self.token);
        }
        if let Some(id) = &self.id {
            request = request.header("mcp-session-id", id).header("mcp-protocol-version", PROTOCOL);
        }
        request
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let response = self.post(&body).send().await.context("server MCP non raggiungibile")?.error_for_status()?;
        if let Some(id) = response.headers().get("mcp-session-id") {
            self.id = Some(id.to_str()?.to_string());
        }
        let streamed =
            response.headers().get("content-type").is_some_and(|t| t.as_bytes().starts_with(b"text/event-stream"));
        let reply = if streamed { read_event(response).await? } else { response.json().await? };
        if let Some(message) = reply["error"]["message"].as_str() {
            bail!("il server MCP ha risposto: {message}");
        }
        Ok(reply["result"].clone())
    }
}

/// The stream may carry notifications before our answer, and may stay open after it.
async fn read_event(response: reqwest::Response) -> Result<Value> {
    let mut stream = response.bytes_stream();
    let mut buffer = Vec::new();
    while let Some(chunk) = stream.next().await {
        buffer.extend_from_slice(&chunk?);
        while let Some(end) = buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=end).collect();
            let Some(data) = line.strip_prefix(b"data:") else { continue };
            if let Ok(event) = serde_json::from_slice::<Value>(data)
                && event["id"] == 1
            {
                return Ok(event);
            }
        }
    }
    bail!("il server MCP ha chiuso la connessione senza rispondere")
}

/// Connects to a server and returns its tools.
pub async fn discover(app: &App, url: &str, token: &str) -> Result<Vec<Value>> {
    let mut session = Session::open(&app.http, url, token).await?;
    let mut tools = Vec::new();
    let mut params = json!({});
    for _ in 0..20 {
        let page = session.request("tools/list", params).await?;
        tools.extend(page["tools"].as_array().cloned().unwrap_or_default());
        match page["nextCursor"].as_str() {
            Some(cursor) => params = json!({ "cursor": cursor }),
            None => break,
        }
    }
    Ok(tools)
}

fn local_name(server: &str, tool: &str) -> String {
    let clean = |text: &str| text.replace(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-', "_");
    // model servers reject names over 64 characters
    format!("mcp_{}_{}", clean(server), clean(tool)).chars().take(64).collect()
}

pub fn tools(app: &App) -> Result<Vec<Tool>> {
    let mut out = Vec::new();
    for server in app.db.rows("SELECT name, tools FROM mcp_servers ORDER BY id", [])? {
        let name = server["name"].as_str().unwrap_or("");
        let list: Vec<Value> = serde_json::from_str(server["tools"].as_str().unwrap_or("[]"))?;
        for t in list {
            let original = t["name"].as_str().unwrap_or("");
            let read_only = t["annotations"]["readOnlyHint"] == true;
            out.push(Tool {
                name: local_name(name, original),
                label: t["title"].as_str().unwrap_or(original).to_string(),
                group: name.to_string(),
                kind: if read_only { Kind::Fetch } else { Kind::Write },
                description: t["description"].as_str().unwrap_or("").chars().take(1000).collect(),
                params: t["inputSchema"].clone(),
            });
        }
    }
    Ok(out)
}

pub async fn call(app: &App, name: &str, args: &Value) -> Result<String> {
    for server in app.db.rows("SELECT * FROM mcp_servers", [])? {
        let list: Vec<Value> = serde_json::from_str(server["tools"].as_str().unwrap_or("[]"))?;
        let field = |k: &str| server[k].as_str().unwrap_or("");
        let found = list.iter().filter_map(|t| t["name"].as_str()).find(|t| local_name(field("name"), t) == name);
        let Some(original) = found else { continue };
        let token = app.db.decrypt(field("token"))?;
        let mut session = Session::open(&app.http, field("url"), &token).await?;
        let result = session.request("tools/call", json!({ "name": original, "arguments": args })).await?;
        let content = result["content"].as_array().into_iter().flatten();
        let text: Vec<&str> = content.filter_map(|c| c["text"].as_str().or(c["resource"]["text"].as_str())).collect();
        let text = if text.is_empty() { result["structuredContent"].to_string() } else { text.join("\n") };
        if result["isError"] == true {
            bail!("{text}");
        }
        return Ok(text);
    }
    bail!("lo strumento «{name}» non esiste")
}
