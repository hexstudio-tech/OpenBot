//! Skills: how to do a kind of job well, written once. The right one travels with the request that needs
//! it, so that a small model does not have to work out the method each time.
use crate::{
    api::{ApiError, ApiResult},
    app::{App, Shared},
    tools,
};
use anyhow::{Result, bail};
use axum::{
    Json,
    extract::{Path, State},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Serialize, Deserialize, Clone)]
pub struct Skill {
    pub name: String,
    /// Phrases that call it, separated by commas. All the words of a phrase must be there, in any order;
    /// the beginning of a word is enough.
    pub words: String,
    /// Groups of tools that it needs, separated by commas.
    #[serde(default)]
    pub groups: String,
    pub text: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

const LONGEST: usize = 6000;

/// Each one starts with "# name", then its words and its groups, then the text.
const BUILT_IN: &str = include_str!("skills.md");

fn built_in() -> Vec<Skill> {
    let one = |part: &str| {
        let mut lines = part.splitn(4, '\n');
        let mut next = |start: &str| lines.next().unwrap_or("").trim().trim_start_matches(start).trim().to_string();
        Skill { name: next(""), words: next("parole:"), groups: next("strumenti:"), text: next(""), enabled: true }
    };
    BUILT_IN.replace('\r', "").split("\n# ").map(|part| one(part.trim_start_matches("# "))).collect()
}

/// The built-in ones, replaced by the owner's version when there is one with the same name.
pub fn all(app: &App) -> Result<Vec<Skill>> {
    let mut list = built_in();
    for row in app.db.rows("SELECT name, words, groups, text, enabled FROM skills ORDER BY name", [])? {
        let text = |field: &str| row[field].as_str().unwrap_or("").to_string();
        let skill = Skill {
            name: text("name"),
            words: text("words"),
            groups: text("groups"),
            text: text("text"),
            enabled: row["enabled"] == 1,
        };
        match list.iter_mut().find(|s| s.name == skill.name) {
            Some(old) => *old = skill,
            None => list.push(skill),
        }
    }
    Ok(list)
}

/// The skills for a new message: the one chosen by the owner, or the one that its words call for.
pub fn choose(app: &App, conversation: i64, text: &str, chosen: &str) -> Result<Vec<String>> {
    let mut all: Vec<Skill> = all(app)?.into_iter().filter(|s| s.enabled).collect();
    let scheduled = "SELECT 1 FROM conversations WHERE id = ? AND automation_id IS NOT NULL";
    if app.db.row(scheduled, [conversation])?.is_some() {
        // its instructions say "every morning" too, but it must not schedule itself again
        all.retain(|s| !s.groups.contains(tools::MANAGE));
    }
    let before = app.db.rows("SELECT skills FROM messages WHERE conversation_id = ?", [conversation])?;
    let known = |name: &str| before.iter().any(|m| names(m).iter().any(|n| n == name));
    if !chosen.is_empty() {
        return Ok(all.iter().filter(|s| s.name == chosen && !known(chosen)).map(|s| s.name.clone()).collect());
    }
    let words = tools::choice::split(text);
    let groups: Vec<String> = tools::available(app)?.into_iter().map(|t| t.group).collect();
    let usable = |s: &Skill| list(&s.groups).all(|g| groups.iter().any(|known| known == g));
    let best = all.iter().filter(|s| usable(s)).map(|s| (score(&s.words, &words), s)).filter(|s| s.0 > 0);
    // the first of equals, not the last
    let best = best.reduce(|a, b| if b.0 > a.0 { b } else { a });
    Ok(best.filter(|(_, s)| !known(&s.name)).map(|(_, s)| s.name.clone()).into_iter().collect())
}

/// Letters of the longest phrase that is all there.
fn score(phrases: &str, words: &[String]) -> usize {
    let found = |key: &String| words.iter().any(|word| word.starts_with(key.as_str()));
    let phrases = list(phrases).map(tools::choice::split);
    phrases.filter(|keys| !keys.is_empty() && keys.iter().all(found)).map(|keys| keys.concat().len()).max().unwrap_or(0)
}

pub fn list(text: &str) -> impl Iterator<Item = &str> {
    text.split(',').map(str::trim).filter(|part| !part.is_empty())
}

/// The names saved with a message.
pub fn names(message: &Value) -> Vec<String> {
    serde_json::from_str(message["skills"].as_str().unwrap_or("[]")).unwrap_or_default()
}

pub fn save(app: &App, skill: &Skill) -> Result<()> {
    let (name, text) = (skill.name.trim(), skill.text.trim());
    if name.is_empty() || name.chars().count() > 80 || name.contains(['/', '\n']) {
        bail!("dai all'abilità un nome breve, senza barre");
    }
    if text.is_empty() || text.chars().count() > LONGEST {
        bail!("scrivi come si fa il lavoro, in non più di {LONGEST} caratteri: il testo viaggia con la richiesta");
    }
    app.db.exec(
        "INSERT INTO skills (name, words, groups, text, enabled) VALUES (?, ?, ?, ?, ?) ON CONFLICT DO UPDATE SET
         words = excluded.words, groups = excluded.groups, text = excluded.text, enabled = excluded.enabled",
        (name, skill.words.trim(), skill.groups.trim(), text, skill.enabled),
    )?;
    app.changed(None);
    Ok(())
}

pub async fn read(State(app): State<Shared>) -> ApiResult {
    let standard = built_in();
    let own = app.db.rows("SELECT name FROM skills", [])?;
    let mut out = Vec::new();
    for skill in all(&app)? {
        let mut item = json!(skill);
        item["built_in"] = json!(standard.iter().any(|s| s.name == skill.name));
        item["changed"] = json!(own.iter().any(|row| row["name"] == *skill.name));
        out.push(item);
    }
    Ok(Json(json!(out)))
}

pub async fn write(State(app): State<Shared>, Json(skill): Json<Skill>) -> ApiResult {
    save(&app, &skill)?;
    Ok(Json(Value::Null))
}

/// Deletes the owner's version. A built-in one goes back to how it was.
pub async fn remove(State(app): State<Shared>, Path(name): Path<String>) -> ApiResult {
    if app.db.exec("DELETE FROM skills WHERE name = ?", [name])? == 0 {
        return Err(ApiError::bad("Questa abilità non c'è più"));
    }
    app.changed(None);
    Ok(Json(Value::Null))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_call_the_right_skill() {
        let all = built_in();
        assert!(all.len() >= 10);
        for s in &all {
            assert!(
                !s.name.is_empty() && !s.words.is_empty() && s.text.len() > 200 && s.text.len() < 2500,
                "{}",
                s.name
            );
        }
        let best = |text: &str| {
            let words = tools::choice::split(text);
            let best = all.iter().map(|s| (score(&s.words, &words), &s.name)).filter(|s| s.0 > 0);
            best.reduce(|a, b| if b.0 > a.0 { b } else { a }).map_or("", |s| s.1.as_str())
        };
        for (text, name) in [
            ("Riassumi le mail di oggi", "Riassumere la posta"),
            ("Rispondi alla mail di Marta", "Rispondere a una mail"),
            ("Crea un bot che ogni mattina mi manda le notizie", "Creare un bot o un’automazione"),
            ("Ricordami di chiamare il dentista", "Creare un bot o un’automazione"),
            ("Fai una ricerca approfondita sulle pompe di calore", "Ricerca approfondita"),
            ("Che ore sono?", ""),
        ] {
            assert_eq!(best(text), name, "{text}");
        }
    }
}
