use super::{Kind, Tool, clip, text, tool};
use crate::app::App;
use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use reqwest::{
    Client, Url,
    dns::{Addrs, Name, Resolve, Resolving},
    redirect::Policy,
};
use serde_json::Value;
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Duration,
};

const MAX_PAGE: usize = 3_000_000;

pub fn tools() -> Vec<Tool> {
    vec![
        tool(
            "Web",
            Kind::Read,
            "web_search",
            "Cerca sul web",
            "Cerca sul web. Restituisce titoli, indirizzi ed estratti.",
            &[("query", "Parole da cercare", "string", true)],
        ),
        tool(
            "Web",
            Kind::Fetch,
            "web_fetch",
            "Leggi pagina",
            "Legge il testo di una pagina web pubblica.",
            &[("url", "Indirizzo completo", "string", true)],
        ),
    ]
}

pub async fn call(app: &App, name: &str, args: &Value) -> Result<String> {
    match name {
        "web_search" => search(app, text(args, "query")?).await,
        "web_fetch" => fetch(app, text(args, "url")?).await,
        _ => bail!("lo strumento «{name}» non esiste"),
    }
}

async fn search(app: &App, query: &str) -> Result<String> {
    let searx = app.db.setting("searx_url")?.filter(|u| !u.is_empty());
    let results: Vec<(String, String, String)> = if let Some(url) = searx {
        let page: Value = app
            .http
            .get(format!("{url}/search"))
            .query(&[("q", query), ("format", "json")])
            .timeout(Duration::from_secs(20))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("SearXNG non restituisce JSON: abilita il formato json in settings.yml")?;
        let field = |r: &Value, k: &str| r[k].as_str().unwrap_or("").to_string();
        let list = page["results"].as_array().into_iter().flatten();
        list.map(|r| (field(r, "title"), field(r, "url"), field(r, "content"))).collect()
    } else {
        let page = app
            .web
            .get("https://html.duckduckgo.com/html/")
            .query(&[("q", query)])
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        let results = parse_duckduckgo(&page);
        if results.is_empty() && !page.contains("no-results") {
            bail!("DuckDuckGo ha bloccato la ricerca. Riprova più tardi o indica un server SearXNG nelle impostazioni");
        }
        results
    };
    if results.is_empty() {
        return Ok("Nessun risultato.".into());
    }
    let lines = results.iter().take(8).map(|(title, url, snippet)| format!("{title}\n{url}\n{snippet}"));
    Ok(lines.collect::<Vec<_>>().join("\n\n"))
}

fn parse_duckduckgo(page: &str) -> Vec<(String, String, String)> {
    let plain = |html: &str| {
        let text = html2text::config::plain_no_decorate().string_from_read(html.as_bytes(), 10_000);
        text.unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let results = page.split("class=\"result__a\"").skip(1).filter_map(|block| {
        let href = block.split_once("href=\"")?.1.split_once('"')?.0.replace("&amp;", "&");
        let title = block.split_once('>')?.1.split_once("</a>")?.0;
        let link = Url::parse("https://duckduckgo.com").ok()?.join(&href).ok()?;
        if link.path() == "/y.js" {
            return None; // advert
        }
        let target = link.query_pairs().find(|(k, _)| k == "uddg").map(|(_, v)| v.into_owned());
        let snippet = block.split_once("class=\"result__snippet\"").and_then(|(_, s)| s.split_once('>'));
        let snippet = snippet.and_then(|(_, s)| s.split_once("</a>")).map_or("", |(s, _)| s);
        Some((plain(title), target.unwrap_or(link.into()), plain(snippet)))
    });
    results.collect()
}

async fn fetch(app: &App, address: &str) -> Result<String> {
    let url = Url::parse(address).context("indirizzo non valido")?;
    check_url(&url)?;
    let response = app.web.get(url).send().await.context("pagina non raggiungibile")?.error_for_status()?;
    let kind = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let is_text = kind.starts_with("text/") || kind.contains("json") || kind.contains("xml");
    if !is_text {
        bail!("non è una pagina di testo ({kind})");
    }
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        body.extend_from_slice(&chunk?);
        if body.len() > MAX_PAGE {
            break;
        }
    }
    Ok(if kind.contains("html") { html_to_text(&body) } else { String::from_utf8_lossy(&body).into_owned() })
}

