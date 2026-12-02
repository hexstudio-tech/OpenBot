use crate::{
    agent,
    app::{App, Shared, random_token},
    auth, llm, oauth, scheduler, tools,
};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{
        DefaultBodyLimit, Path, Query, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderValue, StatusCode, Uri, header},
    middleware,
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, post, put},
};
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

pub struct ApiError(pub StatusCode, pub String);
pub type ApiResult = Result<Json<Value>, ApiError>;

impl ApiError {
    pub fn bad(message: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, message.into())
    }
}

impl<E: Into<anyhow::Error>> From<E> for ApiError {
    fn from(error: E) -> Self {
        Self(StatusCode::BAD_REQUEST, format!("{:#}", error.into()))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

const OK: ApiResult = Ok(Json(Value::Null));
const MAX_PHOTO: usize = 8 * 1024 * 1024; // Instagram's own limit

pub fn router(app: Shared) -> Router {
    let private = Router::new()
        .route("/api/logout", post(auth::logout))
        .route("/api/ws", get(websocket))
        .route("/api/conversations", get(conversations).post(new_conversation))
        .route("/api/conversations/{id}", get(conversation).delete(delete_conversation))
        .route("/api/conversations/{id}/messages", post(new_message))
        .route("/api/conversations/{id}/stop", post(stop))
        .route("/api/conversations/{id}/resume", post(resume))
        .route("/api/calls/{id}", post(decide))
        .route("/api/photos", post(upload))
        .route("/api/automations", get(automations).post(new_automation))
        .route("/api/automations/{id}", put(edit_automation).delete(delete_automation))
        .route("/api/automations/{id}/run", post(run_automation))
        .route("/api/accounts", get(accounts))
        .route("/api/accounts/{id}", delete(delete_account))
        .route("/api/providers/{provider}", put(save_provider))
        .route("/api/providers/{provider}/connect", post(connect))
        .route("/api/mcp", post(add_mcp))
        .route("/api/mcp/{id}", delete(delete_mcp))
        .route("/api/tools/{name}", put(set_policy))
        .route("/api/settings", get(settings).put(save_settings))
        .route("/api/model", put(save_model))
        .route("/api/models", post(models))
        .route("/api/memories/{id}", delete(delete_memory))
        .route_layer(middleware::from_fn_with_state(app.clone(), auth::require));
    Router::new()
        .route("/api/state", get(auth::state))
        .route("/api/setup", post(auth::setup))
        .route("/api/login", post(auth::login))
        .route("/oauth/{provider}/callback", get(oauth_callback))
        .route("/media/{name}", get(media))
        .merge(private)
        .fallback(assets)
        .layer(DefaultBodyLimit::max(MAX_PHOTO))
        .layer(middleware::from_fn(auth::same_origin))
        .layer(middleware::map_response(security_headers))
        .with_state(app)
}

async fn security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    // images only from here: an external image in an answer could carry data out in its address
    let policy = "default-src 'self'; img-src 'self' blob: data:; object-src 'none'; base-uri 'none'; \
                  form-action 'self'; frame-ancestors 'none'";
    headers.insert("content-security-policy", HeaderValue::from_static(policy));
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    response
}

#[derive(RustEmbed)]
#[folder = "web/dist"]
struct Web;

async fn assets(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return ApiError(StatusCode::NOT_FOUND, "Indirizzo inesistente".into()).into_response();
    }
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(file) = Web::get(path) else {
        let hint = if path == "index.html" { "Interfaccia non compilata: esegui «npm run build» in web/ e ricompila" } else { "Non trovato" };
        return (StatusCode::NOT_FOUND, hint).into_response();
    };
    let kind = mime_guess::from_path(path).first_or_octet_stream();
    // names under assets/ contain a hash of their content
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    ([(header::CONTENT_TYPE, kind.as_ref()), (header::CACHE_CONTROL, cache)], file.data).into_response()
}

async fn websocket(State(app): State<Shared>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.on_upgrade(move |socket| forward_events(app, socket))
}

async fn forward_events(app: Shared, mut socket: WebSocket) {
    let mut events = app.events.subscribe();
    // Cloudflare closes connections that stay silent for 100 seconds
    let mut ping = tokio::time::interval(Duration::from_secs(30));
    loop {
        let message = tokio::select! {
            event = events.recv() => match event {
                Ok(text) => Message::text(text),
                // a slow connection missed something: ask it to reload
                Err(RecvError::Lagged(_)) => Message::text(json!({ "type": "reload" }).to_string()),
                Err(RecvError::Closed) => return,
            },
            _ = ping.tick() => Message::Ping(Bytes::new()),
            incoming = socket.recv() => match incoming {
                Some(Ok(_)) => continue,
                _ => return,
            },
        };
        if socket.send(message).await.is_err() {
            return;
        }
    }
}

