mod automations;
pub mod basics;
pub mod choice;
mod figma;
mod gokapi;
pub mod google;
pub mod instagram;
mod mail;
pub mod mcp;
pub mod web;

pub use automations::MANAGE;

use crate::{app::App, services};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// What a tool can do, which decides when the owner must confirm it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Reads something that is not personal.
    Read,
    /// Reads the owner's data.
    Private,
    /// Contacts an address chosen by the model, so it could carry data out.
    Fetch,
    /// Changes what the agent will believe in future conversations.
    Memory,
    /// Acts on the owner's behalf.
    Write,
}

#[derive(Clone)]
pub struct Tool {
    pub name: String,
    pub label: String,
    pub group: String,
    pub kind: Kind,
    pub description: String,
    pub params: Value,
}

/// Actions that the owner can take from a result with one press: they can be undone with another.
pub const REVERSIBLE: [&str; 1] = ["gmail_organize"];

/// Tools that only touch RustDot's own data, so using them reveals nothing of the owner's.
pub const OWN: [&str; 7] = [
    "remember",
    "forget",
    "save_skill",
    "create_automation",
    "update_automation",
    "delete_automation",
    "run_automation",
];

/// (name, description, type, required). A type of "a|b" is a choice, "[]" a list of strings.
type Param = (&'static str, &'static str, &'static str, bool);

fn tool(group: &str, kind: Kind, name: &str, label: &str, description: &str, params: &[Param]) -> Tool {
    let mut properties = json!({});
    for (name, description, kind, _) in params {
        properties[name] = match *kind {
            "[]" => json!({ "type": "array", "items": { "type": "string" }, "description": description }),
            k if k.contains('|') => {
                json!({ "type": "string", "enum": k.split('|').collect::<Vec<_>>(), "description": description })
            }
            k => json!({ "type": k, "description": description }),
        };
    }
    let required: Vec<_> = params.iter().filter(|p| p.3).map(|p| p.0).collect();
    Tool {
        name: name.into(),
        label: label.into(),
        group: group.into(),
        kind,
        description: description.into(),
        params: json!({ "type": "object", "properties": properties, "required": required }),
    }
}

/// Tools usable right now: those of connected accounts only, because small models choose badly
/// among many. The order is stable so that servers can reuse their prompt cache.
pub fn available(app: &App) -> Result<Vec<Tool>> {
    let mut tools = [web::tools(), basics::tools(), automations::tools()].concat();
    for (provider, provider_tools) in [("google", google::tools()), ("instagram", instagram::tools())] {
        let accounts = app.db.rows("SELECT label FROM accounts WHERE provider = ? ORDER BY id", [provider])?;
        if accounts.is_empty() {
            continue;
        }
        let labels: Vec<&Value> = accounts.iter().map(|a| &a["label"]).collect();
        for mut tool in provider_tools {
            if labels.len() > 1 {
                tool.params["properties"]["account"] = json!({ "type": "string", "enum": labels });
                tool.params["required"].as_array_mut().context("schema")?.push(json!("account"));
            }
            tools.push(tool);
        }
    }
    for (service, service_tools) in [("gokapi", gokapi::tools()), ("figma", figma::tools())] {
        if services::find(app, service)?.is_some() {
            tools.extend(service_tools);
        }
    }
    tools.extend(mcp::tools(app)?);
    Ok(tools)
}

pub async fn call(app: &App, name: &str, args: &Value) -> Result<String> {
    match name {
        _ if name.starts_with("web_") => web::call(app, name, args).await,
        _ if name.starts_with("mcp_") => mcp::call(app, name, args).await,
        _ if name.starts_with("gokapi_") => gokapi::call(app, name, args).await,
        _ if name.starts_with("figma_") => figma::call(app, name, args).await,
        _ if name.starts_with("instagram_") => instagram::call(app, name, args).await,
        _ if ["gmail_", "calendar_", "youtube_"].iter().any(|p| name.starts_with(p)) => {
            google::call(app, name, args).await
        }
        _ if name.ends_with("_automation") || name == "list_automations" => automations::call(app, name, args),
        _ => basics::call(app, name, args),
    }
}

/// What an action refers to, for arguments that are only identifiers. It is read from the service,
/// not written by the model, so the owner confirms facts.
pub async fn preview(app: &App, name: &str, args: &Value) -> Option<String> {
    let result = match name {
        "gmail_organize" | "gmail_send" | "youtube_reply_comment" | "youtube_update_video" => {
            google::preview(app, name, args).await
        }
        "gokapi_share" | "gokapi_delete" => gokapi::preview(app, name, args).await,
        "figma_comment" => figma::preview(app, args).await.map(Some),
        "update_automation" | "delete_automation" | "run_automation" => automations::preview(app, args).map(Some),
        "instagram_reply_comment" => instagram::preview(app, args).await.map(Some),
        _ => Ok(None),
    };
    result.unwrap_or_else(|e| Some(format!("Non riesco a leggere l'elemento originale: {e:#}")))
}

/// Required text argument. The error goes back to the model, which can correct itself.
pub fn text<'a>(args: &'a Value, name: &str) -> Result<&'a str> {
    match args[name].as_str().map(str::trim) {
        Some(value) if !value.is_empty() => Ok(value),
        _ => bail!("manca il parametro «{name}»"),
    }
}

pub fn clip(text: &str, chars: usize) -> String {
    match text.char_indices().nth(chars) {
        Some((end, _)) => format!("{}\n[… testo tagliato]", &text[..end]),
        None => text.to_string(),
    }
}

/// Identifiers end up in URL paths: refuse anything that could change the path.
pub fn id<'a>(args: &'a Value, name: &str) -> Result<&'a str> {
    check_id(text(args, name)?)
}

pub fn check_id(value: &str) -> Result<&str> {
    if value.is_empty()
        || !value.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        || value.starts_with('.')
    {
        bail!("identificativo non valido: {value}");
    }
    Ok(value)
}
