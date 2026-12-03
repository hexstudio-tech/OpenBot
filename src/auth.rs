//! One owner, one password. The server normally listens only on this machine and Cloudflare is the
//! only way in, so nothing here assumes a friendly network.
use crate::{
    api::{ApiError, ApiResult},
    app::{App, Shared, now, random_token},
};
use anyhow::{Result, anyhow};
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    Json,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

const SESSION: i64 = 30 * 86_400;
const MAX_FAILURES: u32 = 8;
const LOCKOUT: Duration = Duration::from_secs(900);
pub const MIN_PASSWORD: usize = 10;

fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// What identifies the device's session in the database.
pub fn session_hash(headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok());
    cookies.flat_map(|c| c.split(';')).find_map(|c| c.trim().strip_prefix("rustdot=")).map(digest)
}

fn logged_in(app: &App, headers: &HeaderMap) -> bool {
    let Some(session) = session_hash(headers) else { return false };
    let found = app.db.row("SELECT 1 FROM sessions WHERE token_hash = ? AND expires_at > ?", (session, now()));
    matches!(found, Ok(Some(_)))
}

/// Guards every private route.
pub async fn require(State(app): State<Shared>, request: Request, next: Next) -> Response {
    if !logged_in(&app, request.headers()) {
        return ApiError(StatusCode::UNAUTHORIZED, "Accedi per continuare".into()).into_response();
    }
    next.run(request).await
}

/// Refuses requests started by other sites, WebSocket included.
pub async fn same_origin(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let get = |name| headers.get(name).and_then(|v: &HeaderValue| v.to_str().ok());
    let foreign = match (get(header::ORIGIN), get(header::HOST)) {
        (Some(origin), host) => origin.split_once("://").map(|(_, h)| h) != host,
        (None, _) => false,
    };
    let reads = matches!(*request.method(), Method::GET | Method::HEAD) && !headers.contains_key(header::UPGRADE);
    if foreign && !reads {
        return ApiError(StatusCode::FORBIDDEN, "Richiesta da un altro sito".into()).into_response();
    }
    next.run(request).await
}

pub async fn state(State(app): State<Shared>, headers: HeaderMap) -> ApiResult {
    Ok(Json(json!({
        "setup_needed": app.db.setting("password")?.is_none(),
        "authenticated": logged_in(&app, &headers),
    })))
}

/// Code printed in the terminal: proves that who configures the server also controls it.
pub fn setup_code(app: &App) -> Result<Option<String>> {
    if app.db.setting("password")?.is_some() {
        return Ok(None);
    }
    let code = match app.db.setting("setup_code")? {
        Some(code) => code,
        None => random_token()[..20].to_string(),
    };
    app.db.set_setting("setup_code", &code)?;
    Ok(Some(code))
}

/// For `rustdot reset-password`: also signs out every device.
pub fn reset(app: &App) -> Result<()> {
    app.db.exec("DELETE FROM settings WHERE key IN ('password', 'setup_code')", [])?;
    app.db.exec("DELETE FROM sessions", [])?;
    app.db.exec("DELETE FROM push_devices", [])?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Setup {
    code: String,
    password: String,
    public_url: String,
}

pub async fn setup(
    State(app): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Setup>,
) -> Result<Response, ApiError> {
    check_attempts(&app, &headers)?;
    let expected = setup_code(&app)?.ok_or(ApiError(StatusCode::CONFLICT, "RustDot è già configurato".into()))?;
    if digest(&body.code) != digest(&expected) {
        record_failure(&app, &headers);
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Il codice non è quello di questo RustDot: riaprilo dal menù delle app del computer, la pagina avrà già quello giusto".into(),
        ));
    }
    let url = crate::api::clean_url(&body.public_url)?;
    let hash = hash_password(body.password).await?;
    // of two simultaneous setups only one can win
    if app.db.exec("INSERT OR IGNORE INTO settings VALUES ('password', ?)", [hash])? == 0 {
        return Err(ApiError(StatusCode::CONFLICT, "RustDot è già configurato".into()));
    }
    app.db.set_setting("public_url", &url)?;
    app.db.exec("DELETE FROM settings WHERE key = 'setup_code'", [])?;
    open_session(&app, &headers)
}

