//! Figma. Its API reads and comments but cannot draw, so new designs are kept here and the plugin in
//! web/public/figma inserts them as native layers.
use super::{Kind, Tool, check_id, text, tool};
use crate::{app::App, oauth::json_or_error, services};
use anyhow::{Context, Result, bail};
use reqwest::Url;
use serde_json::{Value, json};
use std::time::Duration;

const FORMAT: &str = "Elemento radice, di tipo frame. Ogni elemento è un oggetto con \"type\": \
\"frame\" (contenitore: dir \"column\" o \"row\", gap, pad, align e justify \"start\", \"center\", \"end\" o \"between\", children), \
\"text\" (text, size, weight 400-700, color) oppure \"rect\" (rettangolo, per immagini e linee). \
Tutti accettano name, w e h (numero di pixel oppure \"fill\"; se mancano si adattano al contenuto), fill, stroke, radius. \
I colori sono #rrggbb. Esempio: {\"type\":\"frame\",\"name\":\"Accesso\",\"w\":390,\"h\":844,\"dir\":\"column\",\"gap\":16,\"pad\":24,\"fill\":\"#ffffff\",\
\"children\":[{\"type\":\"text\",\"text\":\"Bentornato\",\"size\":28,\"weight\":700,\"color\":\"#111827\"},\
{\"type\":\"frame\",\"name\":\"Pulsante\",\"w\":\"fill\",\"h\":48,\"dir\":\"row\",\"align\":\"center\",\"justify\":\"center\",\"fill\":\"#2a3a9b\",\"radius\":8,\
\"children\":[{\"type\":\"text\",\"text\":\"Accedi\",\"size\":16,\"weight\":600,\"color\":\"#ffffff\"}]}]}";

pub fn tools() -> Vec<Tool> {
    let link = ("file", "Link del file Figma, anche di un singolo riquadro", "string", true);
    vec![
        tool(
            "Figma",
            Kind::Private,
            "figma_read",
            "Leggi progetto Figma",
            "Struttura e testi di un file, o del riquadro a cui punta il link.",
            &[link],
        ),
        tool("Figma", Kind::Private, "figma_comments", "Leggi commenti Figma", "Commenti di un file.", &[link]),
        tool(
            "Figma",
            Kind::Private,
            "figma_export",
            "Esporta da Figma",
            "Link a un'immagine PNG del riquadro a cui punta il link.",
            &[link],
        ),
        tool(
            "Figma",
            Kind::Write,
            "figma_comment",
            "Commenta su Figma",
            "Scrive un commento visibile a chi ha accesso al file.",
            &[link, ("text", "Commento", "string", true)],
        ),
        // only stored here: the owner decides whether to insert it in Figma
        tool(
            "Figma",
            Kind::Read,
            "figma_design",
            "Disegna interfaccia",
            "Disegna una schermata. L'utente la vede subito e può inserirla in Figma con il plugin RustDot.",
            &[("title", "Titolo breve", "string", true), ("design", FORMAT, "object", true)],
        ),
    ]
}

/// File key and node of a link like figma.com/design/KEY/Name?node-id=1-2
fn target(args: &Value) -> Result<(String, Option<String>)> {
    let link = text(args, "file")?;
    let Ok(url) = Url::parse(link) else { return Ok((check_id(link)?.to_string(), None)) };
    if !url.host_str().is_some_and(|h| h == "figma.com" || h.ends_with(".figma.com")) {
        bail!("non è un link di Figma");
    }
    let parts: Vec<&str> = url.path_segments().into_iter().flatten().collect();
    let key = match parts[..] {
        [_, _, "branch", branch, ..] => branch,
        ["file" | "design" | "proto" | "board" | "slides", key, ..] => key,
        _ => bail!("il link non punta a un file di Figma"),
    };
    let node = url.query_pairs().find(|(name, _)| name == "node-id").map(|(_, id)| id.replace('-', ":"));
    Ok((check_id(key)?.to_string(), node))
}

