//! Models that run on other people's computers: where they are, how to pay for them, what they offer.
use super::{AGENT, ModelConfig, anthropic, kimi_models, program_status};
use crate::{app::App, chatgpt, oauth::json_or_error};
use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use std::time::Duration;

/// (id, name, dialect, address). OpenCode has a dialect for each model.
pub const ALL: [(&str, &str, &str, &str); 16] = [
    ("chatgpt", "ChatGPT", "responses", "https://api.openai.com/v1"),
    ("claude", "Claude Code", "program", ""),
    ("opencode", "OpenCode Go", "", "https://opencode.ai/inference/go"),
    ("anthropic", "Anthropic", "anthropic", "https://api.anthropic.com/v1"),
    ("openai", "OpenAI", "responses", "https://api.openai.com/v1"),
    ("gemini", "Google Gemini", "openai", "https://generativelanguage.googleapis.com/v1beta/openai"),
    ("openrouter", "OpenRouter", "openai", "https://openrouter.ai/api/v1"),
    // subscriptions first, then the same makers paid by use
    ("kimi-code", "Kimi Code", "program", ""),
    ("kimi", "Kimi, abbonamento", "openai", "https://api.kimi.ai/coding/v1"),
    ("glm-plan", "GLM Coding Plan", "openai", "https://api.z.ai/api/coding/paas/v4"),
    ("qwen-plan", "Qwen Coding Plan", "openai", "https://coding-intl.dashscope.aliyuncs.com/v1"),
    (
        "qwen-tokens",
        "Qwen Token Plan",
        "openai",
        "https://token-plan.ap-southeast-1.maas.aliyuncs.com/compatible-mode/v1",
    ),
    ("moonshot", "Kimi", "openai", "https://api.moonshot.ai/v1"),
    ("glm", "GLM", "openai", "https://api.z.ai/api/paas/v4"),
    ("qwen", "Qwen", "openai", "https://dashscope-intl.aliyuncs.com/compatible-mode/v1"),
    ("deepseek", "DeepSeek", "openai", "https://api.deepseek.com"),
];

/// What a ChatGPT plan answers when it cannot be used, in words that say what to do.
pub const PLAN_ERRORS: [(&str, &str); 4] = [
    (
        "subscription_sharing_usage_limit_exceeded",
        "hai raggiunto il limite d'uso del piano ChatGPT. Controllalo su https://chatgpt.com/settings/usage",
    ),
    (
        "subscription_sharing_user_not_eligible",
        "questo account o il suo piano non permette di usare ChatGPT da altre app",
    ),
    ("subscription_sharing_invalid_user", "ChatGPT non riconosce più l'accesso: collegalo di nuovo"),
    ("subscription_sharing_usage_unavailable", "ChatGPT non riesce a controllare il tuo piano: riprova più tardi"),
];

const LEVELS: [&str; 3] = ["low", "medium", "high"];

pub fn name(id: &str) -> &str {
    ALL.iter().find(|s| s.0 == id).map_or(id, |s| s.1)
}

fn keys(app: &App) -> Result<Map<String, Value>> {
    let Some(sealed) = app.db.setting("model_keys")? else { return Ok(Map::new()) };
    Ok(serde_json::from_str(&app.db.decrypt(&sealed)?)?)
}

pub fn key(app: &App, id: &str) -> Result<String> {
    Ok(keys(app)?.get(id).and_then(Value::as_str).unwrap_or("").to_string())
}

/// An empty key forgets the one there is.
pub fn save_key(app: &App, id: &str, key: &str) -> Result<()> {
    let mut all = keys(app)?;
    if key.is_empty() {
        all.remove(id)
    } else {
        all.insert(id.into(), json!(key))
    };
    app.db.set_setting("model_keys", &app.db.encrypt(&Value::Object(all).to_string())?)
}

