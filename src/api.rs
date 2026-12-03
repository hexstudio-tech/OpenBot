use crate::{
    actions, agent,
    app::{App, Shared},
    auth, chatgpt, download, engine, hardware, library, oauth, push, scheduler, serve, services, settings, skills,
    tools, tunnel, voice,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::StatusCode,
    middleware,
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};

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
        .route("/api/ws", get(serve::websocket))
        .route("/api/conversations", get(conversations).post(new_conversation))
        .route("/api/conversations/{id}", get(conversation).delete(delete_conversation))
        .route("/api/conversations/{id}/messages", post(new_message))
        .route("/api/conversations/{id}/stop", post(stop))
        .route("/api/conversations/{id}/resume", post(resume))
        .route("/api/conversations/{id}/press", post(actions::press))
        .route("/api/actions", get(actions::list))
        .route("/api/actions/{id}", post(actions::run))
        .route("/api/calls/{id}", post(decide))
        .route("/api/photos", post(serve::upload))
        .route("/api/files", post(services::upload))
        .route("/api/services/{id}", put(services::save).delete(services::remove))
        .route("/api/automations", get(automations).post(new_automation))
        .route("/api/automations/{id}", put(edit_automation).delete(delete_automation))
        .route("/api/automations/{id}/run", post(run_automation))
        .route("/api/skills", get(skills::read).put(skills::write))
        .route("/api/skills/{name}", delete(skills::remove))
        .route("/api/accounts", get(accounts))
        .route("/api/accounts/{id}", delete(delete_account))
        .route("/api/providers/{provider}", put(save_provider))
        .route("/api/providers/{provider}/connect", post(connect))
        .route("/api/mcp", post(add_mcp))
        .route("/api/mcp/{id}", delete(delete_mcp))
        .route("/api/tools/{name}", put(set_policy))
        .route("/api/settings", get(settings::read).put(settings::save))
        .route("/api/model", put(settings::save_model))
        .route("/api/models", post(settings::models))
        .route("/api/cloud", get(settings::cloud))
        .route("/api/cloud/{id}", get(settings::cloud_models).put(settings::cloud_key).delete(settings::cloud_remove))
        .route("/api/chatgpt/login", post(chatgpt::login).put(chatgpt::paste))
        .route("/api/usage", get(settings::usage))
        .route("/api/hardware", get(hardware::read).put(hardware::save))
        .route("/api/download", get(download::state).delete(download::stop))
        .route("/api/library", get(library::search).post(library::fetch))
        .route("/api/library/versions", get(library::versions))
        .route("/api/engine", get(engine::read))
        .route("/api/engine/model", delete(engine::delete_model))
        .route("/api/engine/{id}", post(engine::install).delete(engine::remove))
        .route("/api/voice", get(voice::read).delete(voice::remove))
        .route("/api/voice/{part}", put(voice::install))
        .route("/api/voice/listen", post(voice::listen))
        .route("/api/voice/speak", post(voice::speak))
        .route("/api/memories/{id}", delete(settings::delete_memory))
        .route("/api/push", get(push::key).put(push::subscribe).delete(push::unsubscribe))
        .route("/api/prefs", get(settings::prefs).put(settings::save_prefs))
        .route("/api/password", put(auth::change_password))
        .route("/api/tunnel", get(tunnel::state).put(tunnel::choose))
        .route("/api/tunnel/login", post(tunnel::login).delete(tunnel::logout))
        .route("/api/tunnel/tailscale", delete(tunnel::forget_tailscale))
        .route("/api/system", get(settings::system).put(settings::set_system))
        .route("/api/system/update", get(settings::check_update).post(settings::update))
        .route("/api/system/quit", post(settings::quit))
        .route_layer(middleware::from_fn_with_state(app.clone(), auth::require));
    Router::new()
        .route("/api/state", get(auth::state))
        .route("/api/setup", post(auth::setup))
        .route("/api/login", post(auth::login))
        .route("/oauth/{provider}/callback", get(oauth_callback))
        .route("/auth/callback", get(chatgpt::callback))
        .route("/auth/done", get(chatgpt::done))
        .route("/media/{name}", get(serve::media))
        .route("/figma/{key}", get(services::designs))
        .merge(private)
        .fallback(serve::assets)
        .layer(DefaultBodyLimit::max(MAX_PHOTO))
        .layer(middleware::from_fn(auth::same_origin))
        .layer(middleware::map_response(serve::security_headers))
        .with_state(app)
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
    let row = "SELECT id, title, status, error, automation_id, created_at, updated_at FROM conversations WHERE id = ?";
    let row = app.db.row(row, [id])?;
    let mut row = row.ok_or(ApiError(StatusCode::NOT_FOUND, "Questo incarico non esiste più".into()))?;
    // read before the messages: an answer saved in between shows twice for an instant, never zero times
    let run = app.runs.lock().unwrap().get(&id).cloned().unwrap_or_default();
    (row["live"], row["note"]) = (json!(run.live), json!(run.note));
    let calls = app.db.rows("SELECT * FROM tool_calls WHERE conversation_id = ? ORDER BY id", [id])?;
    let calls: Vec<_> = calls.into_iter().map(|c| with_json(c, &["args"])).collect();
    let messages = app.db.rows(
        "SELECT id, role, content, attachments, created_at, direct, model, input, output, cached, skills
         FROM messages WHERE conversation_id = ? ORDER BY id",
        [id],
    )?;
    let messages = messages.into_iter().map(|m| {
        let mut m = with_json(m, &["attachments", "skills"]);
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
    /// Name of a skill, when the owner chose one.
    #[serde(default)]
    skill: String,
}

impl NewMessage {
    fn check(&self, app: &App) -> Result<(), ApiError> {
        if self.text.trim().is_empty() {
            return Err(ApiError::bad("Scrivi cosa deve fare RustDot"));
        }
        for name in &self.attachments {
            if !app.attachment_path(name)?.is_file() {
                return Err(ApiError::bad("Un allegato non esiste più: caricalo di nuovo"));
            }
        }
        Ok(())
    }
}

async fn new_conversation(State(app): State<Shared>, Json(body): Json<NewMessage>) -> ApiResult {
    body.check(&app)?;
    let id = agent::create(&app, &body.text, &body.text, &body.attachments, &body.skill, None)?;
    Ok(Json(json!({ "id": id })))
}

async fn new_message(State(app): State<Shared>, Path(id): Path<i64>, Json(body): Json<NewMessage>) -> ApiResult {
    body.check(&app)?;
    agent::send(&app, id, &body.text, &body.attachments, &body.skill)?;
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
        let names: Vec<String> = serde_json::from_str(m["attachments"].as_str().unwrap_or("[]"))?;
        for name in names {
            std::fs::remove_file(app.attachment_path(&name)?).ok(); // already gone is fine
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

async fn automations(State(app): State<Shared>) -> ApiResult {
    Ok(Json(json!(app.db.rows("SELECT * FROM automations ORDER BY id", [])?)))
}

#[derive(Deserialize)]
struct Automation {
    title: String,
    prompt: String,
    cron: String,
    enabled: bool,
    /// Read this first, without a model. Then instructions are optional.
    #[serde(default)]
    action: String,
    /// Then it turns itself off.
    #[serde(default)]
    once: bool,
}

impl Automation {
    fn check(&self, app: &App) -> Result<i64, ApiError> {
        if self.title.trim().is_empty() || (self.prompt.trim().is_empty() && self.action.is_empty()) {
            return Err(ApiError::bad("Servono un titolo e le istruzioni"));
        }
        if !self.action.is_empty() && !actions::exists(app, &self.action)? {
            return Err(ApiError::bad("Questa azione non è disponibile: collega prima l'account"));
        }
        Ok(scheduler::next_run(&self.cron)?)
    }
}

async fn new_automation(State(app): State<Shared>, Json(a): Json<Automation>) -> ApiResult {
    let next = a.check(&app)?;
    app.db.exec(
        "INSERT INTO automations (title, prompt, cron, enabled, next_run, action, once) VALUES (?, ?, ?, ?, ?, ?, ?)",
        (a.title, a.prompt.trim(), a.cron, a.enabled, next, a.action, a.once),
    )?;
    app.changed(None);
    OK
}

async fn edit_automation(State(app): State<Shared>, Path(id): Path<i64>, Json(a): Json<Automation>) -> ApiResult {
    let next = a.check(&app)?;
    app.db.exec(
        "UPDATE automations SET title = ?, prompt = ?, cron = ?, enabled = ?, next_run = ?, action = ?, once = ? WHERE id = ?",
        (a.title, a.prompt.trim(), a.cron, a.enabled, next, a.action, a.once, id),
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
            "asks": match t.kind {
                tools::Kind::Write => "always",
                tools::Kind::Fetch | tools::Kind::Memory => "sometimes",
                tools::Kind::Read | tools::Kind::Private => "never",
            } })
    });
    Ok(Json(json!({
        "providers": providers,
        "services": services::list(&app)?,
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

async fn save_provider(
    State(app): State<Shared>,
    Path(provider): Path<String>,
    Json(c): Json<Credentials>,
) -> ApiResult {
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

async fn oauth_callback(
    State(app): State<Shared>,
    Path(provider): Path<String>,
    Query(q): Query<Callback>,
) -> Response {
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

/// An http(s) address without the final slash.
pub fn clean_url(text: &str) -> Result<String, ApiError> {
    let text = text.trim().trim_end_matches('/');
    match reqwest::Url::parse(text) {
        Ok(url) if matches!(url.scheme(), "http" | "https") && url.has_host() => Ok(text.to_string()),
        _ => Err(ApiError::bad(format!("«{text}» non è un indirizzo valido: deve iniziare con http:// o https://"))),
    }
}