pub async fn call(app: &App, name: &str, args: &Value) -> Result<String> {
    if name == "figma_design" {
        return design(app, args);
    }
    let service = services::find(app, "figma")?.context("Figma non è collegato")?;
    let (key, node) = target(args)?;
    let base = &app.endpoints.figma;
    let get = |path: String, query: Vec<(&'static str, String)>| {
        let request = app.http.get(format!("{base}{path}")).query(&query).header("x-figma-token", &service.token);
        async move { json_or_error(request.timeout(Duration::from_secs(60)).send().await?).await }
    };
    match name {
        "figma_read" => {
            let (file, root) = match &node {
                Some(node) => {
                    let query = vec![("ids", node.clone()), ("depth", "6".into())];
                    let file = get(format!("/v1/files/{key}/nodes"), query).await?;
                    let root = file["nodes"][node]["document"].clone();
                    (file, root)
                }
                None => {
                    let file = get(format!("/v1/files/{key}"), vec![("depth", "4".into())]).await?;
                    let root = file["document"].clone();
                    (file, root)
                }
            };
            if root.is_null() {
                bail!("il riquadro non esiste");
            }
            let mut out = format!("File: {}\n", file["name"].as_str().unwrap_or("?"));
            outline(&root, 0, &mut out);
            Ok(out)
        }
        "figma_comments" => {
            let reply = get(format!("/v1/files/{key}/comments"), vec![]).await?;
            let lines = reply["comments"].as_array().into_iter().flatten().map(|c| {
                let state = if c["resolved_at"].is_string() { " (risolto)" } else { "" };
                let field = |v: &Value| v.as_str().unwrap_or("?").to_string();
                format!(
                    "{} · {}{state}\n{}",
                    field(&c["user"]["handle"]),
                    field(&c["created_at"]),
                    field(&c["message"])
                )
            });
            let lines: Vec<_> = lines.collect();
            Ok(if lines.is_empty() { "Nessun commento.".into() } else { lines.join("\n\n") })
        }
        "figma_export" => {
            let node =
                node.context("serve il link di un riquadro: in Figma, tasto destro, Copia link alla selezione")?;
            let query = vec![("ids", node.clone()), ("format", "png".into()), ("scale", "2".into())];
            let reply = get(format!("/v1/images/{key}"), query).await?;
            let url = reply["images"][&node].as_str().context("Figma non è riuscito a creare l'immagine")?;
            Ok(format!("Immagine, valida 30 giorni: {url}"))
        }
        "figma_comment" => {
            let mut body = json!({ "message": text(args, "text")? });
            if let Some(node) = node {
                body["client_meta"] = json!({ "node_id": node, "node_offset": { "x": 0, "y": 0 } });
            }
            let request = app.http.post(format!("{base}/v1/files/{key}/comments")).json(&body);
            let request = request.header("x-figma-token", &service.token).timeout(Duration::from_secs(30));
            json_or_error(request.send().await?).await?;
            Ok("Commento pubblicato.".into())
        }
        _ => bail!("lo strumento «{name}» non esiste"),
    }
}

fn outline(node: &Value, depth: usize, out: &mut String) {
    let field = |k: &str| node[k].as_str().unwrap_or("");
    let size = &node["absoluteBoundingBox"];
    let size = size["width"].as_f64().zip(size["height"].as_f64()).map(|(w, h)| format!(" {w:.0}×{h:.0}"));
    let words = if field("type") == "TEXT" { format!(": «{}»", field("characters")) } else { String::new() };
    let indent = "  ".repeat(depth);
    *out +=
        &format!("{indent}{} {} [{}]{}{words}\n", field("type"), field("name"), field("id"), size.unwrap_or_default());
    for child in node["children"].as_array().into_iter().flatten() {
        outline(child, depth + 1, out);
    }
}

