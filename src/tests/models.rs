//! Models that run elsewhere, and what needs no model at all.
use super::*;
use aws_lc_rs::{
    rand::SystemRandom,
    rsa::KeySize,
    signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair},
};
use axum::http::HeaderMap;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;

fn sse(events: &[Value]) -> Response {
    let text: String = events.iter().map(|e| format!("event: x\ndata: {e}\n\n")).collect();
    ([("content-type", "text/event-stream")], text).into_response()
}

fn claude(blocks: &[Value], stop: &str) -> Vec<Value> {
    let usage = json!({ "input_tokens": 10, "cache_read_input_tokens": 90, "cache_creation_input_tokens": 0 });
    let mut out = vec![json!({ "type": "message_start", "message": { "usage": usage } })];
    for (index, block) in blocks.iter().enumerate() {
        let mut start = block.clone();
        let delta = match block["type"].as_str().unwrap() {
            "text" => json!({ "type": "text_delta", "text": block["text"] }),
            "thinking" => json!({ "type": "signature_delta", "signature": block["signature"] }),
            _ => json!({ "type": "input_json_delta", "partial_json": block["input"].to_string() }),
        };
        for field in ["text", "signature", "input"].iter().filter(|f| block.get(**f).is_some()) {
            start[*field] = if *field == "input" { json!({}) } else { json!("") };
        }
        out.push(json!({ "type": "content_block_start", "index": index, "content_block": start }));
        out.push(json!({ "type": "content_block_delta", "index": index, "delta": delta }));
    }
    out.push(json!({ "type": "message_delta", "delta": { "stop_reason": stop }, "usage": { "output_tokens": 7 } }));
    out
}

#[derive(Default)]
struct Cloud {
    log: Mutex<Vec<(String, HeaderMap, Value)>>,
    answers: Mutex<VecDeque<(u16, Vec<Value>)>>,
}

async fn cloud(State(cloud): State<Arc<Cloud>>, uri: Uri, headers: HeaderMap, body: Bytes) -> Response {
    let body = serde_json::from_slice(&body).unwrap_or_default();
    cloud.log.lock().unwrap().push((uri.path().to_string(), headers.clone(), body));
    let authorized = headers.get("authorization").is_some_and(|a| a == "Bearer buona")
        || headers.get("x-api-key").is_some_and(|k| k == "buona");
    if !authorized && !uri.path().contains("opencode/v1/models") {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": { "message": "chiave errata" } }))).into_response();
    }
    if uri.path().ends_with("/usage") {
        return Json(json!({})).into_response();
    }
    if uri.path().ends_with("/models") {
        let levels = json!({ "low": { "supported": true }, "supported": true });
        let model = json!({ "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5", "max_input_tokens": 1_000_000, "type": "chat",
            "capabilities": { "effort": levels, "thinking": { "types": { "adaptive": { "supported": true } } }, "tools": { "supported": true } },
            "limit": { "context": 1000 }, "api": { "messages": {} } });
        return Json(json!({ "data": [model] })).into_response();
    }
    let (status, events) = cloud.answers.lock().unwrap().pop_front().expect("risposta non prevista");
    if status != 200 {
        return (StatusCode::from_u16(status).unwrap(), [("retry-after", "0")], Json(events[0].clone()))
            .into_response();
    }
    sse(&events)
}

async fn with_cloud() -> (Bench, Arc<Cloud>) {
    let mut b = Bench::new().await;
    let state = Arc::new(Cloud::default());
    let url = listen(Router::new().fallback(cloud).with_state(state.clone())).await;
    let fake = b.fake_url.clone();
    b.app = App::open(
        &b.dir,
        Endpoints {
            gmail: format!("{fake}/gmail"),
            google_token: format!("{fake}/token"),
            models: url,
            ..Default::default()
        },
    )
    .unwrap();
    b.url = listen(api::router(b.app.clone())).await;
    (b, state)
}

