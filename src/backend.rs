//! Async work requested by the UI. Results come back over a bounded channel.
use crate::api::{models::*, Api};
use crate::auth::{self, WebAuth};
use crate::cache::{Art, ImageCache, DISK_LIMIT};
use crate::config::{ProxyMode, Settings};
use crate::lyrics::{self, Lyrics};
use crate::update::{self, Update};
use eframe::egui;
use std::future::Future;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use rand::seq::SliceRandom;
use tokio::sync::{mpsc, Semaphore};

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Page {
    Home,
    Search,
    Liked,
    Albums,
    Artists,
    Playlists,
    Album(String),
    Artist(String),
    Playlist(String),
    Settings,
}

#[derive(Default)]
pub struct Content {
    /// Heading for album / artist / playlist pages.
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    pub context: Option<String>,
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
    pub next: Option<String>,
    pub problem: Option<String>,
}

pub enum Event {
    SignedIn(Result<(), String>),
    Step(&'static str),
    Content(Page, Content),
    More(Page, Vec<Track>, Option<String>),
    Sidebar(Vec<Playlist>),
    /// Generation, whether this is the tracks half, and the answer.
    Search(u64, bool, Result<SearchResults, String>),
    Lyrics(String, Lyrics),
    Art(String, Option<Art>),
    Names(Vec<Track>),
    Saved(String, bool),
    /// Every track of a list, already in the order to play it.
    Shuffled(Vec<String>),
    /// Lyrics collected for the library search: (track URI, words) and how many remain.
    Indexed(String, String, usize),
    Update(Update),
    LastPlayed(Box<Track>),
    /// A song was taken out of a playlist: (playlist, song).
    Removed(String, String),
    Created(Box<Playlist>),
    /// The song behind a pasted link.
    Linked(Box<Track>),
    /// The answer to "Check for updates".
    Checked(Result<Option<Update>, String>),
    Failed(String),
    Quit,
    /// A song was added to the playlist with this ID.
    Added(String, String),
}

#[derive(Clone)]
pub struct Backend {
    runtime: tokio::runtime::Handle,
    tx: mpsc::Sender<Event>,
    ctx: egui::Context,
    http: reqwest::Client,
    api: Arc<RwLock<Option<Api>>>,
    cache: ImageCache,
    art_slots: Arc<Semaphore>,
}

fn text_of(e: &anyhow::Error) -> String {
    format!("{e:#}")
}

fn text(e: anyhow::Error) -> String {
    format!("{e:#}")
}

impl Backend {
    pub fn new(
        runtime: tokio::runtime::Handle,
        ctx: egui::Context,
        settings: &Settings,
    ) -> (Self, mpsc::Receiver<Event>) {
        let (tx, rx) = mpsc::channel(128);
        let mut http = reqwest::Client::builder()
            .user_agent(concat!(
                "Rustify/",
                env!("CARGO_PKG_VERSION"),
                " (https://github.com/VecPrime/Rustify)"
            ))
            .timeout(Duration::from_secs(60))
            .connect_timeout(Duration::from_secs(10))
            .pool_idle_timeout(Duration::from_secs(300))
            .tcp_keepalive(Duration::from_secs(60));
        match settings.proxy_mode {
            ProxyMode::Off => http = http.no_proxy(),
            ProxyMode::Custom => {
                if let Some(p) = settings.proxy().and_then(|p| reqwest::Proxy::all(p).ok()) {
                    http = http.proxy(p);
                }
            }
            ProxyMode::Auto => {}
        }
        let http = http.build().unwrap_or_default();
        let cache = ImageCache::new(settings.cache_path(), DISK_LIMIT);
        let trimmer = cache.clone();
        runtime.spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(600));
            loop {
                every.tick().await;
                let c = trimmer.clone();
                let _ = tokio::task::spawn_blocking(move || c.trim()).await;
            }
        });
        let backend = Self {
            runtime,
            tx,
            ctx,
            http,
            api: Default::default(),
            cache,
            art_slots: Arc::new(Semaphore::new(8)),
        };
        (backend, rx)
    }

    fn spawn(&self, work: impl Future<Output = Option<Event>> + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.runtime.spawn(async move {
            if let Some(event) = work.await {
                if tx.send(event).await.is_ok() {
                    ctx.request_repaint();
                }
            }
        });
    }

    async fn progress(&self, event: Event) {
        if self.tx.send(event).await.is_ok() {
            self.ctx.request_repaint();
        }
    }

    fn api(&self) -> Option<Api> {
        self.api.read().ok()?.clone()
    }

    fn set_api(&self, auth: Option<WebAuth>) {
        if let Ok(mut slot) = self.api.write() {
            *slot = auth.map(|a| Api::new(self.http.clone(), Arc::new(a)));
        }
    }

    /// Restore a saved session.
    pub fn restore(&self, client_id: String) {
        let me = self.clone();
        self.spawn(async move {
            let result = WebAuth::restore(&client_id).await;
            Some(Event::SignedIn(match result {
                Ok(auth) => {
                    me.set_api(Some(auth));
                    Ok(())
                }
                Err(e) => Err(text(e)),
            }))
        });
    }

    /// Both browser approvals, one after the other.
    pub fn sign_in(&self, client_id: String) {
        let me = self.clone();
        self.spawn(async move {
            me.progress(Event::Step(
                "Step 1 of 2: approve library access in your browser",
            ))
            .await;
            let auth = match WebAuth::sign_in(&client_id).await {
                Ok(a) => a,
                Err(e) => return Some(Event::SignedIn(Err(text(e)))),
            };
            me.progress(Event::Step("Step 2 of 2: approve playback in your browser"))
                .await;
            if let Err(e) = auth::stream_sign_in().await {
                return Some(Event::SignedIn(Err(text(e))));
            }
            me.set_api(Some(auth));
            Some(Event::SignedIn(Ok(())))
        });
    }

    pub fn sign_out(&self) {
        auth::sign_out();
        self.set_api(None);
    }

    pub fn sidebar(&self) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            Some(match api.playlists().await {
                Ok(p) => Event::Sidebar(p),
                Err(e) => Event::Failed(text(e)),
            })
        });
    }

    pub fn open(&self, page: Page, known: Option<(String, String, Option<String>)>) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            let mut c = Content::default();
            if let Some((title, subtitle, cover)) = known {
                (c.title, c.subtitle, c.cover) = (title, subtitle, cover);
            }
            if let Err(e) = fill(&api, &page, &mut c).await {
                c.problem = Some(text(e));
            }
            Some(Event::Content(page, c))
        });
    }

    pub fn more(&self, page: Page, url: String) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            let result = match &page {
                Page::Liked => api.liked(Some(url)).await,
                Page::Playlist(id) => api.playlist_items(id, Some(url)).await,
                _ => return None,
            };
            Some(match result {
                Ok((tracks, next)) => Event::More(page, tracks, next),
                Err(e) => Event::Failed(text(e)),
            })
        });
    }

    pub fn search(&self, generation: u64, query: String) {
        // Songs are what people are usually after, so they get their own quick request
        // instead of waiting for everything else.
        for (tracks, types) in [(true, "track"), (false, "artist,album,playlist")] {
            let Some(api) = self.api() else { return };
            let query = query.clone();
            self.spawn(async move {
                Some(Event::Search(
                    generation,
                    tracks,
                    api.search(&query, types).await.map_err(text),
                ))
            });
        }
    }

    pub fn warm(&self) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            api.warm().await;
            None
        });
    }

    pub fn lyrics(
        &self,
        uri: String,
        title: String,
        artists: String,
        album: String,
        duration: u32,
    ) {
        let http = self.http.clone();
        self.spawn(async move {
            let found = lyrics::fetch(&http, &title, &artists, &album, duration)
                .await
                .unwrap_or_else(|e| {
                    log::warn!("lyrics: {e}");
                    Lyrics::None
                });
            Some(Event::Lyrics(uri, found))
        });
    }

    pub fn set_cache_dir(&mut self, dir: std::path::PathBuf) {
        self.cache = ImageCache::new(dir, DISK_LIMIT);
    }

    pub fn cache(&self) -> ImageCache {
        self.cache.clone()
    }

    /// Gathers every track of the given lists and shuffles them properly (Fisher–Yates).
    pub fn shuffle_all(&self, pages: Vec<Page>, have: Vec<Track>, spread: bool) {
        let api = self.api();
        self.spawn(async move {
            let mut tracks = have;
            if let Some(api) = api {
                for page in pages {
                    let mut next = None;
                    loop {
                        let result = match &page {
                            Page::Liked => api.liked(next.take()).await,
                            Page::Playlist(id) => api.playlist_items(id, next.take()).await,
                            _ => break,
                        };
                        match result {
                            Ok((more, url)) => {
                                tracks.extend(more);
                                next = url;
                            }
                            Err(e) => return Some(Event::Failed(text(e))),
                        }
                        if next.is_none() || tracks.len() >= 10_000 {
                            break;
                        }
                    }
                }
            }
            Some(Event::Shuffled(shuffled(&tracks, spread)))
        });
    }

    pub fn index_lyrics(&self, tracks: Vec<Track>) {
        let me = self.clone();
        self.spawn(async move {
            let total = tracks.len();
            for (i, t) in tracks.into_iter().enumerate() {
                let album = t.album.as_ref().map(|a| a.name.clone()).unwrap_or_default();
                let found =
                    lyrics::fetch(&me.http, &t.name, &t.artist_line(), &album, t.duration_ms).await;
                // a failed request is left out so it's tried again next time
                if let Ok(found) = found {
                    me.progress(Event::Indexed(t.uri, found.searchable(), total - i - 1))
                        .await;
                }
                // be polite to a free service
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Some(Event::Indexed(String::new(), String::new(), 0))
        });
    }

    pub fn add_to_playlist(&self, id: String, name: String, uri: String) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            Some(match api.add_to_playlist(&id, &uri).await {
                Ok(()) => Event::Added(id, name),
                Err(e) if text_of(&e).contains("403") => Event::Failed(
                    "Spotify said no. Sign out and back in once to allow adding, and pick a \
                     playlist you can edit."
                        .into(),
                ),
                Err(e) => Event::Failed(text(e)),
            })
        });
    }

    pub fn art(&self, key: String, url: String, side: u32) {
        let me = self.clone();
        self.spawn(async move {
            let _slot = me.art_slots.acquire().await.ok()?;
            let art = me.cache.load(&me.http, &url, side).await.ok();
            Some(Event::Art(key, art))
        });
    }

    pub fn names(&self, uris: Vec<String>) {
        let Some(api) = self.api() else { return };
        self.spawn(async move { api.tracks(&uris).await.ok().map(Event::Names) });
    }

    pub fn check_saved(&self, uri: String) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            let saved = api.is_saved(&uri).await.ok()?;
            Some(Event::Saved(uri, saved))
        });
    }

    pub fn set_saved(&self, uri: String, saved: bool) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            Some(match api.set_saved(&uri, saved).await {
                Ok(()) => Event::Saved(uri, saved),
                Err(e) => Event::Failed(text(e)),
            })
        });
    }

    pub fn last_played(&self) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            match api.recently_played().await {
                Ok(tracks) => tracks
                    .into_iter()
                    .next()
                    .map(|t| Event::LastPlayed(Box::new(t))),
                Err(e) => {
                    log::warn!("last played: {e}");
                    None
                }
            }
        });
    }

    pub fn remove_from_playlist(&self, id: String, uri: String) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            Some(match api.remove_from_playlist(&id, &uri).await {
                Ok(()) => Event::Removed(id, uri),
                Err(e) => {
                    log::warn!("remove from playlist: {e}");
                    Event::Failed("Couldn't remove it. You can only edit your own playlists.".into())
                }
            })
        });
    }

    /// Makes a playlist and, if a song was given, puts it in.
    pub fn create_playlist(&self, name: String, first: Option<String>) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            let made = match api.create_playlist(&name).await {
                Ok(p) => p,
                Err(e) => {
                    log::warn!("new playlist: {e}");
                    return Some(Event::Failed(
                        "Couldn't make the playlist. Sign out and back in once, then try again."
                            .into(),
                    ));
                }
            };
            if let Some(uri) = first {
                if let Err(e) = api.add_to_playlist(&made.id, &uri).await {
                    log::warn!("first song: {e}");
                }
            }
            Some(Event::Created(Box::new(made)))
        });
    }

    pub fn linked_track(&self, id: String) {
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            Some(match api.track(&id).await {
                Ok(t) => Event::Linked(Box::new(t)),
                Err(e) => Event::Failed(text(e)),
            })
        });
    }

    pub fn check_updates(&self) {
        let me = self.clone();
        self.spawn(async move {
            loop {
                match update::check(&me.http).await {
                    Ok(Some(u)) => return Some(Event::Update(u)),
                    Ok(None) => {}
                    Err(e) => log::warn!("update check: {e}"),
                }
                tokio::time::sleep(Duration::from_secs(4 * 3600)).await;
            }
        });
    }

    /// One check on request, which also reports "nothing new" and failures.
    pub fn check_now(&self) {
        let http = self.http.clone();
        self.spawn(async move {
            let found = update::check(&http).await.map_err(|e| {
                log::warn!("update check: {e}");
                "Couldn't check for updates. Try again in a moment.".to_string()
            });
            Some(Event::Checked(found))
        });
    }

    pub fn install(&self, u: Update) {
        let http = self.http.clone();
        self.spawn(async move {
            Some(match update::install(&http, &u).await {
                Ok(()) => Event::Quit,
                Err(e) => Event::Failed(text(e)),
            })
        });
    }
}