pub async fn preview(app: &App, args: &Value) -> Result<String> {
    let service = services::find(app, "figma")?.context("Figma non è collegato")?;
    let (key, _) = target(args)?;
    let request = app.http.get(format!("{}/v1/files/{key}", app.endpoints.figma)).query(&[("depth", "1")]);
    let request = request.header("x-figma-token", service.token).timeout(Duration::from_secs(30));
    let file = json_or_error(request.send().await?).await?;
    Ok(format!("File: {}", file["name"].as_str().context("file senza nome")?))
}

fn design(app: &App, args: &Value) -> Result<String> {
    // some models write nested objects as text
    let parsed = args["design"].as_str().map(serde_json::from_str::<Value>).transpose();
    let parsed = parsed.context("«design» non è JSON valido")?;
    let root = parsed.as_ref().unwrap_or(&args["design"]);
    if root["type"] != "frame" {
        bail!("l'elemento radice deve essere di tipo frame");
    }
    check(root, 0, &mut 0)?;
    let title = text(args, "title")?;
    let id = app.db.insert("INSERT INTO designs (title, design) VALUES (?, ?)", (title, root.to_string()))?;
    Ok(format!("Disegno {id} pronto. L'utente lo vede qui sotto e lo trova nel plugin RustDot dentro Figma."))
}

/// The error goes back to the model, so it says where and what.
fn check(node: &Value, depth: usize, count: &mut usize) -> Result<()> {
    *count += 1;
    let name = node["name"].as_str().or(node["text"].as_str()).unwrap_or("senza nome");
    if depth > 12 || *count > 400 {
        bail!("disegno troppo grande: al massimo 400 elementi e 12 livelli");
    }
    if !matches!(node["type"].as_str(), Some("frame" | "text" | "rect")) {
        bail!("«{name}»: type deve essere frame, text o rect");
    }
    if node["type"] == "text" && !node["text"].is_string() {
        bail!("«{name}»: manca text");
    }
    for key in ["w", "h", "gap", "pad", "radius", "size", "weight"] {
        let fill = node[key] == "fill" && (key == "w" || key == "h");
        if !node[key].is_null() && !fill && !node[key].as_f64().is_some_and(|n| (0.0..=10_000.0).contains(&n)) {
            bail!("«{name}»: {key} deve essere un numero tra 0 e 10000");
        }
    }
    for key in ["fill", "stroke", "color"] {
        let valid = |c: &str| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|c| c.is_ascii_hexdigit());
        if !node[key].is_null() && !node[key].as_str().is_some_and(valid) {
            bail!("«{name}»: {key} deve essere un colore come #1a2140");
        }
    }
    match &node["children"] {
        Value::Null => Ok(()),
        Value::Array(children) => children.iter().try_for_each(|child| check(child, depth + 1, count)),
        _ => bail!("«{name}»: children deve essere un elenco"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_point_to_files_and_frames() {
        let at = |link: &str| target(&json!({ "file": link }));
        let frame = at("https://www.figma.com/design/AbC123/Sito?node-id=12-34&t=x").unwrap();
        assert_eq!(frame, ("AbC123".into(), Some("12:34".into())));
        assert_eq!(at("https://figma.com/design/AbC/branch/Ramo9/Sito").unwrap().0, "Ramo9");
        assert!(at("https://figma.com.evil.example/design/AbC123/x").is_err());
        assert!(at("https://www.figma.com/community/plugin/1").is_err());
        assert!(at("../me").is_err());
    }

    #[test]
    fn broken_designs_are_explained() {
        let bad = |node: Value| check(&node, 0, &mut 0).unwrap_err().to_string();
        assert!(bad(json!({ "type": "frame", "children": [{ "type": "text", "name": "Titolo" }] })).contains("Titolo"));
        assert!(bad(json!({ "type": "rect", "fill": "red" })).contains("fill"));
        assert!(bad(json!({ "type": "rect", "fill": "#é1234" })).contains("fill"));
        assert!(bad(json!({ "type": "rect", "gap": "fill" })).contains("gap"));
        check(&json!({ "type": "frame", "w": "fill", "children": [{ "type": "text", "text": "Ciao" }] }), 0, &mut 0)
            .unwrap();
    }
}
