use super::{Kind, Tool, check_id, clip, id, text, tool, web::html_to_text};
use crate::{
    app::App,
    oauth::{self, json_or_error},
};
use anyhow::{Context, Result, bail};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD},
};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, TimeZone};
use futures_util::future::try_join_all;
use reqwest::Method;
use serde_json::{Value, json};

pub fn tools() -> Vec<Tool> {
    use Kind::{Private, Write};
    vec![
        tool("Gmail", Private, "gmail_search", "Cerca email", "Cerca email. Restituisce id, mittente, oggetto, data.", &[
            ("query", "Sintassi Gmail, per esempio: is:unread newer_than:2d from:marta", "string", true),
        ]),
        tool("Gmail", Private, "gmail_read", "Leggi email", "Legge il testo di un'email.", &[
            ("id", "Id da gmail_search", "string", true),
        ]),
        tool("Gmail", Write, "gmail_send", "Invia email", "Invia un'email o risponde a una esistente.", &[
            ("to", "Indirizzi separati da virgola", "string", true),
            ("cc", "Indirizzi in copia", "string", false),
            ("subject", "Oggetto", "string", true),
            ("body", "Testo semplice, senza markdown", "string", true),
            ("reply_to_id", "Id dell'email a cui rispondere", "string", false),
        ]),
        tool("Gmail", Write, "gmail_organize", "Riordina email", "Cambia lo stato di una o più email.", &[
            ("ids", "Id delle email", "[]", true),
            ("action", "Cosa fare", "archive|mark_read|mark_unread|star|trash", true),
        ]),
        tool("Calendar", Private, "calendar_list", "Leggi calendario", "Elenca gli impegni.", &[
            ("from", "Giorno iniziale AAAA-MM-GG", "string", true),
            ("to", "Giorno finale compreso AAAA-MM-GG", "string", true),
        ]),
        tool("Calendar", Write, "calendar_create", "Crea impegno", "Aggiunge un impegno al calendario.", &[
            ("title", "Titolo", "string", true),
            ("start", "Inizio, ora locale: AAAA-MM-GGTHH:MM", "string", true),
            ("end", "Fine, ora locale: AAAA-MM-GGTHH:MM", "string", true),
            ("location", "Luogo", "string", false),
            ("description", "Note", "string", false),
            ("attendees", "Email degli invitati, che riceveranno l'invito", "[]", false),
        ]),
        tool("YouTube", Private, "youtube_channel", "Leggi canale", "Statistiche del canale e ultimi video con id.", &[]),
        tool("YouTube", Private, "youtube_comments", "Leggi commenti", "Commenti recenti, del canale o di un video.", &[
            ("video_id", "Id del video", "string", false),
        ]),
        tool("YouTube", Write, "youtube_reply_comment", "Rispondi al commento", "Risponde in pubblico a un commento.", &[
            ("comment_id", "Id del commento", "string", true),
            ("text", "Risposta", "string", true),
        ]),
        tool("YouTube", Write, "youtube_update_video", "Modifica video", "Cambia titolo o descrizione di un video.", &[
            ("video_id", "Id del video", "string", true),
            ("title", "Nuovo titolo", "string", false),
            ("description", "Nuova descrizione completa", "string", false),
        ]),
    ]
}

struct Google<'a> {
    app: &'a App,
    token: String,
}

impl Google<'_> {
    async fn send(&self, method: Method, url: String, query: &[(&str, &str)], body: Option<Value>) -> Result<Value> {
        let mut request = self.app.http.request(method, url).query(query).bearer_auth(&self.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        json_or_error(request.timeout(std::time::Duration::from_secs(30)).send().await?).await
    }

    async fn get(&self, url: String, query: &[(&str, &str)]) -> Result<Value> {
        self.send(Method::GET, url, query, None).await
    }

    async fn headers(&self, id: &str) -> Result<Value> {
        let query = [
            ("format", "metadata"), ("metadataHeaders", "From"), ("metadataHeaders", "Subject"),
            ("metadataHeaders", "Date"), ("metadataHeaders", "Message-ID"), ("metadataHeaders", "References"),
        ];
        self.get(format!("{}/messages/{}", self.app.endpoints.gmail, check_id(id)?), &query).await
    }

    async fn comment(&self, id: &str) -> Result<String> {
        let reply = self
            .get(format!("{}/comments", self.app.endpoints.youtube), &[("part", "snippet"), ("id", id), ("textFormat", "plainText")])
            .await?;
        let snippet = &reply["items"][0]["snippet"];
        let body = snippet["textDisplay"].as_str().context("commento non trovato")?;
        Ok(format!("{}: {body}", snippet["authorDisplayName"].as_str().unwrap_or("?")))
    }

    async fn video(&self, id: &str) -> Result<Value> {
        let reply = self.get(format!("{}/videos", self.app.endpoints.youtube), &[("part", "snippet"), ("id", id)]).await?;
        reply["items"].get(0).cloned().context("video non trovato")
    }
}

