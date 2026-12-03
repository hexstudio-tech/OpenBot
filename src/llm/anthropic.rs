//! Claude's own API. Requests only ever grow at the end, so that the beginning is read from the cache
//! and the signed reasoning stays valid.
use super::{
    CUT, ModelConfig, Refused, Reply, Request, ToolCall, Usage, calls_of, error_message, events, raw_of, send, text_of,
    tool_parts,
};
use crate::app::App;
use anyhow::{Result, bail};
use serde_json::{Value, json};

pub const VERSION: &str = "2026-10-21";
const MAX_TOKENS: u32 = 32_000;

pub async fn chat(app: &App, cfg: &ModelConfig, request: &Request<'_>, mut on_text: impl FnMut(&str)) -> Result<Reply> {
    let ask = |careful: bool| {
        let mut http = app.http.post(format!("{}/messages", cfg.url));
        http = http.header("anthropic-version", VERSION);
        // who resells Claude wants the key like everyone else
        http = if cfg.service == "anthropic" {
            http.header("x-api-key", &cfg.api_key)
        } else {
            http.bearer_auth(&cfg.api_key)
        };
        if !careful && falls_back(cfg) {
            http = http.header("anthropic-beta", "server-side-fallback-2026-07-01");
        }
        send(app, cfg, request.conversation, http.json(&body(cfg, request, careful)))
    };
    let response = match ask(false).await {
        // reasoning written before something changed, such as the available tools, is no longer accepted
        Err(e) if e.downcast_ref::<Refused>().is_some_and(|r| r.status == 400 && mentions(&r.message)) => {
            ask(true).await?
        }
        other => other?,
    };
    let mut stream = Stream::default();
    events(response, |event| stream.read(&event, &mut on_text)).await?;
    stream.finish()
}

fn mentions(message: &str) -> bool {
    ["thinking", "fallback"].iter().any(|word| message.contains(word))
}

/// Models with a second one ready to answer what their safety filters decline by mistake.
fn falls_back(cfg: &ModelConfig) -> bool {
    let families = ["opus-5", "fable-5", "sonnet-5-5"];
    cfg.service == "anthropic" && families.iter().any(|family| cfg.model.contains(family))
}

/// `careful` leaves out what the service may refuse.
fn body(cfg: &ModelConfig, request: &Request, careful: bool) -> Value {
    let mut system = String::new();
    let mut messages: Vec<Value> = Vec::new();
    for message in request.messages {
        let (role, mut content) = match message["role"].as_str() {
            Some("system") => {
                system = text_of(message).to_string();
                continue;
            }
            Some("assistant") => ("assistant", assistant(message, cfg, careful)),
            Some("tool") => (
                "user",
                vec![json!({ "type": "tool_result", "tool_use_id": id(message["tool_call_id"].as_str().unwrap_or("")),
                    "content": text_of(message) })],
            ),
            _ => ("user", vec![json!({ "type": "text", "text": text_of(message) })]),
        };
        // all the results of a step, and what the owner adds to them, are one message
        match messages.last_mut() {
            Some(last) if last["role"] == role => {
                last["content"].as_array_mut().expect("always a list").append(&mut content);
            }
            _ => messages.push(json!({ "role": role, "content": content })),
        }
    }
    let tools = request.tools.iter().map(|tool| {
        let (name, description, parameters) = tool_parts(tool);
        json!({ "name": name, "description": description, "input_schema": parameters })
    });
    let mut body = json!({
        "model": cfg.model, "max_tokens": MAX_TOKENS, "stream": true,
        // one mark for what all conversations share, one that follows the end of this one
        "system": [{ "type": "text", "text": system, "cache_control": { "type": "ephemeral" } }],
        "cache_control": { "type": "ephemeral" },
        "messages": messages, "tools": tools.collect::<Vec<_>>(),
    });
    if cfg.thinking {
        body["thinking"] = json!({ "type": "adaptive" });
    }
    if !cfg.effort.is_empty() {
        body["output_config"] = json!({ "effort": cfg.effort });
    }
    if !careful && falls_back(cfg) {
        body["fallbacks"] = json!("default");
    }
    body
}

fn assistant(message: &Value, cfg: &ModelConfig, careful: bool) -> Vec<Value> {
    if let Some(blocks) = raw_of(message, cfg).and_then(Value::as_array) {
        let mut blocks = blocks.clone();
        if careful {
            blocks.retain(|b| matches!(b["type"].as_str(), Some("text" | "tool_use")));
        }
        return blocks;
    }
    let text = Some(text_of(message)).filter(|t| !t.is_empty()).map(|t| json!({ "type": "text", "text": t }));
    let calls = calls_of(message).map(|(call, name, args)| {
        let input: Value = serde_json::from_str(args).unwrap_or_else(|_| json!({}));
        json!({ "type": "tool_use", "id": id(call), "name": name, "input": input })
    });
    text.into_iter().chain(calls).collect()
}

/// Identifiers given by other models can have characters that Claude refuses.
fn id(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_alphanumeric() || "-_".contains(c) { c } else { '_' }).collect()
}

/// Puts together the blocks of an answer. Claude Code prints the same events.
#[derive(Default)]
pub struct Stream {
    blocks: Vec<Value>,
    /// Arguments being written, for each block.
    json: Vec<String>,
    text: String,
    usage: Usage,
    stop: String,
}

