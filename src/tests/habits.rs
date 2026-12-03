//! Skills and automations: methods that travel with a request, jobs written by talking.
use super::*;

fn sent(b: &Bench) -> Value {
    serde_json::from_str(b.fake.bodies("POST /v1/chat").last().unwrap()).unwrap()
}

#[tokio::test]
async fn automations_are_written_tried_and_changed_by_talking() {
    let b = Bench::new().await;
    let tomorrow = (chrono::Local::now() + chrono::Duration::days(1)).format("%Y-%m-%d").to_string();
    let reminder = json!({ "title": "Dentista", "prompt": "Ricordami di chiamare il dentista",
        "frequency": "una volta", "time": "09:30", "day": tomorrow });
    b.script([act("create_automation", reminder), say("Fatto")]);
    let id = b.ask("Ricordami domani di chiamare il dentista").await;
    let c = b.until(id, "waiting").await;
    assert_eq!(b.ok(Method::GET, "/api/automations", Value::Null).await, json!([]), "prima serve la conferma");
    let first = &sent(&b);
    assert!(first["messages"][1]["content"].as_str().unwrap().contains("[Metodo da seguire: Creare un bot"));
    assert!(first["tools"].to_string().contains("update_automation"));
    assert_eq!(c["messages"][0]["skills"], json!(["Creare un bot o un’automazione"]));
    b.ok(Method::POST, &format!("/api/calls/{}", calls(&c)[0]["id"]), json!({ "approve": true })).await;
    let c = b.until(id, "idle").await;
    assert!(calls(&c)[0]["result"].as_str().unwrap().contains(&tomorrow), "la risposta dice quando parte");

    // tried at once: it runs, then it is over and does not schedule itself again
    b.script([act("run_automation", json!({ "automation_id": 1 })), say("Parte ora")]);
    b.ok(Method::POST, &format!("/api/conversations/{id}/messages"), json!({ "text": "Provala" })).await;
    let c = b.until(id, "waiting").await;
    let call = calls(&c)[1];
    assert!(call["preview"].as_str().unwrap().contains("Dentista"));
    b.ok(Method::POST, &format!("/api/calls/{}", call["id"]), json!({ "approve": true })).await;
    b.until(id, "idle").await;
    b.script([say("Chiama il dentista!")]);
    crate::scheduler::start_due(&b.app).unwrap();
    let run = b.app.db.row("SELECT id FROM conversations WHERE automation_id = 1", []).unwrap().unwrap();
    let c = b.until(run["id"].as_i64().unwrap(), "idle").await;
    assert_eq!(c["messages"][0]["skills"], json!([]));
    assert!(sent(&b)["messages"][1]["content"].as_str().unwrap().contains("svolgilo adesso"));
    assert_eq!(b.ok(Method::GET, "/api/automations", Value::Null).await[0]["enabled"], 0);

    let change = json!({ "automation_id": "1", "frequency": "ogni settimana", "time": "18:00", "day": "lunedì", "state": "attiva" });
    b.ok(Method::PUT, "/api/tools/update_automation", json!({ "policy": "allow" })).await;
    b.ok(Method::PUT, "/api/tools/delete_automation", json!({ "policy": "allow" })).await;
    b.script([act("update_automation", change), act("list_automations", json!({})), say("ok")]);
    let c = b.until(b.ask("Sposta il promemoria a ogni lunedì").await, "idle").await;
    assert!(calls(&c)[1]["result"].as_str().unwrap().contains("Dentista (cron 0 18 * * 1; prossima"), "{c}");
    b.script([act("delete_automation", json!({ "automation_id": 1 })), say("ok")]);
    b.until(b.ask("Elimina l'automazione").await, "idle").await;
    assert_eq!(b.ok(Method::GET, "/api/automations", Value::Null).await, json!([]));
}