/// A uniformly random order of the playable tracks, without repeats.
pub fn shuffled(tracks: &[Track], spread: bool) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut list: Vec<&Track> = tracks
        .iter()
        .filter(|t| !t.is_local && !t.uri.is_empty())
        .filter(|t| seen.insert(t.uri.as_str()))
        .collect();
    list.shuffle(&mut rand::thread_rng());
    list.truncate(3000);
    if spread {
        spread_artists(&mut list);
    }
    list.into_iter().map(|t| t.uri.clone()).collect()
}

/// Where the same artist comes up twice running, pulls a later song forward.
fn spread_artists(list: &mut [&Track]) {
    fn lead<'a>(t: &'a Track) -> &'a str {
        t.artists.first().map_or("", |a| a.name.as_str())
    }
    for i in 1..list.len() {
        let previous = lead(list[i - 1]);
        if lead(list[i]) == previous {
            if let Some(other) = (i + 1..list.len()).find(|&j| lead(list[j]) != previous) {
                list.swap(i, other);
            }
        }
    }
}

async fn fill(api: &Api, page: &Page, c: &mut Content) -> anyhow::Result<()> {
    match page {
        Page::Home => {
            // Each shelf is optional: one failing shouldn't blank the page.
            let (recent, top) = tokio::join!(api.recently_played(), api.top_artists());
            match (recent, top) {
                (Err(e), Err(_)) => return Err(e),
                (recent, top) => {
                    c.tracks = recent.unwrap_or_default();
                    c.artists = top.unwrap_or_default();
                }
            }
        }
        Page::Liked => {
            c.title = "Liked Songs".into();
            (c.tracks, c.next) = api.liked(None).await?;
        }
        Page::Albums => c.albums = api.saved_albums().await?,
        Page::Artists => c.artists = api.followed_artists().await?,
        Page::Playlists => c.playlists = api.playlists().await?,
        Page::Album(id) => {
            let (album, tracks) = api.album_tracks(id).await?;
            c.title = album.name;
            c.subtitle = join_artists(&album.artists);
            c.cover = pick(&album.images, 200);
            c.context = Some(album.uri);
            c.tracks = tracks;
        }
        Page::Artist(id) => {
            c.context = Some(format!("spotify:artist:{id}"));
            if c.title.is_empty() {
                c.title = api.artist(id).await.map(|a| a.name).unwrap_or_default();
            }
            c.albums = api.artist_albums(id).await?;
        }
        Page::Playlist(id) => {
            c.context = Some(format!("spotify:playlist:{id}"));
            if c.title.is_empty() {
                if let Ok(p) = api.playlist(id).await {
                    c.cover = pick(&p.images, 200);
                    c.title = p.name;
                    c.subtitle = p.owner.display_name.unwrap_or_default();
                }
            }
            match api.playlist_items(id, None).await {
                Ok(found) => (c.tracks, c.next) = found,
                // someone else's playlist: Spotify won't list it, but it can be played
                Err(e) if e.to_string().contains("403") => log::info!("playlist not listable"),
                Err(e) => return Err(e),
            }
        }
        Page::Search | Page::Settings => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::ArtistRef;

    #[test]
    fn shuffle_keeps_every_song_once_and_spreads_artists() {
        let tracks: Vec<Track> = (0..40)
            .map(|i| Track {
                uri: format!("t{i}"),
                artists: vec![ArtistRef {
                    id: String::new(),
                    name: if i < 20 { "A" } else { "B" }.into(),
                }],
                ..Default::default()
            })
            .collect();
        let mut out = shuffled(&tracks, false);
        out.sort();
        out.dedup();
        assert_eq!(out.len(), 40);
        let out = shuffled(&tracks[..6], true);
        assert_eq!(out.len(), 6);
    }
}
