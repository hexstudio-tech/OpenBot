//! The email format: reading the parts of a Gmail message and writing a new one.
use anyhow::{Result, bail};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use serde_json::Value;

pub fn walk_parts(part: &Value, plain: &mut String, html: &mut String, files: &mut Vec<String>) {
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

/// The text of an email without what nobody reads: earlier messages quoted below, addresses made to follow
/// who clicks, empty lines.
pub fn tidy(body: &str) -> String {
    let own = body.lines().filter(|line| !line.trim_start().starts_with('>'));
    let mut out = String::new();
    let mut empty = 0;
    for line in own {
        empty = if line.trim().is_empty() { empty + 1 } else { 0 };
        if empty > 1 {
            continue;
        }
        for (i, word) in line.split(' ').enumerate() {
            out += if i > 0 { " " } else { "" };
            match word.find("http").filter(|_| word.len() > LONG) {
                Some(start) => {
                    let host = word[start..].splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
                    out += &format!("{}{host}/… (link lungo)", &word[..start]);
                }
                None => out += word,
            }
        }
        out += "\n";
    }
    let out = out.trim();
    // a message made only of quotes is better than nothing
    if out.is_empty() { body.trim().to_string() } else { out.to_string() }
}

/// Characters of an address beyond which it only serves to follow who clicks.
const LONG: usize = 250;

pub fn compose(to: &str, cc: &str, subject: &str, body: &str, reply: Option<&(String, String)>) -> Result<String> {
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
    use base64::engine::general_purpose::URL_SAFE;
    use serde_json::json;

    #[test]
    fn email_is_well_formed() {
        let reply = ("<1@x>".to_string(), "<0@x> <1@x>".to_string());
        let mail =
            compose("a@b.it", "", "Perché no? È già giovedì, e la riunione è confermata", "Città\nok", Some(&reply))
                .unwrap();
        let (head, body) = mail.split_once("\r\n\r\n").unwrap();
        assert!(head.contains("In-Reply-To: <1@x>\r\nReferences: <0@x> <1@x>"));
        assert!(head.lines().all(|l| l.len() <= 76 && l.is_ascii()), "{head}");
        assert_eq!(STANDARD.decode(body.replace("\r\n", "")).unwrap(), "Città\r\nok".as_bytes());
        assert!(compose("a@b.it\r\nBcc: spia@x.it", "", "x", "y", None).is_err());
        assert!(compose("a@b.it", "", "x\nBcc: spia@x.it", "y", None).is_err());
    }

    #[test]
    fn noise_is_removed() {
        let long = format!("Offerta (https://click.example.com/{})", "x".repeat(300));
        let body =
            format!("Ciao\n\n\n\nVa bene https://x.it/a\n{long}\n\nIl 3 marzo Marta ha scritto:\n> vecchio\n> testo");
        let out = tidy(&body);
        assert_eq!(
            out,
            "Ciao\n\nVa bene https://x.it/a\nOfferta (https://click.example.com/… (link lungo)\n\nIl 3 marzo Marta ha scritto:"
        );
        assert_eq!(tidy("> solo questo"), "> solo questo");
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