fn with_json(mut row: Value, fields: &[&str]) -> Value {
    for field in fields {
        row[field] = row[field].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    }
    row
}

async fn conversations(State(app): State<Shared>) -> ApiResult {
    // shortcut: the latest 200 only, add paging when someone needs older ones
    let items = app.db.rows(
        "SELECT id, title, status, error, automation_id, updated_at FROM conversations ORDER BY updated_at DESC, id DESC LIMIT 200",
        [],
    )?;
    let pending = app.db.rows(
        "SELECT t.*, c.title FROM tool_calls t JOIN conversations c ON c.id = t.conversation_id
         WHERE t.status = 'pending' ORDER BY t.id",
        [],
    )?;
    let pending: Vec<_> = pending.into_iter().map(|c| with_json(c, &["args"])).collect();
    Ok(Json(json!({ "items": items, "pending": pending, "ready": app.model()?.is_some() })))
}

async fn conversation(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    let row = app.db.row("SELECT * FROM conversations WHERE id = ?", [id])?;
    let mut row = row.ok_or(ApiError(StatusCode::NOT_FOUND, "Questo incarico non esiste più".into()))?;
    // read before the messages: an answer saved in between shows twice for an instant, never zero times
    row["live"] = json!(app.runs.lock().unwrap().get(&id).map(|r| r.live.clone()).unwrap_or_default());
    let calls = app.db.rows("SELECT * FROM tool_calls WHERE conversation_id = ? ORDER BY id", [id])?;
    let calls: Vec<_> = calls.into_iter().map(|c| with_json(c, &["args"])).collect();
    let messages = app.db.rows("SELECT * FROM messages WHERE conversation_id = ? ORDER BY id", [id])?;
    let messages = messages.into_iter().map(|m| {
        let mut m = with_json(m, &["attachments"]);
        m["calls"] = calls.iter().filter(|c| c["message_id"] == m["id"]).cloned().collect();
        m
    });
    row["messages"] = messages.collect();
    Ok(Json(row))
}

#[derive(Deserialize)]
struct NewMessage {
    text: String,
    #[serde(default)]
    attachments: Vec<String>,
}

impl NewMessage {
    fn check(&self, app: &App) -> Result<(), ApiError> {
        if self.text.trim().is_empty() {
            return Err(ApiError::bad("Scrivi cosa deve fare OpenBot"));
        }
        for photo in &self.attachments {
            if !app.media_path(photo)?.exists() {
                return Err(ApiError::bad("Una foto allegata non esiste più: caricala di nuovo"));
            }
        }
        Ok(())
    }
}

async fn new_conversation(State(app): State<Shared>, Json(body): Json<NewMessage>) -> ApiResult {
    body.check(&app)?;
    let id = agent::create(&app, &body.text, &body.text, &body.attachments, None)?;
    Ok(Json(json!({ "id": id })))
}

async fn new_message(State(app): State<Shared>, Path(id): Path<i64>, Json(body): Json<NewMessage>) -> ApiResult {
    body.check(&app)?;
    agent::send(&app, id, &body.text, &body.attachments)?;
    OK
}

async fn stop(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    agent::stop(&app, id)?;
    OK
}

async fn resume(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    agent::resume(&app, id)?;
    OK
}

async fn delete_conversation(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    agent::stop(&app, id)?;
    for m in app.db.rows("SELECT attachments FROM messages WHERE conversation_id = ?", [id])? {
        let photos: Vec<String> = serde_json::from_str(m["attachments"].as_str().unwrap_or("[]"))?;
        for photo in photos {
            std::fs::remove_file(app.media_path(&photo)?).ok(); // already gone is fine
        }
    }
    app.db.exec("DELETE FROM conversations WHERE id = ?", [id])?;
    app.changed(None);
    OK
}

#[derive(Deserialize)]
struct Decision {
    approve: bool,
    #[serde(default)]
    args: Value,
    #[serde(default)]
    always: bool,
}

async fn decide(State(app): State<Shared>, Path(id): Path<i64>, Json(body): Json<Decision>) -> ApiResult {
    agent::decide(&app, id, body.approve, &body.args)?;
    if body.approve && body.always {
        app.db.exec(
            "INSERT INTO tool_policies SELECT name, 'allow' FROM tool_calls WHERE id = ?
             ON CONFLICT DO UPDATE SET policy = 'allow'",
            [id],
        )?;
    }
    OK
}

