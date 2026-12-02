use super::{Kind, Tool, check_id, id, text, tool};
use crate::{
    app::App,
    oauth::{self, json_or_error},
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::time::Duration;

pub fn tools() -> Vec<Tool> {
    use Kind::{Private, Write};
    vec![
        tool(
            "Instagram",
            Private,
            "instagram_posts",
            "Leggi profilo",
            "Follower e ultimi post con id, mi piace e commenti.",
            &[],
        ),
        tool(
            "Instagram",
            Private,
            "instagram_comments",
            "Leggi commenti",
            "Commenti di un post.",
            &[("post_id", "Id del post", "string", true)],
        ),
        tool(
            "Instagram",
            Write,
            "instagram_reply_comment",
            "Rispondi al commento",
            "Risponde in pubblico a un commento.",
            &[("comment_id", "Id del commento", "string", true), ("text", "Risposta", "string", true)],
        ),
        tool(
            "Instagram",
            Write,
            "instagram_publish",
            "Pubblica post",
            "Pubblica una foto allegata dall'utente.",
            &[
                ("photo", "Nome della foto allegata, per esempio abc123.jpg", "string", true),
                ("caption", "Didascalia", "string", true),
            ],
        ),
    ]
}

pub async fn call(app: &App, name: &str, args: &Value) -> Result<String> {
    let account = oauth::account(app, "instagram", args).await?;
    let base = &app.endpoints.instagram;
    let get = |path: String, fields: &'static str| {
        let request = app.http.get(format!("{base}/{path}")).query(&[("fields", fields)]).bearer_auth(&account.token);
        async move { json_or_error(request.timeout(Duration::from_secs(30)).send().await?).await }
    };
    let post = |path: String, body: Value| {
        let request = app.http.post(format!("{base}/{path}")).json(&body).bearer_auth(&account.token);
        async move { json_or_error(request.timeout(Duration::from_secs(60)).send().await?).await }
    };
    match name {
        "instagram_posts" => {
            let me = get("me".into(), "followers_count,media_count").await?;
            let posts =
                get("me/media".into(), "id,caption,media_type,permalink,timestamp,like_count,comments_count").await?;
            let mut out = format!("{}: {} follower, {} post", account.label, me["followers_count"], me["media_count"]);
            for p in posts["data"].as_array().into_iter().flatten().take(12) {
                let field = |k: &str| p[k].as_str().unwrap_or("");
                out += &format!(
                    "\n\nid {} · {} · {} mi piace, {} commenti\n{}\n{}",
                    field("id"),
                    field("timestamp"),
                    p["like_count"],
                    p["comments_count"],
                    field("permalink"),
                    field("caption"),
                );
            }
            Ok(out)
        }
        "instagram_comments" => {
            let reply = get(format!("{}/comments", id(args, "post_id")?), "id,text,username,timestamp").await?;
            let lines = reply["data"].as_array().into_iter().flatten().map(|c| {
                let field = |k: &str| c[k].as_str().unwrap_or("?");
                format!("id {} · {}\n{}: {}", field("id"), field("timestamp"), field("username"), field("text"))
            });
            let lines: Vec<_> = lines.collect();
            Ok(if lines.is_empty() { "Nessun commento.".into() } else { lines.join("\n\n") })
        }
        "instagram_reply_comment" => {
            post(format!("{}/replies", id(args, "comment_id")?), json!({ "message": text(args, "text")? })).await?;
            Ok("Risposta pubblicata.".into())
        }
        "instagram_publish" => {
            let photo = id(args, "photo")?;
            if !app.media_path(photo)?.exists() {
                bail!("la foto «{photo}» non esiste: l'utente deve allegarla alla conversazione");
            }
            let site = app.public_url()?;
            if !site.starts_with("https://") {
                bail!(
                    "Instagram deve scaricare la foto da un indirizzo pubblico: configura il tunnel Cloudflare e l'indirizzo nelle impostazioni"
                );
            }
            let user = &account.external_id;
            let body = json!({ "image_url": format!("{site}/media/{photo}"), "caption": text(args, "caption")? });
            let container = post(format!("{user}/media"), body).await?;
            let container =
                check_id(container["id"].as_str().context("Instagram non ha accettato la foto")?)?.to_string();
            for _ in 0..60 {
                match get(container.clone(), "status_code").await?["status_code"].as_str() {
                    Some("FINISHED") => {
                        post(format!("{user}/media_publish"), json!({ "creation_id": container })).await?;
                        return Ok("Post pubblicato.".into());
                    }
                    Some("ERROR" | "EXPIRED") => {
                        bail!("Instagram non è riuscito a elaborare la foto. Nessun post pubblicato")
                    }
                    _ => tokio::time::sleep(Duration::from_secs(5)).await,
                }
            }
            bail!("Instagram sta ancora elaborando la foto dopo 5 minuti. Nessun post pubblicato")
        }
        _ => bail!("lo strumento «{name}» non esiste"),
    }
}

pub async fn preview(app: &App, args: &Value) -> Result<String> {
    let account = oauth::account(app, "instagram", args).await?;
    let url = format!("{}/{}", app.endpoints.instagram, id(args, "comment_id")?);
    let request = app.http.get(url).query(&[("fields", "text,username")]).bearer_auth(&account.token);
    let comment = json_or_error(request.timeout(Duration::from_secs(30)).send().await?).await?;
    Ok(format!(
        "{}: {}",
        comment["username"].as_str().unwrap_or("?"),
        comment["text"].as_str().context("commento non trovato")?
    ))
}
