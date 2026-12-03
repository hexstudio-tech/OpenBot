//! OpenAI's Responses, paid with a key or with the owner's ChatGPT plan. Nothing stays on their servers:
//! every request carries the conversation, with the reasoning encrypted by OpenAI.
use super::{
    CUT, ModelConfig, Reply, Request, ToolCall, Usage, calls_of, error_message, events, raw_of, send, session, text_of,
    tool_parts,
};
use crate::{app::App, chatgpt};
use anyhow::{Result, bail};
use serde_json::{Value, json};

/// A ChatGPT plan only accepts tools inside a group.
const GROUP: &str = "openbot";

pub async fn chat(app: &App, cfg: &ModelConfig, request: &Request<'_>, mut on_text: impl FnMut(&str)) -> Result<Reply> {
    let plan = cfg.service == "chatgpt";
    let key = if plan { chatgpt::token(app).await? } else { cfg.api_key.clone() };
    let mut body = body(cfg, request, plan);
    body["prompt_cache_key"] = json!(session(app, request.conversation)?);
    let http = app.http.post(format!("{}/responses", cfg.url)).bearer_auth(key).json(&body);
    let response = send(app, cfg, request.conversation, http).await?;

    let (mut written, mut items, mut usage) = (String::new(), Vec::new(), Usage::default());
    let (mut done, mut cut) = (false, false);
    events(response, |event| {
        match event["type"].as_str().unwrap_or("") {
            "response.output_text.delta" => {
                written.push_str(event["delta"].as_str().unwrap_or(""));
                on_text(&written);
            }
            // two messages in one answer must not run into each other
            "response.output_item.added" if event["item"]["type"] == "message" && !written.is_empty() => {
                written.push_str("\n\n");
            }
            "response.output_item.done" => items.push(event["item"].clone()),
            kind @ ("response.completed" | "response.incomplete") => {
                let count = |value: &Value| value.as_u64().unwrap_or(0);
                let u = &event["response"]["usage"];
                let cached = count(&u["input_tokens_details"]["cached_tokens"]);
                usage = Usage { input: count(&u["input_tokens"]), output: count(&u["output_tokens"]), cached };
                cut = kind == "response.incomplete";
                done = true;
            }
            "response.failed" => bail!("errore del modello: {}", error_message(&event["response"].to_string())),
            "error" => bail!("errore del modello: {}", error_message(&event.to_string())),
            _ => {}
        }
        Ok(())
    })
    .await?;
    if !done {
        bail!("la risposta si è interrotta a metà");
    }
    let mut calls = Vec::new();
    for item in &mut items {
        let field = |name: &str| item[name].as_str().unwrap_or("").to_string();
        if item["type"] == "function_call" {
            calls.push(ToolCall { id: field("call_id"), name: field("name"), args: field("arguments") });
        }
        // names of objects that OpenAI has not stored
        if let Some(fields) = item.as_object_mut() {
            fields.remove("id");
            fields.remove("status");
        }
    }
    let mut text = written.trim().to_string();
    if cut && calls.is_empty() {
        text += CUT;
    }
    Ok(Reply { text, calls, raw: json!(items), usage })
}

fn body(cfg: &ModelConfig, request: &Request, plan: bool) -> Value {
    let mut instructions = "";
    let mut input: Vec<Value> = Vec::new();
    for message in request.messages {
        let text = text_of(message);
        match message["role"].as_str() {
            Some("system") => instructions = text,
            Some("tool") => input
                .push(json!({ "type": "function_call_output", "call_id": message["tool_call_id"], "output": text })),
            Some("assistant") => {
                if let Some(items) = raw_of(message, cfg).and_then(Value::as_array) {
                    input.extend(items.iter().cloned());
                    continue;
                }
                if !text.is_empty() {
                    let content = json!([{ "type": "output_text", "text": text }]);
                    input.push(json!({ "type": "message", "role": "assistant", "content": content }));
                }
                input.extend(calls_of(message).map(|(id, name, args)| {
                    let mut call = json!({ "type": "function_call", "call_id": id, "name": name, "arguments": args });
                    if plan {
                        call["namespace"] = json!(GROUP);
                    }
                    call
                }));
            }
            _ => {
                let content = json!([{ "type": "input_text", "text": text }]);
                input.push(json!({ "type": "message", "role": "user", "content": content }));
            }
        }
    }
    let tools = request.tools.iter().map(|tool| {
        let (name, description, parameters) = tool_parts(tool);
        // strict would make every optional argument mandatory
        json!({ "type": "function", "name": name, "description": description, "parameters": parameters, "strict": false })
    });
    let mut tools: Vec<Value> = tools.collect();
    if plan && !tools.is_empty() {
        let about = "Azioni che OpenBot svolge per l'utente.";
        tools = vec![json!({ "type": "namespace", "name": GROUP, "description": about, "tools": tools })];
    }
    let mut body = json!({
        "model": cfg.model, "instructions": instructions, "input": input, "tools": tools,
        "store": false, "stream": true, "include": ["reasoning.encrypted_content"],
    });
    if !cfg.effort.is_empty() {
        body["reasoning"] = json!({ "effort": cfg.effort });
    }
    body
}
