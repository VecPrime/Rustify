//! Latest playback state, shared through a `watch` channel so the audio side never waits on the UI.
use std::time::Instant;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    Context,
    Track,
}

impl Repeat {
    pub fn next(self) -> Self {
        match self {
            Repeat::Off => Repeat::Context,
            Repeat::Context => Repeat::Track,
            Repeat::Track => Repeat::Off,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NowPlaying {
    pub uri: String,
    pub title: String,
    pub artists: String,
    pub album: String,
    pub cover: Option<String>,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub enum Link {
    #[default]
    Connecting,
    Ready,
    Reconnecting,
    NeedsPremium,
    NeedsSignIn,
}

#[derive(Debug, Clone, Default)]
pub struct PlayerState {
    pub link: Link,
    pub track: Option<NowPlaying>,
    pub playing: bool,
    pub loading: bool,
    /// Position at `stamp`.
    pub position_ms: u32,
    pub stamp: Option<Instant>,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// 0..=100
    pub volume: u8,
    pub upcoming: Vec<(String, bool)>,
    pub notice: Option<String>,
    pub sleep: Option<Sleep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sleep {
    At(Instant),
    EndOfTrack,
}

impl PlayerState {
    pub fn position(&self) -> u32 {
        let extra = match (self.playing, self.stamp) {
            (true, Some(t)) => t.elapsed().as_millis() as u32,
            _ => 0,
        };
        let pos = self.position_ms.saturating_add(extra);
        match &self.track {
            Some(t) => pos.min(t.duration_ms),
            None => 0,
        }
    }

    pub fn anchor(&mut self, position_ms: u32, playing: bool) {
        self.position_ms = position_ms;
        self.playing = playing;
        self.loading = false;
        self.stamp = Some(Instant::now());
    }
}

pub fn to_u16(volume: u8) -> u16 {
    (volume.min(100) as u32 * u16::MAX as u32 / 100) as u16
}

pub fn from_u16(volume: u16) -> u8 {
    ((volume as u32 * 100 + u16::MAX as u32 / 2) / u16::MAX as u32) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_round_trips() {
        for v in 0..=100 {
            assert_eq!(from_u16(to_u16(v)), v);
        }
    }

    #[test]
    fn repeat_cycles() {
        assert_eq!(Repeat::Off.next().next().next(), Repeat::Off);
    }

    #[test]
    fn position_clamps_to_duration() {
        let mut s = PlayerState::default();
        assert_eq!(s.position(), 0);
        s.track = Some(NowPlaying {
            duration_ms: 1000,
            ..Default::default()
        });
        s.anchor(5000, false);
        assert_eq!(s.position(), 1000);
    }
}
