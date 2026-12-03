//! Jobs that start by themselves, written by talking with the assistant. Times are said in words: small
//! models often get cron wrong.
use super::{Kind, Tool, text, tool};
use crate::{app::App, history::date, scheduler};
use anyhow::{Context, Result, bail};
use chrono::{Datelike, Local, NaiveDate, NaiveTime, Timelike};
use serde_json::Value;

const TIMES: &str = "una volta|ogni ora|ogni giorno|giorni lavorativi|ogni settimana|ogni mese|cron";
pub const MANAGE: &str = "Gestione automazioni";

pub fn tools() -> Vec<Tool> {
    let when = |required| {
        [
            ("frequency", "Quando si ripete", TIMES, required),
            ("time", "Ora locale, come 08:30. Serve sempre tranne che per «cron»", "string", false),
            (
                "day",
                "Per «una volta» la data 2026-12-31, per «ogni settimana» uno o più giorni come «lunedì, giovedì», per «ogni mese» il numero del giorno",
                "string",
                false,
            ),
            ("cron", "Solo per «cron»: 5 campi, ora locale", "string", false),
        ]
    };
    let id = ("automation_id", "Numero dell'automazione", "string", true);
    let prompt = "Istruzioni complete per chi non ha letto questa conversazione";
    vec![
        tool(
            "Automazioni",
            Kind::Write,
            "create_automation",
            "Crea automazione",
            "Programma un incarico o un promemoria, una volta sola o che si ripete.",
            &[&[("title", "Titolo breve", "string", true), ("prompt", prompt, "string", true)][..], &when(true)]
                .concat(),
        ),
        tool(
            MANAGE,
            Kind::Private,
            "list_automations",
            "Leggi automazioni",
            "Elenca le automazioni con numero, istruzioni, orario ed esito.",
            &[],
        ),
        tool(
            MANAGE,
            Kind::Write,
            "update_automation",
            "Modifica automazione",
            "Cambia solo i campi che indichi.",
            &[
                &[
                    id,
                    ("title", "Titolo breve", "string", false),
                    ("prompt", prompt, "string", false),
                    ("state", "Attiva o in pausa", "attiva|in pausa", false),
                ][..],
                &when(false),
            ]
            .concat(),
        ),
        tool(
            MANAGE,
            Kind::Write,
            "delete_automation",
            "Elimina automazione",
            "Elimina per sempre un'automazione.",
            &[id],
        ),
        tool(
            MANAGE,
            Kind::Write,
            "run_automation",
            "Prova automazione",
            "Fa partire subito un'automazione attiva, per provarla.",
            &[id],
        ),
    ]
}

pub fn call(app: &App, name: &str, args: &Value) -> Result<String> {
    if name == "list_automations" {
        return list(app);
    }
    if name == "create_automation" {
        let (cron, once) = schedule(args)?;
        let next = scheduler::next_run(&cron)?;
        let id = app.db.insert(
            "INSERT INTO automations (title, prompt, cron, next_run, once) VALUES (?, ?, ?, ?, ?)",
            (text(args, "title")?, text(args, "prompt")?, cron, next, once),
        )?;
        app.changed(None);
        return Ok(format!("Automazione {id} creata. Prossima esecuzione: {}.", date(next)));
    }
    let old = find(app, args)?;
    let id = old["id"].as_i64();
    let done = match name {
        "update_automation" => {
            let field = |name: &str| args[name].as_str().map(str::trim).filter(|t| !t.is_empty());
            let (cron, once) = match field("frequency") {
                Some(_) => schedule(args)?,
                None if field("time").or(field("day")).or(field("cron")).is_some() => {
                    bail!("per cambiare l'orario indica anche «frequency»")
                }
                None => (old["cron"].as_str().unwrap_or("").to_string(), old["once"] == 1),
            };
            let next = scheduler::next_run(&cron)?;
            let enabled = field("state").map_or(old["enabled"] == 1, |s| s == "attiva");
            app.db.exec(
                "UPDATE automations SET title = ?, prompt = ?, cron = ?, next_run = ?, once = ?, enabled = ? WHERE id = ?",
                (
                    field("title").or(old["title"].as_str()),
                    field("prompt").or(old["prompt"].as_str()),
                    cron,
                    next,
                    once,
                    enabled,
                    id,
                ),
            )?;
            if enabled {
                format!("Automazione aggiornata. Prossima esecuzione: {}.", date(next))
            } else {
                "Automazione aggiornata: è in pausa.".into()
            }
        }
        "delete_automation" => {
            app.db.exec("DELETE FROM automations WHERE id = ?", [id])?;
            "Automazione eliminata.".into()
        }
        "run_automation" => {
            if old["enabled"] != 1 {
                bail!("è in pausa: prima riattivala con update_automation");
            }
            // the scheduler looks every few seconds
            app.db.exec("UPDATE automations SET next_run = unixepoch() WHERE id = ?", [id])?;
            "Parte entro venti secondi. Il risultato compare tra gli incarichi.".into()
        }
        _ => bail!("lo strumento «{name}» non esiste"),
    };
    app.changed(None);
    Ok(done)
}

fn find(app: &App, args: &Value) -> Result<Value> {
    // models send numbers both as text and as numbers
    let id = args["automation_id"].as_i64().or_else(|| args["automation_id"].as_str()?.trim().parse().ok());
    let found = app.db.row("SELECT * FROM automations WHERE id = ?", [id])?;
    found.context("questa automazione non esiste: usa list_automations per vedere i numeri")
}

pub fn preview(app: &App, args: &Value) -> Result<String> {
    let found = find(app, args)?;
    let text = |name: &str| found[name].as_str().unwrap_or("");
    Ok(format!("Automazione: {}\n{}", text("title"), text("prompt")))
}

