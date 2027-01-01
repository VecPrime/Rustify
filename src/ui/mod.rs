//! Window, screens and event handling.
mod art;
mod backdrop;
#[cfg(feature = "demo")]
mod demo;
mod dock;
mod extras;
mod library;
mod motion;
mod recent;
mod screens;
mod search;
mod session;
mod settings;
mod side;
mod theme;
mod views;
mod widgets;

use crate::api::models::Track;
use crate::auth;
use crate::backend::{Backend, Content, Event, Page};
use crate::config::{AccentMode, Animation, CloseAction, Settings, Startup};
use crate::lyrics::Lyrics;
use crate::platform;
use crate::player::{
    self, rules,
    state::{Link, PlayerState},
    Cmd,
};
use crate::update::Update;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Ui};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};

#[derive(Clone, Copy, PartialEq)]
pub enum Drawer {
    Queue,
    Lyrics,
    NowPlaying,
}

pub enum Screen {
    Splash,
    Setup,
    Main,
}

pub struct App {
    pub backend: Backend,
    events: mpsc::Receiver<Event>,
    pub cmds: player::CmdTx,
    player_rx: watch::Receiver<PlayerState>,
    settings_tx: watch::Sender<Settings>,
    pub settings: Settings,
    pub now: PlayerState,

    pub screen: Screen,
    started: Instant,
    signed_in: bool,
    pub setup_status: Option<String>,
    pub setup_error: Option<String>,
    pub busy: bool,
    pub client_input: String,

    pub page: Page,
    pub content: HashMap<Page, Content>,
    pub loading_more: bool,
    pub page_changed: Instant,
    pub sidebar: Vec<crate::api::models::Playlist>,
    pub drawer: Option<Drawer>,
    pub drawer_shown: Drawer,

    pub search: search::Search,
    pub recents: recent::Recents,
    pub focus_search: bool,

    pub tab: settings::Tab,
    backdrop: backdrop::Backdrop,
    pub devices: Option<Vec<String>>,
    pub cache_size: Option<u64>,
    pub unsaved: bool,
    pub reconnect_needed: bool,
    picker: Option<std::sync::mpsc::Receiver<Picked>>,
    runtime: tokio::runtime::Handle,
    /// 0 = dark, 1 = light; eased while switching.
    light: f32,
    pub pill_y: f32,
    pub track_changed: Instant,
    screen_changed: Instant,
    start_minimized: bool,
    /// Page to load once signed in again.
    reopen: Option<(Page, session::Known)>,

    pub rules: rules::Rules,
    pub filter: library::Filter,
    pub lyric_index: HashMap<String, String>,
    /// Songs still to be looked up for lyric search.
    pub indexing: Option<usize>,
    pub blackout: bool,
    /// Track being trimmed: (uri, rule).
    pub trimming: Option<(String, rules::Trim)>,

    pub textures: art::Textures,
    pub names: HashMap<String, Track>,
    names_asked: Vec<String>,
    pub lyrics: Option<(String, Option<Lyrics>)>,
    pub lyric_line: Option<usize>,
    pub saved: HashMap<String, bool>,
    last_uri: String,

    pub accent: Color32,
    /// The logo in the current theme colours, with the colours it was drawn for.
    pub logo: Option<((Color32, bool), egui::TextureHandle)>,
    accent_target: Color32,
    pub toast: Option<(String, Instant)>,
    pub update: Option<Update>,
    pub update_later: bool,
    pub installing: bool,
    checking: bool,

    pub drag_volume: Option<u8>,
    pub drag_seek: Option<f32>,
    pub before_mute: u8,

    hwnd: isize,
    quitting: Arc<AtomicBool>,
    tray: Option<tray_icon::TrayIcon>,
    tray_song: Option<tray_icon::menu::MenuItem>,
    tray_shows: String,
    /// Name being typed for a new playlist, and the song to put in it.
    new_playlist: Option<(String, Option<String>)>,
    /// A song to scroll the open list to.
    jump: Option<String>,
    saved_json: String,
    cjk_loaded: bool,

    history: Vec<(Page, session::Known)>,
    forward: Vec<(Page, session::Known)>,
    /// The list playback was last started from.
    source: (Option<String>, Vec<String>),
    /// Last time's song, shown until something plays.
    restored: Option<crate::player::state::NowPlaying>,
    restored_at: u32,
    session_saved: Instant,
    pub sort: library::Sort,
    /// What the Undo button on the current message would take back.
    pub undo: Option<Undo>,
    mini: Option<session::Mini>,
    hidden: bool,
    hotkeys: Option<platform::hotkeys::Hotkeys>,
}

