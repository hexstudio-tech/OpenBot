//! Services reached with a key pasted by the owner, and the files attached to conversations.
use crate::{
    api::{ApiError, ApiResult, clean_url},
    app::{App, Shared, random_token},
    oauth::json_or_error,
};
use anyhow::{Context, Result};
use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

#[derive(Serialize, Deserialize, Clone)]
pub struct Service {
    /// Empty for services that live at a known address.
    pub url: String,
    pub token: String,
    /// Whose account it is, or where.
    pub label: String,
}

pub const SERVICES: [&str; 2] = ["gokapi", "figma"];

pub fn find(app: &App, id: &str) -> Result<Option<Service>> {
    let Some(sealed) = app.db.setting(&format!("service_{id}"))? else { return Ok(None) };
    Ok(Some(serde_json::from_str(&app.db.decrypt(&sealed)?)?))
}

/// For the accounts page. Never the keys.
pub fn list(app: &App) -> Result<Vec<Value>> {
    let mut list = Vec::new();
    for id in SERVICES {
        let service = find(app, id)?;
        let mut row = json!({ "id": id, "label": service.as_ref().map(|s| &s.label) });
        if id == "figma" && service.is_some() {
            row["plugin_link"] = json!(format!("{}/figma/{}", app.public_url()?, plugin_key(app)?));
        }
        list.push(row);
    }
    Ok(list)
}

#[derive(Deserialize)]
pub struct Key {
    #[serde(default)]
    url: String,
    token: String,
}

/// Saved only after the service has accepted it.
pub async fn save(State(app): State<Shared>, Path(id): Path<String>, Json(key): Json<Key>) -> ApiResult {
    let token = key.token.trim().to_string();
    if token.is_empty() {
        return Err(ApiError::bad("Manca la chiave"));
    }
    let wait = Duration::from_secs(20);
    let service = match id.as_str() {
        "gokapi" => {
            // people copy the address of the page they are looking at
            let url = clean_url(&key.url)?.trim_end_matches("/admin").trim_end_matches("/apiKeys").to_string();
            let request = app.http.get(format!("{url}/api/files/list")).header("apikey", &token).timeout(wait);
            let response = request.send().await.map_err(reqwest::Error::without_url).context("Gokapi non risponde")?;
            json_or_error(response).await.context("Gokapi non accetta la chiave")?;
            Service { label: url.clone(), url, token }
        }
        "figma" => {
            let request = app.http.get(format!("{}/v1/me", app.endpoints.figma)).header("x-figma-token", &token);
            let me = json_or_error(request.timeout(wait).send().await?).await.context("Figma non accetta il token")?;
            let label = me["email"].as_str().or(me["handle"].as_str()).unwrap_or("Figma").to_string();
            Service { url: String::new(), token, label }
        }
        _ => return Err(ApiError::bad("Servizio sconosciuto")),
    };
    app.db.set_setting(&format!("service_{id}"), &app.db.encrypt(&serde_json::to_string(&service)?)?)?;
    app.changed(None);
    Ok(Json(Value::Null))
}

pub async fn remove(State(app): State<Shared>, Path(id): Path<String>) -> ApiResult {
    app.db.exec("DELETE FROM settings WHERE key = ?", [format!("service_{id}")])?;
    if id == "figma" {
        app.db.exec("DELETE FROM settings WHERE key = 'figma_key'", [])?; // the plugin loses access too
    }
    app.changed(None);
    Ok(Json(Value::Null))
}

fn plugin_key(app: &App) -> Result<String> {
    app.db.exec("INSERT OR IGNORE INTO settings VALUES ('figma_key', ?)", [random_token()])?;
    app.db.setting("figma_key")?.context("chiave del plugin mancante")
}

/// What the Figma plugin reads. Plugins have no cookies and no origin, so the address is the key.
pub async fn designs(State(app): State<Shared>, Path(key): Path<String>) -> Result<Response, ApiError> {
    // looked up by the database, so the time of the answer says nothing about the key
    if app.db.row("SELECT 1 FROM settings WHERE key = 'figma_key' AND value = ?", [key])?.is_none() {
        return Err(ApiError(StatusCode::NOT_FOUND, "Collegamento non valido".into()));
    }
    let mut rows = app.db.rows("SELECT id, title, design, created_at FROM designs ORDER BY id DESC LIMIT 30", [])?;
    for row in &mut rows {
        row["design"] = serde_json::from_str(row["design"].as_str().unwrap_or("null"))?;
    }
    Ok(([(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], Json(json!(rows))).into_response())
}

/// Cloudflare's free plan refuses larger requests.
const MAX_FILE: usize = 100_000_000;

#[derive(Deserialize)]
pub struct FileName {
    name: String,
}

/// Any file, saved while it arrives. The stored name keeps the original one readable.
pub async fn upload(State(app): State<Shared>, Query(file): Query<FileName>, body: Body) -> ApiResult {
    let safe = |c: char| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' };
    let clean: String = file.name.chars().map(safe).collect();
    let clean = &clean[clean.len().saturating_sub(80)..]; // the end has the extension
    let name = format!("{}-{clean}", &random_token()[..32]);
    let path = app.attachment_path(&name)?;
    let mut output = tokio::fs::File::create(&path).await?;
    let mut stream = body.into_data_stream();
    let mut size = 0;
    let saved: Result<(), ApiError> = async {
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.context("caricamento interrotto")?;
            size += chunk.len();
            if size > MAX_FILE {
                return Err(ApiError::bad("Il file supera i 100 MB"));
            }
            output.write_all(&chunk).await?;
        }
        Ok(output.flush().await?)
    }
    .await;
    if let Err(error) = saved {
        tokio::fs::remove_file(path).await.ok();
        return Err(error);
    }
    Ok(Json(json!({ "name": name })))
}
