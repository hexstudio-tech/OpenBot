//! Services with a key, attached files, the tunnel and the password.
use super::*;

async fn attach(b: &Bench, name: &str, content: &str) -> String {
    let request = b.http.post(format!("{}/api/files?name={name}", b.url)).body(content.to_string());
    request.send().await.unwrap().json::<Value>().await.unwrap()["name"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn files_are_shared_after_approval_and_stay_private() {
    let b = Bench::new().await;
    let gokapi = json!({ "url": format!("{}/gokapi/admin", b.fake_url), "token": "chiave" });
    b.ok(Method::PUT, "/api/services/gokapi", gokapi).await;
    let file = attach(&b, "..%2F..%2FListino%20d%27autunno.txt", "Prezzo segreto 42").await;
    assert!(file.ends_with("-.._.._Listino_d_autunno.txt"), "{file}");
    // unlike photos, files are never public
    assert_ne!(reqwest::get(format!("{}/media/{file}", b.url)).await.unwrap().status(), 200);

    b.script([
        act("web_fetch", json!({ "url": "https://example.invalid/?prezzo=42" })),
        act("gokapi_share", json!({ "file": file, "days": "3" })),
        say("Ecco il link."),
    ]);
    let body = json!({ "text": "Condividi il listino", "attachments": [file] });
    let id = b.ok(Method::POST, "/api/conversations", body).await["id"].as_i64().unwrap();
    let c = b.until(id, "waiting").await;
    assert_eq!(calls(&c)[0]["status"], "pending", "il contenuto di un allegato non deve uscire in un indirizzo");
    assert!(b.fake.bodies("POST /v1/chat")[0].contains("Prezzo segreto 42"));
    b.ok(Method::POST, &format!("/api/calls/{}", calls(&c)[0]["id"]), json!({ "approve": false })).await;
    let c = b.until(id, "waiting").await;
    assert!(calls(&c)[1]["preview"].as_str().unwrap().contains("Listino_d_autunno.txt"));
    assert!(b.fake.bodies("POST /gokapi").is_empty());
    b.ok(Method::POST, &format!("/api/calls/{}", calls(&c)[1]["id"]), json!({ "approve": true })).await;
    let c = b.until(id, "idle").await;
    assert!(calls(&c)[1]["result"].as_str().unwrap().contains("https://file.example/d?id=f2"));
    let sent = b.fake.bodies("POST /gokapi/api/files/add").concat();
    assert!(sent.contains("Prezzo segreto 42") && sent.contains("\"expiryDays\"\r\n\r\n3"), "{sent}");

    let path = b.app.attachment_path(&file).unwrap();
    assert!(path.exists());
    b.ok(Method::DELETE, &format!("/api/conversations/{id}"), json!({})).await;
    assert!(!path.exists());
}

#[tokio::test]
async fn designs_reach_the_plugin_only_with_its_link() {
    let b = Bench::new().await;
    b.ok(Method::PUT, "/api/services/figma", json!({ "token": "t" })).await;
    let accounts = b.ok(Method::GET, "/api/accounts", Value::Null).await;
    let figma = accounts["services"].as_array().unwrap().iter().find(|s| s["id"] == "figma").unwrap().clone();
    assert_eq!(figma["label"], "io@x.it");
    let link = figma["plugin_link"].as_str().unwrap().replace("https://bot.example", &b.url);

    let design = json!({ "type": "frame", "children": [{ "type": "text", "text": "Ciao" }] });
    b.script([
        act("figma_design", json!({ "title": "Prova", "design": { "type": "text", "text": "x" } })),
        act("figma_design", json!({ "title": "Prova", "design": design.to_string() })), // as text, like some models do
        say("Pronto."),
    ]);
    let id = b.ask("Disegna").await;
    let c = b.until(id, "idle").await;
    assert_eq!((&calls(&c)[0]["status"], &calls(&c)[1]["status"]), (&json!("error"), &json!("done")));

    let answer = reqwest::get(&link).await.unwrap();
    assert_eq!(answer.headers()["access-control-allow-origin"], "*");
    let list: Value = answer.json().await.unwrap();
    assert_eq!((list.as_array().unwrap().len(), &list[0]["design"]), (1, &design));
    assert_eq!(reqwest::get(format!("{}/figma/{}", b.url, "0".repeat(64))).await.unwrap().status(), 404);
    b.ok(Method::DELETE, "/api/services/figma", json!({})).await;
    assert_eq!(reqwest::get(&link).await.unwrap().status(), 404);
}

#[cfg(unix)]
#[tokio::test]
async fn cloudflare_login_gives_a_fixed_address_that_comes_back() {
    const CLOUDFLARED: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/../cf.log"
case "$*" in
  "tunnel login")
    echo "Please open the following URL" >&2
    echo "https://dash.cloudflare.com/argotunnel?x=1" >&2
    /bin/sleep 0.2; /bin/mkdir -p "$HOME/.cloudflared"; echo c > "$HOME/.cloudflared/cert.pem" ;;
  "tunnel create"*) echo '{"TunnelID":"abc-1"}' > "$4" ;;
  "tunnel route dns abc-1 bot") echo "INF Added CNAME bot.casa.example which will route to this tunnel" >&2 ;;
  "tunnel route dns"*) echo "An A, AAAA, or CNAME record with that host already exists" >&2; exit 1 ;;
  *run*) echo "INF Registered tunnel connection connIndex=0 ip=1" >&2; /bin/sleep 0.2
    [ -e "$HOME/ok" ] && exec /bin/sleep 60
    echo > "$HOME/ok"; echo "2026 ERR caduto connIndex=0 x" >&2 ;;
