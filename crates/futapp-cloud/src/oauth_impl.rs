//! OAuth2 helpers for Google Drive / OneDrive / Dropbox.
//! Client IDs are supplied by the user at runtime (FUTAPP ships no secrets).

use crate::oauth::{OAuthConfig, OAuthTokens};

/// Builds an authorization URL for the given provider config.
pub fn authorize_url(cfg: &OAuthConfig, state: &str) -> String {
    let scope = cfg.scopes.join(" ");
    format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}",
        cfg.auth_url,
        url_enc(&cfg.client_id),
        url_enc(&cfg.redirect_uri),
        url_enc(&scope),
        url_enc(state),
    )
}

/// Exchanges an authorization code for tokens.
pub async fn exchange_code(cfg: &OAuthConfig, code: &str) -> Result<OAuthTokens, String> {
    let client = reqwest::Client::new();
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", cfg.redirect_uri.as_str()),
        ("client_id", cfg.client_id.as_str()),
    ];
    if let Some(secret) = &cfg.client_secret {
        form.push(("client_secret", secret.as_str()));
    }
    let resp = client
        .post(&cfg.token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    parse_token_response(&json)
}

/// Refreshes an access token.
pub async fn refresh(cfg: &OAuthConfig, refresh_token: &str) -> Result<OAuthTokens, String> {
    let client = reqwest::Client::new();
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", cfg.client_id.as_str()),
    ];
    if let Some(secret) = &cfg.client_secret {
        form.push(("client_secret", secret.as_str()));
    }
    let resp = client
        .post(&cfg.token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut tokens = parse_token_response(&json)?;
    tokens.refresh_token = Some(refresh_token.to_string());
    Ok(tokens)
}

fn parse_token_response(json: &serde_json::Value) -> Result<OAuthTokens, String> {
    let access = json["access_token"]
        .as_str()
        .ok_or("missing access_token")?
        .to_string();
    let refresh = json["refresh_token"].as_str().map(String::from);
    let expires_in = json["expires_in"].as_i64();
    let expires_at = expires_in.map(|s| chrono::Utc::now().timestamp() + s);
    Ok(OAuthTokens {
        access_token: access,
        refresh_token: refresh,
        expires_at,
        account_name: None,
    })
}

fn url_enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