#[tokio::test]
async fn claude_gets_back_its_signed_reasoning_and_reads_from_the_cache() {
    let (b, cloud) = with_cloud().await;
    b.connect_google("r", now() + 3600);
    assert_eq!(b.call(Method::PUT, "/api/cloud/anthropic", json!({ "key": "sbagliata" })).await.0, 400);
    let models = b.ok(Method::PUT, "/api/cloud/anthropic", json!({ "key": "buona" })).await;
    assert_eq!((&models[0]["effort"], &models[0]["thinking"]), (&json!(["low"]), &json!(true)));
    let choice = json!({ "service": "anthropic", "kind": "", "model": "claude-opus-5-5", "context": 100_000, "effort": "low", "thinking": true });
    b.ok(Method::PUT, "/api/model", choice).await;
    let thinking = json!({ "type": "thinking", "thinking": "", "signature": "firma" });
    let call =
        json!({ "type": "tool_use", "id": "toolu_1", "name": "gmail_search", "input": { "query": "is:unread" } });
    let refused = json!({ "error": { "message": "messages.1.content.0: Invalid `signature` in `thinking` block" } });
    cloud.answers.lock().unwrap().extend([
        (529, vec![json!({ "error": { "message": "overloaded" } })]), // busy: tried again
        (200, claude(&[thinking.clone(), call.clone()], "tool_use")),
        (200, claude(&[json!({ "type": "text", "text": "Una email di Marta." })], "end_turn")),
        (400, vec![refused]), // reasoning no longer valid: sent again without
        (200, claude(&[json!({ "type": "text", "text": "Prego." })], "end_turn")),
    ]);
    let id = b.ask("Ho posta non letta?").await;
    let c = b.until(id, "idle").await;
    assert_eq!(c["messages"][2]["content"], "Una email di Marta.");
    assert_eq!(
        (&c["messages"][1]["input"], &c["messages"][1]["cached"], &c["messages"][1]["output"]),
        (&json!(100), &json!(90), &json!(7))
    );
    assert!(c["messages"][1].get("raw").is_none(), "il ragionamento firmato non serve al browser");
    // a new memory must not change what Claude has already read in this conversation
    b.app.db.exec("INSERT INTO memories (text) VALUES ('nuovo ricordo')", []).unwrap();
    b.ok(Method::POST, &format!("/api/conversations/{id}/messages"), json!({ "text": "grazie" })).await;
    b.until(id, "idle").await;

    let log = cloud.log.lock().unwrap();
    let asked: Vec<&Value> = log.iter().filter(|l| l.0 == "/anthropic/messages").map(|l| &l.2).collect();
    assert_eq!(asked.len(), 5);
    assert_eq!(asked[2]["messages"][1]["content"], json!([thinking, call]));
    assert_eq!(asked[2]["messages"][2]["content"][0]["tool_use_id"], "toolu_1");
    assert_eq!(asked[3]["system"], asked[0]["system"]);
    assert_eq!(asked[3]["tools"], asked[0]["tools"]);
    assert_eq!(asked[4]["messages"][1]["content"], json!([call]));
    assert_eq!(
        (&asked[0]["output_config"]["effort"], &asked[0]["thinking"]["type"]),
        (&json!("low"), &json!("adaptive"))
    );
    for field in ["temperature", "tool_choice"] {
        assert!(asked[0].get(field).is_none());
    }
}

#[tokio::test]
async fn opencode_go_speaks_the_dialect_of_each_model() {
    let (b, cloud) = with_cloud().await;
    assert_eq!(b.call(Method::PUT, "/api/cloud/opencode", json!({ "key": "sbagliata" })).await.0, 400);
    let models = b.ok(Method::PUT, "/api/cloud/opencode", json!({ "key": "buona" })).await;
    assert_eq!(models[0]["kind"], "anthropic");
    let choice = json!({ "service": "opencode", "kind": "anthropic", "model": "claude-opus-5-5", "context": 100_000 });
    b.ok(Method::PUT, "/api/model", choice).await;
    cloud.answers.lock().unwrap().push_back((200, claude(&[json!({ "type": "text", "text": "Ciao" })], "end_turn")));
    b.until(b.ask("Ciao").await, "idle").await;
    let (path, headers, body) = cloud.log.lock().unwrap().last().unwrap().clone();
    assert_eq!(path, "/opencode/anthropic/v1/messages");
    assert!(headers["x-opencode-session"].to_str().unwrap().starts_with("rustdot-"));
    assert!(headers["user-agent"].to_str().unwrap().starts_with("rustdot/"));
    assert!(body.get("fallbacks").is_none());
    b.ok(Method::DELETE, "/api/cloud/opencode", json!({})).await;
    assert_eq!(b.ok(Method::GET, "/api/conversations", Value::Null).await["ready"], false);
}

