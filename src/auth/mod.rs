//! Two PKCE sign-ins, neither needs a client secret:
//!  * `web`: your own Developer app, for library and search (rspotify).
//!  * `stream`: librespot's built-in client, which Spotify's audio servers require.
//! Only refresh tokens are stored, in Windows Credential Manager.
use anyhow::{anyhow, bail, Context, Result};
use librespot_oauth::OAuthClientBuilder;
use rspotify::{
    clients::BaseClient, clients::OAuthClient, AuthCodePkceSpotify, Credentials, OAuth, Token,
};
use std::collections::HashSet;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const WEB_REDIRECT: &str = "http://127.0.0.1:8888/callback";
const STREAM_CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";
const STREAM_REDIRECT: &str = "http://127.0.0.1:8898/login";

pub const WEB_SCOPES: &[&str] = &[
    "user-read-private",
    "user-library-read",
    "user-library-modify",
    "user-follow-read",
    "playlist-read-private",
    "playlist-modify-private",
    "playlist-modify-public",
    "playlist-read-collaborative",
    "user-top-read",
    "user-read-recently-played",
];

const SERVICE: &str = "Rustify";
/// The app's earlier name; sign-ins saved under it are moved across.
const OLD_SERVICE: &str = "Glasswave";

fn entry(name: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, name).context("Windows Credential Manager is unavailable")
}

fn load_secret(name: &str) -> Option<String> {
    if let Ok(secret) = entry(name).ok()?.get_password() {
        return Some(secret);
    }
    let old = keyring::Entry::new(OLD_SERVICE, name).ok()?;
    let secret = old.get_password().ok()?;
    save_secret(name, &secret);
    let _ = old.delete_credential();
    Some(secret)
}

fn save_secret(name: &str, value: &str) {
    if let Err(e) = entry(name).and_then(|e| Ok(e.set_password(value)?)) {
        log::warn!("could not store {name}: {e}");
    }
}

pub fn sign_out() {
    for name in ["web-refresh", "stream-refresh"] {
        if let Ok(e) = entry(name) {
            let _ = e.delete_credential();
        }
    }
}

pub fn has_saved_login() -> bool {
    load_secret("web-refresh").is_some() && load_secret("stream-refresh").is_some()
}

// ---------------------------------------------------------------- Web API ---

pub struct WebAuth {
    client: AuthCodePkceSpotify,
}

fn web_client(client_id: &str) -> AuthCodePkceSpotify {
    let scopes: HashSet<String> = WEB_SCOPES.iter().map(|s| s.to_string()).collect();
    AuthCodePkceSpotify::new(
        Credentials::new_pkce(client_id),
        OAuth {
            redirect_uri: WEB_REDIRECT.into(),
            scopes,
            ..Default::default()
        },
    )
}

impl WebAuth {
    /// Restores a previous session from the stored refresh token.
    pub async fn restore(client_id: &str) -> Result<Self> {
        let refresh = load_secret("web-refresh").ok_or_else(|| anyhow!("not signed in"))?;
        let client = web_client(client_id);
        set_token(
            &client,
            Token {
                refresh_token: Some(refresh),
                ..Default::default()
            },
        )
        .await;
        // The first request refreshes it, so starting offline still opens the app.
        Ok(Self { client })
    }

    /// Opens the browser and waits for Spotify to redirect back.
    pub async fn sign_in(client_id: &str) -> Result<Self> {
        let mut client = web_client(client_id);
        let listener = TcpListener::bind("127.0.0.1:8888")
            .await
            .context("port 8888 is in use; close the other program and try again")?;
        let url = client.get_authorize_url(None)?;
        let state = client.oauth.state.clone();
        open::that(&url).context("could not open the browser")?;
        let code = tokio::time::timeout(Duration::from_secs(300), wait_for_code(listener, &state))
            .await
            .map_err(|_| anyhow!("sign-in timed out"))??;
        client
            .request_token(&code)
            .await
            .context("Spotify rejected the sign-in; check the Client ID and redirect URI")?;
        let auth = Self { client };
        auth.persist().await?;
        Ok(auth)
    }

    async fn persist(&self) -> Result<()> {
        let token = self.client.get_token();
        let token = token.lock().await.map_err(|_| anyhow!("token lock"))?;
        if let Some(refresh) = token.as_ref().and_then(|t| t.refresh_token.as_ref()) {
            save_secret("web-refresh", refresh);
        }
        Ok(())
    }

    pub async fn refresh(&self) -> Result<()> {
        // PKCE rotates refresh tokens; keep the old one if none comes back.
        let previous = {
            let token = self.client.get_token();
            let token = token.lock().await.map_err(|_| anyhow!("token lock"))?;
            token.as_ref().and_then(|t| t.refresh_token.clone())
        };
        self.client.refresh_token().await.context(
            "Couldn't refresh your sign-in. Check your connection; if it keeps happening, sign out in Settings and sign in again.",
        )?;
        let token = self.client.get_token();
        {
            let mut guard = token.lock().await.map_err(|_| anyhow!("token lock"))?;
            match guard.as_mut() {
                Some(t) if t.refresh_token.is_none() => t.refresh_token = previous,
                Some(_) => {}
                None => bail!("sign-in expired"),
            }
        }
        self.persist().await
    }

