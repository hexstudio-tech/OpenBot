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
