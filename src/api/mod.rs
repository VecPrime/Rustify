//! Web API calls (post February 2026 paths) with refresh, `429` and offline handling.
pub mod models;

use crate::auth::WebAuth;
use anyhow::{anyhow, bail, Result};
use models::*;
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use std::sync::Arc;
use std::time::Duration;

const BASE: &str = "https://api.spotify.com/v1";

#[derive(Clone)]
pub struct Api {
    http: reqwest::Client,
    auth: Arc<WebAuth>,
}

/// Exponential backoff: 1, 2, 4, 8... capped at 30 seconds.
pub fn backoff(attempt: u32) -> Duration {
    Duration::from_secs((1u64 << attempt.min(5)).min(30))
}

impl Api {
    pub fn new(http: reqwest::Client, auth: Arc<WebAuth>) -> Self {
        Self { http, auth }
    }

    async fn send(
        &self,
        method: Method,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<reqwest::Response> {
        let url = if url.starts_with("http") {
            url.to_string()
        } else {
            format!("{BASE}{url}")
        };
        // `next` links come from Spotify; never send the token anywhere else.
        if !url.starts_with(BASE) {
            bail!("unexpected address from Spotify");
        }
        let mut refreshed = false;
        let mut attempt = 0;
        loop {
            let token = self.auth.access_token().await?;
            let mut req = self
                .http
                .request(method.clone(), &url)
                .bearer_auth(token)
                .query(query);
            if method != Method::GET {
                req = req.header(reqwest::header::CONTENT_LENGTH, 0);
            }
            let response = match req.send().await {
                Ok(r) => r,
                Err(e) if attempt < 3 => {
                    log::warn!("network error, retrying: {e}");
                    tokio::time::sleep(backoff(attempt)).await;
                    attempt += 1;
                    continue;
                }
                Err(_) => bail!("Can't reach Spotify. Check your connection."),
            };
            match response.status() {
                StatusCode::UNAUTHORIZED if !refreshed => {
                    self.auth.refresh().await?;
                    refreshed = true;
                }
                StatusCode::TOO_MANY_REQUESTS => {
                    let wait = response
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse::<u64>().ok())
                        .unwrap_or(2);
                    if wait > 30 || attempt >= 3 {
                        bail!("Spotify is rate limiting this app. Try again in {wait} seconds.");
                    }
                    tokio::time::sleep(Duration::from_secs(wait.max(1))).await;
                    attempt += 1;
                }
                s if s.is_server_error() && attempt < 3 => {
                    tokio::time::sleep(backoff(attempt)).await;
                    attempt += 1;
                }
                s if s.is_success() => return Ok(response),
                StatusCode::FORBIDDEN => bail!(
                    "Spotify refused this request (403). Check that your account is added under \
                     User Management in your Developer app."
                ),
                s => bail!("Spotify returned {s}"),
            }
        }
    }

    async fn get<T: DeserializeOwned>(&self, url: &str, query: &[(&str, &str)]) -> Result<T> {
        let response = self.send(Method::GET, url, query).await?;
        response
            .json()
            .await
            .map_err(|e| anyhow!("unexpected reply from Spotify: {e}"))
    }

    pub async fn liked(&self, next: Option<String>) -> Result<(Vec<Track>, Option<String>)> {
        let page: Page<SavedTrack> = match next {
            Some(url) => self.get(&url, &[]).await?,
            None => self.get("/me/tracks", &[("limit", "50")]).await?,
        };
        let next = page.next.clone();
        Ok((
            page.list().into_iter().filter_map(|s| s.track).collect(),
            next,
        ))
    }

    pub async fn playlist_items(
        &self,
        id: &str,
        next: Option<String>,
    ) -> Result<(Vec<Track>, Option<String>)> {
        let page: Page<PlaylistEntry> = match next {
            Some(url) => self.get(&url, &[]).await?,
            None => {
                self.get(&format!("/playlists/{id}/items"), &[("limit", "50")])
                    .await?
            }
        };
        let next = page.next.clone();
        Ok((
            page.list().into_iter().filter_map(|s| s.item).collect(),
            next,
        ))
    }

    pub async fn playlists(&self) -> Result<Vec<Playlist>> {
        let mut all = Vec::new();
        let mut page: Page<Playlist> = self.get("/me/playlists", &[("limit", "50")]).await?;
        loop {
            let next = page.next.take();
            all.extend(page.list());
            match next {
                Some(url) if all.len() < 500 => page = self.get(&url, &[]).await?,
                _ => return Ok(all),
            }
        }
    }

