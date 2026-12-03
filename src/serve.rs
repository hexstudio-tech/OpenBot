//! What is not JSON: the interface, its live updates and the photos.
use crate::{
    api::{ApiError, ApiResult},
    app::{Shared, random_token},
};
use axum::{
    Json,
    body::Bytes,
    extract::{
        Path, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;
use serde_json::json;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

pub async fn security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    // images only from here: an external image in an answer could carry data out in its address
    let policy = "default-src 'self'; img-src 'self' blob: data:; media-src 'self' blob:; object-src 'none'; base-uri 'none'; \
                  form-action 'self'; frame-ancestors 'none'";
    headers.insert("content-security-policy", HeaderValue::from_static(policy));
    headers.insert("x-rustdot", HeaderValue::from_static("1")); // lets a second start recognise the first
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    response
}

#[derive(RustEmbed)]
#[folder = "web/dist"]
struct Web;

pub async fn assets(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return ApiError(StatusCode::NOT_FOUND, "Indirizzo inesistente".into()).into_response();
    }
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(file) = Web::get(path) else {
        let hint = if path == "index.html" {
            "Interfaccia non compilata: esegui «npm run build» in web/ e ricompila"
        } else {
            "Non trovato"
        };
        return (StatusCode::NOT_FOUND, hint).into_response();
    };
    let kind = mime_guess::from_path(path).first_or_octet_stream();
    // names under assets/ contain a hash of their content
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    ([(header::CONTENT_TYPE, kind.as_ref()), (header::CACHE_CONTROL, cache)], file.data).into_response()
}

pub async fn websocket(State(app): State<Shared>, upgrade: WebSocketUpgrade) -> Response {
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

pub async fn upload(State(app): State<Shared>, body: Bytes) -> ApiResult {
    if !body.starts_with(&[0xff, 0xd8, 0xff]) {
        return Err(ApiError::bad("Il file non è una foto JPEG"));
    }
    // the name is the only protection of the public address, so it must be impossible to guess
    let name = format!("{}.jpg", &random_token()[..32]);
    tokio::fs::write(app.media_path(&name)?, &body).await?;
    Ok(Json(json!({ "name": name })))
}

pub async fn media(State(app): State<Shared>, Path(name): Path<String>) -> Result<Response, ApiError> {
    let missing = |_| ApiError(StatusCode::NOT_FOUND, "Foto non trovata".into());
    let bytes = tokio::fs::read(app.media_path(&name)?).await.map_err(missing)?;
    Ok(([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "private, max-age=86400")], bytes)
        .into_response())
}
