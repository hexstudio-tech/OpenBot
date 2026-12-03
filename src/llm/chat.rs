//! Chat completions, the dialect nearly every server speaks, and Ollama's own version of it: only that
//! one accepts `num_ctx`.
use super::{CUT, ModelConfig, Reply, Request, ToolCall, Usage, error_message, events, raw_of, reply_budget, send};
use crate::app::App;
use anyhow::{Result, bail};
use serde_json::{Map, Value, json};

/// Reasoning that some models must find again in the conversation, or they refuse it or lose the thread.
const REASONING: [&str; 2] = ["reasoning_content", "reasoning_details"];

pub async fn chat(app: &App, cfg: &ModelConfig, request: &Request<'_>, mut on_text: impl FnMut(&str)) -> Result<Reply> {
    let ollama = cfg.kind == "ollama";
    let mut body = json!({ "model": cfg.model, "stream": true });
    if !request.tools.is_empty() {
        body["tools"] = json!(request.tools);
    }
    let url = if ollama {
        body["messages"] = request.messages.iter().map(to_ollama).collect();
        // num_predict stops small models that never end their answer
        body["options"] = json!({ "num_ctx": cfg.context, "num_predict": reply_budget(cfg.context) });
        format!("{}/api/chat", cfg.url)
    } else {
        body["messages"] = request.messages.iter().map(|m| to_openai(m, cfg)).collect();
        body["stream_options"] = json!({ "include_usage": true });
        if !cfg.engine.is_empty() {
            body["max_tokens"] = json!(reply_budget(cfg.context)); // small models may never end
        }
        if !cfg.effort.is_empty() {
            body["reasoning_effort"] = json!(cfg.effort);
        }
        // the address of a service is complete; of other servers people know only the beginning
        format!("{}{}/chat/completions", cfg.url, if cfg.service.is_empty() { "/v1" } else { "" })
    };
    let mut http = app.http.post(url).json(&body);
    if !cfg.api_key.is_empty() {
        http = http.bearer_auth(&cfg.api_key);
    }
    let response = send(app, cfg, request.conversation, http).await?;

    let mut written = String::new();
    let mut calls: Vec<ToolCall> = Vec::new();
    let mut raw = json!({ "calls": [] });
    let mut usage = Usage::default();
    let mut cut = false;
    events(response, |event| {
        if !event["error"].is_null() {
            bail!("errore del modello: {}", error_message(&event.to_string()));
        }
        let choice = &event["choices"][0];
        let delta = if ollama { &event["message"] } else { &choice["delta"] };
        cut |= choice["finish_reason"] == "length" || event["done_reason"] == "length";
        if let Some(text) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            written.push_str(text);
            on_text(visible(&written));
        }
        for field in REASONING {
            match &delta[field] {
                Value::String(piece) => raw[field] = json!(raw[field].as_str().unwrap_or("").to_string() + piece),
                Value::Array(pieces) => {
                    let mut all = raw[field].as_array().cloned().unwrap_or_default();
                    all.extend(pieces.iter().cloned());
                    raw[field] = json!(all);
                }
                _ => {}
            }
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
            let (found, function) = (&mut calls[index], &call["function"]);
            if let Some(id) = call["id"].as_str().filter(|_| found.id.is_empty()) {
                found.id = id.to_string();
            }
            // Google signs its calls here
            if !call["extra_content"].is_null() {
                let list = raw["calls"].as_array_mut().expect("created above");
                list.resize(list.len().max(index + 1), Value::Null);
                list[index] = call["extra_content"].clone();
            }
            found.name.push_str(function["name"].as_str().unwrap_or(""));
            match &function["arguments"] {
                Value::String(piece) => found.args.push_str(piece),
                Value::Null => {}
                object => found.args = object.to_string(),
            }
        }
        let count = |value: &Value| value.as_u64().unwrap_or(0);
        if ollama && event["done"] == true {
            usage = Usage { input: count(&event["prompt_eval_count"]), output: count(&event["eval_count"]), cached: 0 };
        } else if let Some(u) = event["usage"].as_object() {
            let part = |name: &str| u.get(name).map_or(0, count);
            let cached = u.get("prompt_tokens_details").map_or(0, |d| count(&d["cached_tokens"]));
            usage = Usage { input: part("prompt_tokens"), output: part("completion_tokens"), cached };
        }
        Ok(())
    })
    .await?;
    let mut text = visible(&written).trim().to_string();
    if cut && calls.is_empty() && !text.is_empty() {
        text += CUT;
    }
    // small local models are better off with the room that old reasoning would take
    let raw = if cfg.remote() { raw } else { Value::Null };
    Ok(Reply { text, calls, raw, usage })
}

/// Servers may refuse fields that they do not know.
fn to_openai(message: &Value, cfg: &ModelConfig) -> Value {
    let mut out = message.clone();
    let Some(fields) = out.as_object_mut() else { return out };
    fields.remove("raw");
    fields.remove("tool_name");
    let nothing = Map::new();
    let raw = raw_of(message, cfg).and_then(Value::as_object).unwrap_or(&nothing);
    for field in REASONING {
        if let Some(value) = raw.get(field) {
            fields.insert(field.into(), value.clone());
        }
    }
    // they refuse the whole conversation when the reasoning of a call is missing, as after changing model
    let strict = ["kimi", "moonshot", "deepseek"].contains(&cfg.service.as_str());
    if strict && fields.contains_key("tool_calls") && !fields.contains_key("reasoning_content") {
        fields.insert("reasoning_content".into(), json!(" "));
    }
    let signed = raw.get("calls").and_then(Value::as_array).into_iter().flatten();
    for (call, extra) in fields.get_mut("tool_calls").and_then(Value::as_array_mut).into_iter().flatten().zip(signed) {
        if !extra.is_null() {
            call["extra_content"] = extra.clone();
        }
    }
    out
}

fn to_ollama(message: &Value) -> Value {
    let mut message = message.clone();
    if let Some(fields) = message.as_object_mut() {
        fields.remove("raw");
    }
    for call in message.get_mut("tool_calls").and_then(Value::as_array_mut).into_iter().flatten() {
        let args = call["function"]["arguments"].as_str().and_then(|a| serde_json::from_str(a).ok());
        call["function"]["arguments"] = args.unwrap_or_else(|| json!({}));
    }
    message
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
    fn calls_of_another_model_do_not_stop_the_conversation() {
        let call = json!({ "role": "assistant", "content": "", "tool_calls": [{ "id": "a" }] });
        let cfg = |service: &str| ModelConfig { service: service.into(), ..Default::default() };
        assert_eq!(to_openai(&call, &cfg("deepseek"))["reasoning_content"], " ");
        assert!(to_openai(&call, &cfg("openrouter")).get("reasoning_content").is_none());
    }

    #[test]
    fn ollama_gets_arguments_as_objects() {
        let out =
            to_ollama(&json!({"role":"assistant","tool_calls":[{"function":{"name":"x","arguments":"{\"a\":1}"}}]}));
        assert_eq!(out["tool_calls"][0]["function"]["arguments"]["a"], 1);
        assert_eq!(to_ollama(&json!({"role":"user","content":"x"})), json!({"role":"user","content":"x"}));
    }
}