/// Completes the owner's choice with what this table knows.
pub fn complete(app: &App, cfg: &mut ModelConfig) -> Result<()> {
    let found = ALL.iter().find(|s| s.0 == cfg.service).context("servizio sconosciuto")?;
    cfg.url = app.service_url(found.0, found.3);
    if !found.2.is_empty() {
        cfg.kind = found.2.into();
    } else if !matches!(cfg.kind.as_str(), "openai" | "responses" | "anthropic") {
        bail!("scegli un modello dall'elenco");
    } else {
        cfg.url += if cfg.kind == "anthropic" { "/anthropic/v1" } else { "/openai/v1" };
    }
    cfg.api_key = key(app, found.0)?;
    Ok(())
}

pub async fn list(app: &App) -> Result<Value> {
    let keys = keys(app)?;
    let mut out = Vec::new();
    for (id, name, ..) in ALL {
        let mut item = match id {
            "chatgpt" => chatgpt::status(app)?,
            "claude" | "kimi-code" => program_status(id).await,
            _ => json!({ "connected": keys.contains_key(id) }),
        };
        (item["id"], item["name"]) = (json!(id), json!(name));
        out.push(item);
    }
    Ok(json!(out))
}

/// The models of a service that can use tools: name, label, context, levels of reasoning to choose from.
/// Also the way to check that a key works.
pub async fn models(app: &App, id: &str, key: &str) -> Result<Vec<Value>> {
    if id == "claude" {
        let name =
            |id: &str, label: &str| json!({ "name": id, "label": label, "context": 1_000_000, "effort": LEVELS });
        return Ok(vec![name("sonnet", "Sonnet"), name("haiku", "Haiku, il più parsimonioso"), name("opus", "Opus")]);
    }
    if id == "kimi-code" {
        return kimi_models().await;
    }
    let (.., url) = ALL.iter().find(|s| s.0 == id).context("servizio sconosciuto")?;
    let url = app.service_url(id, url);
    let url = if id == "opencode" { format!("{url}/v1") } else { url };
    let mut request =
        app.http.get(format!("{url}/models")).timeout(Duration::from_secs(20)).header("user-agent", AGENT);
    request = match id {
        "anthropic" => {
            let request = request.query(&[("limit", "100")]);
            request.header("x-api-key", key).header("anthropic-version", anthropic::VERSION)
        }
        "chatgpt" => request.bearer_auth(chatgpt::token(app).await?),
        _ => request.bearer_auth(key),
    };
    let reply = json_or_error(request.send().await.with_context(|| format!("{} non risponde", name(id)))?).await?;
    if matches!(id, "opencode" | "openrouter") {
        check_key(app, id, &url, key).await?; // their lists are public
    }
    let list = if id == "chatgpt" { &reply["models"] } else { &reply["data"] };
    let found = list.as_array().with_context(|| format!("{} non ha dato l'elenco dei modelli", name(id)))?;
    let found: Vec<Value> = found.iter().filter_map(|m| describe(id, m)).collect();
    if found.is_empty() {
        bail!("{} non offre modelli adatti a questo account", name(id));
    }
    if id == "qwen-plan" {
        // this list is public too, and only a real question tells whether the key is good
        let question =
            json!({ "model": found[0]["name"], "max_tokens": 1, "messages": [{ "role": "user", "content": "." }] });
        let request = app.http.post(format!("{url}/chat/completions")).timeout(Duration::from_secs(60));
        json_or_error(request.header("user-agent", AGENT).bearer_auth(key).json(&question).send().await?).await?;
    }
    Ok(found)
}

async fn check_key(app: &App, id: &str, url: &str, key: &str) -> Result<()> {
    let path = if id == "opencode" { "usage" } else { "key" };
    let request = app.http.get(format!("{url}/{path}")).timeout(Duration::from_secs(20)).header("user-agent", AGENT);
    json_or_error(request.bearer_auth(key).send().await?).await?;
    Ok(())
}

