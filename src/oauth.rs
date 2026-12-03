//! Connecting accounts and keeping their tokens fresh. Credentials belong to the owner: there is no
//! RustDot server in between.
use crate::app::{App, now, random_token};
use anyhow::{Context, Result, bail};
use reqwest::{Response, Url};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Service addresses, replaceable so that tests can use a fake server.
pub struct Endpoints {
    pub google_auth: String,
    pub google_token: String,
    pub google_userinfo: String,
    pub gmail: String,
    pub calendar: String,
    pub youtube: String,
    pub instagram_auth: String,
    pub instagram_token: String,
    pub instagram_oauth: String,
    pub instagram: String,
    pub figma: String,
    pub github: String,
    pub openai_auth: String,
    pub huggingface: String,
    /// The registry of Ollama's library.
    pub ollama: String,
    /// Replaces the address of every model service, when not empty.
    pub models: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            google_auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            google_token: "https://oauth2.googleapis.com/token".into(),
            google_userinfo: "https://openidconnect.googleapis.com/v1/userinfo".into(),
            gmail: "https://gmail.googleapis.com/gmail/v1/users/me".into(),
            calendar: "https://www.googleapis.com/calendar/v3/calendars/primary/events".into(),
            youtube: "https://www.googleapis.com/youtube/v3".into(),
            instagram_auth: "https://www.instagram.com/oauth/authorize".into(),
            instagram_token: "https://api.instagram.com/oauth/access_token".into(),
            instagram_oauth: "https://graph.instagram.com".into(),
            instagram: "https://graph.instagram.com/v27.0".into(),
            figma: "https://api.figma.com".into(),
            github: "https://api.github.com".into(),
            openai_auth: "https://auth.openai.com".into(),
            huggingface: "https://huggingface.co".into(),
            ollama: "https://registry.ollama.ai".into(),
            models: String::new(),
        }
    }
}

pub const PROVIDERS: [&str; 2] = ["google", "instagram"];

const GOOGLE_SCOPES: &str = "openid email https://www.googleapis.com/auth/gmail.modify \
    https://www.googleapis.com/auth/calendar.events https://www.googleapis.com/auth/youtube.force-ssl";
const INSTAGRAM_SCOPES: &str =
    "instagram_business_basic,instagram_business_content_publish,instagram_business_manage_comments";

const STATE_LIFE: Duration = Duration::from_secs(600);
const DAY: i64 = 86_400;

pub struct Account {
    pub label: String,
    pub external_id: String,
    pub token: String,
}

pub fn client(app: &App, provider: &str) -> Result<Option<(String, String)>> {
    let Some(sealed) = app.db.setting(&format!("client_{provider}"))? else { return Ok(None) };
    Ok(Some(serde_json::from_str(&app.db.decrypt(&sealed)?)?))
}

pub fn save_client(app: &App, provider: &str, id: &str, secret: &str) -> Result<()> {
    let sealed = app.db.encrypt(&json!([id, secret]).to_string())?;
    app.db.set_setting(&format!("client_{provider}"), &sealed)
}

pub fn redirect_uri(app: &App, provider: &str) -> Result<String> {
    Ok(format!("{}/oauth/{provider}/callback", app.public_url()?))
}

/// Address of the provider's consent page.
pub fn authorize_url(app: &App, provider: &str) -> Result<String> {
    let (id, _) = client(app, provider)?.context("inserisci prima le credenziali dell'app")?;
    let state = random_token();
    {
        let mut states = app.oauth_states.lock().unwrap();
        states.retain(|_, (_, created)| created.elapsed() < STATE_LIFE);
        states.insert(state.clone(), (provider.to_string(), Instant::now()));
    }
    let redirect = redirect_uri(app, provider)?;
    let mut params =
        vec![("client_id", id.as_str()), ("redirect_uri", &redirect), ("response_type", "code"), ("state", &state)];
    let base = match provider {
        "google" => {
            // without prompt=consent Google omits the refresh token when reconnecting
            params.extend([("scope", GOOGLE_SCOPES), ("access_type", "offline"), ("prompt", "consent")]);
            &app.endpoints.google_auth
        }
        "instagram" => {
            params.push(("scope", INSTAGRAM_SCOPES));
            &app.endpoints.instagram_auth
        }
        _ => bail!("servizio sconosciuto"),
    };
    Ok(Url::parse_with_params(base, params)?.into())
}

