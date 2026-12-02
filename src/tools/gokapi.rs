//! Files shared through the owner's Gokapi server.
use super::{Kind, Tool, id, text, tool};
use crate::{app::App, oauth::json_or_error, services};
use anyhow::{Context, Result, bail};
use reqwest::multipart::{Form, Part};
use serde_json::Value;
use std::time::Duration;

pub fn tools() -> Vec<Tool> {
    let group = "File (Gokapi)";
    let limits = [
        ("days", "Giorni di validità del link, 0 = senza scadenza. Se manca: 7", "integer", false),
        ("downloads", "Numero massimo di download, 0 = senza limite. Se manca: 0", "integer", false),
        ("password", "Password per scaricare, solo se l'utente la chiede", "string", false),
    ];
    let share = [&[("file", "Nome del file o della foto allegata", "string", true)][..], &limits].concat();
    let write = [
        &[
            ("filename", "Nome con estensione, per esempio appunti.md", "string", true),
            ("text", "Contenuto completo", "string", true),
        ][..],
        &limits,
    ]
    .concat();
    vec![
        tool(group, Kind::Private, "gokapi_list", "Elenca file", "File condivisi, con link, scadenza e download.", &[]),
        tool(
            group,
            Kind::Write,
            "gokapi_share",
            "Condividi file",
            "Carica un file allegato dall'utente e restituisce il link per scaricarlo.",
            &share,
        ),
        tool(
            group,
            Kind::Write,
            "gokapi_write",
            "Crea e condividi file",
            "Crea un file di testo (txt, md, csv, html…) e restituisce il link per scaricarlo.",
            &write,
        ),
        tool(
            group,
            Kind::Write,
            "gokapi_delete",
            "Elimina file condiviso",
            "Elimina un file condiviso: il suo link smette di funzionare.",
            &[("file_id", "Id del file", "string", true)],
        ),
    ]
}

/// The name people know, without the random part added when it was attached.
fn shown(stored: &str) -> &str {
    stored.split_once('-').map_or(stored, |(_, name)| name)
}

pub async fn call(app: &App, name: &str, args: &Value) -> Result<String> {
    let service = services::find(app, "gokapi")?.context("Gokapi non è collegato")?;
    let wait = Duration::from_secs(30);
    match name {
        "gokapi_list" => {
            let list = files(app, &service).await?;
            let lines = list.iter().map(|f| {
                let field = |k: &str| f[k].as_str().unwrap_or("").to_string();
                let limit =
                    |unlimited: &str, value: String| if f[unlimited] == true { "nessuno".into() } else { value };
                format!(
                    "id {} · {} · {}\nscade: {} · download rimasti: {} · scaricato {} volte\n{}",
                    field("Id"),
                    field("Name"),
                    field("Size"),
                    limit("UnlimitedTime", field("ExpireAtString")),
                    limit("UnlimitedDownloads", f["DownloadsRemaining"].to_string()),
                    f["DownloadCount"],
                    field("UrlDownload"),
                )
            });
            let lines: Vec<_> = lines.collect();
            Ok(if lines.is_empty() { "Nessun file condiviso.".into() } else { lines.join("\n\n") })
        }
        "gokapi_share" | "gokapi_write" => {
            let part = if name == "gokapi_write" {
                Part::text(text(args, "text")?.to_string()).file_name(text(args, "filename")?.to_string())
            } else {
                let stored = id(args, "file")?;
                let path = app.attachment_path(stored)?;
                if !path.is_file() {
                    bail!("il file «{stored}» non esiste: l'utente deve allegarlo alla conversazione");
                }
                Part::file(path).await?.file_name(shown(stored).to_string())
            };
            let mut form = Form::new()
                .text("expiryDays", number(args, "days", 7)?.to_string())
                .text("allowedDownloads", number(args, "downloads", 0)?.to_string());
            if let Some(password) = args["password"].as_str().filter(|p| !p.is_empty()) {
                form = form.text("password", password.to_string());
            }
            let request = app.http.post(format!("{}/api/files/add", service.url)).header("apikey", &service.token);
            let request = request.multipart(form.part("file", part)).timeout(Duration::from_secs(600));
            let reply = json_or_error(request.send().await?).await?;
            let link = reply["FileInfo"]["UrlDownload"].as_str().context("Gokapi non ha restituito il link")?;
            Ok(format!("File condiviso. Link da dare all'utente: {link}"))
        }
        "gokapi_delete" => {
            let request = app.http.delete(format!("{}/api/files/delete", service.url)).header("apikey", &service.token);
            json_or_error(request.header("id", id(args, "file_id")?).timeout(wait).send().await?).await?;
            Ok("File eliminato.".into())
        }
        _ => bail!("lo strumento «{name}» non esiste"),
    }
}

/// Models send numbers both as text and as numbers.
fn number(args: &Value, name: &str, default: u64) -> Result<u64> {
    match &args[name] {
        Value::Null => Ok(default),
        value => {
            let number = value.as_u64().or_else(|| value.as_str()?.trim().parse().ok());
            number.with_context(|| format!("«{name}» deve essere un numero"))
        }
    }
}

async fn files(app: &App, service: &services::Service) -> Result<Vec<Value>> {
    let request = app.http.get(format!("{}/api/files/list", service.url)).header("apikey", &service.token);
    let reply = json_or_error(request.timeout(Duration::from_secs(30)).send().await?).await?;
    Ok(reply.as_array().cloned().unwrap_or_default()) // null when there are none
}

pub async fn preview(app: &App, name: &str, args: &Value) -> Result<Option<String>> {
    if name == "gokapi_share" {
        let stored = id(args, "file")?;
        let size = tokio::fs::metadata(app.attachment_path(stored)?).await.context("il file non esiste")?.len();
        return Ok(Some(format!("{}\n{:.1} MB", shown(stored), size as f64 / 1e6)));
    }
    let service = services::find(app, "gokapi")?.context("Gokapi non è collegato")?;
    let list = files(app, &service).await?;
    let file = list.iter().find(|f| f["Id"] == args["file_id"]).context("file non trovato")?;
    let field = |k: &str| file[k].as_str().unwrap_or("?");
    Ok(Some(format!("{}\n{} · {}", field("Name"), field("Size"), field("UrlDownload"))))
}