fn describe(id: &str, m: &Value) -> Option<Value> {
    let model = m["id"].as_str().or(m["slug"].as_str())?.trim_start_matches("models/");
    let number = |value: &Value| value.as_u64().filter(|n| *n > 0);
    let supports = |value: &Value| value["supported"] == true;
    let mut effort = vec![];
    let mut kind = Value::Null;
    let mut thinking = false;
    let mut context = None;
    let usable = match id {
        "anthropic" => {
            let can = &m["capabilities"];
            effort = LEVELS.into_iter().filter(|l| supports(&can["effort"][l])).collect();
            thinking = supports(&can["thinking"]["types"]["adaptive"]);
            context = number(&m["max_input_tokens"]);
            true
        }
        "chatgpt" => {
            effort = LEVELS.to_vec();
            context = number(&m["context_window"]);
            m["visibility"] == "list"
        }
        "openai" => {
            effort = LEVELS.to_vec();
            // the list mixes everything OpenAI sells: keep the text models that can reason
            let version = model.strip_prefix("gpt-").and_then(|v| v.split(['.', '-']).next()?.parse::<u32>().ok());
            let other = ["audio", "realtime", "image", "transcribe", "tts", "search", "chat", "decision"];
            version.is_some_and(|v| v >= 5) && !other.iter().any(|word| model.contains(word))
        }
        "opencode" => {
            let levels = m["capabilities"]["reasoning"]["effort"].as_array().cloned().unwrap_or_default();
            effort = LEVELS.into_iter().filter(|l| levels.contains(&json!(l))).collect();
            let dialects = [("chat-completions", "openai"), ("responses", "responses"), ("messages", "anthropic")];
            kind = dialects.iter().find(|d| m["api"][d.0].is_object()).map_or(Value::Null, |d| json!(d.1));
            context = number(&m["limit"]["context"]);
            m["type"] == "chat" && supports(&m["capabilities"]["tools"]) && kind.is_string()
        }
        "openrouter" => {
            let can = m["supported_parameters"].as_array()?;
            context = number(&m["context_length"]);
            can.contains(&json!("tools"))
        }
        "gemini" => {
            effort = LEVELS.to_vec();
            let other = ["embedding", "image", "tts", "audio", "live", "veo", "imagen", "aqa", "robotics", "computer"];
            model.starts_with("gemini") && !other.iter().any(|word| model.contains(word))
        }
        _ => {
            context = number(&m["context_length"]);
            let other = [
                "embed",
                "rerank",
                "image",
                "video",
                "tts",
                "asr",
                "audio",
                "speech",
                "ocr",
                "omni",
                "realtime",
                "live",
                "-mt-",
                "translate",
                "wan",
                "character",
                "vision",
                "-vl",
                "cogview",
            ];
            !other.iter().any(|word| model.to_lowercase().contains(word))
        }
    };
    let label = m["display_name"].as_str().or(m["name"].as_str()).unwrap_or(model);
    usable.then(|| {
        json!({ "name": model, "label": label, "context": context.unwrap_or(200_000), "effort": effort, "thinking": thinking, "kind": kind })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_models_that_can_work_are_offered() {
        let kept = |id, m: Value| describe(id, &m).is_some();
        assert!(kept("openai", json!({ "id": "gpt-6.1-sol" })));
        for wrong in ["gpt-4o", "gpt-6-luna-decision", "text-embedding-3-small", "gpt-5-realtime"] {
            assert!(!kept("openai", json!({ "id": wrong })), "{wrong}");
        }
        assert!(kept("qwen", json!({ "id": "qwen3.7-plus" })) && !kept("qwen", json!({ "id": "qwen3-vl-plus" })));
        assert!(!kept("chatgpt", json!({ "slug": "x", "visibility": "hide" })));
        assert_eq!(describe("gemini", &json!({ "id": "models/gemini-4-argon" })).unwrap()["name"], "gemini-4-argon");
        let claude = json!({ "id": "claude-haiku-4-5", "max_input_tokens": 200_000, "capabilities": { "effort": { "supported": false, "low": { "supported": false } } } });
        let claude = describe("anthropic", &claude).unwrap();
        assert_eq!(
            (&claude["effort"], &claude["thinking"], &claude["context"]),
            (&json!([]), &json!(false), &json!(200_000))
        );
    }
}
