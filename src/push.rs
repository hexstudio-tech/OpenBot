//! Web Push without content: the services of Google, Apple and Mozilla only learn that something
//! happened. The service worker (web/public/sw.js) then reads from this server what to show.
use crate::{
    api::{ApiError, ApiResult},
    app::{App, Shared, now},
    auth, tools,
};
use anyhow::{Context, Result, anyhow, bail};
use aws_lc_rs::{
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

/// Push services want to know who to contact about a server. This is the program, never its owner.
const CONTACT: &str = env!("CARGO_PKG_REPOSITORY");
const KEEP: u32 = 7 * 86_400;

/// Identifies this server to the push services. Created the first time it is needed.
fn signing_key(app: &App) -> Result<EcdsaKeyPair> {
    if app.db.setting("push_key")?.is_none() {
        let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())?;
        // of two simultaneous requests only one can win
        let sealed = app.db.encrypt(&B64.encode(key))?;
        app.db.exec("INSERT OR IGNORE INTO settings VALUES ('push_key', ?)", [sealed])?;
    }
    let sealed = app.db.setting("push_key")?.context("chiave delle notifiche mancante")?;
    let key = B64.decode(app.db.decrypt(&sealed)?)?;
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &key).map_err(|e| anyhow!("{e}"))
}

/// The proof of identity for one push service. Apple refuses servers that renew it too often.
fn authorization(app: &App, endpoint: &Url) -> Result<String> {
    let service = endpoint.origin().ascii_serialization();
    let mut cache = app.push_tokens.lock().unwrap();
    if let Some((header, expires)) = cache.get(&service)
        && *expires > now() + 3600
    {
        return Ok(header.clone());
    }
    let key = signing_key(app)?;
    let expires = now() + 12 * 3600;
    let claims = json!({ "aud": service, "exp": expires, "sub": CONTACT });
    let text = format!("{}.{}", B64.encode(r#"{"typ":"JWT","alg":"ES256"}"#), B64.encode(claims.to_string()));
    let signature = key.sign(&SystemRandom::new(), text.as_bytes())?;
    let header = format!("vapid t={text}.{}, k={}", B64.encode(signature), B64.encode(key.public_key()));
    cache.insert(service, (header.clone(), expires));
    Ok(header)
}

/// False when the device no longer wants notifications.
async fn deliver(app: &App, endpoint: &str) -> Result<bool> {
    let url = Url::parse(endpoint)?;
    let request = app.http.post(url.clone()).header("authorization", authorization(app, &url)?);
    // the topic makes a newer notice replace one still to be delivered
    let request = request.header("ttl", KEEP).header("urgency", "high").header("topic", "conferma");
    let response = request.header("content-length", 0).timeout(Duration::from_secs(20)).send().await;
    let response = response.map_err(reqwest::Error::without_url)?; // the address is a secret of the device
    match response.status() {
        status if status.is_success() => Ok(true),
        StatusCode::NOT_FOUND | StatusCode::GONE => Ok(false),
        status => bail!("{status} {}", tools::clip(&response.text().await.unwrap_or_default(), 300)),
    }
}

/// Tells every device that the owner is needed.
pub async fn notify(app: Shared) {
    let devices = app.db.rows("SELECT endpoint FROM push_devices", []).unwrap_or_else(|error| {
        eprintln!("notifiche non inviate: {error:#}");
        vec![]
    });
    let endpoints = devices.iter().filter_map(|d| d["endpoint"].as_str());
    futures_util::future::join_all(endpoints.map(|endpoint| reach(&app, endpoint))).await;
}

async fn reach(app: &App, endpoint: &str) {
    for wait in [0, 5, 60] {
        tokio::time::sleep(Duration::from_secs(wait)).await;
        match deliver(app, endpoint).await {
            Ok(true) => return,
            Ok(false) => {
                app.db.exec("DELETE FROM push_devices WHERE endpoint = ?", [endpoint]).ok(); // retried next time
                return;
            }
            Err(error) => eprintln!("notifica non inviata: {error:#}"),
        }
    }
}

pub async fn key(State(app): State<Shared>) -> ApiResult {
    Ok(Json(json!({ "key": B64.encode(signing_key(&app)?.public_key()) })))
}

#[derive(Deserialize)]
pub struct Device {
    endpoint: String,
    /// Sends a first notification, to find out now whether they arrive.
    #[serde(default)]
    welcome: bool,
}

pub async fn subscribe(State(app): State<Shared>, headers: HeaderMap, Json(device): Json<Device>) -> ApiResult {
    if !Url::parse(&device.endpoint).is_ok_and(|url| url.scheme() == "https") {
        return Err(ApiError::bad("Il browser ha dato un indirizzo per le notifiche non valido"));
    }
    if device.welcome && !deliver(&app, &device.endpoint).await.context("il servizio di notifiche ha rifiutato")? {
        return Err(ApiError::bad("Il servizio di notifiche non riconosce questo dispositivo. Riprova."));
    }
    app.db.exec(
        "INSERT INTO push_devices VALUES (?, ?) ON CONFLICT DO UPDATE SET session = excluded.session",
        (device.endpoint, auth::session_hash(&headers)),
    )?;
    Ok(Json(Value::Null))
}

pub async fn unsubscribe(State(app): State<Shared>, Json(device): Json<Device>) -> ApiResult {
    app.db.exec("DELETE FROM push_devices WHERE endpoint = ?", [device.endpoint])?;
    Ok(Json(Value::Null))
}
