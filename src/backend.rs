//! Async work requested by the UI. Results come back over a bounded channel.
use crate::api::{models::*, Api};
use crate::auth::{self, WebAuth};
use crate::cache::{Art, ImageCache, DISK_LIMIT};
use crate::lyrics::{self, Lyrics};
use crate::update::{self, Update};
use eframe::egui;
use std::future::Future;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::{mpsc, Semaphore};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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
    Search(u64, Result<SearchResults, String>),
    Lyrics(String, Lyrics),
    Art(String, Option<Art>),
    Names(Vec<Track>),
    Saved(String, bool),
    Update(Update),
    Failed(String),
    Quit,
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

fn text(e: anyhow::Error) -> String {
    format!("{e:#}")
}

impl Backend {
    pub fn new(
        runtime: tokio::runtime::Handle,
        ctx: egui::Context,
    ) -> (Self, mpsc::Receiver<Event>) {
        let (tx, rx) = mpsc::channel(128);
        let http = reqwest::Client::builder()
            .user_agent(concat!(
                "Glasswave/",
                env!("CARGO_PKG_VERSION"),
                " (https://github.com/VecPrime/Glasswave)"
            ))
            .timeout(Duration::from_secs(60))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        let cache = ImageCache::new(crate::config::data_dir().join("art"), DISK_LIMIT);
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
            art_slots: Arc::new(Semaphore::new(4)),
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
        let Some(api) = self.api() else { return };
        self.spawn(async move {
            Some(Event::Search(
                generation,
                api.search(&query).await.map_err(text),
            ))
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
            c.albums = api.artist_albums(id).await?;
        }
        Page::Playlist(id) => {
            c.context = Some(format!("spotify:playlist:{id}"));
            (c.tracks, c.next) = api.playlist_items(id, None).await?;
        }
        Page::Search | Page::Settings => {}
    }
    Ok(())
}