impl Stream {
    pub fn read(&mut self, event: &Value, on_text: &mut impl FnMut(&str)) -> Result<()> {
        let index = event["index"].as_u64().unwrap_or(0) as usize;
        match event["type"].as_str().unwrap_or("") {
            "message_start" => self.count(&event["message"]["usage"]),
            "content_block_start" if index == self.blocks.len() && index < 256 => {
                self.blocks.push(event["content_block"].clone());
                self.json.push(String::new());
            }
            "content_block_delta" if index < self.blocks.len() => {
                let (block, delta) = (&mut self.blocks[index], &event["delta"]);
                for field in ["text", "thinking", "signature"] {
                    if let Some(piece) = delta[field].as_str() {
                        block[field] = json!(block[field].as_str().unwrap_or("").to_string() + piece);
                    }
                }
                if let Some(piece) = delta["text"].as_str() {
                    self.text.push_str(piece);
                    on_text(&self.text);
                }
                self.json[index].push_str(delta["partial_json"].as_str().unwrap_or(""));
            }
            "message_delta" => {
                self.stop = event["delta"]["stop_reason"].as_str().unwrap_or("").to_string();
                self.count(&event["usage"]);
            }
            "error" => bail!("errore del modello: {}", error_message(&event.to_string())),
            _ => {}
        }
        Ok(())
    }

    fn count(&mut self, usage: &Value) {
        let part = |name: &str| usage[name].as_u64();
        if let Some(fresh) = part("input_tokens") {
            let cached = part("cache_read_input_tokens").unwrap_or(0);
            self.usage.cached = cached;
            self.usage.input = fresh + cached + part("cache_creation_input_tokens").unwrap_or(0);
        }
        self.usage.output = part("output_tokens").unwrap_or(self.usage.output);
    }

    pub fn finish(mut self) -> Result<Reply> {
        match self.stop.as_str() {
            "refusal" => bail!("Claude ha rifiutato questa richiesta. Riformulala, oppure scegli un altro modello"),
            "" => bail!("la risposta si è interrotta a metà"),
            _ => {}
        }
        // after a change of model halfway, what the first one was thinking or about to do does not count
        if let Some(switch) = self.blocks.iter().rposition(|b| b["type"] == "fallback") {
            let parts = self.blocks.into_iter().zip(self.json).enumerate();
            let counts = |i: usize, b: &Value| i >= switch || matches!(b["type"].as_str(), Some("text" | "fallback"));
            (self.blocks, self.json) = parts.filter(|(i, (b, _))| counts(*i, b)).map(|(_, part)| part).unzip();
        }
        let mut calls = Vec::new();
        for (block, json) in self.blocks.iter_mut().zip(self.json) {
            if block["type"] == "tool_use" {
                let field = |name: &str| block[name].as_str().unwrap_or("").to_string();
                calls.push(ToolCall { id: field("id"), name: field("name"), args: json.clone() });
                let input: Option<Value> = serde_json::from_str(&json).ok().filter(Value::is_object);
                block["input"] = input.unwrap_or_else(|| json!({}));
            }
        }
        // an empty text is refused when it comes back
        self.blocks.retain(|b| b["type"] != "text" || b["text"].as_str().is_some_and(|t| !t.trim().is_empty()));
        let mut text = self.text.trim().to_string();
        if self.stop == "max_tokens" && calls.is_empty() {
            text += CUT;
        }
        Ok(Reply { text, calls, raw: json!(self.blocks), usage: self.usage })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversations_become_alternating_messages() {
        let cfg = ModelConfig {
            kind: "anthropic".into(),
            service: "anthropic".into(),
            model: "claude-opus-5-5".into(),
            ..Default::default()
        };
        let call = |id: &str| json!({ "id": id, "function": { "name": "x", "arguments": "{\"a\":1}" } });
        let signed =
            json!([{ "type": "thinking", "thinking": "", "signature": "s" }, { "type": "text", "text": "Ecco" }]);
        let messages = [
            json!({ "role": "system", "content": "regole" }),
            json!({ "role": "user", "content": "ciao" }),
            json!({ "role": "assistant", "content": "", "tool_calls": [call("functions.x:0"), call("b")] }),
            json!({ "role": "tool", "tool_call_id": "functions.x:0", "content": "1" }),
            json!({ "role": "tool", "tool_call_id": "b", "content": "2" }),
            json!({ "role": "user", "content": "e poi?" }),
            json!({ "role": "assistant", "content": "Ecco", "raw": { "by": cfg.signature(), "data": signed } }),
            json!({ "role": "assistant", "content": "Altro", "raw": { "by": "anthropic claude-x", "data": signed } }),
        ];
        let request = Request { conversation: 1, messages: &messages, tools: &[] };
        let body = body(&cfg, &request, false);
        let sent = body["messages"].as_array().unwrap();
        assert_eq!(
            sent.iter().map(|m| m["role"].as_str().unwrap()).collect::<Vec<_>>(),
            ["user", "assistant", "user", "assistant"]
        );
        assert_eq!(
            (&sent[1]["content"][0]["id"], &sent[1]["content"][0]["input"]["a"]),
            (&json!("functions_x_0"), &json!(1))
        );
        assert_eq!(sent[2]["content"][0]["tool_use_id"], "functions_x_0");
        assert_eq!(sent[2]["content"].as_array().unwrap().len(), 3);
        assert_eq!(sent[3]["content"].as_array().unwrap().len(), 3, "il ragionamento di un altro modello resta fuori");
        assert_eq!(body["fallbacks"], "default");
    }
}