type Seen = Arc<Mutex<Vec<String>>>;

/// Plays OpenAI: the sign-in, the plan's models and one answer.
async fn openai(
    State((key, seen)): State<(Arc<RsaKeyPair>, Seen)>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let body = String::from_utf8_lossy(&body).into_owned();
    seen.lock().unwrap().push(format!("{} {body}", uri.path()));
    let grant = |nonce: &str, access: &str, refresh: &str| {
        let part = |v: Value| B64.encode(v.to_string());
        let claims = json!({ "iss": "https://auth.openai.com", "aud": "oaiapp_1", "sub": "u1", "email": "io@x.it", "exp": now() + 600, "nonce": nonce });
        let text = format!("{}.{}", part(json!({ "alg": "RS256", "kid": "k" })), part(claims));
        let mut signature = vec![0; key.public_modulus_len()];
        key.sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), text.as_bytes(), &mut signature).unwrap();
        json!({ "access_token": access, "refresh_token": refresh, "expires_in": 3600,
            "scope": "openid chatgpt.tokens.use.direct", "id_token": format!("{text}.{}", B64.encode(signature)) })
    };
    let reply = match uri.path() {
        "/.well-known/jwks.json" => {
            // a fixed layout: header, 256 bytes of modulus after a zero, exponent 65537
            let der = key.public_key().as_ref();
            let (n, e) = (&der[9..265], &der[der.len() - 3..]);
            json!({ "keys": [{ "kty": "RSA", "kid": "k", "n": B64.encode(n), "e": B64.encode(e) }] })
        }
        "/api/accounts/oauth/token" if body.contains("refresh_token=r2") || body.contains("code=rifiuta") => {
            return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_grant", "error_description": "finito" })))
                .into_response();
        }
        "/api/accounts/oauth/token" if body.contains("grant_type=refresh_token") => grant("", "due", "r2"),
        "/api/accounts/oauth/token" => {
            grant(body.split("code=").nth(1).unwrap().split('&').next().unwrap(), "uno", "r1")
        }
        "/chatgpt/models" => json!({ "models": [
            { "slug": "gpt-6.2-sol", "display_name": "GPT-6.2 Sol", "visibility": "list" }, { "slug": "x", "visibility": "hide" }] }),
        "/chatgpt/responses" if headers["authorization"] == "Bearer uno" => {
            let call = json!({ "type": "function_call", "id": "fc_1", "status": "completed", "call_id": "call_9", "namespace": "rustdot",
                "name": "remember", "arguments": "{\"text\":\"ama il tè\"}" });
            let reasoning = json!({ "type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "segreto" });
            return sse(&[
                json!({ "type": "response.output_item.done", "item": reasoning }),
                json!({ "type": "response.output_item.done", "item": call }),
                json!({ "type": "response.completed", "response": { "usage": { "input_tokens": 50, "output_tokens": 5, "input_tokens_details": { "cached_tokens": 40 } } } }),
            ]);
        }
        "/chatgpt/responses" => {
            return sse(&[
                json!({ "type": "response.failed", "response": { "error": { "code": "subscription_sharing_usage_limit_exceeded", "message": "limit" } } }),
            ]);
        }
        _ => json!({}),
    };
    Json(reply).into_response()
}

#[tokio::test]
async fn a_chatgpt_plan_is_connected_used_and_renewed() {
    let mut b = Bench::new().await;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let key = Arc::new(RsaKeyPair::generate(KeySize::Rsa2048).unwrap());
    let url = listen(Router::new().fallback(openai).with_state((key, seen.clone()))).await;
    b.app = App::open(&b.dir, Endpoints { openai_auth: url.clone(), models: url, ..Default::default() }).unwrap();
    b.app.addr.set(([127, 0, 0, 1], 7777).into()).unwrap();
    b.url = listen(api::router(b.app.clone())).await;

    let start = async || {
        let url = b.ok(Method::POST, "/api/chatgpt/login", json!({})).await["url"].clone();
        let url = reqwest::Url::parse(url.as_str().unwrap()).unwrap();
        url.query_pairs().into_owned().collect::<std::collections::HashMap<String, String>>()
    };
    let first = start().await;
    assert_eq!(
        (&*first["client_id"], &*first["redirect_uri"]),
        ("dynamic_agent_client", "http://127.0.0.1:7777/auth/callback")
    );
    let back = |state: &str, nonce: &str| format!("/auth/callback?code={nonce}&state={state}&client_id=oaiapp_1");
    let page = async |path: String| reqwest::get(format!("{}{path}", b.url)).await.unwrap().text().await.unwrap();
    assert!(page(back("inventato", &first["nonce"])).await.contains("non riuscito"));
    // refused: the next attempt uses the name just received, and if that does not help a new one
    assert!(page(back(&first["state"], "rifiuta")).await.contains("finestra anonima"));
    let again = start().await;
    assert_eq!((&*again["client_id"], again.get("agent_name_hint")), ("oaiapp_1", None));
    assert!(page(back(&again["state"], "rifiuta")).await.contains("non riuscito"));
    // signed by OpenAI, but for another attempt
    let wrong = start().await;
    assert_eq!(&*wrong["client_id"], "dynamic_agent_client");
    assert!(page(back(&wrong["state"], "altro")).await.contains("non è valida"));
    let second = start().await;
    assert!(page(back(&second["state"], &second["nonce"])).await.contains("è collegato"));
    assert!(page(back(&second["state"], &second["nonce"])).await.contains("scaduta"), "vale una volta sola");
    let third = start().await;
    assert_eq!((&*third["client_id"], third.get("agent_name_hint")), ("oaiapp_1", None));
    // from a phone the owner pastes the address of the last page
    let pasted = format!("http://127.0.0.1:7777{}", back(&third["state"], &third["nonce"]));
    b.ok(Method::PUT, "/api/chatgpt/login", json!({ "url": pasted })).await;

    let models = b.ok(Method::GET, "/api/cloud/chatgpt", Value::Null).await;
    assert_eq!((models.as_array().unwrap().len(), &models[0]["label"]), (1, &json!("GPT-6.2 Sol")));
    b.ok(
        Method::PUT,
        "/api/model",
        json!({ "service": "chatgpt", "kind": "", "model": "gpt-6.2-sol", "context": 100_000 }),
    )
    .await;
    let id = b.ask("Ricorda che amo il tè").await;
    for _ in 0..100 {
        if b.app.db.row("SELECT 1 FROM memories", []).unwrap().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    b.ok(Method::POST, &format!("/api/conversations/{id}/stop"), json!({})).await;
    b.until(id, "idle").await;

    // the second request is made with the renewed access, and finds the plan exhausted
    let sealed = b.app.db.setting("chatgpt").unwrap().unwrap();
    let mut account: Value = serde_json::from_str(&b.app.db.decrypt(&sealed).unwrap()).unwrap();
    account["expires_at"] = json!(now());
    b.app.db.set_setting("chatgpt", &b.app.db.encrypt(&account.to_string()).unwrap()).unwrap();
    b.ok(Method::POST, &format!("/api/conversations/{id}/messages"), json!({ "text": "E ora?" })).await;
    let c = b.until(id, "error").await;
    assert!(c["error"].as_str().unwrap().contains("chatgpt.com/settings/usage"), "{}", c["error"]);
    let sent = seen
        .lock()
        .unwrap()
        .iter()
        .filter_map(|l| Some(l.strip_prefix("/chatgpt/responses ")?.to_string()))
        .collect::<Vec<_>>();
    let last: Value = serde_json::from_str(sent.last().unwrap()).unwrap();
    assert_eq!(
        (&last["store"], &last["stream"], &last["tools"][0]["type"]),
        (&json!(false), &json!(true), &json!("namespace"))
    );
    for field in ["max_output_tokens", "temperature", "truncation", "user", "metadata", "previous_response_id"] {
        assert!(last.get(field).is_none(), "{field} non è ammesso");
    }
    let input = last["input"].as_array().unwrap();
    assert!(input.contains(&json!({ "type": "reasoning", "summary": [], "encrypted_content": "segreto" })));
    assert!(input.iter().any(|i| i["type"] == "function_call_output" && i["call_id"] == "call_9"));
    assert!(input.iter().all(|i| i["role"] != "system"));

    // the renewal token has been used up: only a new sign-in helps
    let sealed = b.app.db.setting("chatgpt").unwrap().unwrap();
    let mut account: Value = serde_json::from_str(&b.app.db.decrypt(&sealed).unwrap()).unwrap();
    account["expires_at"] = json!(now());
    b.app.db.set_setting("chatgpt", &b.app.db.encrypt(&account.to_string()).unwrap()).unwrap();
    assert_eq!(b.call(Method::GET, "/api/cloud/chatgpt", Value::Null).await.0, 400);
    let find =
        |list: Value| list.as_array().unwrap().iter().find(|s| s["id"] == "chatgpt").unwrap()["connected"].clone();
    assert_eq!(find(b.ok(Method::GET, "/api/cloud", Value::Null).await), false);
}

#[tokio::test]
async fn buttons_read_accounts_without_a_model() {
    let b = Bench::new().await;
    assert_eq!(b.ok(Method::GET, "/api/actions", Value::Null).await, json!([]));
    b.connect_google("r", now() + 3600);
    b.app.db.exec("DELETE FROM settings WHERE key = 'model'", []).unwrap(); // not even one is needed
    let id = b.ok(Method::POST, "/api/actions/posta", json!({})).await["id"].as_i64().unwrap();
    let c = b.until(id, "idle").await;
    assert!(calls(&c)[0]["result"].as_str().unwrap().contains("Oggetto: Riunione"));
    let press = format!("/api/conversations/{id}/press");
    b.ok(Method::POST, &press, json!({ "name": "gmail_read", "args": { "id": "m1" } })).await;
    b.until(id, "idle").await;
    b.ok(Method::POST, &press, json!({ "name": "gmail_organize", "args": { "ids": ["m1"], "action": "mark_read" } }))
        .await;
    let c = b.until(id, "idle").await;
    assert_eq!(calls(&c).iter().filter(|c| c["status"] == "done").count(), 3);
    let send = json!({ "name": "gmail_send", "args": { "to": "a@b.it", "subject": "x", "body": "y" } });
    assert_eq!(b.call(Method::POST, &press, send).await.0, 400, "inviare passa sempre dalla conferma");
    assert!(b.fake.bodies("POST /v1/chat").is_empty());

    // then a question about it finds the results, and only the tools that matter
    let model = json!({ "kind": "openai", "url": b.fake_url, "model": "finto", "context": 8192 });
    b.ok(Method::PUT, "/api/model", model).await;
    b.script([act("enable_tools", json!({ "group": "YouTube" })), say("Marta chiede una riunione.")]);
    b.ok(Method::POST, &format!("/api/conversations/{id}/messages"), json!({ "text": "Riassumi" })).await;
    b.until(id, "idle").await;
    let sent: Vec<Value> = b.fake.bodies("POST /v1/chat").iter().map(|b| serde_json::from_str(b).unwrap()).collect();
    let names = |body: &Value| -> Vec<String> {
        body["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap().to_string()).collect()
    };
    assert!(sent[0]["messages"].to_string().contains("Oggetto: Riunione"));
    assert!(names(&sent[0]).contains(&"gmail_send".into()) && !names(&sent[0]).contains(&"youtube_channel".into()));
    assert!(names(&sent[1]).starts_with(&names(&sent[0])) && names(&sent[1]).contains(&"youtube_channel".into()));

    // an automation with nothing to report costs nothing; with something, one request
    let automation =
        json!({ "title": "Posta", "prompt": "Riassumi", "cron": "0 8 * * *", "enabled": true, "action": "posta" });
    b.ok(Method::POST, "/api/automations", automation).await;
    b.script([say("Una sola email.")]);
    let id = b.ok(Method::POST, "/api/automations/1/run", json!({})).await["id"].as_i64().unwrap();
    let c = b.until(id, "idle").await;
    assert_eq!(c["messages"][2]["content"], "Una sola email.");
    let before = b.fake.bodies("POST /v1/chat").len();
    b.fake.empty.store(true, std::sync::atomic::Ordering::Relaxed);
    let id = b.ok(Method::POST, "/api/automations/1/run", json!({})).await["id"].as_i64().unwrap();
    let c = b.until(id, "idle").await;
    assert_eq!(
        (calls(&c)[0]["result"].as_str().unwrap(), b.fake.bodies("POST /v1/chat").len()),
        ("Nessuna email trovata.", before)
    );

    // the empty ones do not pile up, and one that cannot start says why
    let again = b.ok(Method::POST, "/api/automations/1/run", json!({})).await["id"].as_i64().unwrap();
    b.until(again, "idle").await;
    let kept = b.app.db.rows("SELECT id FROM conversations WHERE automation_id = 1", []).unwrap();
    assert_eq!(kept.len(), 2, "quella con un'email e l'ultima vuota");
    b.app.db.exec("DELETE FROM accounts", []).unwrap();
    for _ in 0..2 {
        b.app.db.exec("UPDATE automations SET next_run = 1", []).unwrap();
        crate::scheduler::start_due(&b.app).unwrap();
    }
    let failed = b.app.db.rows("SELECT error FROM conversations WHERE status = 'error'", []).unwrap();
    assert!(failed.len() == 1 && failed[0]["error"].as_str().unwrap().contains("collega l'account"), "{failed:?}");
}

#[tokio::test]
async fn a_model_learns_what_the_owner_changed() {
    let (b, cloud) = with_cloud().await;
    b.connect_google("r", now() + 3600);
    b.ok(Method::PUT, "/api/cloud/anthropic", json!({ "key": "buona" })).await;
    let choice =
        json!({ "service": "anthropic", "kind": "", "model": "claude-opus-5-5", "context": 100_000, "thinking": true });
    b.ok(Method::PUT, "/api/model", choice).await;
    let args = json!({ "to": "a@b.it", "subject": "x", "body": "bozza" });
    let call = json!({ "type": "tool_use", "id": "t", "name": "gmail_send", "input": args });
    cloud.answers.lock().unwrap().push_back((200, claude(&[call], "tool_use")));
    cloud.answers.lock().unwrap().push_back((200, claude(&[json!({ "type": "text", "text": "Ok" })], "end_turn")));
    let id = b.ask("Scrivi ad a@b.it").await;
    let c = b.until(id, "waiting").await;
    let answer = json!({ "approve": true, "args": { "body": "testo mio" } });
    b.ok(Method::POST, &format!("/api/calls/{}", calls(&c)[0]["id"]), answer).await;
    b.until(id, "idle").await;
    let (_, _, body) = cloud.log.lock().unwrap().last().unwrap().clone();
    assert!(body["messages"][2]["content"][0]["content"].as_str().unwrap().contains("testo mio"), "{body}");
}

#[tokio::test]
async fn a_repeated_error_is_not_tried_for_ever() {
    let b = Bench::new().await;
    let wrong = || act("web_fetch", json!({ "url": "ftp://example.com" }));
    b.script([wrong(), wrong(), say("Non riesco.")]);
    let id = b.ask("Apri ftp://example.com").await;
    let c = b.until(id, "idle").await;
    let results: Vec<_> = calls(&c).iter().map(|c| c["result"].as_str().unwrap().to_string()).collect();
    assert!(!results[0].contains("non riprovare") && results[1].contains("non riprovare"), "{results:?}");
}
