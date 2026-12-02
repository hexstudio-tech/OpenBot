mod agent;
mod api;
mod app;
mod auth;
mod db;
mod history;
mod llm;
mod oauth;
mod push;
mod scheduler;
mod serve;
#[cfg(test)]
mod tests;
mod tools;

use anyhow::{Context, Result, bail};
use std::{env, net::SocketAddr, path::PathBuf};

const HELP: &str = "OpenBot: agente IA personale per modelli locali

  openbot                  avvia il server
  openbot reset-password   cancella la password e scollega tutti i dispositivi

Variabili d'ambiente:
  OPENBOT_ADDR   indirizzo e porta (127.0.0.1:7777)
  OPENBOT_DATA   cartella dei dati (~/.local/share/openbot)";

#[tokio::main]
async fn main() -> Result<()> {
    let dir = match (env::var_os("OPENBOT_DATA"), env::var_os("HOME")) {
        (Some(dir), _) => PathBuf::from(dir),
        (None, Some(home)) => PathBuf::from(home).join(".local/share/openbot"),
        _ => bail!("imposta OPENBOT_DATA"),
    };
    let command = env::args().nth(1);
    if !matches!(command.as_deref(), None | Some("reset-password")) {
        println!("{HELP}");
        return Ok(());
    }
    let app =
        app::App::open(&dir, Default::default()).with_context(|| format!("cartella dei dati {}", dir.display()))?;
    let addr: SocketAddr =
        env::var("OPENBOT_ADDR").unwrap_or("127.0.0.1:7777".into()).parse().context("OPENBOT_ADDR non valido")?;
    if command.is_some() {
        auth::reset(&app)?;
    }
    if let Some(code) = auth::setup_code(&app)? {
        println!("Per configurare OpenBot apri http://{addr}/#/setup?code={code}");
        println!("Da un altro indirizzo usa il codice {code}");
    }
    if command.is_some() {
        return Ok(());
    }

    let listener = tokio::net::TcpListener::bind(addr).await.with_context(|| format!("porta occupata: {addr}"))?;
    agent::recover(&app)?; // after taking the port: another instance may be working on the same data
    tokio::spawn(scheduler::run(app.clone()));
    println!("OpenBot è attivo su http://{addr}");
    // open WebSockets never end by themselves, so stop without waiting for them
    tokio::select! {
        served = async { axum::serve(listener, api::router(app)).await } => served?,
        _ = tokio::signal::ctrl_c() => {}
    }
    Ok(())
}