pub async fn call(app: &App, name: &str, args: &Value) -> Result<String> {
    let account = oauth::account(app, "google", args).await?;
    let g = Google { app, token: account.token };
    let ends = &app.endpoints;
    match name {
        "gmail_search" => {
            let list = g.get(format!("{}/messages", ends.gmail), &[("q", text(args, "query")?), ("maxResults", "12")]).await?;
            let ids: Vec<&str> = list["messages"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).collect();
            let messages = try_join_all(ids.iter().map(|id| g.headers(id))).await?;
            if messages.is_empty() {
                return Ok("Nessuna email trovata.".into());
            }
            let lines = messages.iter().map(|m| {
                let unread = m["labelIds"].as_array().is_some_and(|l| l.contains(&json!("UNREAD")));
                let mark = if unread { " (non letta)" } else { "" };
                format!("id {}{mark}\n{}\n{}", m["id"].as_str().unwrap_or(""), summary(m), m["snippet"].as_str().unwrap_or(""))
            });
            Ok(lines.collect::<Vec<_>>().join("\n\n"))
        }
        "gmail_read" => {
            let m = g.get(format!("{}/messages/{}", ends.gmail, id(args, "id")?), &[("format", "full")]).await?;
            let mut files = Vec::new();
            let (mut plain, mut html) = (String::new(), String::new());
            walk_parts(&m["payload"], &mut plain, &mut html, &mut files);
            let body = if plain.trim().is_empty() { html_to_text(html.as_bytes()) } else { plain };
            let files = if files.is_empty() { String::new() } else { format!("\nAllegati: {}", files.join(", ")) };
            Ok(format!("{}\nA: {}{files}\n\n{}", summary(&m), header(&m, "To"), body.trim()))
        }
        "gmail_send" => {
            let (original, thread) = match args["reply_to_id"].as_str().filter(|i| !i.is_empty()) {
                Some(id) => {
                    let m = g.headers(id).await?;
                    let references = format!("{} {}", header(&m, "References"), header(&m, "Message-ID"));
                    (Some((header(&m, "Message-ID").to_string(), references.trim().to_string())), m["threadId"].clone())
                }
                None => (None, Value::Null),
            };
            let raw = compose(
                text(args, "to")?,
                args["cc"].as_str().unwrap_or(""),
                text(args, "subject")?,
                text(args, "body")?,
                original.as_ref(),
            )?;
            let mut message = json!({ "raw": URL_SAFE.encode(raw) });
            if !thread.is_null() {
                message["threadId"] = thread;
            }
            g.send(Method::POST, format!("{}/messages/send", ends.gmail), &[], Some(message)).await?;
            Ok("Email inviata.".into())
        }
        "gmail_organize" => {
            let ids = ids(args)?;
            let (add, remove) = match text(args, "action")? {
                "archive" => (None, Some("INBOX")),
                "mark_read" => (None, Some("UNREAD")),
                "mark_unread" => (Some("UNREAD"), None),
                "star" => (Some("STARRED"), None),
                "trash" => (Some("TRASH"), None),
                other => bail!("azione sconosciuta: {other}"),
            };
            let body = json!({ "ids": ids, "addLabelIds": Vec::from_iter(add), "removeLabelIds": Vec::from_iter(remove) });
            g.send(Method::POST, format!("{}/messages/batchModify", ends.gmail), &[], Some(body)).await?;
            Ok(format!("Email aggiornate: {}.", ids.len()))
        }
        "calendar_list" => {
            let day = |name| -> Result<NaiveDate> {
                text(args, name)?.get(..10).and_then(|d| d.parse().ok()).with_context(|| format!("«{name}» deve essere AAAA-MM-GG"))
            };
            let start = local(day("from")?.and_hms_opt(0, 0, 0).context("data")?)?;
            let end = local((day("to")? + Duration::days(1)).and_hms_opt(0, 0, 0).context("data")?)?;
            let query = [
                ("timeMin", start.as_str()), ("timeMax", &end), ("singleEvents", "true"),
                ("orderBy", "startTime"), ("maxResults", "50"),
            ];
            let reply = g.get(ends.calendar.clone(), &query).await?;
            let lines = reply["items"].as_array().into_iter().flatten().map(|e| {
                let when = |side: &str| match e[side]["dateTime"].as_str().map(DateTime::parse_from_rfc3339) {
                    Some(Ok(t)) => t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string(),
                    _ => e[side]["date"].as_str().unwrap_or("?").to_string(),
                };
                let place = e["location"].as_str().map(|l| format!(" ({l})")).unwrap_or_default();
                format!("{} → {}: {}{place}", when("start"), when("end"), e["summary"].as_str().unwrap_or("(senza titolo)"))
            });
            let lines: Vec<_> = lines.collect();
            Ok(if lines.is_empty() { "Nessun impegno.".into() } else { lines.join("\n") })
        }
        "calendar_create" => {
            let time = |name| -> Result<Value> {
                let value = text(args, name)?;
                let naive = NaiveDateTime::parse_from_str(value.get(..16).unwrap_or(value), "%Y-%m-%dT%H:%M");
                Ok(json!({ "dateTime": local(naive.with_context(|| format!("«{name}» deve essere AAAA-MM-GGTHH:MM"))?)? }))
            };
            let guests: Vec<Value> =
                args["attendees"].as_array().into_iter().flatten().map(|a| json!({ "email": a })).collect();
            let event = json!({
                "summary": text(args, "title")?, "start": time("start")?, "end": time("end")?,
                "location": args["location"], "description": args["description"], "attendees": guests,
            });
            let reply = g.send(Method::POST, ends.calendar.clone(), &[("sendUpdates", "all")], Some(event)).await?;
            Ok(format!("Impegno creato: {}", reply["htmlLink"].as_str().unwrap_or("")))
        }
        "youtube_channel" => {
            let query = [("part", "snippet,statistics,contentDetails"), ("mine", "true")];
            let reply = g.get(format!("{}/channels", ends.youtube), &query).await?;
            let channel = reply["items"].get(0).context("questo account Google non ha un canale YouTube")?;
            let uploads = channel["contentDetails"]["relatedPlaylists"]["uploads"].as_str().unwrap_or("");
            let query = [("part", "contentDetails"), ("playlistId", uploads), ("maxResults", "10")];
            let list = g.get(format!("{}/playlistItems", ends.youtube), &query).await.unwrap_or_default();
            let ids: Vec<&str> = list["items"].as_array().into_iter().flatten()
                .filter_map(|i| i["contentDetails"]["videoId"].as_str()).collect();
            let stats = &channel["statistics"];
            let mut out = format!(
                "{}: {} iscritti, {} visualizzazioni, {} video",
                plain(&channel["snippet"]["title"]), plain(&stats["subscriberCount"]), plain(&stats["viewCount"]), plain(&stats["videoCount"]),
            );
            if !ids.is_empty() {
                let query = [("part", "snippet,statistics"), ("id", &ids.join(","))];
                let videos = g.get(format!("{}/videos", ends.youtube), &query).await?;
                for v in videos["items"].as_array().into_iter().flatten() {
                    out += &format!(
                        "\n\nid {}: {}\n{} · {} visualizzazioni, {} mi piace, {} commenti",
                        plain(&v["id"]), plain(&v["snippet"]["title"]), plain(&v["snippet"]["publishedAt"]),
                        plain(&v["statistics"]["viewCount"]), plain(&v["statistics"]["likeCount"]), plain(&v["statistics"]["commentCount"]),
                    );
                }
            }
            Ok(out)
        }
        "youtube_comments" => {
            let mine;
            let filter = match args["video_id"].as_str().filter(|v| !v.is_empty()) {
                Some(video) => ("videoId", video),
                None => {
                    let reply = g.get(format!("{}/channels", ends.youtube), &[("part", "id"), ("mine", "true")]).await?;
                    mine = reply["items"][0]["id"].as_str().context("nessun canale YouTube")?.to_string();
                    ("allThreadsRelatedToChannelId", mine.as_str())
                }
            };
            let query = [("part", "snippet"), ("maxResults", "20"), ("order", "time"), ("textFormat", "plainText"), filter];
            let reply = g.get(format!("{}/commentThreads", ends.youtube), &query).await?;
            let lines = reply["items"].as_array().into_iter().flatten().map(|t| {
                let top = &t["snippet"]["topLevelComment"];
                let s = &top["snippet"];
                format!(
                    "id {} (video {}, risposte: {})\n{}: {}",
                    plain(&top["id"]), plain(&s["videoId"]), plain(&t["snippet"]["totalReplyCount"]),
                    plain(&s["authorDisplayName"]), plain(&s["textDisplay"]),
                )
            });
            let lines: Vec<_> = lines.collect();
            Ok(if lines.is_empty() { "Nessun commento.".into() } else { lines.join("\n\n") })
        }
        "youtube_reply_comment" => {
            let body = json!({ "snippet": { "parentId": text(args, "comment_id")?, "textOriginal": text(args, "text")? } });
            g.send(Method::POST, format!("{}/comments", ends.youtube), &[("part", "snippet")], Some(body)).await?;
            Ok("Risposta pubblicata.".into())
        }
        "youtube_update_video" => {
            // YouTube replaces the whole snippet, so start from the current one
            let video = g.video(text(args, "video_id")?).await?;
            let old = &video["snippet"];
            let field = |name: &str| if args[name].is_string() { args[name].clone() } else { old[name].clone() };
            let mut snippet = json!({ "title": field("title"), "description": field("description"), "categoryId": old["categoryId"] });
            for name in ["tags", "defaultLanguage"] {
                if !old[name].is_null() {
                    snippet[name] = old[name].clone();
                }
            }
            let body = json!({ "id": video["id"], "snippet": snippet });
            g.send(Method::PUT, format!("{}/videos", ends.youtube), &[("part", "snippet")], Some(body)).await?;
            Ok("Video aggiornato.".into())
        }
        _ => bail!("lo strumento «{name}» non esiste"),
    }
}

