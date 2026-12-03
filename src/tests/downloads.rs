//! Downloading models: true totals, stopping, going on from where it was, refusing damaged files.
use super::*;
use axum::{
    body::Body,
    http::HeaderMap,
    routing::{get, post},
};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};

const WEIGHTS: &[u8] = b"GGUF pesi del modello";

async fn pull(body: String) -> Response {
    if body.contains("eterno") {
        let first = "{\"status\":\"pulling a\",\"digest\":\"a\",\"total\":200,\"completed\":50}\n";
        let first = futures_util::stream::once(async move { Ok::<_, std::io::Error>(first) });
        return Body::from_stream(first.chain(futures_util::stream::pending())).into_response();
    }
    [
        "{\"status\":\"pulling manifest\"}",
        "{\"status\":\"pulling a\",\"digest\":\"a\",\"total\":200,\"completed\":200}",
        "{\"status\":\"pulling b\",\"digest\":\"b\",\"total\":10,\"completed\":10}",
        "{\"status\":\"success\"}\n",
    ]
    .join("\n")
    .into_response()
}

async fn weights(headers: HeaderMap) -> Response {
    match headers.get("range") {
        None => WEIGHTS.into_response(),
        Some(range) => {
            let from: usize = range.to_str().unwrap()[6..].trim_end_matches('-').parse().unwrap();
            (StatusCode::PARTIAL_CONTENT, &WEIGHTS[from..]).into_response()
        }
    }
}

pub fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let sha = Sha256::digest(WEIGHTS).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let file = move |name: &str, sha: &str| json!({ "type": "file", "path": name, "size": WEIGHTS.len(), "lfs": { "oid": sha } });
    let tree = json!([file("m-Q4_K_M.gguf", &sha), file("m-Q8_0.gguf", "altro")]);
    let manifest = json!({ "config": { "size": 10 }, "layers": [{ "size": 200 }] });
    let found = json!([
        { "id": "unsloth/m-GGUF", "gated": false, "downloads": 5, "gguf": { "total": 9, "context_length": 4096, "chat_template": "{{ tools }}" } },
        { "id": "x/embed-GGUF", "gguf": { "total": 9 } },
    ]);
    Router::new()
        .route("/ollama/api/version", get(|| async { Json(json!({ "version": "1" })) }))
        .route(
            "/ollama/api/tags",
            get(|| async { Json(json!({ "models": [{ "name": "m:1b", "capabilities": ["tools"] }] })) }),
        )
        .route("/ollama/api/pull", post(pull))
        .route("/registry/v2/library/{name}/manifests/{tag}", get(|| async { Json(manifest) }))
        .route("/hf/api/models", get(|| async { Json(found) }))
        .route("/hf/api/models/unsloth/m-GGUF/tree/main", get(|| async { Json(tree) }))
        .route("/hf/unsloth/m-GGUF/resolve/main/{file}", get(weights))
}

impl Bench {
    async fn download(&self, until: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..500 {
            let state = self.ok(Method::GET, "/api/download", Value::Null).await;
            if until(&state) {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("scaricamento mai arrivato: {}", self.ok(Method::GET, "/api/download", Value::Null).await);
    }
}

#[tokio::test]
async fn ollama_downloads_tell_the_truth_and_stop() {
    let b = Bench::new().await;
    let ask = |model: &str| json!({ "engine": "ollama", "url": format!("{}/ollama", b.fake_url), "model": model });
    b.ok(Method::POST, "/api/library", ask("m:1b")).await;
    let end = b.download(|s| s["running"] == false).await;
    assert_eq!((&end["total"], &end["done"], &end["from"]), (&json!(210), &json!(210), &json!("Libreria di Ollama")));
    assert_eq!((&end["result"]["model"], &end["result"]["tools"]), (&json!("m:1b"), &json!(true)));

    // Ollama says "success", but its list does not have it
    b.ok(Method::POST, "/api/library", ask("fantasma")).await;
    let end = b.download(|s| s["running"] == false).await;
    assert!(end["error"].as_str().unwrap().contains("non compare"), "{end}");

    b.ok(Method::POST, "/api/library", ask("eterno")).await;
    b.download(|s| s["done"] == 50).await;
    assert_eq!(b.call(Method::POST, "/api/library", ask("m:1b")).await.0, 400, "uno alla volta");
    b.ok(Method::DELETE, "/api/download", Value::Null).await;
    let end = b.download(|s| s["running"] == false).await;
    assert_eq!((&end["stopped"], &end["result"]), (&json!(true), &Value::Null));
    b.ok(Method::DELETE, "/api/download", Value::Null).await;
    assert_eq!(b.ok(Method::GET, "/api/download", Value::Null).await, Value::Null);
}

#[tokio::test]
async fn files_from_hugging_face_go_on_and_are_checked() {
    let b = Bench::new().await;
    let found = b.ok(Method::GET, "/api/library?q=m&engine=llama", Value::Null).await;
    assert_eq!(found.as_array().unwrap().len(), 1, "solo modelli che conversano: {found}");
    let versions = b.ok(Method::GET, "/api/library/versions?repo=unsloth/m-GGUF", Value::Null).await;
    assert_eq!(versions[0], json!({ "name": "Q4_K_M", "size": WEIGHTS.len() }));

    let folder = b.dir.join("models/unsloth/m-GGUF");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("m-Q4_K_M.gguf.part"), &WEIGHTS[..7]).unwrap();
    let ask = |quant: &str| json!({ "engine": "llama", "model": "unsloth/m-GGUF", "quant": quant });
    b.ok(Method::POST, "/api/library", ask("Q4_K_M")).await;
    let end = b.download(|s| s["running"] == false).await;
    assert_eq!(end["error"], Value::Null);
    assert_eq!(std::fs::read(folder.join("m-Q4_K_M.gguf")).unwrap(), WEIGHTS);
    let mut chosen = end["result"].clone();
    b.ok(Method::PUT, "/api/model", chosen.clone()).await;
    chosen["model"] = json!("mai scaricato");
    assert_eq!(b.call(Method::PUT, "/api/model", chosen).await.0, 400);

    b.ok(Method::POST, "/api/library", ask("Q8_0")).await;
    let end = b.download(|s| s["running"] == false).await;
    assert!(end["error"].as_str().unwrap().contains("rovinato"), "{end}");
    assert!(!folder.join("m-Q8_0.gguf").exists());

    let gone = json!({ "engine": "llama", "name": "unsloth/m-GGUF:Q4_K_M" });
    b.ok(Method::DELETE, "/api/engine/model", gone).await;
    assert!(!folder.join("m-Q4_K_M.gguf").exists());
    assert_eq!(b.ok(Method::GET, "/api/settings", Value::Null).await["model"], Value::Null);
}
