//! User settings (non-secret). Secrets live in Windows Credential Manager.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const APP_NAME: &str = "Glasswave";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO: &str = "VecPrime/Glasswave";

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

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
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
