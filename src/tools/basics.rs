use super::{Kind, Tool, text, tool};
use crate::{app::App, scheduler};
use anyhow::{Result, bail};
use serde_json::Value;

pub fn tools() -> Vec<Tool> {
    vec![
        tool(
            "Memoria",
            Kind::Memory,
            "remember",
            "Memorizza",
            "Salva per sempre un fatto o una preferenza dell'utente.",
            &[("text", "Una frase completa", "string", true)],
        ),
        tool(
            "Memoria",
            Kind::Memory,
            "forget",
            "Dimentica",
            "Elimina un ricordo salvato.",
            &[("memory_id", "Numero del ricordo", "string", true)],
        ),
        tool(
            "Automazioni",
            Kind::Write,
            "create_automation",
            "Crea automazione",
            "Programma un incarico che si ripete da solo.",
            &[
                ("title", "Titolo breve", "string", true),
                ("prompt", "Istruzioni complete per l'incarico", "string", true),
                ("cron", "Cron a 5 campi, ora locale. Ogni giorno alle 8: 0 8 * * *", "string", true),
            ],
        ),
    ]
}

pub fn call(app: &App, name: &str, args: &Value) -> Result<String> {
    match name {
        "remember" => {
            let id = app.db.insert("INSERT INTO memories (text) VALUES (?)", [text(args, "text")?])?;
            Ok(format!("Memorizzato con numero {id}."))
        }
        "forget" => {
            // models send numbers both as text and as numbers
            let id = args["memory_id"].as_i64().or_else(|| args["memory_id"].as_str()?.trim().parse().ok());
            match app.db.exec("DELETE FROM memories WHERE id = ?", [id])? {
                0 => bail!("questo ricordo non esiste"),
                _ => Ok("Ricordo eliminato.".into()),
            }
        }
        "create_automation" => {
            let cron = text(args, "cron")?;
            let next = scheduler::next_run(cron)?;
            app.db.insert(
                "INSERT INTO automations (title, prompt, cron, next_run) VALUES (?, ?, ?, ?)",
                (text(args, "title")?, text(args, "prompt")?, cron, next),
            )?;
            app.changed(None);
            Ok("Automazione creata.".into())
        }
        _ => bail!("lo strumento «{name}» non esiste"),
    }
}
