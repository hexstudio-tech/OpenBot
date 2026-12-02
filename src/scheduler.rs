use crate::{agent, app::Shared, oauth};
use anyhow::{Context, Result};
use chrono::Local;
use croner::Cron;
use serde_json::Value;
use std::{str::FromStr, time::Duration};

pub fn next_run(cron: &str) -> Result<i64> {
    if cron.split_whitespace().count() != 5 {
        anyhow::bail!("la pianificazione deve avere 5 campi: minuto ora giorno mese giorno-della-settimana");
    }
    let parsed = Cron::from_str(cron).map_err(|e| anyhow::anyhow!("pianificazione non valida: {e}"))?;
    let next = parsed.find_next_occurrence(&Local::now(), false);
    Ok(next.map_err(|e| anyhow::anyhow!("la pianificazione non cade mai: {e}"))?.timestamp())
}

pub async fn run(app: Shared) {
    let mut ticks = 0u32;
    loop {
        if let Err(error) = start_due(&app) {
            eprintln!("automazioni: {error:#}");
        }
        if ticks.is_multiple_of(60 * 24 * 3) // daily, with a tick every 20 seconds
            && let Err(error) = oauth::renew_instagram(&app).await
        {
            eprintln!("rinnovo account: {error:#}");
        }
        ticks = ticks.wrapping_add(1);
        tokio::time::sleep(Duration::from_secs(20)).await;
    }
}

/// Runs missed while the computer was off start once, not once per missed time.
fn start_due(app: &Shared) -> Result<()> {
    for automation in app.db.rows("SELECT * FROM automations WHERE enabled AND next_run <= unixepoch()", [])? {
        if let Err(error) = start(app, &automation) {
            eprintln!("automazione {}: {error:#}", automation["title"]);
        }
    }
    Ok(())
}

pub fn start(app: &Shared, automation: &Value) -> Result<i64> {
    let text = |name: &str| automation[name].as_str().unwrap_or("");
    let id = automation["id"].as_i64().context("automazione senza id")?;
    // scheduled first: a failure below must not restart it every 20 seconds
    app.db.exec(
        "UPDATE automations SET last_run = unixepoch(), next_run = ? WHERE id = ?",
        (next_run(text("cron")).ok(), id),
    )?;
    agent::create(app, text("title"), text("prompt"), &[], Some(id))
}

#[cfg(test)]
mod tests {
    #[test]
    fn schedules() {
        let next = super::next_run("0 8 * * *").unwrap() - crate::app::now();
        assert!((1..=90_000).contains(&next)); // up to 25 hours when clocks change
        for wrong in ["", "domani", "* * * * * *", "99 8 * * *", "0 0 31 2 *"] {
            assert!(super::next_run(wrong).is_err(), "{wrong}");
        }
    }
}
