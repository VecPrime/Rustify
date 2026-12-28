//! User settings (non-secret). Secrets live in Windows Credential Manager.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_ACCENT: [u8; 3] = [96, 170, 255];
pub const APP_NAME: &str = "Rustify";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO: &str = "VecPrime/Rustify";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub client_id: String,
    pub bitrate: u16,
    pub normalisation: bool,
    /// 0..=100
    pub volume: u8,
    pub discord: bool,
    /// Discord application ID used for Rich Presence.
    pub discord_app_id: String,
    pub close_to_tray: bool,
    pub debug_badge: bool,
    pub reduce_motion: bool,

    // playback
    pub gapless: bool,
    /// Seconds, 0 = off.
    pub crossfade: u8,
    pub autoplay: bool,
    pub explicit: bool,
    pub loudness: Loudness,
    pub mono: bool,
    pub eq_on: bool,
    /// Gains in dB for `player::dsp::BANDS`.
    pub eq: [f32; 6],
    pub output_device: Option<String>,

    // appearance
    pub light: bool,
    pub accent_mode: AccentMode,
    pub accent: [u8; 3],
    /// Window colour behind the glass; `None` follows the light/dark default.
    pub base: Option<[u8; 3]>,
    pub background: Option<PathBuf>,
    /// 0..=80, darkens (or lightens) the background picture.
    pub bg_dim: u8,
    /// 0..=20
    pub bg_blur: u8,
    /// Panel opacity, 20..=100.
    pub glass: u8,
    pub animation: Animation,
    pub zoom: f32,
    pub compact: bool,

    // window and system
    pub startup: Startup,
    pub close_action: CloseAction,
    pub notifications: bool,
    pub now_playing_on_play: bool,
    pub cache_dir: Option<PathBuf>,
    pub proxy_mode: ProxyMode,
    pub proxy_url: String,

    pub pins: Vec<Pin>,

    pub home_recent: bool,
    pub home_artists: bool,
    pub home_artists_first: bool,
    /// Hide deluxe editions, reissues, demos and bonus tracks.
    pub originals_only: bool,
    /// Keep songs by the same artist apart when shuffling.
    pub spread_artists: bool,
    /// Open on the same page and song as last time.
    pub resume: bool,
    /// Shortcuts that work while another program is in front.
    pub hotkeys: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub enum Loudness {
    Quiet,
    #[default]
    Normal,
    Loud,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub enum AccentMode {
    /// Follow the album art.
    #[default]
    Album,
    /// Follow the background picture.
    Background,
    Custom,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub enum Animation {
    #[default]
    Smooth,
    Quick,
    Off,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub enum Startup {
    #[default]
    No,
    Yes,
    Minimized,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub enum CloseAction {
    #[default]
    Tray,
    Minimize,
    Quit,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub enum ProxyMode {
    #[default]
    Auto,
    Off,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Pin {
    pub id: String,
    pub name: String,
    pub owner: String,
    pub image: Option<String>,
}

impl Settings {
    pub fn proxy(&self) -> Option<String> {
        let url = self.proxy_url.trim();
        (self.proxy_mode == ProxyMode::Custom && url.starts_with("http://")).then(|| url.to_string())
    }

    pub fn cache_path(&self) -> PathBuf {
        self.cache_dir
            .clone()
            .unwrap_or_else(data_dir)
            .join("art")
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            bitrate: 160,
            normalisation: true,
            volume: 70,
            discord: false,
            discord_app_id: String::new(),
            close_to_tray: true,
            debug_badge: false,
            reduce_motion: false,
            gapless: true,
            crossfade: 0,
            autoplay: true,
            explicit: true,
            loudness: Loudness::Normal,
            mono: false,
            eq_on: false,
            eq: [0.0; 6],
            output_device: None,
            light: false,
            accent_mode: AccentMode::Album,
            accent: DEFAULT_ACCENT,
            base: None,
            background: None,
            bg_dim: 35,
            bg_blur: 0,
            glass: 66,
            animation: Animation::Smooth,
            zoom: 1.0,
            compact: false,
            startup: Startup::No,
            close_action: CloseAction::Tray,
            notifications: false,
            now_playing_on_play: false,
            cache_dir: None,
            proxy_mode: ProxyMode::Auto,
            proxy_url: String::new(),
            pins: Vec::new(),
            home_recent: true,
            home_artists: true,
            home_artists_first: false,
            originals_only: false,
            spread_artists: false,
            resume: true,
            hotkeys: false,
        }
    }
}

pub fn data_dir() -> PathBuf {
    let dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(APP_NAME);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

impl Settings {
    fn path() -> PathBuf {
        data_dir().join("settings.json")
    }

    /// Brings settings over from when the app was called Glasswave.
    fn adopt_old_data() {
        let Some(old) = dirs::data_local_dir().map(|d| d.join("Glasswave")) else {
            return;
        };
        if Self::path().exists() {
            return;
        }
        for name in ["settings.json", "device-id"] {
            let _ = std::fs::copy(old.join(name), data_dir().join(name));
        }
    }

    pub fn load() -> Self {
        Self::adopt_old_data();
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .map(|mut s: Self| {
                // 1.0 settings: a plain on/off switch, and a reduce-motion box
                if !s.close_to_tray {
                    s.close_action = CloseAction::Quit;
                    s.close_to_tray = true;
                }
                if s.reduce_motion {
                    s.animation = Animation::Off;
                    s.reduce_motion = false;
                }
                s
            })
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            if let Err(e) = std::fs::write(Self::path(), json) {
                log::warn!("could not save settings: {e}");
            }
        }
    }
}

pub fn valid_client_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