/// Final step of the consent. `state` proves that the owner started it, and works once.
pub async fn finish(app: &App, provider: &str, code: &str, state: &str) -> Result<String> {
    let started = app.oauth_states.lock().unwrap().remove(state);
    match started {
        Some((p, created)) if p == provider && created.elapsed() < STATE_LIFE => {}
        _ => bail!("la richiesta è scaduta: premi di nuovo Collega"),
    }
    let (id, secret) = client(app, provider)?.context("credenziali mancanti")?;
    let redirect = redirect_uri(app, provider)?;
    let form = [
        ("client_id", id.as_str()),
        ("client_secret", &secret),
        ("grant_type", "authorization_code"),
        ("redirect_uri", &redirect),
        ("code", code),
    ];
    let ends = &app.endpoints;
    let (external_id, label, tokens, expires_at);
    if provider == "google" {
        let reply = json_or_error(app.http.post(&ends.google_token).form(&form).send().await?).await?;
        let access = reply["access_token"].as_str().context("Google non ha restituito l'accesso")?;
        let refresh = reply["refresh_token"].as_str().context("Google non ha concesso l'accesso continuativo")?;
        let user = json_or_error(app.http.get(&ends.google_userinfo).bearer_auth(access).send().await?).await?;
        external_id = user["sub"].as_str().context("profilo Google senza identificativo")?.to_string();
        label = user["email"].as_str().unwrap_or("Account Google").to_string();
        expires_at = now() + reply["expires_in"].as_i64().unwrap_or(3600);
        tokens = json!({ "access": access, "refresh": refresh });
    } else {
        let reply = json_or_error(app.http.post(&ends.instagram_token).form(&form).send().await?).await?;
        // documented inside "data", seen without it as well
        let short = if reply["data"][0].is_object() { &reply["data"][0] } else { &reply };
        let short = short["access_token"].as_str().context("Instagram non ha restituito l'accesso")?;
        let request = app.http.get(format!("{}/access_token", ends.instagram_oauth)).query(&[
            ("grant_type", "ig_exchange_token"),
            ("client_secret", &secret),
            ("access_token", short),
        ]);
        let long = json_or_error(request.send().await?).await?;
        let access = long["access_token"].as_str().context("Instagram non ha prolungato l'accesso")?;
        let me = app.http.get(format!("{}/me", ends.instagram)).query(&[("fields", "user_id,username")]);
        let me = json_or_error(me.bearer_auth(access).send().await?).await?;
        external_id = match &me["user_id"] {
            Value::String(id) => id.clone(),
            Value::Number(id) => id.to_string(),
            _ => bail!("profilo Instagram senza identificativo"),
        };
        label = format!("@{}", me["username"].as_str().unwrap_or("instagram"));
        expires_at = now() + long["expires_in"].as_i64().unwrap_or(60 * DAY);
        tokens = json!({ "access": access });
    }
    app.db.exec(
        "INSERT INTO accounts (provider, external_id, label, tokens, expires_at) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT DO UPDATE SET label = excluded.label, tokens = excluded.tokens,
           expires_at = excluded.expires_at, error = NULL",
        (provider, &external_id, &label, app.db.encrypt(&tokens.to_string())?, expires_at),
    )?;
    app.changed(None);
    Ok(label)
}

/// The account a tool must use, with a valid token.
pub async fn account(app: &App, provider: &str, args: &Value) -> Result<Account> {
    let rows = app.db.rows("SELECT * FROM accounts WHERE provider = ? ORDER BY id", [provider])?;
    let wanted = args["account"].as_str();
    let found = match wanted {
        Some(label) => rows.iter().find(|r| r["label"] == label),
        None if rows.len() == 1 => rows.first(),
        None => None,
    };
    let Some(row) = found else {
        let labels: Vec<_> = rows.iter().filter_map(|r| r["label"].as_str()).collect();
        bail!("indica «account» con uno di questi valori: {}", labels.join(", "));
    };
    let token = fresh_token(app, provider, row["id"].as_i64().unwrap_or(0)).await?;
    let field = |name: &str| row[name].as_str().unwrap_or("").to_string();
    Ok(Account { label: field("label"), external_id: field("external_id"), token })
}

