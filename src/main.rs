// on Windows a double click must not open a black window; the interface is in the browser
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actions;
mod agent;
mod api;
mod app;
mod auth;
mod chatgpt;
mod db;
mod download;
mod engine;
mod hardware;
mod history;
mod library;
mod llm;
mod oauth;
mod power;
mod push;
mod scheduler;
mod serve;
mod services;
mod settings;
mod skills;
mod system;
#[cfg(test)]
mod tests;
mod tools;
mod tunnel;
mod voice;

use anyhow::{Context, Result, bail};
use std::{
    env,
    io::{ErrorKind, IsTerminal},
    net::SocketAddr,
    process::ExitCode,
    time::Duration,
};
use tokio::net::TcpListener;

const HELP: &str = "RustDot: agente IA personale sul tuo computer

  rustdot                  avvia il server e apre l'interfaccia nel browser
  rustdot --background     avvia il server senza aprire il browser
  rustdot autostart        lo avvia da solo all'accensione del computer
  rustdot reset-password   cancella la password e scollega tutti i dispositivi

Variabili d'ambiente:
  RUSTDOT_ADDR   indirizzo e porta (127.0.0.1:7777, o la prima libera dopo)
  RUSTDOT_DATA   cartella dei dati";

/// What to do once the server has stopped.
#[derive(Clone, Copy, PartialEq)]
pub enum End {
    Quit,
    Restart,
}

#[tokio::main]
async fn main() -> ExitCode {
    match start().await {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error:#}");
            // without a terminal this is the only place to look
            if let Ok(dir) = system::data_dir() {
                std::fs::write(dir.join("errore.txt"), format!("{error:#}\n")).ok();
            }
            ExitCode::FAILURE
        }
    }
}

async fn start() -> Result<ExitCode> {
    let dir = system::data_dir()?;
    let command = env::args().nth(1).unwrap_or_default();
    match command.as_str() {
        "" if launched_by_click() => {
            let own = system::install(&dir)?;
            if env::current_exe()?.canonicalize()? != own.canonicalize()? {
                std::process::Command::new(own).spawn()?;
                return Ok(ExitCode::SUCCESS);
            }
        }
        "" | "--background" | "--service" | "reset-password" => {}
        "autostart" => {
            system::set_autostart(&dir, true).await?;
            println!("RustDot si avvierà da solo.");
            return Ok(ExitCode::SUCCESS);
        }
        _ => {
            println!("{HELP}");
            return Ok(ExitCode::SUCCESS);
        }
    }
    let app =
        app::App::open(&dir, Default::default()).with_context(|| format!("cartella dei dati {}", dir.display()))?;
    if command == "reset-password" {
        auth::reset(&app)?;
        let url = welcome(&app, &app.db.setting("local_url")?.unwrap_or("http://127.0.0.1:7777".into()))?;
        system::open_browser(&url).await;
        return Ok(ExitCode::SUCCESS);
    }

    let interactive = command.is_empty();
    // a development build, or other data, must not take the place of the owner's program
    if !cfg!(debug_assertions) && env::var_os("RUSTDOT_DATA").is_none() {
        let added = if interactive { system::install(&dir).map(drop) } else { Ok(()) };
        if let Err(error) = async {
            added?;
            system::add_to_menu(&dir).await
        }
        .await
        {
            eprintln!("menù delle app: {error:#}");
        }
    }
    let Some(listener) = listen(&app, interactive).await? else { return Ok(ExitCode::SUCCESS) };
    let mut addr = listener.local_addr()?;
    if addr.ip().is_unspecified() {
        addr.set_ip([127, 0, 0, 1].into());
    }
    app.addr.set(addr).ok(); // set only here
    app.db.set_setting("local_url", &format!("http://{addr}"))?;
    agent::recover(&app)?; // after taking the port: another instance may be working on the same data
    let url = welcome(&app, &format!("http://{addr}"))?;
    println!("RustDot è attivo su http://{addr}");
    tokio::spawn(scheduler::run(app.clone()));
    tunnel::start(&app)?;
    if app.db.setting("awake")?.as_deref() == Some("1")
        && let Err(error) = power::keep_awake(&app, true).await
    {
        eprintln!("sospensione: {error:#}");
    }

    let mut ending = app.ending.subscribe();
    let server = tokio::spawn({
        let app = app.clone();
        async move { axum::serve(listener, api::router(app)).await }
    });
    if interactive {
        system::open_browser(&url).await;
    }
    // open WebSockets never end by themselves, so stop without waiting for them
    let end = tokio::select! {
        served = server => { served??; End::Quit }
        _ = system::stop_signal() => End::Quit,
        _ = ending.changed() => ending.borrow().unwrap_or(End::Quit),
    };
    if end == End::Restart {
        if command == "--service" {
            return Ok(ExitCode::FAILURE); // the system starts it again
        }
        std::process::Command::new(system::bin(&dir, "rustdot")).arg("--background").spawn()?;
    }
    Ok(ExitCode::SUCCESS)
}

/// Opened from a desktop instead of a terminal. Downloads get deleted or forgotten: the program that
/// runs is a copy kept with the data, which is also the one that gets updated.
fn launched_by_click() -> bool {
    if cfg!(debug_assertions) {
        return false;
    }
    let bundle = env::current_exe().is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS"));
    let desktop = env::var_os("DISPLAY").is_some() || env::var_os("WAYLAND_DISPLAY").is_some();
    cfg!(windows) || bundle || (cfg!(target_os = "linux") && desktop && !std::io::stdout().is_terminal())
}

/// The address to open first. Until there is a password it contains the code to choose one.
fn welcome(app: &app::App, url: &str) -> Result<String> {
    let Some(code) = auth::setup_code(app)? else { return Ok(url.to_string()) };
    println!("Per configurare RustDot apri {url}/#/setup?code={code}");
    println!("Da un altro indirizzo usa il codice {code}");
    Ok(format!("{url}/#/setup?code={code}"))
}

/// Takes the port, or shows the RustDot that already has it.
async fn listen(app: &app::App, interactive: bool) -> Result<Option<TcpListener>> {
    let addresses: Vec<SocketAddr> = match env::var("RUSTDOT_ADDR") {
        Ok(addr) => vec![addr.parse().context("RUSTDOT_ADDR non valido")?],
        Err(_) => (7777..7787).map(|port| ([127, 0, 0, 1], port).into()).collect(),
    };
    for addr in addresses {
        // after an update the previous version may still be closing
        for _ in 0..40 {
            match TcpListener::bind(addr).await {
                Ok(listener) => return Ok(Some(listener)),
                Err(e) if matches!(e.kind(), ErrorKind::AddrInUse | ErrorKind::PermissionDenied) => {}
                Err(e) => return Err(e).with_context(|| format!("indirizzo {addr}")),
            }
            let url = format!("http://{addr}");
            let state = app.http.get(format!("{url}/api/state")).timeout(Duration::from_secs(3)).send().await;
            if !state.is_ok_and(|r| r.headers().contains_key("x-rustdot")) {
                break; // some other program
            }
            if interactive {
                // with the code, or whoever closed the first page could not choose the password any more
                system::open_browser(&welcome(app, &url)?).await;
                return Ok(None);
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
    bail!("porta occupata: chiudi l'altro programma o imposta RUSTDOT_ADDR")
}