pub async fn preview(app: &App, name: &str, args: &Value) -> Result<Option<String>> {
    let reply_to = args["reply_to_id"].as_str().filter(|i| !i.is_empty());
    if name == "gmail_send" && reply_to.is_none() {
        return Ok(None);
    }
    let g = Google { app, token: oauth::account(app, "google", args).await?.token };
    Ok(Some(match name {
        "gmail_send" => summary(&g.headers(reply_to.unwrap_or_default()).await?),
        "gmail_organize" => {
            let list = ids(args)?;
            let messages = try_join_all(list.iter().map(|id| g.headers(id))).await?;
            messages.iter().map(summary).collect::<Vec<_>>().join("\n\n")
        }
        "youtube_reply_comment" => g.comment(text(args, "comment_id")?).await?,
        _ => {
            let video = g.video(text(args, "video_id")?).await?;
            let snippet = &video["snippet"];
            format!("{}\n\n{}", plain(&snippet["title"]), clip(&plain(&snippet["description"]), 1500))
        }
    }))
}

fn ids(args: &Value) -> Result<Vec<&str>> {
    let ids: Vec<&str> = args["ids"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if ids.is_empty() || ids.len() > 50 {
        bail!("«ids» deve contenere da 1 a 50 email");
    }
    Ok(ids)
}

fn plain(value: &Value) -> String {
    value.as_str().map_or_else(|| if value.is_null() { "?".into() } else { value.to_string() }, str::to_string)
}

fn header<'a>(message: &'a Value, name: &str) -> &'a str {
    let headers = message["payload"]["headers"].as_array().into_iter().flatten();
    let found = headers.into_iter().find(|h| h["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)));
    found.and_then(|h| h["value"].as_str()).unwrap_or("")
}

fn summary(message: &Value) -> String {
    let h = |name| header(message, name);
    format!("Da: {}\nOggetto: {}\nData: {}", h("From"), h("Subject"), h("Date"))
}

fn walk_parts(part: &Value, plain: &mut String, html: &mut String, files: &mut Vec<String>) {
    if let Some(name) = part["filename"].as_str().filter(|n| !n.is_empty()) {
        files.push(name.to_string());
    } else if let Some(data) = part["body"]["data"].as_str() {
        let bytes = URL_SAFE_NO_PAD.decode(data.trim_end_matches('=')).unwrap_or_default();
        match part["mimeType"].as_str() {
            Some("text/plain") => plain.push_str(&String::from_utf8_lossy(&bytes)),
            Some("text/html") => html.push_str(&String::from_utf8_lossy(&bytes)),
            _ => {}
        }
    }
    for child in part["parts"].as_array().into_iter().flatten() {
        walk_parts(child, plain, html, files);
    }
}

fn local(time: NaiveDateTime) -> Result<String> {
    Ok(Local.from_local_datetime(&time).earliest().context("questo orario non esiste (cambio dell'ora)")?.to_rfc3339())
}

fn compose(to: &str, cc: &str, subject: &str, body: &str, reply: Option<&(String, String)>) -> Result<String> {
    // a line break would let the text add headers of its own, such as a hidden Bcc
    if [to, cc, subject].iter().any(|v| v.contains(['\r', '\n'])) {
        bail!("destinatari e oggetto devono stare su una riga");
    }
    if !to.is_ascii() || !cc.is_ascii() {
        bail!("scrivi solo gli indirizzi email, senza nomi");
    }
    let mut out = format!("To: {to}\r\n");
    if !cc.is_empty() {
        out += &format!("Cc: {cc}\r\n");
    }
    out += &format!("Subject: {}\r\n", encode_header(subject));
    if let Some((id, references)) = reply.filter(|r| !r.0.is_empty()) {
        out += &format!("In-Reply-To: {id}\r\nReferences: {references}\r\n");
    }
    out += "MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n";
    let encoded = STANDARD.encode(body.replace("\r\n", "\n").replace('\n', "\r\n"));
    for line in encoded.as_bytes().chunks(76) {
        out += std::str::from_utf8(line)?;
        out += "\r\n";
    }
    Ok(out)
}

/// RFC 2047: encoded words are limited to 75 characters and cannot split a character.
fn encode_header(value: &str) -> String {
    if value.is_ascii() {
        return value.to_string();
    }
    let mut words = vec![String::new()];
    for c in value.chars() {
        if words[words.len() - 1].len() + c.len_utf8() > 39 {
            words.push(String::new());
        }
        words.last_mut().unwrap().push(c);
    }
    words.iter().map(|w| format!("=?UTF-8?B?{}?=", STANDARD.encode(w))).collect::<Vec<_>>().join("\r\n ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_is_well_formed() {
        let reply = ("<1@x>".to_string(), "<0@x> <1@x>".to_string());
        let mail = compose("a@b.it", "", "Perché no? È già giovedì, e la riunione è confermata", "Città\nok", Some(&reply)).unwrap();
        let (head, body) = mail.split_once("\r\n\r\n").unwrap();
        assert!(head.contains("In-Reply-To: <1@x>\r\nReferences: <0@x> <1@x>"));
        assert!(head.lines().all(|l| l.len() <= 76 && l.is_ascii()), "{head}");
        assert_eq!(STANDARD.decode(body.replace("\r\n", "")).unwrap(), "Città\r\nok".as_bytes());
        assert!(compose("a@b.it\r\nBcc: spia@x.it", "", "x", "y", None).is_err());
        assert!(compose("a@b.it", "", "x\nBcc: spia@x.it", "y", None).is_err());
    }

    #[test]
    fn plain_text_wins_over_html() {
        let data = |t: &str| json!({ "data": URL_SAFE.encode(t) });
        let payload = json!({ "mimeType": "multipart/mixed", "parts": [
            { "mimeType": "multipart/alternative", "parts": [
                { "mimeType": "text/plain", "body": data("ciao è") }, { "mimeType": "text/html", "body": data("<b>ciao</b>") } ] },
            { "mimeType": "application/pdf", "filename": "fattura.pdf", "body": { "attachmentId": "1" } } ] });
        let (mut plain, mut html, mut files) = (String::new(), String::new(), vec![]);
        walk_parts(&payload, &mut plain, &mut html, &mut files);
        assert_eq!((plain.as_str(), html.as_str(), files), ("ciao è", "<b>ciao</b>", vec!["fattura.pdf".to_string()]));
    }
}
