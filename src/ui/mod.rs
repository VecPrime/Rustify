//! Window, screens and event handling.
mod art;
#[cfg(feature = "demo")]
mod demo;
mod dock;
mod screens;
mod side;
mod theme;
mod views;

use crate::api::models::{SearchResults, Track};
use crate::auth;
use crate::backend::{Backend, Content, Event, Page};
use crate::config::Settings;
use crate::lyrics::Lyrics;
use crate::platform;
use crate::player::{
    self,
    state::{Link, PlayerState},
    Cmd,
};
use crate::update::Update;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Ui};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};

#[derive(Clone, Copy, PartialEq)]
pub enum Drawer {
    Queue,
    Lyrics,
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

    pub query: String,
    typed_at: Option<Instant>,
    pub generation: u64,
    pub results: Option<SearchResults>,
    pub searching: bool,
    pub focus_search: bool,

    pub textures: art::Textures,
    pub names: HashMap<String, Track>,
    names_asked: Vec<String>,
    pub lyrics: Option<(String, Option<Lyrics>)>,
    pub lyric_line: Option<usize>,
    pub saved: HashMap<String, bool>,
    last_uri: String,

    pub accent: Color32,
    accent_target: Color32,
    pub toast: Option<(String, Instant)>,
    pub update: Option<Update>,
    pub update_later: bool,
    pub installing: bool,

    pub drag_volume: Option<u8>,
    pub drag_seek: Option<f32>,
    pub before_mute: u8,

    hwnd: isize,
    quitting: Arc<AtomicBool>,
    _tray: Option<tray_icon::TrayIcon>,
    cjk_loaded: bool,
}