fn list(app: &App) -> Result<String> {
    let all = app.db.rows(
        "SELECT a.*, (SELECT status FROM conversations WHERE automation_id = a.id ORDER BY id DESC LIMIT 1) AS outcome
         FROM automations a ORDER BY id",
        [],
    )?;
    if all.is_empty() {
        return Ok("Nessuna automazione.".into());
    }
    let lines = all.iter().map(|a| {
        let text = |name: &str| a[name].as_str().unwrap_or("");
        let state = match a["next_run"].as_i64() {
            Some(next) if a["enabled"] == 1 => format!("prossima esecuzione {}", date(next)),
            _ => "in pausa".into(),
        };
        let outcome = match text("outcome") {
            "" => "mai eseguita",
            "error" => "ultima volta non riuscita",
            "waiting" => "aspetta una conferma dell'utente",
            _ => "ultima volta riuscita",
        };
        let once = if a["once"] == 1 { ", una volta sola" } else { "" };
        format!("{}: {} (cron {}{once}; {state}; {outcome})\n{}", a["id"], text("title"), text("cron"), text("prompt"))
    });
    Ok(lines.collect::<Vec<_>>().join("\n\n"))
}

/// The cron line, and whether it is for one time only.
fn schedule(args: &Value) -> Result<(String, bool)> {
    // some models write only the cron line
    let frequency = args["frequency"].as_str().or(args["cron"].as_str().map(|_| "cron"));
    let frequency = frequency.context("manca il parametro «frequency»")?;
    if frequency == "cron" {
        return Ok((text(args, "cron")?.to_string(), false));
    }
    let time = text(args, "time").context("indica l'ora, come 08:30")?.replace('.', ":");
    let time = if time.contains(':') { time } else { format!("{time}:00") };
    let time = NaiveTime::parse_from_str(&time, "%H:%M").context("l'ora va scritta come 08:30")?;
    let at = format!("{} {}", time.minute(), time.hour());
    let day =
        args["day"].as_str().map(str::to_string).or(args["day"].as_i64().map(|n| n.to_string())).unwrap_or_default();
    let cron = match frequency {
        "una volta" => {
            let now = Local::now().naive_local();
            let date = NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d").context("indica il giorno come 2026-12-31")?;
            if date.and_time(time) <= now {
                bail!("questo momento è già passato: adesso è {}", now.format("%Y-%m-%d %H:%M"));
            }
            if (date - now.date()).num_days() > 364 {
                bail!("posso programmare una cosa al massimo entro un anno");
            }
            return Ok((format!("{at} {} {} *", date.day(), date.month()), true));
        }
        "ogni ora" => format!("{} * * * *", time.minute()),
        "ogni giorno" => format!("{at} * * *"),
        "giorni lavorativi" => format!("{at} * * 1-5"),
        "ogni settimana" => format!("{at} * * {}", weekdays(&day)?),
        "ogni mese" => {
            let day: u32 = day.trim().parse().context("indica il giorno del mese con un numero da 1 a 31")?;
            if !(1..=31).contains(&day) {
                bail!("il giorno del mese va da 1 a 31");
            }
            // a month without that day uses its last one
            format!("{at} {} * *", if day > 28 { "L".to_string() } else { day.to_string() })
        }
        _ => bail!("«frequency» deve essere uno tra: {}", TIMES.replace('|', ", ")),
    };
    Ok((cron, false))
}

fn weekdays(text: &str) -> Result<String> {
    const NAMES: [(&str, &str); 7] = [
        ("dom", "sun"),
        ("lun", "mon"),
        ("mar", "tue"),
        ("mer", "wed"),
        ("gio", "thu"),
        ("ven", "fri"),
        ("sab", "sat"),
    ];
    let mut days = Vec::new();
    for word in super::choice::split(text).iter().filter(|w| w.len() > 2) {
        let found = NAMES.iter().position(|n| word.starts_with(n.0) || word.starts_with(n.1));
        days.push(
            found.with_context(|| format!("non capisco il giorno «{word}»: scrivi per esempio lunedì, giovedì"))?,
        );
    }
    if days.is_empty() {
        bail!("indica il giorno della settimana, per esempio lunedì");
    }
    days.sort();
    days.dedup();
    Ok(days.iter().map(usize::to_string).collect::<Vec<_>>().join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn times_in_words_become_cron() {
        let cron = |frequency: &str, time: &str, day: &str| {
            schedule(&json!({ "frequency": frequency, "time": time, "day": day }))
                .map(|s| s.0)
                .unwrap_or("errore".into())
        };
        for (frequency, time, day, expected) in [
            ("ogni giorno", "08:30", "", "30 8 * * *"),
            ("ogni giorno", "8", "", "0 8 * * *"),
            ("giorni lavorativi", "7.15", "", "15 7 * * 1-5"),
            ("ogni settimana", "18:00", "giovedì e lunedì", "0 18 * * 1,4"),
            ("ogni mese", "09:00", "31", "0 9 L * *"),
            ("ogni ora", "00:05", "", "5 * * * *"),
            ("ogni settimana", "18:00", "", "errore"),
            ("una volta", "18:00", "2020-01-01", "errore"),
            ("domani", "18:00", "", "errore"),
        ] {
            let found = cron(frequency, time, day);
            assert_eq!(found, expected, "{frequency}");
            assert!(expected == "errore" || scheduler::next_run(&found).is_ok(), "{found}");
        }
        let tomorrow = Local::now().date_naive().succ_opt().unwrap();
        let once =
            schedule(&json!({ "frequency": "una volta", "time": "12:00", "day": tomorrow.to_string() })).unwrap();
        assert!(once.1 && scheduler::next_run(&once.0).unwrap() - crate::app::now() < 49 * 3600);
    }
}