async fn upload(State(app): State<Shared>, body: Bytes) -> ApiResult {
    if !body.starts_with(&[0xff, 0xd8, 0xff]) {
        return Err(ApiError::bad("Il file non è una foto JPEG"));
    }
    // the name is the only protection of the public address, so it must be impossible to guess
    let name = format!("{}.jpg", &random_token()[..32]);
    tokio::fs::write(app.media_path(&name)?, &body).await?;
    Ok(Json(json!({ "name": name })))
}

async fn media(State(app): State<Shared>, Path(name): Path<String>) -> Result<Response, ApiError> {
    let missing = |_| ApiError(StatusCode::NOT_FOUND, "Foto non trovata".into());
    let bytes = tokio::fs::read(app.media_path(&name)?).await.map_err(missing)?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=86400")], bytes).into_response())
}

async fn automations(State(app): State<Shared>) -> ApiResult {
    Ok(Json(json!(app.db.rows("SELECT * FROM automations ORDER BY id", [])?)))
}

#[derive(Deserialize)]
struct Automation {
    title: String,
    prompt: String,
    cron: String,
    enabled: bool,
}

impl Automation {
    fn check(&self) -> Result<i64, ApiError> {
        if self.title.trim().is_empty() || self.prompt.trim().is_empty() {
            return Err(ApiError::bad("Servono un titolo e le istruzioni"));
        }
        Ok(scheduler::next_run(&self.cron)?)
    }
}

async fn new_automation(State(app): State<Shared>, Json(a): Json<Automation>) -> ApiResult {
    let next = a.check()?;
    app.db.exec(
        "INSERT INTO automations (title, prompt, cron, enabled, next_run) VALUES (?, ?, ?, ?, ?)",
        (a.title, a.prompt, a.cron, a.enabled, next),
    )?;
    app.changed(None);
    OK
}

async fn edit_automation(State(app): State<Shared>, Path(id): Path<i64>, Json(a): Json<Automation>) -> ApiResult {
    let next = a.check()?;
    app.db.exec(
        "UPDATE automations SET title = ?, prompt = ?, cron = ?, enabled = ?, next_run = ? WHERE id = ?",
        (a.title, a.prompt, a.cron, a.enabled, next, id),
    )?;
    app.changed(None);
    OK
}

async fn delete_automation(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    app.db.exec("DELETE FROM automations WHERE id = ?", [id])?;
    app.changed(None);
    OK
}

async fn run_automation(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    let row = app.db.row("SELECT * FROM automations WHERE id = ?", [id])?;
    let row = row.ok_or(ApiError(StatusCode::NOT_FOUND, "Questa automazione non esiste più".into()))?;
    Ok(Json(json!({ "id": scheduler::start(&app, &row)? })))
}

async fn accounts(State(app): State<Shared>) -> ApiResult {
    let mut providers = Vec::new();
    for id in oauth::PROVIDERS {
        providers.push(json!({
            "id": id,
            "configured": oauth::client(&app, id)?.is_some(),
            "redirect_uri": oauth::redirect_uri(&app, id)?,
            "accounts": app.db.rows("SELECT id, label, error FROM accounts WHERE provider = ? ORDER BY id", [id])?,
        }));
    }
    let policies = app.db.rows("SELECT * FROM tool_policies", [])?;
    let tools = tools::available(&app)?.into_iter().map(|t| {
        let policy = policies.iter().find(|p| p["name"] == t.name.as_str()).map(|p| p["policy"].clone());
        json!({ "name": t.name, "label": t.label, "group": t.group, "policy": policy.unwrap_or(json!("default")),
            "asks": t.kind == tools::Kind::Write })
    });
    Ok(Json(json!({
        "providers": providers,
        "mcp": app.db.rows("SELECT id, name, url, json_array_length(tools) AS tools FROM mcp_servers ORDER BY id", [])?,
        "tools": tools.collect::<Vec<_>>(),
    })))
}

async fn delete_account(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    app.db.exec("DELETE FROM accounts WHERE id = ?", [id])?;
    app.changed(None);
    OK
}

#[derive(Deserialize)]
struct Credentials {
    client_id: String,
    client_secret: String,
}

async fn save_provider(State(app): State<Shared>, Path(provider): Path<String>, Json(c): Json<Credentials>) -> ApiResult {
    let (id, secret) = (c.client_id.trim(), c.client_secret.trim());
    if !oauth::PROVIDERS.contains(&provider.as_str()) || id.is_empty() || secret.is_empty() {
        return Err(ApiError::bad("Servono sia l'ID sia il segreto"));
    }
    oauth::save_client(&app, &provider, id, secret)?;
    OK
}