esac
"#;
    let b = Bench::new().await;
    let program = crate::system::bin(&b.dir, "cloudflared");
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::write(&program, CLOUDFLARED).unwrap();
    std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    b.app.addr.set(b.url.strip_prefix("http://").unwrap().parse().unwrap()).unwrap();
    let state = || b.ok(Method::GET, "/api/tunnel", Value::Null);

    let fixed = |name: &str| json!({ "mode": "fixed", "name": name });
    assert_eq!(b.call(Method::PUT, "/api/tunnel", fixed("bot")).await.0, 400, "prima serve l'accesso");
    let login = b.ok(Method::POST, "/api/tunnel/login", json!({})).await;
    assert_eq!(login["url"], "https://dash.cloudflare.com/argotunnel?x=1");
    for _ in 0..100 {
        if state().await["logged_in"] == true {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (status, error) = b.call(Method::PUT, "/api/tunnel", fixed("www")).await;
    assert!(status == 400 && error["error"].as_str().unwrap().contains("already exists"), "{error}");
    assert_eq!(b.call(Method::PUT, "/api/tunnel", fixed("bot; rm -rf")).await.0, 400);
    b.ok(Method::PUT, "/api/tunnel", fixed("Bot")).await;
    assert_eq!(state().await["url"], "https://bot.casa.example");

    // it goes online, falls, and comes back by itself
    let mut seen = vec![];
    for _ in 0..250 {
        let online = state().await["online"] == true;
        if seen.last() != Some(&online) {
            seen.push(online);
        }
        if seen.ends_with(&[true, false, true]) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(seen.ends_with(&[true, false, true]), "{seen:?}");
    let log = std::fs::read_to_string(b.dir.join("cf.log")).unwrap();
    assert_eq!(log.matches("tunnel create").count(), 1);

    b.ok(Method::DELETE, "/api/tunnel/login", json!({})).await;
    let after = state().await;
    assert_eq!((&after["mode"], &after["logged_in"], &after["online"]), (&json!("off"), &json!(false), &json!(false)));
    assert!(std::fs::read_to_string(b.dir.join("cf.log")).unwrap().contains("tunnel delete -f abc-1"));
}

#[tokio::test]
async fn a_new_password_signs_out_the_other_devices() {
    let mut b = Bench::new().await;
    let first = b.http.clone();
    let login = b.http.post(format!("{}/api/login", b.url)).json(&json!({ "password": "una password lunga" }));
    let response = login.send().await.unwrap();
    b.login(&response);
    let change = |current: &str| json!({ "current": current, "password": "un'altra ancora più lunga" });
    assert_eq!(b.call(Method::PUT, "/api/password", change("sbagliata")).await.0, 403);
    b.ok(Method::PUT, "/api/password", change("una password lunga")).await;
    b.ok(Method::GET, "/api/settings", Value::Null).await;
    assert_eq!(first.get(format!("{}/api/settings", b.url)).send().await.unwrap().status(), 401);
}

#[tokio::test]
async fn wishes_reach_the_model() {
    let b = Bench::new().await;
    b.ok(Method::PUT, "/api/prefs", json!({ "name": "Ada", "instructions": "Dammi del lei", "theme": "bosco" })).await;
    assert_eq!(b.call(Method::PUT, "/api/prefs", json!([])).await.0, 400);
    b.script([say("Buongiorno.")]);
    let id = b.ask("Ciao").await;
    b.until(id, "idle").await;
    let request = b.fake.bodies("POST /v1/chat").concat();
    assert!(request.contains("Sei Ada,") && request.contains("Dammi del lei"));
}

#[tokio::test]
async fn updates_are_installed_only_when_intact() {
    // the second file is not what was published
    async fn github(headers: axum::http::HeaderMap, uri: axum::http::Uri) -> axum::response::Response {
        if uri.path().ends_with("/file") {
            return "nuovo programma".into_response();
        }
        let url = format!("http://{}/file", headers["host"].to_str().unwrap());
        let good = "sha256:".to_string() + &hex(b"nuovo programma");
        let digest = if uri.path().starts_with("/bad") { "sha256:00" } else { &good };
        let names = ["macos-universal", "windows-x86_64.exe", "linux-x86_64", "linux-aarch64"];
        let assets =
            names.map(|n| json!({ "name": format!("rustdot-{n}"), "digest": digest, "browser_download_url": url }));
        Json(json!({ "tag_name": "v99.0.0", "assets": assets })).into_response()
    }
    let server = listen(Router::new().fallback(github)).await;
    for (path, installed) in [("bad", false), ("good", true)] {
        let dir = std::env::temp_dir().join(format!("rustdot-test-{}", crate::app::random_token()));
        let app = App::open(&dir, Endpoints { github: format!("{server}/{path}"), ..Default::default() }).unwrap();
        let program = crate::system::bin(&dir, "rustdot");
        crate::system::install(&dir).unwrap();
        assert_eq!(crate::system::update_available(&app).await.unwrap().as_deref(), Some("v99.0.0"));
        assert_eq!(crate::system::update(&app).await.is_ok(), installed);
        // opening the old download again must not go back
        crate::system::install(&dir).unwrap();
        assert_eq!(std::fs::read(&program).unwrap() == b"nuovo programma", installed);
        drop(app);
        std::fs::remove_dir_all(dir).ok();
    }
}

#[cfg(target_os = "linux")]
#[test]
fn the_menu_entry_survives_unusual_folders() {
    let entry = crate::system::menu_entry("/home/a b/50%/$x/rustdot".as_ref(), "/home/a b/icon.png".as_ref());
    assert!(entry.contains("\nExec=\"/home/a b/50%%/\\\\$x/rustdot\"\n"), "{entry}");
    assert!(entry.contains("\nIcon=/home/a b/icon.png\n"), "{entry}");
}

fn hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

#[tokio::test]
async fn models_are_downloaded_with_progress() {
    async fn ollama(body: String) -> String {
        if body.contains("ignoto") {
            return "{\"status\":\"pulling manifest\"}\n{\"error\":\"pull model manifest: file does not exist\"}\n"
                .into();
        }
        [
            "{\"status\":\"pulling manifest\"}",
            "{\"total\":200,\"completed\":90}",
            "{\"total\":200,\"completed\":200}",
            "{\"total\":10,\"completed\":1}",
            "{\"status\":\"success\"}\n",
        ]
        .join("\n")
    }
    let url = listen(Router::new().route("/api/pull", axum::routing::post(ollama))).await;
    let (http, mut seen) = (reqwest::Client::new(), Vec::new());
    crate::llm::pull(&http, &url, "qwen3:4b", |p| seen.push(p)).await.unwrap();
    assert_eq!(seen, [45, 100]);
    let error = crate::llm::pull(&http, &url, "ignoto", |_| {}).await.unwrap_err();
    assert!(error.to_string().contains("does not exist"));
}
