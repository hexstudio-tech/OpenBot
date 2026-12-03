//! Reaching OpenBot without a domain, and computers that sleep.
use super::*;

#[cfg(target_os = "linux")]
#[tokio::test]
async fn tailscale_gives_a_fixed_address_without_a_domain() {
    const DAEMON: &str = "#!/bin/sh\nfor last; do :; done\necho > \"$last\"; exec sleep 60\n";
    // the same words that the real program prints, in the same places
    const CLIENT: &str = r#"#!/bin/sh
d="$(dirname "$2")"; shift 2; echo "$*" >> "$d/../ts.log"
case "$*" in
  "status --json") [ -e "$d/in" ] && echo '{"BackendState":"Running","Self":{"DNSName":"openbot.gatto.ts.net.","Online":true}}' ||
    { echo '{"BackendState":"NeedsLogin","Self":{"DNSName":""}}'; exit 1; } ;;
  "up --hostname=openbot") printf '\nTo authenticate, visit:\n\n\thttps://login.tailscale.com/a/1\n\n' >&2
    while [ ! -e "$d/in" ]; do sleep 0.05; done ;;
  "funnel status --json") cat "$d/funnel" 2>/dev/null || echo '{"TCP":{"443":{"HTTPS":true}},"Web":{"x:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:1"}}}}}' ;;
  "funnel --bg --yes --https=8443 "*) printf '\nFunnel is not enabled on your tailnet.\nTo enable, visit:\n\n         https://login.tailscale.com/f/funnel?node=1\n\n'
    while [ ! -e "$d/yes" ]; do sleep 0.05; done
    echo "{\"TCP\":{\"8443\":{\"HTTPS\":true}},\"Web\":{\"x:8443\":{\"Handlers\":{\"/\":{\"Proxy\":\"$5\"}}}}}" > "$d/funnel" ;;
esac
"#;
    let b = Bench::new().await;
    for (name, text) in [("tailscaled", DAEMON), ("tailscale", CLIENT)] {
        let program = crate::system::bin(&b.dir, name);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, text).unwrap();
        std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    b.app.addr.set(b.url.strip_prefix("http://").unwrap().parse().unwrap()).unwrap();
    let until = async |field: &str, value: Value| {
        for _ in 0..250 {
            let state = b.ok(Method::GET, "/api/tunnel", Value::Null).await;
            if state[field] == value {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("{field}: {}", b.ok(Method::GET, "/api/tunnel", Value::Null).await);
    };
    b.ok(Method::PUT, "/api/tunnel", json!({ "mode": "tailscale" })).await;
    until("login_url", json!("https://login.tailscale.com/a/1")).await;
    std::fs::write(b.dir.join("tailscale/in"), "").unwrap();
    until("login_url", json!("https://login.tailscale.com/f/funnel?node=1")).await;
    std::fs::write(b.dir.join("tailscale/yes"), "").unwrap();
    let state = until("online", json!(true)).await;
    assert_eq!(state["url"], "https://openbot.gatto.ts.net:8443", "la porta 443 era già usata per altro");
    assert_eq!(state["login_url"], "");

    // Tailscale says who is calling; whoever calls can write the other header
    let stranger = reqwest::Client::new();
    let mut seen = Vec::new();
    for i in 0..9 {
        let guess = stranger.post(format!("{}/api/login", b.url)).header("cf-connecting-ip", format!("1.1.1.{i}"));
        let guess = guess.header("x-forwarded-for", "6.6.6.6").json(&json!({ "password": "sbagliata" }));
        seen.push(guess.send().await.unwrap().status().as_u16());
    }
    assert_eq!((seen[7], seen[8]), (403, 429));

    b.ok(Method::DELETE, "/api/tunnel/tailscale", json!({})).await;
    until("mode", json!("off")).await;
    assert!(!b.dir.join("tailscale").exists());
    assert!(std::fs::read_to_string(b.dir.join("ts.log")).unwrap().ends_with("logout\n"));
}

#[tokio::test]
async fn a_sleeping_computer_is_woken_before_giving_up() {
    let b = Bench::new().await;
    // an address where nobody listens yet
    let place = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap();
    let model = |mac: &str| json!({ "kind": "openai", "url": format!("http://{place}"), "model": "finto", "context": 8192, "mac": mac });
    assert_eq!(b.call(Method::PUT, "/api/model", model("ciao")).await.0, 400);
    b.ok(Method::PUT, "/api/model", model("02:00:00:00:00:01")).await;
    b.script([say("Eccomi.")]);
    let id = b.ask("Ci sei?").await;
    for _ in 0..100 {
        let c = b.ok(Method::GET, &format!("/api/conversations/{id}"), Value::Null).await;
        if c["note"] == "Sveglio il computer del modello…" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let listener = tokio::net::TcpListener::bind(place).await.unwrap();
    tokio::spawn(axum::serve(listener, Router::new().fallback(fake).with_state(b.fake.clone())).into_future());
    let c = b.until(id, "idle").await;
    assert_eq!(c["messages"][1]["content"], "Eccomi.");
}
