//! Things that need no model: the owner presses a button, OpenBot reads the account and shows the result.
//! No token is spent until someone asks something about it.
use crate::{
    agent,
    api::{ApiError, ApiResult},
    app::{App, Shared},
    tools::{self, Kind, Tool},
};
use anyhow::{Context, Result};
use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{Days, Local};
use serde::Deserialize;
use serde_json::{Value, json};

/// (id, label, tool)
const ALL: [(&str, &str, &str); 7] = [
    ("posta", "Posta non letta", "gmail_search"),
    ("oggi", "Impegni di oggi", "calendar_list"),
    ("settimana", "Prossimi 7 giorni", "calendar_list"),
    ("commenti", "Commenti su YouTube", "youtube_comments"),
    ("canale", "Andamento del canale", "youtube_channel"),
    ("instagram", "Andamento di Instagram", "instagram_posts"),
    ("file", "File condivisi", "gokapi_list"),
];

fn args(id: &str) -> Value {
    let day = |after| (Local::now().date_naive() + Days::new(after)).to_string();
    match id {
        "posta" => json!({ "query": "is:unread in:inbox" }),
        "oggi" => json!({ "from": day(0), "to": day(0) }),
        "settimana" => json!({ "from": day(0), "to": day(6) }),
        _ => json!({}),
    }
}

fn available(app: &App) -> Result<Vec<(&'static str, &'static str, Tool)>> {
    let tools = agent::enabled(app)?;
    let found = ALL.into_iter().filter_map(|(id, label, name)| {
        let tool = tools.iter().find(|t| t.name == name)?;
        Some((id, label, tool.clone()))
    });
    Ok(found.collect())
}

pub fn exists(app: &App, id: &str) -> Result<bool> {
    Ok(available(app)?.iter().any(|a| a.0 == id))
}

/// What to call: once for each account of the same kind.
fn calls(id: &str, tool: &Tool) -> Vec<(String, Value)> {
    let with = |account: Option<&Value>| {
        let mut args = args(id);
        if let Some(account) = account {
            args["account"] = account.clone();
        }
        (tool.name.clone(), args)
    };
    match tool.params["properties"]["account"]["enum"].as_array() {
        Some(accounts) => accounts.iter().map(|a| with(Some(a))).collect(),
        None => vec![with(None)],
    }
}

/// Starts an action in a conversation of its own. With instructions, the model continues from the result,
/// unless there is nothing to work on.
pub fn start(app: &Shared, id: &str, title: Option<&str>, prompt: &str, automation: Option<i64>) -> Result<i64> {
    let (_, label, tool) =
        available(app)?.into_iter().find(|a| a.0 == id).context("azione non disponibile: collega l'account")?;
    agent::act(
        app,
        title.unwrap_or(label),
        if prompt.is_empty() { label } else { prompt },
        calls(id, &tool),
        !prompt.is_empty(),
        automation,
    )
}

pub async fn list(State(app): State<Shared>) -> ApiResult {
    let list =
        available(&app)?.into_iter().map(|(id, label, tool)| json!({ "id": id, "label": label, "group": tool.group }));
    Ok(Json(list.collect()))
}

pub async fn run(State(app): State<Shared>, Path(id): Path<String>) -> ApiResult {
    Ok(Json(json!({ "id": start(&app, &id, None, "", None)? })))
}

#[derive(Deserialize)]
pub struct Button {
    name: String,
    args: Value,
}

/// A button next to a result, such as opening one of the emails found.
pub async fn press(State(app): State<Shared>, Path(conversation): Path<i64>, Json(b): Json<Button>) -> ApiResult {
    let tools = agent::enabled(&app)?;
    let tool = tools.iter().find(|t| t.name == b.name).ok_or_else(|| ApiError::bad("Azione non disponibile"))?;
    if !b.args.is_object() || !(tool.kind == Kind::Private || tools::REVERSIBLE.contains(&b.name.as_str())) {
        return Err(ApiError::bad("Questa azione passa dall'assistente, che ti chiede conferma"));
    }
    agent::press(&app, conversation, vec![(b.name, b.args)])?;
    Ok(Json(Value::Null))
}