    pub async fn saved_albums(&self) -> Result<Vec<Album>> {
        let mut all = Vec::new();
        let mut page: Page<SavedAlbum> = self.get("/me/albums", &[("limit", "50")]).await?;
        loop {
            let next = page.next.take();
            all.extend(page.list().into_iter().filter_map(|s| s.album));
            match next {
                Some(url) if all.len() < 500 => page = self.get(&url, &[]).await?,
                _ => return Ok(all),
            }
        }
    }

    pub async fn followed_artists(&self) -> Result<Vec<Artist>> {
        #[derive(serde::Deserialize)]
        struct Wrap {
            artists: Page<Artist>,
        }
        let mut all = Vec::new();
        let mut wrap: Wrap = self
            .get("/me/following", &[("type", "artist"), ("limit", "50")])
            .await?;
        loop {
            let next = wrap.artists.next.take();
            all.extend(wrap.artists.list());
            match next {
                Some(url) if all.len() < 500 => wrap = self.get(&url, &[]).await?,
                _ => return Ok(all),
            }
        }
    }

    pub async fn album_tracks(&self, id: &str) -> Result<(Album, Vec<Track>)> {
        let album: Album = self.get(&format!("/albums/{id}"), &[]).await?;
        let mut tracks = Vec::new();
        let mut page: Page<Track> = self
            .get(&format!("/albums/{id}/tracks"), &[("limit", "50")])
            .await?;
        loop {
            let next = page.next.take();
            tracks.extend(page.list());
            match next {
                Some(url) if tracks.len() < 500 => page = self.get(&url, &[]).await?,
                _ => break,
            }
        }
        for t in &mut tracks {
            t.album = Some(album.clone());
        }
        Ok((album, tracks))
    }

    /// The whole discography, ten at a time (the most a new developer app may ask for).
    pub async fn artist_albums(&self, id: &str) -> Result<Vec<Album>> {
        let mut all = Vec::new();
        let mut page: Page<Album> = self
            .get(
                &format!("/artists/{id}/albums"),
                &[("include_groups", "album,single,compilation"), ("limit", "10")],
            )
            .await?;
        loop {
            let next = page.next.take();
            all.extend(page.list());
            match next {
                Some(url) if all.len() < 100 => page = self.get(&url, &[]).await?,
                _ => return Ok(all),
            }
        }
    }

    pub async fn add_to_playlist(&self, id: &str, uri: &str) -> Result<()> {
        self.send(Method::POST, &format!("/playlists/{id}/items"), &[("uris", uri)])
            .await?;
        Ok(())
    }

    pub async fn search(&self, q: &str, types: &str) -> Result<SearchResults> {
        // New developer apps are capped at 10 results per type.
        self.get(
            "/search",
            &[
                ("q", q),
                ("type", types),
                ("limit", "10"),
            ],
        )
        .await
    }

    /// Opens the connection (and renews the token) before it's needed.
    pub async fn warm(&self) {
        let _ = self.send(Method::GET, "/me", &[]).await;
    }

    /// Names for queued URIs (up to 50 at a time).
    pub async fn tracks(&self, uris: &[String]) -> Result<Vec<Track>> {
        #[derive(serde::Deserialize)]
        struct Wrap {
            tracks: Vec<Option<Track>>,
        }
        let ids: Vec<&str> = uris
            .iter()
            .filter_map(|u| u.strip_prefix("spotify:track:"))
            .take(50)
            .collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let wrap: Wrap = self.get("/tracks", &[("ids", &ids.join(","))]).await?;
        Ok(wrap.tracks.into_iter().flatten().collect())
    }

    pub async fn recently_played(&self) -> Result<Vec<Track>> {
        #[derive(serde::Deserialize)]
        struct Item {
            track: Track,
        }
        let page: Page<Item> = self
            .get("/me/player/recently-played", &[("limit", "30")])
            .await?;
        let mut seen = std::collections::HashSet::new();
        Ok(page
            .list()
            .into_iter()
            .map(|i| i.track)
            .filter(|t| seen.insert(t.uri.clone()))
            .take(12)
            .collect())
    }

    pub async fn top_artists(&self) -> Result<Vec<Artist>> {
        let page: Page<Artist> = self.get("/me/top/artists", &[("limit", "8")]).await?;
        Ok(page.list())
    }

    pub async fn is_saved(&self, uri: &str) -> Result<bool> {
        let v: Vec<bool> = self.get("/me/library/contains", &[("uris", uri)]).await?;
        Ok(v.first().copied().unwrap_or(false))
    }

    pub async fn set_saved(&self, uri: &str, saved: bool) -> Result<()> {
        let method = if saved { Method::PUT } else { Method::DELETE };
        self.send(method, "/me/library", &[("uris", uri)]).await?;
        Ok(())
    }
}