fn window_handle(cc: &eframe::CreationContext) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// Windows fonts give wider language coverage than the built-in ones.
fn load_fonts(ctx: &egui::Context, cjk: bool) {
    let mut fonts = egui::FontDefinitions::default();
    let mut add = |name: &str, first: bool| {
        let Ok(bytes) = std::fs::read(format!("C:\\Windows\\Fonts\\{name}")) else {
            return;
        };
        fonts
            .font_data
            .insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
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
        let (backend, events) = Backend::new(runtime.clone(), ctx.clone());
        let hwnd = window_handle(cc);
        let quitting = Arc::new(AtomicBool::new(false));

        let tray = cfg!(windows)
            .then(|| {
                platform::tray::create(ctx.clone(), hwnd, engine.cmds.clone(), quitting.clone())
            })
            .and_then(|t| t.map_err(|e| log::warn!("tray unavailable: {e}")).ok());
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

        let accent = Color32::from_rgb(96, 170, 255);
        theme::apply(&ctx, accent);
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
            query: String::new(),
            typed_at: None,
            generation: 0,
            results: None,
            searching: false,
            focus_search: false,
            textures: Default::default(),
            names: HashMap::new(),
            names_asked: Vec::new(),
            lyrics: None,
            lyric_line: None,
            saved: HashMap::new(),
            last_uri: String::new(),
            accent,
            accent_target: accent,
            toast: None,
            update: None,
            update_later: false,
            installing: false,
            drag_volume: None,
            drag_seek: None,
            before_mute: 70,
            hwnd,
            quitting,
            _tray: tray,
            cjk_loaded: false,
        };
        #[cfg(feature = "demo")]
        app.demo();
        app
    }

    /// Never blocks: if the engine is busy the click is dropped, not queued forever.
    pub fn send(&mut self, cmd: Cmd) {
        if self.cmds.try_send(cmd).is_err() {
            self.say("The player is busy. Try again.");
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    pub fn save_settings(&mut self) {
        self.settings.save();
        self.settings_tx.send_replace(self.settings.clone());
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
        self.page = page.clone();
        self.page_changed = Instant::now();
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

    pub fn typed(&mut self) {
        self.typed_at = Some(Instant::now());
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
                let first = !self.signed_in;
                self.signed_in = true;
                self.backend.sidebar();
                self.backend.open(Page::Home, None);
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
            Event::Search(generation, result) => {
                if generation == self.generation {
                    self.searching = false;
                    match result {
                        Ok(r) => self.results = Some(r),
                        Err(e) => self.say(e),
                    }
                }
            }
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
            Event::Update(u) => {
                self.update = Some(u);
                self.update_later = false;
            }
            Event::Failed(e) => {
                self.loading_more = false;
                self.installing = false;
                self.say(e);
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
            self.now = self.player_rx.borrow_and_update().clone();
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
        if let Some(track) = self.now.track.clone() {
            if track.uri != self.last_uri {
                self.last_uri = track.uri.clone();
                self.lyrics = None;
                self.backend.check_saved(track.uri.clone());
            }
            if let Some(url) = &track.cover {
                if let Some(c) = self.textures.accent(&self.backend, url, 256) {
                    self.accent_target = c;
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
        if self.drawer == Some(Drawer::Queue) {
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

        // Debounced search: wait for a pause in typing.
        if let Some(at) = self.typed_at {
            let wait = Duration::from_millis(350);
            if at.elapsed() >= wait {
                self.typed_at = None;
                self.generation += 1;
                let q = self.query.trim().to_string();
                if q.is_empty() {
                    self.results = None;
                    self.searching = false;
                } else {
                    self.searching = true;
                    self.backend.search(self.generation, q);
                }
            } else {
                ctx.request_repaint_after(wait - at.elapsed());
            }
        }

        if self.accent != self.accent_target {
            let dt = ctx.input(|i| i.stable_dt).min(0.05);
            let t = if self.settings.reduce_motion {
                1.0
            } else {
                dt * 4.0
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
            theme::apply(ctx, self.accent);
            ctx.request_repaint();
        }
    }

    fn main_screen(&mut self, ui: &mut Ui, full: Rect) {
        let gap = 12.0;
        let dock_h = 104.0;
        let inner = full.shrink(gap);
        let dock = Rect::from_min_max(pos2(inner.left(), inner.bottom() - dock_h), inner.max);
        let body = Rect::from_min_max(inner.min, pos2(inner.right(), dock.top() - gap));

        let nav = Rect::from_min_size(body.min, vec2(212.0, body.height()));
        theme::glass(ui, nav, 12, |ui| self.navigation(ui));

        if let Some(d) = self.drawer {
            self.drawer_shown = d;
        }
        let time = if self.settings.reduce_motion {
            0.0
        } else {
            0.22
        };
        let open = ui.ctx().animate_bool_with_time(
            egui::Id::unique("drawer"),
            self.drawer.is_some(),
            time,
        );
        let open = egui::emath::easing::cubic_out(open);
        let drawer_w = (body.width() * 0.3).clamp(270.0, 360.0);
        let main = Rect::from_min_max(
            pos2(nav.right() + gap, body.top()),
            pos2(body.right() - (drawer_w + gap) * open, body.bottom()),
        );
        theme::glass(ui, main, 18, |ui| {
            let age = self.page_changed.elapsed().as_secs_f32();
            if age < 0.25 && !self.settings.reduce_motion {
                let t = egui::emath::easing::cubic_out(age / 0.25);
                ui.multiply_opacity(t);
                ui.add_space((1.0 - t) * 18.0);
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
        theme::glass(ui, dock, 14, |ui| self.dock(ui));
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BASE.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested())
            && self.settings.close_to_tray
            && self._tray.is_some()
            && self.hwnd != 0
            && !self.quitting.load(Relaxed)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            platform::hide(self.hwnd);
        }
        self.sync(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        theme::background(ui, full, self.accent);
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
                }
                ctx.request_repaint();
            }
            Screen::Setup => self.setup(ui, full),
            Screen::Main => self.main_screen(ui, full),
        }
        self.overlays(ui, full);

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