    /// A valid access token, refreshing shortly before expiry.
    pub async fn access_token(&self) -> Result<String> {
        let (access, stale) = {
            let token = self.client.get_token();
            let token = token.lock().await.map_err(|_| anyhow!("token lock"))?;
            let t = token.as_ref().ok_or_else(|| anyhow!("not signed in"))?;
            let left = t
                .expires_at
                .map(|at| at.timestamp() - unix_now())
                .unwrap_or(0);
            (t.access_token.clone(), left < 60)
        };
        if !stale {
            return Ok(access);
        }
        self.refresh().await?;
        let token = self.client.get_token();
        let token = token.lock().await.map_err(|_| anyhow!("token lock"))?;
        Ok(token
            .as_ref()
            .ok_or_else(|| anyhow!("not signed in"))?
            .access_token
            .clone())
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

async fn set_token(client: &AuthCodePkceSpotify, value: Token) {
    let token = client.get_token();
    if let Ok(mut guard) = token.lock().await {
        *guard = Some(value);
    };
}

/// Minimal loopback listener for the OAuth redirect.
async fn wait_for_code(listener: TcpListener, state: &str) -> Result<String> {
    loop {
        let (mut sock, _) = listener.accept().await?;
        let mut buf = vec![0u8; 8192];
        let n = sock.read(&mut buf).await.unwrap_or(0);
        let request = String::from_utf8_lossy(&buf[..n]);
        let parsed = parse_redirect(&request, state);
        let (status, message) = match &parsed {
            Some(Ok(_)) => (
                "200 OK",
                "Signed in. Return to Rustify for one more approval.",
            ),
            Some(Err(_)) => ("400 Bad Request", "Sign-in failed. Return to Rustify."),
            None => ("404 Not Found", ""),
        };
        let body = format!(
            "<!doctype html><meta charset=utf-8><body style='background:#0d1017;color:#eee;\
             font:18px system-ui;display:grid;place-items:center;height:90vh'>{message}</body>"
        );
        let reply = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = sock.write_all(reply.as_bytes()).await;
        if let Some(result) = parsed {
            return result;
        }
    }
}

/// `None` for unrelated requests (favicon and the like).
fn parse_redirect(request: &str, state: &str) -> Option<Result<String>> {
    let path = request.split_whitespace().nth(1)?;
    let query = path.strip_prefix("/callback?")?;
    let get = |key: &str| {
        query
            .split('&')
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.to_string())
    };
    if get("state").as_deref() != Some(state) {
        return Some(Err(anyhow!("state mismatch")));
    }
    Some(match get("code") {
        Some(code) => Ok(code),
        None => Err(anyhow!(
            "Spotify returned: {}",
            get("error").unwrap_or_else(|| "no code".into())
        )),
    })
}

// -------------------------------------------------------------- Streaming ---

fn stream_client() -> Result<librespot_oauth::OAuthClient> {
    Ok(
        OAuthClientBuilder::new(STREAM_CLIENT_ID, STREAM_REDIRECT, vec!["streaming"])
            .open_in_browser()
            .with_custom_message(
                "Playback approved. You can close this tab and return to Rustify.",
            )
            .build()?,
    )
}

/// Opens the browser for the playback approval.
pub async fn stream_sign_in() -> Result<String> {
    // librespot's redirect listener blocks, so it gets its own thread.
    let waiting =
        tokio::task::spawn_blocking(|| -> Result<_> { Ok(stream_client()?.get_access_token()?) });
    let token = tokio::time::timeout(Duration::from_secs(300), waiting)
        .await
        .map_err(|_| anyhow!("playback approval timed out; restart Rustify and try again"))???;
    save_secret("stream-refresh", &token.refresh_token);
    Ok(token.access_token)
}

/// A fresh playback access token from the stored refresh token.
pub async fn stream_token() -> Result<String> {
    let refresh = load_secret("stream-refresh").ok_or_else(|| anyhow!("not signed in"))?;
    let token = stream_client()?.refresh_token_async(&refresh).await?;
    if !token.refresh_token.is_empty() {
        save_secret("stream-refresh", &token.refresh_token);
    }
    Ok(token.access_token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_parsing() {
        let ok = parse_redirect("GET /callback?code=abc&state=xyz HTTP/1.1", "xyz");
        assert_eq!(ok.unwrap().unwrap(), "abc");
        assert!(
            parse_redirect("GET /callback?code=abc&state=bad HTTP/1.1", "xyz")
                .unwrap()
                .is_err()
        );
        assert!(parse_redirect(
            "GET /callback?error=access_denied&state=xyz HTTP/1.1",
            "xyz"
        )
        .unwrap()
        .is_err());
        assert!(parse_redirect("GET /favicon.ico HTTP/1.1", "xyz").is_none());
    }
}
