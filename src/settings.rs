//! The settings page: model, addresses, look, and the program itself.
use crate::{
    End,
    api::{ApiError, ApiResult, clean_url},
    app::Shared,
    llm, system,
};
use axum::{
    Json,
    extract::{Path, State},
};
use serde::Deserialize;
use serde_json::{Value, json};

pub async fn read(State(app): State<Shared>) -> ApiResult {
    let model = app.model()?.map(|m| {
        json!({ "kind": m.kind, "url": m.url, "model": m.model, "context": m.context, "has_key": !m.api_key.is_empty() })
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
    m.url = model_url(&m.url)?;
    if m.model.is_empty() || !matches!(m.kind.as_str(), "ollama" | "openai") {
        return Err(ApiError::bad("Scegli un modello"));
    }
    if !(2048..=2_000_000).contains(&m.context) {
        return Err(ApiError::bad("Il contesto deve essere di almeno 2048 token"));
    }
    // the page never receives the key, so an empty one means "the same", but only for the same server
    if m.api_key.is_empty()
        && let Some(old) = app.model()?.filter(|o| o.url == m.url)
    {
        m.api_key = old.api_key;
    }
    app.db.set_setting("model", &app.db.encrypt(&serde_json::to_string(&m)?)?)?;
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

pub async fn pull_state(State(app): State<Shared>) -> ApiResult {
    Ok(Json(app.pull.lock().unwrap().clone()))
}

#[derive(Deserialize)]
pub struct Pull {
    url: String,
    model: String,
}

/// Goes on even if the page is closed.
pub async fn pull(State(app): State<Shared>, Json(p): Json<Pull>) -> ApiResult {
    let (url, model) = (model_url(&p.url)?, p.model.trim().to_string());
    if model.is_empty() {
        return Err(ApiError::bad("Scrivi il nome del modello"));
    }
    {
        let mut state = app.pull.lock().unwrap();
        if state["percent"].is_u64() {
            return Err(ApiError::bad("Sto già scaricando un modello"));
        }
        *state = json!({ "model": model, "percent": 0 });
    }
    let update = |app: &Shared, state: Value| {
        *app.pull.lock().unwrap() = state;
        app.emit(json!({ "type": "pull" }));
    };
    update(&app, json!({ "model": model, "percent": 0 }));
    tokio::spawn(async move {
        let progress = |percent| update(&app, json!({ "model": model, "percent": percent }));
        let result = llm::pull(&app.http, &url, &model, progress).await;
        let error = result.err().map(|e| format!("{e:#}"));
        update(&app, json!({ "model": model, "done": error.is_none(), "error": error }));
    });
    Ok(Json(Value::Null))
}

/// Models offered by one server, or by those found at the usual local ports.
pub async fn models(State(app): State<Shared>, Json(s): Json<Server>) -> ApiResult {
    if !s.url.trim().is_empty() {
        let url = model_url(&s.url)?;
        let found = llm::detect(&app.http, &url, &s.api_key).await;
        let found = found.ok_or_else(|| ApiError::bad(format!("Nessun server di modelli risponde su {url}")))?;
        return Ok(Json(json!([found])));
    }
    let ports = [11434, 8080, 8000];
    let found = futures_util::future::join_all(ports.map(|p| {
        let http = &app.http;
        async move { llm::detect(http, &format!("http://127.0.0.1:{p}"), "").await }
    }));
    Ok(Json(json!(found.await.into_iter().flatten().collect::<Vec<_>>())))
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
        "data": app.dir,
    })))
}

#[derive(Deserialize)]
pub struct Autostart {
    autostart: bool,
}

pub async fn set_autostart(State(app): State<Shared>, Json(body): Json<Autostart>) -> ApiResult {
    system::set_autostart(&app.dir, body.autostart).await?;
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