async fn connect(State(app): State<Shared>, Path(provider): Path<String>) -> ApiResult {
    Ok(Json(json!({ "url": oauth::authorize_url(&app, &provider)? })))
}

#[derive(Deserialize)]
struct Callback {
    #[serde(default)]
    code: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    error: String,
}

async fn oauth_callback(State(app): State<Shared>, Path(provider): Path<String>, Query(q): Query<Callback>) -> Response {
    let outcome = if q.error.is_empty() {
        oauth::finish(&app, &provider, &q.code, &q.state).await
    } else {
        Err(anyhow::anyhow!("autorizzazione annullata ({})", q.error))
    };
    let (key, text) = match outcome {
        Ok(label) => ("ok", label),
        Err(error) => ("errore", format!("{error:#}")),
    };
    let text = reqwest::Url::parse_with_params("http://x/", [(key, text)]).map(|u| u.query().unwrap_or("").to_string());
    Redirect::to(&format!("/#/account?{}", text.unwrap_or_default())).into_response()
}

#[derive(Deserialize)]
struct Mcp {
    name: String,
    url: String,
    #[serde(default)]
    token: String,
}

async fn add_mcp(State(app): State<Shared>, Json(m): Json<Mcp>) -> ApiResult {
    let url = clean_url(&m.url)?;
    let name = m.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad("Dai un nome al server"));
    }
    let found = tools::mcp::discover(&app, &url, m.token.trim()).await?;
    // adding the same name again refreshes its tools
    app.db.exec(
        "INSERT INTO mcp_servers (name, url, token, tools) VALUES (?, ?, ?, ?)
         ON CONFLICT DO UPDATE SET url = excluded.url, token = excluded.token, tools = excluded.tools",
        (name, url, app.db.encrypt(m.token.trim())?, json!(found).to_string()),
    )?;
    Ok(Json(json!({ "tools": found.len() })))
}

async fn delete_mcp(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    app.db.exec("DELETE FROM mcp_servers WHERE id = ?", [id])?;
    OK
}

#[derive(Deserialize)]
struct Policy {
    policy: String,
}

async fn set_policy(State(app): State<Shared>, Path(name): Path<String>, Json(p): Json<Policy>) -> ApiResult {
    match p.policy.as_str() {
        "default" => app.db.exec("DELETE FROM tool_policies WHERE name = ?", [name])?,
        "allow" | "ask" | "off" => app.db.exec(
            "INSERT INTO tool_policies VALUES (?, ?) ON CONFLICT DO UPDATE SET policy = excluded.policy",
            [name, p.policy],
        )?,
        _ => return Err(ApiError::bad("Permesso sconosciuto")),
    };
    OK
}

async fn settings(State(app): State<Shared>) -> ApiResult {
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
struct Settings {
    public_url: String,
    searx_url: String,
}

async fn save_settings(State(app): State<Shared>, Json(s): Json<Settings>) -> ApiResult {
    let searx = if s.searx_url.trim().is_empty() { String::new() } else { clean_url(&s.searx_url)? };
    app.db.set_setting("public_url", &clean_url(&s.public_url)?)?;
    app.db.set_setting("searx_url", &searx)?;
    OK
}

async fn save_model(State(app): State<Shared>, Json(mut m): Json<llm::ModelConfig>) -> ApiResult {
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
    OK
}

#[derive(Deserialize)]
struct Server {
    #[serde(default)]
    url: String,
    #[serde(default)]
    api_key: String,
}

/// Models offered by one server, or by those found at the usual local ports.
async fn models(State(app): State<Shared>, Json(s): Json<Server>) -> ApiResult {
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

async fn delete_memory(State(app): State<Shared>, Path(id): Path<i64>) -> ApiResult {
    app.db.exec("DELETE FROM memories WHERE id = ?", [id])?;
    OK
}

/// People often copy the address of a model server with its /v1.
fn model_url(text: &str) -> Result<String, ApiError> {
    clean_url(clean_url(text)?.trim_end_matches("/v1"))
}

/// An http(s) address without the final slash.
pub fn clean_url(text: &str) -> Result<String, ApiError> {
    let text = text.trim().trim_end_matches('/');
    match reqwest::Url::parse(text) {
        Ok(url) if matches!(url.scheme(), "http" | "https") && url.has_host() => Ok(text.to_string()),
        _ => Err(ApiError::bad(format!("«{text}» non è un indirizzo valido: deve iniziare con http:// o https://"))),
    }
}
