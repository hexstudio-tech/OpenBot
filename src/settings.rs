//! The settings page: model, addresses, look, and the program itself.
use crate::{
    End,
    api::{ApiError, ApiResult, clean_url},
    app::Shared,
    chatgpt, engine,
    llm::{self, services},
    power, system,
};
use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;
use serde_json::{Value, json};

pub async fn read(State(app): State<Shared>) -> ApiResult {
    let model = app.model()?.map(|m| {
        json!({ "kind": m.kind, "url": m.url, "model": m.model, "context": m.context, "service": m.service,
            "effort": m.effort, "thinking": m.thinking, "mac": m.mac, "engine": m.engine })
    });
    Ok(Json(json!({
        "model": model,
        "public_url": app.public_url()?,
        "searx_url": app.db.setting("searx_url")?.unwrap_or_default(),
        "memories": app.db.rows("SELECT * FROM memories ORDER BY id", [])?,
        "version": env!("CARGO_PKG_VERSION"),
    })))
}

#[derive(Deserialize)]
pub struct Settings {
    public_url: String,
    searx_url: String,
}

pub async fn save(State(app): State<Shared>, Json(s): Json<Settings>) -> ApiResult {
    let searx = if s.searx_url.trim().is_empty() { String::new() } else { clean_url(&s.searx_url)? };
    app.db.set_setting("public_url", &clean_url(&s.public_url)?)?;
    app.db.set_setting("searx_url", &searx)?;
    Ok(Json(Value::Null))
}

pub async fn save_model(State(app): State<Shared>, Json(mut m): Json<llm::ModelConfig>) -> ApiResult {
    let known = if !m.engine.is_empty() {
        (m.url, m.service, m.kind) = (String::new(), String::new(), engine::dialect(&m.engine).into());
        if !engine::models(&app)?.iter().any(|v| v["engine"] == *m.engine && v["name"] == *m.model) {
            return Err(ApiError::bad("Questo modello non è su questo computer: scaricalo prima"));
        }
        &["openai", "text"][..]
    } else if m.service.is_empty() {
        m.url = model_url(&m.url)?;
        &["ollama", "openai"][..]
    } else {
        services::complete(&app, &mut m)?;
        &["openai", "responses", "anthropic", "program"][..]
    };
    // a name that starts with a dash would be an option for Claude Code
    if m.model.trim().is_empty() || m.model.starts_with('-') || !known.contains(&m.kind.as_str()) {
        return Err(ApiError::bad("Scegli un modello"));
    }
    if !matches!(m.effort.as_str(), "" | "low" | "medium" | "high") {
        return Err(ApiError::bad("Livello di ragionamento sconosciuto"));
    }
    if !(2048..=2_000_000).contains(&m.context) {
        return Err(ApiError::bad("Il contesto deve essere di almeno 2048 token"));
    }
    if !m.mac.is_empty() {
        power::parse_mac(&m.mac)?;
    }
    // the page never receives the key, so an empty one means "the same", but only for the same server
    if m.api_key.is_empty()
        && m.service.is_empty()
        && m.engine.is_empty()
        && let Some(old) = app.model()?.filter(|o| o.url == m.url)
    {
        m.api_key = old.api_key;
    }
    app.db.set_setting("model", &app.db.encrypt(&serde_json::to_string(&m)?)?)?;
    engine::stop(&app, Some(&m)).await;
    app.changed(None);
    Ok(Json(Value::Null))
}

#[derive(Deserialize)]
pub struct Server {
    #[serde(default)]
    url: String,
    #[serde(default)]
    api_key: String,
}

/// Models offered by one server, or by those found at the usual local ports.
pub async fn models(State(app): State<Shared>, Json(s): Json<Server>) -> ApiResult {
    if !s.url.trim().is_empty() {
        let url = model_url(&s.url)?;
        let found = llm::detect(&app.http, &url, &s.api_key).await;
        let mut found = found.ok_or_else(|| ApiError::bad(format!("Nessun server di modelli risponde su {url}")))?;
        if let Some(ip) = power::home_address(&url) {
            (found["home"], found["mac"]) = (json!(true), json!(power::find_mac(ip).await.unwrap_or_default()));
        }
        return Ok(Json(json!([found])));
    }
    let ports = [11434, 8080, 8000];
    let found = futures_util::future::join_all(ports.map(|p| {
        let http = &app.http;
        async move { llm::detect(http, &format!("http://127.0.0.1:{p}"), "").await }
    }));
    Ok(Json(json!(found.await.into_iter().flatten().collect::<Vec<_>>())))
}

