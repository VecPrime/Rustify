//! The listener's own rules: trimmed intros and outros, blocked songs and artists.
use crate::config::data_dir;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Trim {
    pub name: String,
    /// Seconds to skip at the start and at the end.
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub trims: BTreeMap<String, Trim>,
    /// Track URI → name.
    pub songs: BTreeMap<String, String>,
    pub artists: Vec<String>,
}

impl Rules {
    pub fn blocks(&self, uri: &str, artists: &str) -> bool {
        self.songs.contains_key(uri)
            || artists
                .split(", ")
                .any(|a| self.artists.iter().any(|b| b.eq_ignore_ascii_case(a)))
    }

    /// Where playback should stop for this track, if it is trimmed at the end.
    pub fn end_of(&self, uri: &str, duration_ms: u32) -> Option<u32> {
        let cut = self.trims.get(uri)?.end.saturating_mul(1000);
        (cut > 0 && cut < duration_ms).then(|| duration_ms - cut)
    }

    pub fn start_of(&self, uri: &str) -> u32 {
        self.trims
            .get(uri)
            .map_or(0, |t| t.start.saturating_mul(1000))
    }

    pub fn load() -> Self {
        std::fs::read_to_string(data_dir().join("rules.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(data_dir().join("rules.json"), json);
        }
        set(self.clone());
    }
}

static RULES: Mutex<Option<Rules>> = Mutex::new(None);

/// Hands the engine the current rules.
pub fn set(rules: Rules) {
    *RULES.lock().unwrap_or_else(PoisonError::into_inner) = Some(rules);
}

pub fn with<T: Default>(f: impl FnOnce(&Rules) -> T) -> T {
    RULES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(f)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_and_trims() {
        let mut r = Rules::default();
        r.artists.push("Filler Bot".into());
        r.trims.insert(
            "t".into(),
            Trim {
                name: "x".into(),
                start: 12,
                end: 20,
            },
        );
        assert!(r.blocks("a", "Someone, filler bot"));
        assert!(!r.blocks("a", "Someone"));
        assert_eq!(r.start_of("t"), 12_000);
        assert_eq!(r.end_of("t", 100_000), Some(80_000));
        assert_eq!(r.end_of("t", 15_000), None);
    }
}