#[derive(Deserialize)]
pub struct Login {
    password: String,
}

pub async fn login(
    State(app): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Login>,
) -> Result<Response, ApiError> {
    check_password(&app, &headers, body.password).await?;
    open_session(&app, &headers)
}

#[derive(Deserialize)]
pub struct NewPassword {
    current: String,
    password: String,
}

/// Also signs out every other device.
pub async fn change_password(
    State(app): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<NewPassword>,
) -> ApiResult {
    check_password(&app, &headers, body.current).await?;
    let hash = hash_password(body.password).await?;
    app.db.set_setting("password", &hash)?;
    let session = session_hash(&headers);
    app.db.exec("DELETE FROM sessions WHERE token_hash IS NOT ?", [&session])?;
    app.db.exec("DELETE FROM push_devices WHERE session IS NOT ?", [&session])?;
    Ok(Json(Value::Null))
}

async fn hash_password(password: String) -> Result<String, ApiError> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(ApiError::bad(format!("La password deve avere almeno {MIN_PASSWORD} caratteri")));
    }
    let hash = tokio::task::spawn_blocking(move || {
        Argon2::default().hash_password(password.as_bytes()).map(|h| h.to_string())
    });
    Ok(hash.await?.map_err(|e| anyhow!("{e}"))?)
}

async fn check_password(app: &App, headers: &HeaderMap, password: String) -> Result<(), ApiError> {
    check_attempts(app, headers)?;
    let Some(hash) = app.db.setting("password")? else {
        return Err(ApiError(StatusCode::CONFLICT, "Configura prima RustDot".into()));
    };
    // counted before the slow check, so parallel attempts cannot slip through
    record_failure(app, headers);
    let valid = tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
    });
    if !valid.await? {
        return Err(ApiError(StatusCode::FORBIDDEN, "Password errata".into()));
    }
    app.failures.lock().unwrap().remove(&address(app, headers));
    Ok(())
}

pub async fn logout(State(app): State<Shared>, headers: HeaderMap) -> Result<Response, ApiError> {
    if let Some(session) = session_hash(&headers) {
        app.db.exec("DELETE FROM push_devices WHERE session = ?", [&session])?;
        app.db.exec("DELETE FROM sessions WHERE token_hash = ?", [session])?;
    }
    Ok(([(header::SET_COOKIE, "rustdot=; Path=/; Max-Age=0")], Json(Value::Null)).into_response())
}

fn open_session(app: &App, headers: &HeaderMap) -> Result<Response, ApiError> {
    let token = random_token();
    app.db.exec("DELETE FROM sessions WHERE expires_at <= ?", [now()])?;
    app.db.exec("INSERT INTO sessions VALUES (?, ?)", (digest(&token), now() + SESSION))?;
    let https = headers.get("x-forwarded-proto").is_some_and(|p| p == "https");
    let secure = if https { "; Secure" } else { "" };
    let cookie = format!("rustdot={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION}{secure}");
    Ok(([(header::SET_COOKIE, cookie)], Json(Value::Null)).into_response())
}

/// Who runs the tunnel writes the visitor's address, over anything the visitor wrote there. Without it the
/// request comes from this machine.
fn address(app: &App, headers: &HeaderMap) -> String {
    let tailscale = app.db.setting("tunnel").is_ok_and(|mode| mode.as_deref() == Some("tailscale"));
    let header = if tailscale { "x-forwarded-for" } else { "cf-connecting-ip" };
    headers.get(header).and_then(|v| v.to_str().ok()).unwrap_or("local").to_string()
}

fn check_attempts(app: &App, headers: &HeaderMap) -> Result<(), ApiError> {
    let mut failures = app.failures.lock().unwrap();
    failures.retain(|_, (_, since)| since.elapsed() < LOCKOUT);
    match failures.get(&address(app, headers)) {
        Some((count, _)) if *count >= MAX_FAILURES => {
            Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Troppi tentativi: riprova tra 15 minuti".into()))
        }
        _ => Ok(()),
    }
}

fn record_failure(app: &App, headers: &HeaderMap) {
    app.failures.lock().unwrap().entry(address(app, headers)).or_insert((0, Instant::now())).0 += 1;
}