async fn fresh_token(app: &App, provider: &str, id: i64) -> Result<String> {
    // one refresh at a time; the row is read after the wait so a second caller sees the new token
    let _guard = app.refreshing.lock().await;
    let row = app.db.row("SELECT * FROM accounts WHERE id = ?", [id])?.context("account scollegato")?;
    let tokens = app.db.decrypt(row["tokens"].as_str().unwrap_or(""));
    let tokens = tokens.context("l'accesso salvato non si legge più: scollega l'account e collegalo di nuovo")?;
    let tokens: Value = serde_json::from_str(&tokens)?;
    let access = tokens["access"].as_str().unwrap_or("").to_string();
    let left = row["expires_at"].as_i64().unwrap_or(0) - now();

    let request = if provider == "google" {
        if left > 60 {
            return Ok(access);
        }
        let (client_id, secret) = client(app, provider)?.context("credenziali Google mancanti")?;
        let refresh = tokens["refresh"].as_str().unwrap_or("").to_string();
        app.http.post(&app.endpoints.google_token).form(&[
            ("client_id", client_id),
            ("client_secret", secret),
            ("grant_type", "refresh_token".into()),
            ("refresh_token", refresh),
        ])
    } else {
        // Instagram tokens last 60 days and can only be renewed before they expire
        if left > 30 * DAY {
            return Ok(access);
        }
        let query = [("grant_type", "ig_refresh_token"), ("access_token", &access)];
        app.http.get(format!("{}/refresh_access_token", app.endpoints.instagram_oauth)).query(&query)
    };
    let response = request.send().await.context("rinnovo dell'accesso non riuscito")?;
    let refused = response.status().is_client_error();
    match json_or_error(response).await {
        Ok(reply) => {
            let mut tokens = tokens;
            tokens["access"] = reply["access_token"].clone();
            if reply["refresh_token"].is_string() {
                tokens["refresh"] = reply["refresh_token"].clone();
            }
            let expires = now() + reply["expires_in"].as_i64().unwrap_or(3600);
            app.db.exec(
                "UPDATE accounts SET tokens = ?, expires_at = ?, error = NULL WHERE id = ?",
                (app.db.encrypt(&tokens.to_string())?, expires, id),
            )?;
            Ok(tokens["access"].as_str().context("rinnovo senza token")?.to_string())
        }
        Err(_) if left > 60 => Ok(access), // still valid: try again next time
        Err(error) => {
            if refused {
                app.db.exec("UPDATE accounts SET error = ? WHERE id = ?", (format!("{error:#}"), id))?;
                app.changed(None);
                bail!("l'accesso a {} è scaduto: va ricollegato dalla pagina Account", row["label"]);
            }
            Err(error)
        }
    }
}

/// Daily upkeep, so that an unused Instagram account does not expire.
pub async fn renew_instagram(app: &App) -> Result<()> {
    for row in app.db.rows("SELECT id FROM accounts WHERE provider = 'instagram' AND error IS NULL", [])? {
        if let Err(error) = fresh_token(app, "instagram", row["id"].as_i64().unwrap_or(0)).await {
            eprintln!("rinnovo Instagram: {error:#}");
        }
    }
    Ok(())
}

/// Body of a successful reply, or the service's own explanation.
pub async fn json_or_error(response: Response) -> Result<Value> {
    let status = response.status();
    let text = response.text().await?;
    let body: Value = serde_json::from_str(&text).unwrap_or_default();
    if status.is_success() {
        return Ok(body);
    }
    let error = &body["error"];
    let reason = error["message"]
        .as_str()
        .or(body["error_description"].as_str())
        .or(body["error_message"].as_str())
        .or(error.as_str())
        .map_or_else(|| text.chars().take(300).collect(), str::to_string);
    bail!("{status}: {reason}")
}
