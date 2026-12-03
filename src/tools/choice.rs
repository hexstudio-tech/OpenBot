//! Which tools the model sees. Their descriptions travel with every request, so a conversation starts
//! with the few that its words call for; the model can turn on the others by itself.
use super::{Kind, Tool, text, tool};
use crate::app::App;
use anyhow::{Result, bail};
use serde_json::{Value, json};

const ALWAYS: [&str; 3] = ["Web", "Memoria", "Automazioni"];
/// Below this number choosing costs more than it saves.
const FEW: usize = 6;
pub const ENABLE: &str = "enable_tools";

/// Beginnings of the words, Italian and English, that a request for each group contains. A dot marks whole words.
const WORDS: [(&str, &str); 7] = [
    (
        "Gmail",
        "mail email e-mail posta gmail inbox messagg rispond rispost invi manda scriv bozz mittent newsletter \
         fattur lett read reply send write",
    ),
    (
        "Calendar",
        "calendar agenda impegn appuntament riunion event oggi domani dopodomani settiman luned marted mercoled \
         gioved venerd sabato domenic disponib prenot meeting schedul today tomorrow week",
    ),
    ("YouTube", "youtube video canale iscritt comment visualizzazion channel subscriber"),
    ("Instagram", "instagram post. posts. foto photo didascali stori reel comment follower pubblic profil caption"),
    ("Gokapi", "file condivi link scaric gokapi allegat document share upload download"),
    ("Gestione automazioni", "automazion pianific programmat promemori bot. ricordam avvisam automation reminder"),
    ("Figma", "figma design disegn grafic locandin mockup logo banner bozzett schermat interfacc icon ui. ux."),
];

fn matches(group: &str, tools: &[&Tool], words: &[String]) -> bool {
    let known = WORDS.iter().find(|w| w.0 == group).map(|w| w.1.split_whitespace().map(str::to_string).collect());
    let keys: Vec<String> = known.unwrap_or_else(|| {
        // a server added by the owner: its name and what its tools are called
        let names =
            tools.iter().map(|t| t.name.trim_start_matches("mcp_")).chain([group]).collect::<Vec<_>>().join(" ");
        split(&names).into_iter().filter(|w| w.len() > 3).collect()
    });
    keys.iter().any(|key| {
        words.iter().any(|word| match key.strip_suffix('.') {
            Some(whole) => word == whole,
            None => word.starts_with(key.as_str()),
        })
    })
}

pub fn split(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// The tools for the next request. A group once used stays until the end of the conversation.
pub fn choose(app: &App, conversation: i64, all: &[Tool]) -> Result<Vec<Tool>> {
    let mut groups: Vec<&str> = Vec::new();
    for tool in all.iter().filter(|t| !ALWAYS.contains(&t.group.as_str())) {
        if !groups.contains(&tool.group.as_str()) {
            groups.push(&tool.group);
        }
    }
    if all.iter().filter(|t| groups.contains(&t.group.as_str())).count() <= FEW {
        return Ok(all.to_vec());
    }
    let before = active(app, conversation)?;
    let mut active = before.clone();
    let last = "SELECT content, attachments, skills FROM messages WHERE conversation_id = ? AND role = 'user' ORDER BY id DESC LIMIT 1";
    if let Some(message) = app.db.row(last, [conversation])? {
        let mut words = split(message["content"].as_str().unwrap_or(""));
        if message["attachments"].as_str().is_some_and(|a| a != "[]") {
            words.extend(["foto".into(), "file".into()]);
        }
        let chosen = crate::skills::names(&message);
        for skill in crate::skills::all(app)?.iter().filter(|s| chosen.contains(&s.name)) {
            let needed = crate::skills::list(&skill.groups).filter(|g| groups.contains(g)).map(str::to_string);
            let needed: Vec<_> = needed.filter(|g| !active.contains(g)).collect();
            active.extend(needed);
        }
        for group in &groups {
            let own: Vec<&Tool> = all.iter().filter(|t| t.group == *group).collect();
            if !active.iter().any(|a| a == group) && matches(group, &own, &words) {
                active.push(group.to_string());
            }
        }
    }
    // what a button has read can be followed by a question about it
    let used = "SELECT DISTINCT name FROM tool_calls WHERE conversation_id = ?";
    for row in app.db.rows(used, [conversation])? {
        let group = all.iter().find(|t| row["name"] == t.name.as_str()).map(|t| t.group.clone());
        if let Some(group) = group.filter(|g| groups.contains(&g.as_str()) && !active.contains(g)) {
            active.push(group);
        }
    }
    if active != before {
        save(app, conversation, &active)?;
    }
    let mut chosen: Vec<Tool> = all.iter().filter(|t| ALWAYS.contains(&t.group.as_str())).cloned().collect();
    chosen.push(enable(all, &groups));
    // in the order in which they were turned on: the beginning of the request stays the same
    for group in &active {
        chosen.extend(all.iter().filter(|t| t.group == *group).cloned());
    }
    Ok(chosen)
}

fn active(app: &App, conversation: i64) -> Result<Vec<String>> {
    let row = app.db.row("SELECT groups FROM conversations WHERE id = ?", [conversation])?.unwrap_or_default();
    Ok(serde_json::from_str(row["groups"].as_str().unwrap_or("[]"))?)
}

fn save(app: &App, conversation: i64, groups: &[String]) -> Result<()> {
    app.db.exec("UPDATE conversations SET groups = ? WHERE id = ?", (json!(groups).to_string(), conversation))?;
    Ok(())
}

fn enable(all: &[Tool], groups: &[&str]) -> Tool {
    let about = groups.iter().map(|group| {
        let labels = all.iter().filter(|t| t.group == *group).take(6).map(|t| t.label.to_lowercase());
        format!("{group} ({})", labels.collect::<Vec<_>>().join(", "))
    });
    let about = about.collect::<Vec<_>>().join("; ");
    let mut tool = tool(
        "Strumenti",
        Kind::Read,
        ENABLE,
        "Attiva strumenti",
        "",
        &[("group", "Gruppo da attivare", "string", true)],
    );
    tool.description = format!("Attiva altri strumenti, quando servono e non li vedi già. Gruppi: {about}.");
    tool.params["properties"]["group"]["enum"] = json!(groups);
    tool
}

pub fn turn_on(app: &App, conversation: i64, all: &[Tool], args: &Value) -> Result<String> {
    let group = text(args, "group")?;
    if !all.iter().any(|t| t.group == group) {
        bail!("il gruppo «{group}» non esiste");
    }
    let mut groups = active(app, conversation)?;
    if !groups.iter().any(|g| g == group) {
        groups.push(group.to_string());
        save(app, conversation, &groups)?;
    }
    Ok(format!("Strumenti di {group} attivati: usali."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_call_the_right_tools() {
        let groups = |request: &str| -> Vec<&str> {
            let words = split(request);
            WORDS.iter().filter(|w| matches(w.0, &[], &words)).map(|w| w.0).collect()
        };
        assert_eq!(groups("Rispondi a Marta e proponi giovedì alle 15"), ["Gmail", "Calendar"]);
        assert_eq!(groups("Ho posta non letta?"), ["Gmail"]);
        assert_eq!(groups("Quanti iscritti ha il canale?"), ["YouTube"]);
        assert!(groups("Cerca una ricetta con le zucchine").is_empty());
        let server = tool("Note mie", Kind::Write, "mcp_Note_mie_crea_nota", "", "", &[]);
        assert!(matches("Note mie", &[&server], &split("aggiungi una nota")));
        assert!(!matches("Note mie", &[&server], &split("che tempo fa")));
    }
}
