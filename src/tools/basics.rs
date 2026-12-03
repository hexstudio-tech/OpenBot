use super::{Kind, Tool, text, tool};
use crate::{app::App, skills};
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
            "Memoria",
            Kind::Write,
            "save_skill",
            "Salva abilità",
            "Salva come abilità riutilizzabile il metodo per un tipo di lavoro, quando l'utente lo chiede.",
            &[
                ("name", "Nome breve", "string", true),
                ("words", "Parole che la richiamano, separate da virgole", "string", true),
                ("text", "Passi numerati, validi per ogni caso futuro", "string", true),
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
        "save_skill" => {
            let field = |name| text(args, name).map(str::to_string);
            let (name, words, text) = (field("name")?, field("words")?, field("text")?);
            if skills::all(app)?.iter().any(|s| s.name == name) {
                bail!("esiste già un'abilità con questo nome: scegline un altro");
            }
            skills::save(app, &skills::Skill { name, words, groups: String::new(), text, enabled: true })?;
            Ok("Abilità salvata: la userò da sola quando serve.".into())
        }
        _ => bail!("lo strumento «{name}» non esiste"),
    }
}