#[tokio::test]
async fn skills_are_the_owners_to_change() {
    let b = Bench::new().await;
    let skill = json!({ "name": "Ricetta veloce", "words": "ricett, cucin", "text": "1. Massimo cinque ingredienti." });
    b.ok(Method::PUT, "/api/skills", skill).await;
    b.script([say("ok"), say("ok"), say("ok"), say("ok")]);
    let id = b.ask("Dammi una ricetta con le zucchine").await;
    b.until(id, "idle").await;
    assert!(sent(&b).to_string().contains("Massimo cinque ingredienti"));
    // it is already there: once is enough
    b.ok(Method::POST, &format!("/api/conversations/{id}/messages"), json!({ "text": "Un'altra ricetta" })).await;
    let c = b.until(id, "idle").await;
    assert_eq!(c["messages"][2]["skills"], json!([]));

    // chosen by hand
    let body = json!({ "text": "Pesce", "skill": "Ricetta veloce" });
    let id = b.ok(Method::POST, "/api/conversations", body).await["id"].as_i64().unwrap();
    assert_eq!(b.until(id, "idle").await["messages"][0]["skills"], json!(["Ricetta veloce"]));

    let list = b.ok(Method::GET, "/api/skills", Value::Null).await;
    let mut research = list.as_array().unwrap().iter().find(|s| s["name"] == "Ricerca approfondita").unwrap().clone();
    assert_eq!((&research["built_in"], &research["changed"]), (&json!(true), &json!(false)));
    research["enabled"] = json!(false);
    b.ok(Method::PUT, "/api/skills", research).await;
    let id = b.ask("Fai una ricerca approfondita").await;
    assert_eq!(b.until(id, "idle").await["messages"][0]["skills"], json!([]));
    b.ok(Method::DELETE, "/api/skills/Ricerca%20approfondita", Value::Null).await;
    assert_eq!(b.call(Method::PUT, "/api/skills", json!({ "name": "x", "words": "", "text": "" })).await.0, 400);
}

/// The real programs are played by scripts: what they say and hear is not tried here.
#[cfg(unix)]
#[tokio::test]
async fn voice_becomes_text_and_text_becomes_voice() {
    let b = Bench::new().await;
    let wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
    let listen = async |body: Vec<u8>| {
        let response = b.http.post(format!("{}/api/voice/listen", b.url)).body(body).send().await.unwrap();
        (response.status(), response.json::<Value>().await.unwrap())
    };
    assert!(listen(wav.clone()).await.1["error"].as_str().unwrap().contains("non è installata"));

    let voice = b.dir.join("voice");
    let script = |name: &str, text: &str| {
        let path = voice.join("program/pacchetto/bin").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    };
    script("sherpa-onnx-offline", "for f; do :; done; test -f \"$f\" && echo '{\"text\": \" Ciao Marta\"}'");
    script(
        "sherpa-onnx-offline-tts",
        "for a; do case $a in --output-filename=*) out=${a#*=};; esac; done; echo \"$a\" > \"$out\"",
    );
    for (part, files) in [
        ("program", vec![]),
        ("listen", vec!["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"]),
        (
            "speak",
            vec![
                "duration_predictor.int8.onnx",
                "text_encoder.int8.onnx",
                "vector_estimator.int8.onnx",
                "vocoder.int8.onnx",
                "tts.json",
                "unicode_indexer.bin",
                "voice.bin",
            ],
        ),
    ] {
        std::fs::create_dir_all(voice.join(part)).unwrap();
        for file in files.iter().chain(&["ready"]) {
            std::fs::write(voice.join(part).join(file), "").unwrap();
        }
    }
    let ready = b.ok(Method::GET, "/api/voice", Value::Null).await;
    assert_eq!((&ready["listen"], &ready["speak"]), (&json!(true), &json!(true)));
    assert_eq!(listen(wav).await, (StatusCode::OK, json!({ "text": "Ciao Marta" })));
    assert_eq!(listen(b"altro".to_vec()).await.0, 400);

    let speech = |text: &str, speed: f32| json!({ "text": text, "voice": 3, "speed": speed, "lang": "it" });
    let request = b.http.post(format!("{}/api/voice/speak", b.url)).json(&speech("--help mi serve", 1.0));
    let audio = request.send().await.unwrap();
    assert_eq!(audio.headers()["content-type"], "audio/wav");
    assert_eq!(audio.text().await.unwrap().trim(), "help mi serve", "un testo non diventa un'opzione");
    assert_eq!(b.call(Method::POST, "/api/voice/speak", speech("ciao", 9.0)).await.0, 400);
    let left = std::fs::read_dir(&voice).unwrap().flatten().filter(|f| f.path().is_file()).count();
    assert_eq!(left, 0, "le registrazioni non restano sul disco");
}