pub fn html_to_text(html: &[u8]) -> String {
    let text = html2text::config::plain().link_footnotes(true).no_link_wrapping().string_from_read(html, 100);
    text.unwrap_or_else(|_| clip(&String::from_utf8_lossy(html), 20_000))
}

/// Client for addresses chosen by the model: it can never reach this machine or the home network.
pub fn public_client() -> reqwest::Result<Client> {
    Client::builder()
        .user_agent("Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0")
        .timeout(Duration::from_secs(30))
        .no_proxy()
        .dns_resolver(Arc::new(PublicOnly))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() > 5 {
                return attempt.error("troppi reindirizzamenti");
            }
            match check_url(attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(e) => attempt.error(e.to_string()),
            }
        }))
        .build()
}

/// Literal addresses never go through the resolver, so they are checked here.
fn check_url(url: &Url) -> Result<()> {
    if !matches!(url.scheme(), "http" | "https") {
        bail!("sono ammessi solo indirizzi http e https");
    }
    let host = url.host_str().context("indirizzo senza host")?;
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>()
        && !is_public(ip)
    {
        bail!("gli indirizzi della rete locale non sono accessibili");
    }
    Ok(())
}

struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let public: Vec<_> = found.filter(|a| is_public(a.ip())).collect();
            if public.is_empty() {
                return Err("gli indirizzi della rete locale non sono accessibili".into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_documentation()
                || a == 0
                || a >= 224
                || (a == 100 && (64..128).contains(&b))
                || (a == 192 && b == 0 && c == 0)
                || (a == 198 && (b == 18 || b == 19)))
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(v4.into());
            }
            let s = v6.segments();
            // NAT64 and 6to4 carry an IPv4 address inside
            let embedded = match s {
                [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] | [0x2002, hi, lo, ..] => {
                    Some(Ipv4Addr::from((hi as u32) << 16 | lo as u32))
                }
                _ => None,
            };
            // only 2000::/3 is routed on the internet
            embedded.map_or(s[0] & 0xe000 == 0x2000 && !(s[0] == 0x2001 && s[1] == 0xdb8), |v4| is_public(v4.into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_network_is_unreachable() {
        for blocked in [
            "http://127.0.0.1:11434",
            "http://192.168.1.1",
            "http://10.0.0.1",
            "http://169.254.169.254/latest",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[fd00::1]/",
            "http://[64:ff9b::7f00:1]/",
            "http://[2002:7f00:1::]/",
            "http://2130706433/",
            "http://0x7f.1/",
            "http://0.0.0.0",
            "http://100.64.0.1",
            "file:///etc/passwd",
        ] {
            assert!(check_url(&Url::parse(blocked).unwrap()).is_err(), "{blocked}");
        }
        for open in ["https://1.1.1.1", "https://example.com/a", "http://[2606:4700::1111]/"] {
            assert!(check_url(&Url::parse(open).unwrap()).is_ok(), "{open}");
        }
    }

    #[tokio::test]
    async fn names_pointing_home_are_refused() {
        let error = public_client().unwrap().get("http://localhost:9/").send().await.unwrap_err();
        assert!(format!("{error:?}").contains("rete locale"), "{error:?}");
    }

    #[test]
    fn duckduckgo_results() {
        let page = r#"<a rel="nofollow" class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fa%3Fb%3D1&amp;rut=x">Titolo <b>uno</b></a>
            <a class="result__snippet" href="x">Un <b>estratto</b> &amp; altro</a>
            <a class="result__a" href="https://duckduckgo.com/y.js?ad=1">Pubblicità</a>"#;
        assert_eq!(
            parse_duckduckgo(page),
            [("Titolo uno".into(), "https://example.com/a?b=1".into(), "Un estratto & altro".into())]
        );
    }
}