/// Services on other people's computers, and which of them are ready.
pub async fn cloud(State(app): State<Shared>) -> ApiResult {
    Ok(Json(services::list(&app).await?))
}

pub async fn cloud_models(State(app): State<Shared>, Path(id): Path<String>) -> ApiResult {
    let key = services::key(&app, &id)?;
    Ok(Json(json!(services::models(&app, &id, &key).await?)))
}

#[derive(Deserialize)]
pub struct Key {
    key: String,
}

/// Saved only if it works.
pub async fn cloud_key(State(app): State<Shared>, Path(id): Path<String>, Json(body): Json<Key>) -> ApiResult {
    let key = body.key.trim();
    if key.is_empty()
        || !key.chars().all(|c| c.is_ascii_graphic())
        || matches!(id.as_str(), "chatgpt" | "claude" | "kimi-code")
    {
        return Err(ApiError::bad("Incolla la chiave così come te la mostra il servizio"));
    }
    let models = services::models(&app, &id, key).await?;
    services::save_key(&app, &id, key)?;
    // the model in use must not go on with the old one
    if let Some(mut m) = app.model()?.filter(|m| m.service == id) {
        m.api_key = key.to_string();
        app.db.set_setting("model", &app.db.encrypt(&serde_json::to_string(&m)?)?)?;
    }
    app.changed(None);
    Ok(Json(json!(models)))
}

pub async fn cloud_remove(State(app): State<Shared>, Path(id): Path<String>) -> ApiResult {
    if id == "chatgpt" {
        chatgpt::logout(&app).await?;
    } else {
        services::save_key(&app, &id, "")?;
    }
    if app.model()?.is_some_and(|m| m.service == id) {
        app.db.exec("DELETE FROM settings WHERE key = 'model'", [])?;
    }
    app.changed(None);
    Ok(Json(Value::Null))
}

/// Tokens of the last 30 days. Deleted conversations are not counted.
pub async fn usage(State(app): State<Shared>) -> ApiResult {
    let rows = app.db.rows(
        "SELECT model, SUM(input) AS input, SUM(output) AS output, SUM(cached) AS cached, COUNT(*) AS requests
         FROM messages WHERE model IS NOT NULL AND created_at > unixepoch() - 30 * 86400
         GROUP BY model ORDER BY SUM(input) DESC",
        [],
    )?;
    Ok(Json(json!(rows)))
}

pub async fn delete_memory(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    app.db.exec("DELETE FROM memories WHERE id = ?", [id])?;
    Ok(Json(Value::Null))
}

/// People often copy the address of a model server with its /v1.
fn model_url(text: &str) -> Result<String, ApiError> {
    clean_url(clean_url(text)?.trim_end_matches("/v1"))
}

pub async fn prefs(State(app): State<Shared>) -> ApiResult {
    Ok(Json(app.prefs()?))
}

/// The interface decides what is inside and checks it when reading.
pub async fn save_prefs(State(app): State<Shared>, Json(prefs): Json<Value>) -> ApiResult {
    let text = prefs.to_string();
    if !prefs.is_object() || text.len() > 100_000 {
        return Err(ApiError::bad("Personalizzazione non valida o troppo grande"));
    }
    app.db.set_setting("prefs", &text)?;
    app.emit(json!({ "type": "prefs" }));
    Ok(Json(Value::Null))
}

pub async fn system(State(app): State<Shared>) -> ApiResult {
    Ok(Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "autostart": system::autostart(&app.dir).await,
        "awake": power::is_awake(&app),
        "data": app.dir,
    })))
}

#[derive(Deserialize)]
pub struct Choices {
    autostart: Option<bool>,
    awake: Option<bool>,
}

pub async fn set_system(State(app): State<Shared>, Json(body): Json<Choices>) -> ApiResult {
    if let Some(on) = body.autostart {
        system::set_autostart(&app.dir, on).await?;
    }
    if let Some(on) = body.awake {
        power::keep_awake(&app, on).await?;
        app.db.set_setting("awake", if on { "1" } else { "0" })?;
    }
    Ok(Json(Value::Null))
}

pub async fn check_update(State(app): State<Shared>) -> ApiResult {
    Ok(Json(json!({ "available": system::update_available(&app).await? })))
}

pub async fn update(State(app): State<Shared>) -> ApiResult {
    system::update(&app).await?;
    end(&app, End::Restart);
    Ok(Json(Value::Null))
}

pub async fn quit(State(app): State<Shared>) -> ApiResult {
    end(&app, End::Quit);
    Ok(Json(Value::Null))
}

fn end(app: &Shared, how: End) {
    let app = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await; // lets the answer leave
        app.ending.send_replace(Some(how));
    });
}
