//! "Sign in with ChatGPT", OpenAI's official way for open source programs to use the owner's plan:
//! https://developers.openai.com/siwc/token-sharing-open-source. No secret, no server in between: the
//! owner approves in the browser and the browser comes back to this computer.
use crate::{
    api::{ApiError, ApiResult},
    app::{App, Shared, now},
    oauth::json_or_error,
};
use anyhow::{Context, Result, bail};
use aws_lc_rs::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use axum::{
    Json,
    extract::{Query, State},
    response::{Html, Redirect},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

const ISSUER: &str = "https://auth.openai.com";
const RESOURCE: &str = "https://api.openai.com/v1";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const PERMISSION: &str = "chatgpt.tokens.use.direct";
/// Who registers for the first time uses this name; OpenAI then gives the installation its own.
const NEWCOMER: &str = "dynamic_agent_client";
const LIFE: Duration = Duration::from_secs(900);

/// One attempt to sign in, until the browser comes back.
pub struct Attempt {
    state: String,
    nonce: String,
    verifier: String,
    redirect: String,
    client: String,
    started: Instant,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Account {
    client_id: String,
    subject: String,
    email: String,
    id_token: String,
    /// Both empty when the owner must sign in again.
    access: String,
    refresh: String,
    expires_at: i64,
    /// False when the owner signed in without allowing the use of the plan.
    allowed: bool,
}

fn account(app: &App) -> Result<Option<Account>> {
    let Some(sealed) = app.db.setting("chatgpt")? else { return Ok(None) };
    Ok(Some(serde_json::from_str(&app.db.decrypt(&sealed)?)?))
}

fn save(app: &App, account: &Account) -> Result<()> {
    app.db.set_setting("chatgpt", &app.db.encrypt(&serde_json::to_string(account)?)?)?;
    app.changed(None);
    Ok(())
}

pub fn status(app: &App) -> Result<Value> {
    let account = account(app)?.unwrap_or_default();
    let connected = account.allowed && !account.refresh.is_empty();
    let error = if connected { String::new() } else { app.chatgpt_outcome.lock().unwrap().clone() };
    Ok(json!({ "connected": connected, "label": account.email, "error": error }))
}

fn random() -> String {
    B64.encode(rand::random::<[u8; 32]>())
}

/// Address of the page where the owner approves.
fn start(app: &App) -> Result<String> {
    let port = app.addr.get().context("server non avviato")?.port();
    let known = account(app)?;
    let registered = app.db.setting("chatgpt_client")?;
    let client = known.as_ref().map(|a| a.client_id.clone()).or(registered).unwrap_or(NEWCOMER.into());
    let redirect = format!("http://127.0.0.1:{port}/auth/callback"); // never "localhost": they compare it as text
    let attempt =
        Attempt { state: random(), nonce: random(), verifier: random(), redirect, client, started: Instant::now() };
    let host = format!("urn:uuid:{}", app.host_id()?);
    let challenge = B64.encode(Sha256::digest(attempt.verifier.as_bytes()));
    let client_is_new = attempt.client == NEWCOMER;
    let mut params = vec![
        ("client_id", attempt.client.as_str()),
        ("ext_agent_host_id", &host),
        ("response_type", "code"),
        ("redirect_uri", &attempt.redirect),
        ("scope", SCOPES),
        ("resource", RESOURCE),
        ("state", &attempt.state),
        ("nonce", &attempt.nonce),
        ("code_challenge_method", "S256"),
        ("code_challenge", &challenge),
    ];
    match &known {
        None if client_is_new => params.push(("agent_name_hint", "RustDot")),
        None => {}
        Some(a) => {
            params.extend([("id_token_hint", a.id_token.as_str()), ("login_hint", &a.email)]);
            if !a.allowed {
                params.push(("prompt", "consent")); // or the earlier refusal would be repeated silently
            }
        }
    }
    let url = Url::parse_with_params(&format!("{}/api/accounts/authorize", app.endpoints.openai_auth), params)?;
    *app.chatgpt_login.lock().unwrap() = Some(attempt);
    app.chatgpt_outcome.lock().unwrap().clear();
    Ok(url.into())
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Callback {
    code: String,
    state: String,
    client_id: String,
    error: String,
}

async fn finish(app: &App, answer: &Callback) -> Result<()> {
    let attempt = {
        let mut slot = app.chatgpt_login.lock().unwrap();
        // a wrong answer must not cancel the right one
        let expected = slot.as_ref().is_some_and(|a| a.state == answer.state && a.started.elapsed() < LIFE);
        slot.take_if(|_| expected).context("la richiesta è scaduta: premi di nuovo Continua con ChatGPT")?
    };
    if !answer.error.is_empty() {
        bail!("accesso annullato ({})", answer.error);
    }
    let newcomer = attempt.client == NEWCOMER;
    let client = if newcomer { answer.client_id.as_str() } else { attempt.client.as_str() };
    if client.is_empty() || client == NEWCOMER || (!answer.client_id.is_empty() && answer.client_id != client) {
        bail!("OpenAI non ha completato la registrazione: riprova");
    }
    let form = [
        ("grant_type", "authorization_code"),
        ("client_id", client),
        ("code", &answer.code),
        ("code_verifier", &attempt.verifier),
        ("redirect_uri", &attempt.redirect),
        ("resource", RESOURCE),
    ];
    // OpenAI wants a refused attempt repeated with the name it has just given, not with a new one
    app.db.set_setting("chatgpt_client", client)?;
    let reply = match ask(app, &form).await {
        Err(error) if error.downcast_ref::<Refused>().is_some_and(|r| r.code == "invalid_grant") => {
            if !newcomer {
                // it did not help: that name may belong to another account
                app.db.exec("DELETE FROM settings WHERE key = 'chatgpt_client'", [])?;
            }
            return Err(error.context(REFUSED));
        }
        reply => reply?,
    };
    let token = reply["id_token"].as_str().context("OpenAI non ha confermato l'identità")?;
    let claims = verify(app, token, client, &attempt.nonce).await?;
    let subject = claims["sub"].as_str().context("identità senza nome")?.to_string();
    if account(app)?.is_some_and(|old| old.subject != subject) {
        bail!("hai usato un altro account: per cambiarlo scollega prima quello attuale");
    }
    let mut account = Account {
        client_id: client.to_string(),
        subject,
        email: claims["email"].as_str().unwrap_or("account ChatGPT").to_string(),
        id_token: token.to_string(),
        ..Default::default()
    };
    store(&mut account, &reply);
    save(app, &account)?;
    if !account.allowed {
        bail!("accesso riuscito, ma senza il permesso di usare il tuo piano: riprova e accettalo");
    }
    Ok(())
}

/// OpenAI does not say why. These are the causes found by others who had the same answer.
const REFUSED: &str = "OpenAI ha rifiutato l'accesso senza spiegare il motivo. Di solito è uno di questi: \
    nel browser sono rimasti vecchi accessi (esci da chatgpt.com, oppure usa una finestra anonima, e riprova); \
    il permesso di usare il piano non è stato dato; \
    l'account è gratuito o di un'organizzazione, mentre serve un piano personale a pagamento";

/// Everything in an answer replaces what there was: OpenAI refuses a refresh token used twice.
fn store(account: &mut Account, reply: &Value) {
    let text = |name: &str| reply[name].as_str().unwrap_or("").to_string();
    account.access = text("access_token");
    if reply["refresh_token"].is_string() {
        account.refresh = text("refresh_token");
    }
    if reply["id_token"].is_string() {
        account.id_token = text("id_token");
    }
    account.expires_at = now() + reply["expires_in"].as_i64().unwrap_or(3600);
    if let Some(scopes) = reply["scope"].as_str() {
        account.allowed = scopes.split(' ').any(|s| s == PERMISSION);
    }
}

async fn ask(app: &App, form: &[(&str, &str)]) -> Result<Value> {
    let url = format!("{}/api/accounts/oauth/token", app.endpoints.openai_auth);
    let request = app.http.post(url).form(form).timeout(Duration::from_secs(30));
    let response = request.send().await.context("OpenAI non risponde")?;
    let status = response.status();
    let text = response.text().await?;
    let body: Value = serde_json::from_str(&text).unwrap_or_default();
    if status.is_success() {
        return Ok(body);
    }
    // the code, which is what tells a lost access from a passing problem
    let code = body["error"]["code"].as_str().or(body["error"].as_str()).unwrap_or("").to_string();
    Err(Refused { code, text: format!("{status}: {}", text.chars().take(300).collect::<String>()) }.into())
}

#[derive(Debug)]
struct Refused {
    code: String,
    text: String,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Refused {}

/// Codes of a refresh token that will never work again.
const OVER: [&str; 6] = [
    "invalid_grant",
    "invalid_refresh_token",
    "token_expired",
    "refresh_token_expired",
    "refresh_token_invalidated",
    "refresh_token_reused",
];

/// The signed statement of who signed in. Returns its content only if it was made by OpenAI, for this
/// installation, for this attempt.
async fn verify(app: &App, token: &str, client: &str, nonce: &str) -> Result<Value> {
    let parts: Vec<&str> = token.split('.').collect();
    let [head, body, signature] = parts[..] else { bail!("identità non leggibile") };
    let json = |part: &str| -> Result<Value> { Ok(serde_json::from_slice(&B64.decode(part)?)?) };
    let (head, claims) = (json(head)?, json(body)?);
    let keys = app.http.get(format!("{}/.well-known/jwks.json", app.endpoints.openai_auth));
    let keys = json_or_error(keys.timeout(Duration::from_secs(20)).send().await?).await?;
    let key = keys["keys"].as_array().into_iter().flatten().find(|k| k["kid"] == head["kid"] && k["kty"] == "RSA");
    let key = key.context("identità firmata con una chiave sconosciuta")?;
    let number = |name: &str| -> Result<Vec<u8>> { Ok(B64.decode(key[name].as_str().unwrap_or(""))?) };
    let key = RsaPublicKeyComponents { n: number("n")?, e: number("e")? };
    let signed = &token[..token.len() - signature.len() - 1];
    let valid = key.verify(&RSA_PKCS1_2048_8192_SHA256, signed.as_bytes(), &B64.decode(signature)?).is_ok();
    let audience = claims["aud"] == client || claims["aud"].as_array().is_some_and(|a| a.contains(&json!(client)));
    let current = claims["exp"].as_i64().is_some_and(|t| t > now() - 60);
    if !valid || head["alg"] != "RS256" || claims["iss"] != ISSUER || !audience || !current || claims["nonce"] != nonce
    {
        bail!("l'identità ricevuta non è valida: riprova");
    }
    Ok(claims)
}

/// A token good for the next request.
pub async fn token(app: &App) -> Result<String> {
    // one refresh at a time; the account is read after the wait so a second caller sees the new token
    let _guard = app.refreshing.lock().await;
    let mut account = account(app)?.filter(|a| a.allowed && !a.refresh.is_empty());
    let account = account.as_mut().context("collega di nuovo ChatGPT dalle impostazioni del modello")?;
    if account.expires_at - now() > 120 {
        return Ok(account.access.clone());
    }
    let form = [
        ("grant_type", "refresh_token"),
        ("client_id", account.client_id.as_str()),
        ("refresh_token", &account.refresh),
        ("resource", RESOURCE),
    ];
    match ask(app, &form).await {
        Ok(reply) => store(account, &reply),
        Err(error) => {
            if error.downcast_ref::<Refused>().is_some_and(|r| OVER.contains(&r.code.as_str())) {
                (account.access, account.refresh) = (String::new(), String::new());
                save(app, account)?;
                bail!("l'accesso a ChatGPT è scaduto: collegalo di nuovo dalle impostazioni del modello");
            }
            return Err(error.context("rinnovo dell'accesso a ChatGPT"));
        }
    }
    save(app, account)?;
    Ok(account.access.clone())
}

pub async fn login(State(app): State<Shared>) -> ApiResult {
    Ok(Json(json!({ "url": start(&app)? })))
}

/// Where the browser comes back, when it runs on the same computer. `state` proves who started it.
/// The page that follows has no code in its address, and can be reloaded.
pub async fn callback(State(app): State<Shared>, Query(answer): Query<Callback>) -> Redirect {
    let outcome = finish(&app, &answer).await.err().map(|error| format!("{error:#}"));
    *app.chatgpt_outcome.lock().unwrap() = outcome.unwrap_or_default();
    app.changed(None);
    Redirect::to("/auth/done")
}

pub async fn done(State(app): State<Shared>) -> Html<String> {
    let error = app.chatgpt_outcome.lock().unwrap().clone();
    let (title, text) = if error.is_empty() {
        ("ChatGPT è collegato", "Puoi chiudere questa pagina e tornare a RustDot.".to_string())
    } else {
        ("Accesso non riuscito", error + ". Chiudi questa pagina e torna a RustDot per riprovare.")
    };
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    Html(format!(
        "<!doctype html><html lang=it><meta charset=utf-8><meta name=viewport content='width=device-width'>\
         <title>{title}</title><link rel=stylesheet href=/pagina.css><main><img src=/icon.svg alt='' width=56 height=56>\
         <h1>{title}</h1><p>{text}</p></main>"
    ))
}

#[derive(Deserialize)]
pub struct Pasted {
    url: String,
}

/// From a phone the last page cannot open: its address, copied here, contains the same answer.
pub async fn paste(State(app): State<Shared>, Json(body): Json<Pasted>) -> ApiResult {
    let wrong = || ApiError::bad("Copia l'indirizzo intero della pagina: comincia con http://127.0.0.1");
    let url = Url::parse(body.url.trim()).map_err(|_| wrong())?;
    if url.host_str() != Some("127.0.0.1") {
        return Err(wrong());
    }
    let Query(answer) = Query::try_from_uri(&url.as_str().parse().map_err(|_| wrong())?).map_err(|_| wrong())?;
    finish(&app, &answer).await?;
    Ok(Json(Value::Null))
}

pub async fn logout(app: &App) -> Result<()> {
    if let Some(account) = account(app)?.filter(|a| !a.refresh.is_empty()) {
        let form = [
            ("token", account.refresh.as_str()),
            ("token_type_hint", "refresh_token"),
            ("client_id", &account.client_id),
        ];
        let url = format!("{}/api/accounts/oauth/revoke", app.endpoints.openai_auth);
        // best effort: it must be possible to leave even without a connection
        if let Err(error) = app.http.post(url).form(&form).timeout(Duration::from_secs(15)).send().await {
            eprintln!("revoca dell'accesso a ChatGPT: {error}");
        }
    }
    app.db.exec("DELETE FROM settings WHERE key IN ('chatgpt', 'chatgpt_client')", [])?;
    app.changed(None);
    Ok(())
}
