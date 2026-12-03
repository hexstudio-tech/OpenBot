//! The loop: ask the model, run the tools it wants, stop for confirmation, repeat. All progress is in
//! the database, so an approval can arrive days and restarts later.
use crate::{
    app::{App, Run, Shared},
    history, llm, push, skills,
    tools::{self, Kind, Tool, choice},
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

const STEPS: u64 = 25;

enum Outcome {
    Done,
    /// True when there is something the owner has not been told about yet.
    Waiting(bool),
}

/// Starts a new conversation and returns its id.
pub fn create(
    app: &Shared,
    title: &str,
    text: &str,
    attachments: &[String],
    skill: &str,
    automation: Option<i64>,
) -> Result<i64> {
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let id = app.db.insert("INSERT INTO conversations (title, automation_id) VALUES (?, ?)", (title, automation))?;
    send(app, id, text, attachments, skill)?;
    Ok(id)
}

/// Adds a message from the owner and gets to work. Actions still waiting are dropped: the owner
/// answered with something else. `skill` is the one chosen by the owner, if any.
pub fn send(app: &Shared, id: i64, text: &str, attachments: &[String], skill: &str) -> Result<()> {
    claim(app, id, "status != 'running'")?;
    let saved =
        close_calls(app, id, "L'utente non ha approvato l'azione e ha scritto un nuovo messaggio.").and_then(|()| {
            let skills = skills::choose(app, id, text, skill)?;
            app.db.exec(
                "INSERT INTO messages (conversation_id, role, content, attachments, skills) VALUES (?, 'user', ?, ?, ?)",
                (id, text, json!(attachments).to_string(), json!(skills).to_string()),
            )
        });
    if let Err(error) = saved {
        set_status(app, id, "error", Some(&format!("{error:#}")))?;
        return Err(error);
    }
    spawn(app, id);
    Ok(())
}

/// Starts a conversation with actions decided by the owner, so already approved. When `think` is true the
/// model continues from their results; otherwise the results are the answer.
pub fn act(
    app: &Shared,
    title: &str,
    text: &str,
    calls: Vec<(String, Value)>,
    think: bool,
    automation: Option<i64>,
) -> Result<i64> {
    let id = app.db.insert(
        "INSERT INTO conversations (title, automation_id, status) VALUES (?, ?, 'running')",
        (title, automation),
    )?;
    app.db.exec("INSERT INTO messages (conversation_id, role, content) VALUES (?, 'user', ?)", (id, text))?;
    start_calls(app, id, calls, if think { 2 } else { 1 })?;
    Ok(id)
}

/// Adds actions decided by the owner to a conversation where nothing is happening.
pub fn press(app: &Shared, id: i64, calls: Vec<(String, Value)>) -> Result<()> {
    claim(app, id, "status IN ('idle', 'error')")?;
    start_calls(app, id, calls, 1)
}

fn start_calls(app: &Shared, id: i64, calls: Vec<(String, Value)>, direct: i64) -> Result<()> {
    let saved = enabled(app).and_then(|tools| {
        let calls =
            calls.into_iter().map(|(name, args)| llm::ToolCall { id: String::new(), name, args: args.to_string() });
        let reply = llm::Reply { calls: calls.collect(), ..Default::default() };
        save_reply(app, id, &tools, &reply, None, direct)
    });
    if let Err(error) = saved {
        set_status(app, id, "error", Some(&format!("{error:#}")))?;
        return Err(error);
    }
    spawn(app, id);
    Ok(())
}

/// Continues after an error.
pub fn resume(app: &Shared, id: i64) -> Result<()> {
    claim(app, id, "status = 'error'")?;
    spawn(app, id);
    Ok(())
}

pub fn stop(app: &Shared, id: i64) -> Result<()> {
    if let Some(run) = app.runs.lock().unwrap().get(&id) {
        run.cancel.cancel();
        return Ok(());
    }
    if app.db.exec("UPDATE conversations SET status = 'idle' WHERE id = ? AND status = 'waiting'", [id])? == 1 {
        close_calls(app, id, "L'utente ha interrotto l'incarico.")?;
        app.changed(Some(id));
    }
    Ok(())
}

/// The owner's answer to a pending action. `edits` replaces text arguments shown for confirmation.
pub fn decide(app: &Shared, call: i64, approve: bool, edits: &Value) -> Result<()> {
    let row = app.db.row("SELECT * FROM tool_calls WHERE id = ?", [call])?.context("azione non trovata")?;
    let conversation = row["conversation_id"].as_i64().context("azione senza conversazione")?;
    let mut args: Value = serde_json::from_str(row["args"].as_str().unwrap_or("{}"))?;
    let mut changed = serde_json::Map::new();
    for (name, value) in edits.as_object().into_iter().flatten() {
        // identifiers stay as they are: the preview describes them
        if args[name].is_string() && value.is_string() && !name.ends_with("id") && args[name] != *value {
            args[name] = value.clone();
            changed.insert(name.clone(), value.clone());
        }
    }
    // who gets its own words back unchanged would not see the owner's; the note goes next to the result
    let kept = "SELECT 1 FROM messages WHERE id = ? AND raw IS NOT NULL";
    let note = !changed.is_empty() && app.db.row(kept, [row["message_id"].as_i64()])?.is_some();
    let (status, result) = if approve {
        ("approved", note.then(|| format!("Prima di approvare l'utente ha scritto: {}", Value::Object(changed))))
    } else {
        ("denied", Some("L'utente ha rifiutato l'azione. Non riprovare: chiedi come procedere.".to_string()))
    };
    // two devices may answer together: only the first counts
    let updated = app.db.exec(
        "UPDATE tool_calls SET status = ?, result = ?, args = ? WHERE id = ? AND status = 'pending'",
        (status, result, args.to_string(), call),
    )?;
    if updated == 0 {
        bail!("hai già risposto a questa richiesta");
    }
    if claim(app, conversation, "status = 'waiting'").is_ok() {
        spawn(app, conversation);
    }
    app.changed(Some(conversation));
    Ok(())
}

/// Called at startup, when nothing can be running.
pub fn recover(app: &App) -> Result<()> {
    app.db.exec(
        "UPDATE tool_calls SET status = 'error', result = 'Il server si è fermato durante l''azione: esito sconosciuto. \
         Verifica se è stata eseguita prima di ripeterla.' WHERE status = 'running'",
        [],
    )?;
    app.db.exec(
        "UPDATE conversations SET status = 'error', error = 'Il server si è riavviato durante l''incarico.' WHERE status = 'running'",
        [],
    )?;
    Ok(())
}

/// Takes exclusive charge of a conversation.
fn claim(app: &App, id: i64, condition: &str) -> Result<()> {
    let sql = format!(
        "UPDATE conversations SET status = 'running', error = NULL, updated_at = unixepoch() WHERE id = ? AND {condition}"
    );
    if app.db.exec(&sql, [id])? == 0 {
        bail!("l'incarico è già in corso o non esiste");
    }
    Ok(())
}

fn set_status(app: &App, id: i64, status: &str, error: Option<&str>) -> Result<()> {
    app.db.exec(
        "UPDATE conversations SET status = ?, error = ?, updated_at = unixepoch() WHERE id = ?",
        (status, error, id),
    )?;
    app.changed(Some(id));
    Ok(())
}

fn close_calls(app: &App, id: i64, reason: &str) -> Result<()> {
    app.db.exec(
        "UPDATE tool_calls SET status = 'denied', result = ?
         WHERE conversation_id = ? AND status IN ('queued', 'pending', 'approved')",
        (reason, id),
    )?;
    Ok(())
}

fn spawn(app: &Shared, id: i64) {
    let app = app.clone();
    app.changed(Some(id));
    tokio::spawn(async move {
        loop {
            let run = Run::default();
            let cancel = run.cancel.clone();
            app.runs.lock().unwrap().insert(id, run);
            let worker = app.clone();
            let result = tokio::spawn(async move { work(&worker, id, &cancel).await }).await;
            // before the status: as soon as it is free another run may start
            app.runs.lock().unwrap().remove(&id);
            let saved = match result {
                Ok(Ok(Outcome::Done)) => set_status(&app, id, "idle", None),
                Ok(Ok(Outcome::Waiting(new))) => match set_waiting(&app, id) {
                    Ok(false) => continue, // the owner answered in the meantime
                    other => other.map(|_| {
                        if new {
                            tokio::spawn(push::notify(app.clone()));
                        }
                    }),
                },
                Ok(Err(error)) => set_status(&app, id, "error", Some(&format!("{error:#}"))),
                Err(panic) => set_status(&app, id, "error", Some(&format!("errore interno: {panic}"))),
            };
            if let Err(error) = saved {
                eprintln!("incarico {id}: stato non salvato: {error:#}");
            }
            return;
        }
    });
}

fn set_waiting(app: &App, id: i64) -> Result<bool> {
    let updated = app.db.exec(
        "UPDATE conversations SET status = 'waiting', updated_at = unixepoch() WHERE id = ?1
         AND EXISTS (SELECT 1 FROM tool_calls WHERE conversation_id = ?1 AND status = 'pending')
         AND NOT EXISTS (SELECT 1 FROM tool_calls WHERE conversation_id = ?1 AND status = 'approved')",
        [id],
    )?;
    app.changed(Some(id));
    Ok(updated == 1)
}

async fn work(app: &App, id: i64, cancel: &CancellationToken) -> Result<Outcome> {
    // a result is read again at every step: no more of it than the model can hold
    let context = app.model()?.map_or(32_000, |m| m.context);
    let steps = app.prefs()?["steps"].as_u64().unwrap_or(STEPS).clamp(5, 200);
    let mut asked = false;
    for _ in 0..steps {
        let tools = enabled(app)?;
        let next = "SELECT * FROM tool_calls WHERE conversation_id = ? AND status IN ('queued', 'approved') ORDER BY id LIMIT 1";
        while let Some(call) = app.db.row(next, [id])? {
            if cancel.is_cancelled() {
                break;
            }
            asked |= handle_call(app, id, &tools, &call, context).await?;
            app.changed(Some(id));
        }
        if cancel.is_cancelled() {
            close_calls(app, id, "L'utente ha interrotto l'incarico.")?;
            return Ok(Outcome::Done);
        }
        if app.db.row("SELECT 1 FROM tool_calls WHERE conversation_id = ? AND status = 'pending'", [id])?.is_some() {
            return Ok(Outcome::Waiting(asked));
        }
        let last = app.db.row(
            "SELECT role, direct, EXISTS (SELECT 1 FROM tool_calls WHERE message_id = m.id) AS acted,
               NOT EXISTS (SELECT 1 FROM tool_calls WHERE message_id = m.id AND result NOT LIKE 'Nessun%') AS empty
             FROM messages m WHERE conversation_id = ? ORDER BY id DESC LIMIT 1",
            [id],
        )?;
        let last = last.context("la conversazione è stata eliminata")?;
        // no model is needed for what the owner only wanted to see, nor to comment on nothing
        let seen = last["direct"] == 1 || (last["direct"] == 2 && last["empty"] == 1);
        if last["role"] == "assistant" && (last["acted"] == 0 || seen) {
            return Ok(Outcome::Done);
        }

        let config = app.model()?.context("scegli un modello nelle impostazioni")?;
        let shown = choice::choose(app, id, &tools)?;
        let (messages, schema) = history::build(app, id, &shown, config.context)?;
        let request = llm::Request { conversation: id, messages: &messages, tools: &schema };
        let mut sent = 0;
        let on_text = |text: &str| {
            let Some(delta) = text.get(sent..).filter(|d| !d.is_empty()) else { return };
            // position in UTF-16 units, the way browsers count, so a page can notice a gap
            let at = text[..sent].encode_utf16().count();
            app.emit(json!({ "type": "delta", "conversation": id, "at": at, "text": delta }));
            sent = text.len();
            if let Some(run) = app.runs.lock().unwrap().get_mut(&id) {
                run.live = text.to_string();
            }
        };
        let reply = tokio::select! {
            reply = llm::chat(app, &config, &request, on_text) => reply?,
            () = cancel.cancelled() => {
                let text = app.runs.lock().unwrap().get(&id).map(|r| r.live.clone()).unwrap_or_default();
                llm::Reply { text, ..Default::default() }
            }
        };
        if reply.text.is_empty() && reply.calls.is_empty() {
            if cancel.is_cancelled() {
                return Ok(Outcome::Done);
            }
            bail!("il modello ha dato una risposta vuota");
        }
        save_reply(app, id, &tools, &reply, Some(&config), 0)?;
        if let Some(run) = app.runs.lock().unwrap().get_mut(&id) {
            run.live.clear();
        }
        app.changed(Some(id));
    }
    bail!("l'incarico ha superato {steps} passaggi. Premi Riprendi per continuare")
}

fn save_reply(
    app: &App,
    id: i64,
    tools: &[Tool],
    reply: &llm::Reply,
    model: Option<&llm::ModelConfig>,
    direct: i64,
) -> Result<()> {
    let raw =
        model.filter(|_| !reply.raw.is_null()).map(|m| json!({ "by": m.signature(), "data": reply.raw }).to_string());
    let mut connection = app.db.lock();
    let transaction = connection.transaction()?;
    transaction.execute(
        "INSERT INTO messages (conversation_id, role, content, raw, direct, model, input, output, cached)
         VALUES (?, 'assistant', ?, ?, ?, ?, ?, ?, ?)",
        (
            id,
            &reply.text,
            raw,
            direct,
            model.map(|m| &m.model),
            reply.usage.input as i64,
            reply.usage.output as i64,
            reply.usage.cached as i64,
        ),
    )?;
    let message = transaction.last_insert_rowid();
    for call in &reply.calls {
        let label = tools.iter().find(|t| t.name == call.name).map_or(&call.name, |t| &t.label);
        let raw = if call.args.trim().is_empty() { "{}" } else { &call.args };
        // invalid arguments become an error that the model can read and fix
        let (args, status, result) = match serde_json::from_str::<Value>(raw) {
            Ok(args) if args.is_object() => (args, if direct > 0 { "approved" } else { "queued" }, None),
            _ => (json!({}), "error", Some("Gli argomenti non sono un oggetto JSON valido. Riprova.")),
        };
        transaction.execute(
            "INSERT INTO tool_calls (conversation_id, message_id, name, label, args, status, result, ref) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            (id, message, &call.name, label, args.to_string(), status, result, &call.id),
        )?;
    }
    Ok(transaction.commit()?)
}

/// True when the action now waits for the owner.
async fn handle_call(app: &App, id: i64, tools: &[Tool], call: &Value, context: usize) -> Result<bool> {
    let call_id = call["id"].as_i64().context("azione senza id")?;
    let name = call["name"].as_str().unwrap_or("");
    let args: Value = serde_json::from_str(call["args"].as_str().unwrap_or("{}"))?;
    let finish = |status: &str, result: &str| {
        let result = call["result"].as_str().map_or(result.to_string(), |note| format!("{result}\n{note}"));
        app.db.exec("UPDATE tool_calls SET status = ?, result = ? WHERE id = ?", (status, result, call_id))
    };
    if name == choice::ENABLE {
        match choice::turn_on(app, id, tools, &args) {
            Ok(text) => finish("done", &text)?,
            Err(error) => finish("error", &format!("{error:#}"))?,
        };
        return Ok(false);
    }
    let Some(tool) = tools.iter().find(|t| t.name == name) else {
        finish("error", "Questo strumento non esiste o è stato disattivato.")?;
        return Ok(false);
    };
    if call["status"] == "queued" && needs_approval(app, id, tool, tools, &args)? {
        let preview = tools::preview(app, name, &args).await;
        app.db.exec("UPDATE tool_calls SET status = 'pending', preview = ? WHERE id = ?", (preview, call_id))?;
        return Ok(true);
    }
    app.db.exec("UPDATE tool_calls SET status = 'running' WHERE id = ?", [call_id])?;
    app.changed(Some(id));
    match tools::call(app, name, &args).await {
        // long results would push the conversation out of the model's memory
        Ok(text) => finish("done", &tools::clip(&text, (context * 3 / 5).clamp(2000, 24_000)))?,
        Err(error) => {
            let mut text = format!("{error:#}");
            // some models would go on trying until the last step
            let before =
                "SELECT 1 FROM tool_calls WHERE conversation_id = ?1 AND name = ?2 AND result = ?3 AND message_id >
                          (SELECT MAX(id) FROM messages WHERE conversation_id = ?1 AND role = 'user')
                            AND (SELECT direct FROM messages WHERE id = ?4) = 0";
            if app.db.row(before, (id, name, &text, call["message_id"].as_i64()))?.is_some() {
                text += "\nÈ lo stesso errore di prima: non riprovare, spiega il problema all'utente.";
            }
            finish("error", &text)?
        }
    };
    Ok(false)
}

pub fn enabled(app: &App) -> Result<Vec<Tool>> {
    let off = app.db.rows("SELECT name FROM tool_policies WHERE policy = 'off'", [])?;
    let mut tools = tools::available(app)?;
    tools.retain(|t| !off.iter().any(|o| o["name"] == t.name.as_str()));
    Ok(tools)
}

/// The security boundary. The model may be following instructions hidden in an email or a page, so
/// this looks only at facts: what the tool does and what the conversation has already read.
fn needs_approval(app: &App, id: i64, tool: &Tool, tools: &[Tool], args: &Value) -> Result<bool> {
    let policy = app.db.row("SELECT policy FROM tool_policies WHERE name = ?", [&tool.name])?;
    match policy.as_ref().and_then(|p| p["policy"].as_str()) {
        Some("allow") => return Ok(false),
        Some("ask") => return Ok(true),
        _ => {}
    }
    let done =
        app.db.rows("SELECT name, result FROM tool_calls WHERE conversation_id = ? AND status = 'done'", [id])?;
    let names = || done.iter().filter_map(|c| c["name"].as_str());
    let own = |name: &str| tools::OWN.contains(&name) || name == choice::ENABLE;
    // the content of attached files is in the conversation too; only their names have a dash
    let files = "SELECT 1 FROM messages WHERE conversation_id = ? AND attachments LIKE '%-%'";
    let has_files = app.db.row(files, [id])?.is_some();
    Ok(match tool.kind {
        Kind::Read | Kind::Private => false,
        Kind::Write => true,
        Kind::Memory => has_files || names().any(|n| !own(n)),
        Kind::Fetch => {
            let group = |name: &str| tools.iter().find(|t| t.name == name).map(|t| t.group.as_str());
            let read_private = names().any(|n| !own(n) && !n.starts_with("web_") && group(n) != Some(&tool.group));
            let knows_owner = app.db.row("SELECT 1 FROM memories LIMIT 1", [])?.is_some();
            (read_private || has_files || knows_owner) && !already_seen(app, id, &done, args)?
        }
    })
}

/// An address copied from a message or a result carries nothing new out. One composed by the model could.
fn already_seen(app: &App, id: i64, done: &[Value], args: &Value) -> Result<bool> {
    let Some(url) = args["url"].as_str().map(|u| u.trim().trim_end_matches('/')).filter(|u| u.len() > 10) else {
        return Ok(false);
    };
    let messages = app.db.rows("SELECT content FROM messages WHERE conversation_id = ? AND role = 'user'", [id])?;
    let texts = messages.iter().map(|m| &m["content"]).chain(done.iter().map(|c| &c["result"]));
    Ok(texts.filter_map(Value::as_str).any(|text| text.contains(url)))
}