#[derive(Clone)]
pub enum Undo {
    Song(String),
    Artist(String),
}

/// What a file dialog came back with.
enum Picked {
    Background(std::path::PathBuf),
    CacheFolder(std::path::PathBuf),
}

fn window_handle(cc: &eframe::CreationContext) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Maps a Windows font instead of reading it in: only the parts that get drawn take
/// memory, which matters for the Chinese, Japanese and Korean ones (tens of megabytes).
fn map_font(name: &str) -> Option<&'static [u8]> {
    static MAPPED: Mutex<BTreeMap<String, &'static [u8]>> = Mutex::new(BTreeMap::new());
    let mut mapped = MAPPED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(bytes) = mapped.get(name) {
        return Some(bytes);
    }
    let file = std::fs::File::open(format!("C:\\Windows\\Fonts\\{name}")).ok()?;
    // SAFETY: system font files aren't rewritten while programs are using them.
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    // kept for the life of the program, as the fonts are
    let bytes: &'static [u8] = Box::leak(Box::new(map));
    mapped.insert(name.into(), bytes);
    Some(bytes)
}

/// Windows fonts give wider language coverage than the built-in ones.
fn load_fonts(ctx: &egui::Context, cjk: bool) {
    let mut fonts = egui::FontDefinitions::default();
    let mut add = |name: &str, first: bool| {
        let Some(bytes) = map_font(name) else {
            return;
        };
        fonts
            .font_data
            .insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            if first {
                family.insert(0, name.into());
            } else {
                family.push(name.into());
            }
        }
    };
    add("segoeui.ttf", true);
    add("seguisym.ttf", false);
    if cjk {
        add("msgothic.ttc", false);
        add("malgun.ttf", false);
        add("msyh.ttc", false);
    }
    ctx.set_fonts(fonts);
}

fn needs_cjk(s: &str) -> bool {
    s.chars().any(|c| matches!(c as u32, 0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

impl App {
    pub fn new(cc: &eframe::CreationContext, runtime: tokio::runtime::Handle) -> Self {
        let ctx = cc.egui_ctx.clone();
        let settings = Settings::load();
        let (settings_tx, settings_rx) = watch::channel(settings.clone());
        let engine = {
            let _guard = runtime.enter();
            player::start(settings_rx.clone())
        };
        let (backend, events) = Backend::new(runtime.clone(), ctx.clone(), &settings);
        apply_sound(&settings);
        platform::system::register_notifications();
        // keeps the Run entry pointing at wherever the app lives now
        if settings.startup != Startup::No {
            platform::system::set_startup(settings.startup);
        }
        let hwnd = window_handle(cc);
        let quitting = Arc::new(AtomicBool::new(false));

        let tray = cfg!(windows)
            .then(|| {
                platform::tray::create(ctx.clone(), hwnd, engine.cmds.clone(), quitting.clone())
            })
            .and_then(|t| t.map_err(|e| log::warn!("tray unavailable: {e}")).ok());
        let (tray, tray_song) = tray.unzip();
        platform::media::spawn(
            hwnd,
            engine.cmds.clone(),
            engine.state.clone(),
            runtime.clone(),
        );
        platform::discord::spawn(settings_rx, engine.state.clone(), runtime.clone());

        // Repaint when playback changes, but never while nothing is on screen.
        let mut changes = engine.state.clone();
        let repaint = ctx.clone();
        runtime.spawn(async move {
            while changes.changed().await.is_ok() {
                if platform::is_visible(hwnd) {
                    repaint.request_repaint();
                }
            }
        });

        let accent = Color32::from_rgb(
            settings.accent[0],
            settings.accent[1],
            settings.accent[2],
        );
        let light = if settings.light { 1.0 } else { 0.0 };
        load_fonts(&ctx, false);
        backend.check_updates();

        let signed_in =
            !cfg!(feature = "demo") && !settings.client_id.is_empty() && auth::has_saved_login();
        if signed_in {
            backend.restore(settings.client_id.clone());
        }
        #[allow(unused_mut)]
        let mut app = Self {
            backend,
            events,
            cmds: engine.cmds,
            player_rx: engine.state,
            settings_tx,
            search: Default::default(),
            recents: recent::Recents::load(),
            tab: Default::default(),
            backdrop: Default::default(),
            devices: None,
            cache_size: None,
            unsaved: false,
            reconnect_needed: false,
            picker: None,
            runtime: runtime.clone(),
            light,
            pill_y: 0.0,
            track_changed: Instant::now(),
            screen_changed: Instant::now(),
            start_minimized: std::env::args().any(|a| a == "--minimized"),
            reopen: None,
            rules: rules::Rules::load(),
            filter: Default::default(),
            lyric_index: library::load_lyrics(),
            indexing: None,
            blackout: false,
            trimming: None,
            now: PlayerState::default(),
            client_input: settings.client_id.clone(),
            settings,
            screen: Screen::Splash,
            started: Instant::now(),
            signed_in,
            setup_status: None,
            setup_error: None,
            busy: signed_in,
            page: Page::Home,
            content: HashMap::new(),
            loading_more: false,
            page_changed: Instant::now(),
            sidebar: Vec::new(),
            drawer: None,
            drawer_shown: Drawer::Queue,
            focus_search: false,
            textures: Default::default(),
            names: HashMap::new(),
            names_asked: Vec::new(),
            lyrics: None,
            lyric_line: None,
            saved: HashMap::new(),
            last_uri: String::new(),
            accent,
            logo: None,
            accent_target: accent,
            toast: None,
            update: None,
            update_later: false,
            installing: false,
            checking: false,
            drag_volume: None,
            drag_seek: None,
            before_mute: 70,
            hwnd,
            quitting,
            tray: tray,
            tray_song,
            tray_shows: String::new(),
            new_playlist: None,
            jump: None,
            saved_json: String::new(),
            cjk_loaded: false,
            history: Vec::new(),
            forward: Vec::new(),
            source: Default::default(),
            restored: None,
            restored_at: 0,
            session_saved: Instant::now(),
            sort: Default::default(),
            undo: None,
            mini: None,
            hidden: false,
            hotkeys: None,
        };
        app.restore_session();
        app.apply_hotkeys();
        rules::set(app.rules.clone());
        #[cfg(feature = "demo")]
        app.demo();
        app.apply_settings(&ctx);
        app
    }

    fn restore_session(&mut self) {
        if cfg!(feature = "demo") || !self.signed_in || !self.settings.resume {
            return;
        }
        let Some(saved) = session::load() else { return };
        self.source = (saved.context, saved.tracks);
        self.restored = saved.track;
        self.restored_at = saved.position_ms;
        if saved.page != Page::Home {
            self.page = saved.page.clone();
            if !matches!(saved.page, Page::Search | Page::Settings) {
                // opened once signed in
                self.reopen = Some((saved.page, saved.known));
            }
        }
        self.keep_restored();
    }

    /// Turns the system-wide shortcuts on or off to match the setting.
    pub fn apply_hotkeys(&mut self) {
        if !self.settings.hotkeys {
            self.hotkeys = None;
            return;
        }
        if self.hotkeys.is_some() {
            return;
        }
        let backend = self.backend.clone();
        let started = platform::hotkeys::Hotkeys::start(
            self.cmds.clone(),
            self.player_rx.clone(),
            move |uri| backend.set_saved(uri, true),
        );
        if let Some((keys, taken)) = started {
            self.hotkeys = Some(keys);
            if taken > 0 {
                self.say(format!("{taken} shortcuts are already used by another program."));
            }
        }
    }

    /// Never blocks: if the engine is busy the click is dropped, not queued forever.
    pub fn send(&mut self, cmd: Cmd) {
        let Some(cmd) = self.intercept(cmd) else { return };
        if let Cmd::Load { context, tracks, .. } = &cmd {
            self.source = (context.clone(), tracks.clone());
            self.restored = None;
        }
        if self.cmds.try_send(cmd).is_err() {
            self.say("The player is busy. Try again.");
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.undo = None;
        self.toast = Some((text.into(), Instant::now()));
    }

    pub fn save_settings(&mut self) {
        self.unsaved = false;
        self.settings.save();
        self.settings_tx.send_replace(self.settings.clone());
        apply_sound(&self.settings);
    }

    /// Pushes settings that show or sound straight away.
    pub fn apply_settings(&mut self, ctx: &egui::Context) {
        apply_sound(&self.settings);
        motion::set_speed(match self.settings.animation {
            Animation::Smooth => 1.0,
            Animation::Quick => 0.55,
            Animation::Off => 0.0,
        });
        self.backdrop.set(
            ctx,
            self.settings.background.as_deref(),
            self.settings.bg_blur,
        );
        self.settings.zoom = self.settings.zoom.clamp(0.7, 1.3);
        if (ctx.zoom_factor() - self.settings.zoom).abs() > 0.01 {
            ctx.set_zoom_factor(self.settings.zoom);
        }
        self.restyle(ctx);
        ctx.request_repaint();
    }

    fn restyle(&self, ctx: &egui::Context) {
        let s = &self.settings;
        let fallback = if s.light {
            theme::LIGHT_BASE
        } else {
            theme::DARK_BASE
        };
        let chosen = s
            .base
            .map_or(fallback, |c| Color32::from_rgb(c[0], c[1], c[2]));
        // while switching, pass through the two defaults so the change is a fade
        let target = if s.light { 1.0 } else { 0.0 };
        let base = if (self.light - target).abs() > 0.001 {
            theme::lerp(theme::DARK_BASE, theme::LIGHT_BASE, self.light)
        } else {
            chosen
        };
        theme::set_palette(self.light, base, s.glass.clamp(20, 100));
        theme::apply(ctx, self.accent, 0.08 * motion::speed());
    }

    /// Redraws the sidebar, window and tray logos when the theme colour changes.
    fn refresh_logo(&mut self, ctx: &egui::Context) {
        let key = (self.accent_target, self.settings.light);
        if self.logo.as_ref().is_some_and(|(drawn, _)| *drawn == key) {
            return;
        }
        let (c, light) = key;
        let accent = [c.r(), c.g(), c.b()];
        let image = |size: u32| crate::platform::icon_rgba(size, accent, light);
        let picture = egui::ColorImage::from_rgba_unmultiplied([64, 64], &image(64));
        let texture = ctx.load_texture("logo", picture, egui::TextureOptions::LINEAR);
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(Arc::new(egui::IconData {
            rgba: image(256),
            width: 256,
            height: 256,
        }))));
        if let Some(tray) = &self.tray {
            if let Ok(icon) = crate::platform::tray::icon(accent, light) {
                let _ = tray.set_icon(Some(icon));
            }
        }
        self.logo = Some((key, texture));
    }

    fn pick_background(&mut self) {
        self.pick(|| async {
            rfd::AsyncFileDialog::new()
                .add_filter("Pictures and GIFs", &["gif", "png", "jpg", "jpeg", "webp", "bmp"])
                .pick_file()
                .await
                .map(|f| Picked::Background(f.path().to_path_buf()))
        });
    }

    fn pick_cache_folder(&mut self) {
        self.pick(|| async {
            rfd::AsyncFileDialog::new()
                .pick_folder()
                .await
                .map(|f| Picked::CacheFolder(f.path().to_path_buf()))
        });
    }

    /// Runs a file dialog without freezing the window.
    fn pick<F>(&mut self, dialog: impl FnOnce() -> F)
    where
        F: std::future::Future<Output = Option<Picked>> + Send + 'static,
    {
        if self.picker.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let future = dialog();
        self.runtime.spawn(async move {
            if let Some(p) = future.await {
                let _ = tx.send(p);
            }
        });
        self.picker = Some(rx);
    }

    fn take_picks(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| Some(f.path().to_path_buf())));
        if let Some(path) = dropped {
            self.use_background(ctx, path);
        }
        let Some(rx) = &self.picker else { return };
        match rx.try_recv() {
            Ok(Picked::Background(path)) => {
                self.picker = None;
                self.use_background(ctx, path);
            }
            Ok(Picked::CacheFolder(path)) => {
                self.picker = None;
                self.settings.cache_dir = Some(path);
                self.backend.set_cache_dir(self.settings.cache_path());
                self.cache_size = None;
                self.save_settings();
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.picker = None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
    }

    fn use_background(&mut self, ctx: &egui::Context, path: std::path::PathBuf) {
        self.settings.background = Some(path);
        // a background brings its own colours
        if self.settings.accent_mode == AccentMode::Album {
            self.settings.accent_mode = AccentMode::Background;
        }
        self.save_settings();
        self.apply_settings(ctx);
    }

    pub fn navigate(
        &mut self,
        ctx: &egui::Context,
        page: Page,
        known: Option<(String, String, Option<String>)>,
    ) {
        if self.page == page && self.content.contains_key(&page) {
            return;
        }
        if self.page != page {
            self.push_history();
        }
        self.show_page(ctx, page, known);
    }

    fn show_page(&mut self, ctx: &egui::Context, page: Page, known: session::Known) {
        self.jump = None;
        self.sort = Default::default();
        self.page = page.clone();
        self.page_changed = Instant::now();
        motion::page_changed(ctx);
        self.filter.clear();
        self.filter.in_lyrics = false;
        if page == Page::Search {
            self.backend.warm();
        }
        if page == Page::Settings {
            self.cache_size = None;
        }
        self.loading_more = false;
        self.focus_search = page == Page::Search;
        // Keep a handful of pages in memory, no more.
        if self.content.len() > 8 {
            let keep = self.page.clone();
            self.content.retain(|p, _| *p == keep);
        }
        if !matches!(page, Page::Search | Page::Settings) {
            let fresh = self.content.get(&page).is_some_and(|c| c.problem.is_none());
            if !fresh {
                self.content.remove(&page);
                self.backend.open(page, known);
            }
        }
        ctx.request_repaint();
    }

    pub fn reload(&mut self) {
        self.content.remove(&self.page);
        self.backend.open(self.page.clone(), None);
    }

    pub fn sign_in(&mut self) {
        let id = self.client_input.trim().to_string();
        if !crate::config::valid_client_id(&id) {
            self.setup_error = Some(format!(
                "A Client ID is 32 letters and numbers, but this has {} characters. Copy it from your app's Basic Information page.",
                id.chars().count()
            ));
            return;
        }
        self.settings.client_id = id.clone();
        self.save_settings();
        self.setup_error = None;
        self.busy = true;
        self.backend.sign_in(id);
    }

    pub fn sign_out(&mut self) {
        self.backend.sign_out();
        self.send(Cmd::Restart);
        self.signed_in = false;
        self.content.clear();
        self.sidebar.clear();
        self.saved.clear();
        self.history.clear();
        self.forward.clear();
        self.restored = None;
        self.source = Default::default();
        self.now.track = None;
        let _ = std::fs::remove_file(crate::config::data_dir().join("session.json"));
        self.saved_json.clear();
        self.page = Page::Home;
        self.screen = Screen::Setup;
    }

    pub fn install_update(&mut self) {
        if let Some(u) = self.update.clone() {
            self.installing = true;
            self.backend.install(u);
        }
    }

    fn handle(&mut self, ctx: &egui::Context, event: Event) {
        match event {
            Event::Step(s) => self.setup_status = Some(s.to_string()),
            Event::SignedIn(Ok(())) => {
                self.busy = false;
                self.setup_status = None;
                if matches!(self.screen, Screen::Setup) {
                    self.screen_changed = Instant::now();
                }
                let first = !self.signed_in;
                self.signed_in = true;
                if self.settings.resume && self.restored.is_none() {
                    self.backend.last_played();
                }
                self.backend.sidebar();
                self.backend.open(Page::Home, None);
                if let Some((page, known)) = self.reopen.take() {
                    self.backend.open(page, known);
                }
                if first {
                    self.send(Cmd::Restart);
                }
                if !matches!(self.screen, Screen::Splash) {
                    self.screen = Screen::Main;
                }
            }
            Event::SignedIn(Err(e)) => {
                self.busy = false;
                self.signed_in = false;
                self.setup_status = None;
                self.setup_error = Some(e);
                if !matches!(self.screen, Screen::Splash) {
                    self.screen = Screen::Setup;
                }
            }
            Event::Content(page, content) => {
                for t in &content.tracks {
                    self.names.insert(t.uri.clone(), t.clone());
                }
                if page == self.page {
                    motion::page_changed(ctx);
                }
                self.content.insert(page, content);
            }
            Event::More(page, tracks, next) => {
                self.loading_more = false;
                if let Some(c) = self.content.get_mut(&page) {
                    c.tracks.extend(tracks);
                    c.next = next;
                }
            }
            Event::Sidebar(p) => self.sidebar = p,
            Event::Search(generation, tracks, result) => match result {
                Ok(r) => {
                    let first = self.search.results.tracks.items.is_empty();
                    if self.search.answer(generation, tracks, Some(r)) && tracks && first {
                        motion::page_changed(ctx);
                    }
                }
                Err(e) => {
                    if self.search.answer(generation, tracks, None) {
                        self.say(e);
                    }
                }
            },
            Event::Lyrics(uri, found) => {
                if let Some((current, slot)) = &mut self.lyrics {
                    if *current == uri {
                        *slot = Some(found);
                    }
                }
            }
            Event::Art(key, art) => self.textures.insert(ctx, key, art),
            Event::Names(tracks) => {
                if self.names.len() > 600 {
                    self.names.clear();
                }
                for t in tracks {
                    self.names.insert(t.uri.clone(), t);
                }
            }
            Event::Saved(uri, saved) => {
                if self.saved.len() > 300 {
                    self.saved.clear();
                }
                self.saved.insert(uri, saved);
            }
            Event::Shuffled(tracks) => {
                if tracks.is_empty() {
                    self.say("Nothing there to shuffle.");
                } else {
                    self.say(format!("Shuffled {} songs", tracks.len()));
                    // already in random order, so the player mustn't reorder it
                    self.send(Cmd::Shuffle(false));
                    let start = tracks.first().cloned();
                    self.send(Cmd::Load {
                        context: None,
                        tracks,
                        start,
                    });
                }
            }
            Event::Indexed(uri, words, left) => {
                if !uri.is_empty() {
                    self.lyric_index.insert(uri, words);
                }
                self.indexing = (left > 0).then_some(left);
                if left % 20 == 0 {
                    library::save_lyrics(&self.lyric_index);
                }
            }
            Event::Update(u) => {
                self.update = Some(u);
                self.update_later = false;
            }
            Event::LastPlayed(track) => self.show_last_played(&track),
            Event::Removed(id, uri) => {
                if let Some(c) = self.content.get_mut(&Page::Playlist(id)) {
                    c.tracks.retain(|t| t.uri != uri);
                }
                self.say("Removed from the playlist");
            }
            Event::Created(p) => {
                self.say(format!("Made {}", p.name));
                self.sidebar.insert(0, (*p).clone());
                if let Some(c) = self.content.get_mut(&Page::Playlists) {
                    c.playlists.insert(0, *p);
                }
            }
            Event::Linked(track) => {
                let album = track.album.as_ref().map(|a| a.id.clone());
                match album.filter(|id| !id.is_empty()) {
                    Some(id) => {
                        self.navigate(ctx, Page::Album(id), None);
                        self.jump = Some(track.uri.clone());
                    }
                    None => self.say("Couldn't open that song."),
                }
            }
            Event::Checked(found) => {
                self.checking = false;
                match found {
                    Ok(Some(u)) => {
                        self.update = Some(u);
                        self.update_later = false;
                    }
                    Ok(None) => self.say(format!(
                        "You're on the latest version ({}).",
                        crate::config::VERSION
                    )),
                    Err(e) => self.say(e),
                }
            }
            Event::Failed(e) => {
                self.loading_more = false;
                self.installing = false;
                self.say(e);
            }
            Event::Added(id, name) => {
                // the cached copy is now out of date
                if self.page != Page::Playlist(id.clone()) {
                    self.content.remove(&Page::Playlist(id));
                }
                self.say(format!("Added to {name}"));
            }
            Event::Quit => {
                self.quitting.store(true, Relaxed);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn sync(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events.try_recv() {
            self.handle(ctx, event);
        }
        if !cfg!(feature = "demo") && self.player_rx.has_changed().unwrap_or(false) {
            let next = self.player_rx.borrow_and_update().clone();
            if next.track.is_none() && self.restored.is_none() && self.settings.resume {
                if let Some(t) = self.now.track.clone() {
                    self.restored_at = self.now.position().min(t.duration_ms);
                    self.restored = Some(t);
                }
            }
            self.now = next;
            if self.now.link == Link::NeedsSignIn && self.signed_in {
                self.setup_error = Some("Your sign-in expired. Sign in again.".into());
                self.screen = Screen::Setup;
                self.signed_in = false;
                self.busy = false;
            }
            if let Some(n) = self.now.notice.clone() {
                if self.toast.as_ref().is_none_or(|(t, _)| *t != n) {
                    self.say(n);
                }
            }
        }
        self.keep_restored();
        if self.session_saved.elapsed() > Duration::from_secs(10) {
            self.session_saved = Instant::now();
            self.save_session();
        }
        if let Some(track) = self.now.track.clone() {
            if track.uri != self.last_uri {
                let changed = !self.last_uri.is_empty();
                self.last_uri = track.uri.clone();
                self.track_changed = Instant::now();
                let watching = ctx.input(|i| i.viewport().focused.unwrap_or(true))
                    && platform::is_visible(self.hwnd);
                if changed && self.settings.notifications && !watching {
                    platform::system::notify(&track.title, &track.artists);
                }
                self.lyrics = None;
                if self.signed_in {
                    self.backend.check_saved(track.uri.clone());
                }
            }

            if self.drawer == Some(Drawer::Lyrics) && self.lyrics.is_none() {
                self.lyrics = Some((track.uri.clone(), None));
                self.lyric_line = None;
                self.backend.lyrics(
                    track.uri.clone(),
                    track.title,
                    track.artists,
                    track.album,
                    track.duration_ms,
                );
            }
        }
        // while hidden, keep the colours we have rather than reloading pictures
        let cover_accent = self
            .now
            .track
            .as_ref()
            .filter(|_| !self.hidden)
            .and_then(|t| t.cover.clone())
            .and_then(|url| self.textures.accent(&self.backend, &url, 256));
        let own = Color32::from_rgb(
            self.settings.accent[0],
            self.settings.accent[1],
            self.settings.accent[2],
        );
        if !self.hidden {
            self.accent_target = match self.settings.accent_mode {
                AccentMode::Custom => own,
                AccentMode::Background => self.backdrop.accent().unwrap_or(own),
                AccentMode::Album => cover_accent.unwrap_or(own),
            };
            self.accent_target = theme::readable(self.accent_target, theme::base());
        }
        self.refresh_logo(ctx);
        let playing = self
            .now
            .track
            .as_ref()
            .map_or("Nothing playing".to_string(), |t| {
                platform::tray::song_label(&t.title, &t.artists)
            });
        if let Some(item) = &self.tray_song {
            if self.tray_shows != playing {
                item.set_text(&playing);
                self.tray_shows = playing;
            }
        }
        if matches!(self.drawer, Some(Drawer::Queue | Drawer::NowPlaying)) {
            let missing: Vec<String> = self
                .now
                .upcoming
                .iter()
                .take(30)
                .map(|(u, _)| u.clone())
                .filter(|u| !self.names.contains_key(u))
                .collect();
            if !missing.is_empty() && missing != self.names_asked {
                self.names_asked = missing.clone();
                self.backend.names(missing);
            }
        }
        if !self.cjk_loaded {
            let title = self
                .now
                .track
                .as_ref()
                .is_some_and(|t| needs_cjk(&t.title) || needs_cjk(&t.artists));
            let page = self.content.get(&self.page).is_some_and(|c| {
                c.tracks
                    .iter()
                    .take(60)
                    .any(|t| needs_cjk(&t.name) || needs_cjk(&t.artist_line()))
            });
            if title || page {
                self.cjk_loaded = true;
                load_fonts(ctx, true);
            }
        }

        if let Some((generation, q)) = self.search.due(ctx) {
            self.backend.search(generation, q);
        }
        let target = if self.settings.light { 1.0 } else { 0.0 };
        if self.accent != self.accent_target || self.light != target {
            let dt = ctx.input(|i| i.stable_dt).min(0.05);
            let t = if motion::speed() == 0.0 {
                1.0
            } else {
                (dt * 3.5 / motion::speed()).min(1.0)
            };
            let step = |a: u8, b: u8| {
                let d = (b as f32 - a as f32) * t;
                (a as f32
                    + if d.abs() < 1.0 {
                        (b as f32 - a as f32).clamp(-1.0, 1.0)
                    } else {
                        d
                    })
                .round() as u8
            };
            self.accent = Color32::from_rgb(
                step(self.accent.r(), self.accent_target.r()),
                step(self.accent.g(), self.accent_target.g()),
                step(self.accent.b(), self.accent_target.b()),
            );
            self.light = if (target - self.light).abs() < 0.01 {
                target
            } else {
                self.light + (target - self.light) * t
            };
            self.restyle(ctx);
            ctx.request_repaint();
        }
    }

    fn main_screen(&mut self, ui: &mut Ui, full: Rect) {
        let gap = 12.0;
        let dock_h = 104.0;
        let inner = full.shrink(gap);
        // on first arrival the panels glide in from their edges
        let enter = motion::progress(self.screen_changed.elapsed().as_secs_f32(), 0.8);
        if enter < 1.0 {
            ui.ctx().request_repaint();
            ui.multiply_opacity(enter);
        }
        let away = 1.0 - enter;
        let dock = Rect::from_min_max(pos2(inner.left(), inner.bottom() - dock_h), inner.max);
        let body = Rect::from_min_max(inner.min, pos2(inner.right(), dock.top() - gap));

        let nav = Rect::from_min_size(body.min, vec2(212.0, body.height()));
        theme::glass(ui, nav.translate(vec2(-60.0 * away, 0.0)), 12, |ui| {
            self.navigation(ui)
        });

        if let Some(d) = self.drawer {
            self.drawer_shown = d;
        }
        let open = motion::toggle(
            ui.ctx(),
            egui::Id::unique("drawer"),
            self.drawer.is_some(),
            0.42,
        );
        let drawer_w = (body.width() * 0.3).clamp(270.0, 360.0);
        let main = Rect::from_min_max(
            pos2(nav.right() + gap, body.top()),
            pos2(body.right() - (drawer_w + gap) * open, body.bottom()),
        );
        theme::glass(ui, main.translate(vec2(0.0, 36.0 * away)), 18, |ui| {
            let age = self.page_changed.elapsed().as_secs_f32();
            let t = motion::progress(age, 0.45);
            if t < 1.0 {
                ui.multiply_opacity(t);
                ui.add_space((1.0 - t) * 20.0);
                ui.ctx().request_repaint();
            }
            self.banner(ui);
            self.view(ui);
        });
        if open > 0.0 {
            let side = Rect::from_min_size(
                pos2(main.right() + gap, body.top()),
                vec2(drawer_w, body.height()),
            );
            theme::glass(ui, side, 14, |ui| self.drawer_view(ui));
        }
        theme::glass(ui, dock.translate(vec2(0.0, 50.0 * away)), 14, |ui| {
            self.dock(ui)
        });
    }
}

fn apply_sound(s: &Settings) {
    player::sink::set_sound(player::sink::Sound {
        eq_on: s.eq_on,
        eq: s.eq,
        mono: s.mono,
        crossfade: s.crossfade,
    });
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::base().to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting.load(Relaxed) {
            match self.settings.close_action {
                CloseAction::Tray if self.tray.is_some() && self.hwnd != 0 => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    platform::hide(self.hwnd);
                    ctx.request_repaint();
                }
                CloseAction::Minimize | CloseAction::Tray => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                CloseAction::Quit => {}
            }
        }
        if std::mem::take(&mut self.start_minimized) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        // Ctrl +/- changes the zoom directly; remember it.
        let zoom = ctx.zoom_factor();
        if (zoom - self.settings.zoom).abs() > 0.01 {
            self.settings.zoom = zoom.clamp(0.7, 1.3);
            ctx.set_zoom_factor(self.settings.zoom);
            self.save_settings();
        }
        self.follow_visibility(ctx);
        self.take_picks(ctx);
        self.sync(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_session();
        library::save_lyrics(&self.lyric_index);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.hidden {
            return;
        }
        self.shortcuts(&ctx);
        let full = ui.max_rect();
        theme::background(ui, full, self.accent);
        if let Some(e) = self.backdrop.paint(ui, full, self.settings.bg_dim) {
            self.say(e);
        }
        if self.mini.is_some() && matches!(self.screen, Screen::Main) {
            self.mini_player(ui, full);
            self.tick(&ctx);
            return;
        }
        // The window takes a frame or two to grow back after the mini player.
        if full.width() < 640.0 || full.height() < 400.0 {
            ctx.request_repaint();
            return;
        }
        match self.screen {
            Screen::Splash => {
                let age = self.started.elapsed();
                self.splash(ui, full, age.as_secs_f32());
                // Long enough to read, and no longer than the restore takes (10 s cap).
                if age > Duration::from_millis(900) && (!self.busy || age > Duration::from_secs(10))
                {
                    self.screen = if self.signed_in {
                        Screen::Main
                    } else {
                        Screen::Setup
                    };
                    self.page_changed = Instant::now();
                    self.screen_changed = Instant::now();
                    motion::page_changed(&ctx);
                }
                ctx.request_repaint();
            }
            Screen::Setup => self.setup(ui, full),
            Screen::Main => self.main_screen(ui, full),
        }
        self.extras(ui, full);
        self.overlays(ui, full);
        self.tick(&ctx);
    }
}

impl App {
    /// Frees pictures while the window is out of sight and brings them back after.
    fn follow_visibility(&mut self, ctx: &egui::Context) {
        let hidden = ctx.input(|i| i.viewport().minimized.unwrap_or(false))
            || !platform::is_visible(self.hwnd) && self.hwnd != 0;
        if hidden == self.hidden {
            return;
        }
        self.hidden = hidden;
        if hidden {
            self.save_session();
            self.textures.clear();
            self.backdrop.release();
        } else {
            self.apply_settings(ctx);
        }
    }

    fn tick(&self, ctx: &egui::Context) {
        // Only tick while something on screen is actually moving.
        if self.now.playing
            && matches!(self.screen, Screen::Main)
            && !ctx.input(|i| i.viewport().minimized.unwrap_or(false))
        {
            // Twice a second moves the clock and bar; lyrics also wake exactly on each line.
            let mut ms = 500;
            if self.drawer == Some(Drawer::Lyrics) {
                if let Some((_, Some(Lyrics::Synced(lines)))) = &self.lyrics {
                    let at = self.now.position();
                    if let Some(line) = lines.iter().find(|l| l.at_ms > at) {
                        ms = ms.min(u64::from(line.at_ms - at).max(16));
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_millis(ms));
        }
    }
}
