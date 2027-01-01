//! Back and forward, keyboard shortcuts, the mini player, and picking up where you left off.
use super::theme::{self, Icon};
use super::{App, Screen};
use crate::api::models::{pick, Track};
use crate::backend::Page;
use crate::config::data_dir;
use crate::player::state::{Link, NowPlaying, PlayerState};
use crate::player::Cmd;
use eframe::egui::{self, pos2, vec2, Align2, Key, Modifiers, Rect, Sense, Ui, ViewportCommand};
use serde::{Deserialize, Serialize};

/// Title, subtitle and picture of a page, so its heading can be rebuilt.
pub type Known = Option<(String, String, Option<String>)>;

/// What was open and playing when the app was last used.
#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub page: Page,
    pub known: Known,
    pub context: Option<String>,
    pub tracks: Vec<String>,
    pub track: Option<NowPlaying>,
    pub position_ms: u32,
}

/// `live` is whether the player itself has a song. Only that replaces the restored
/// one: the dock already showing it must not count.
fn show_restored(now: &mut PlayerState, restored: &mut Option<NowPlaying>, at: u32, live: bool) {
    if live {
        *restored = None;
    } else if let Some(t) = restored {
        now.track = Some(t.clone());
        now.position_ms = at;
        now.playing = false;
        now.stamp = None;
    }
}

pub fn load() -> Option<Saved> {
    let text = std::fs::read_to_string(data_dir().join("session.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// Window size before the mini player, to go back to.
#[derive(Default)]
pub struct Mini {
    size: egui::Vec2,
    maximized: bool,
}

impl App {
    fn known(&self) -> Known {
        let c = self.content.get(&self.page)?;
        Some((c.title.clone(), c.subtitle.clone(), c.cover.clone()))
    }

    pub fn save_session(&mut self) {
        if cfg!(feature = "demo") || !matches!(self.screen, Screen::Main) {
            return;
        }
        let engine = self.player_rx.borrow().clone();
        let (track, position_ms) = match engine.track {
            Some(ref t) => (Some(t.clone()), engine.position()),
            None => (self.restored.clone(), self.restored_at),
        };
        let (context, mut tracks) = self.source.clone();
        // a very long shuffled list is cut to the part around the current song
        if tracks.len() > 500 {
            let at = track
                .as_ref()
                .and_then(|t| tracks.iter().position(|u| *u == t.uri))
                .unwrap_or(0);
            tracks = tracks.into_iter().skip(at).take(500).collect();
        }
        let saved = Saved {
            page: self.page.clone(),
            known: self.known(),
            context,
            tracks,
            track,
            position_ms,
        };
        if let Ok(json) = serde_json::to_string(&saved) {
            // most saves find nothing changed; don't touch the disk for those
            if json != self.saved_json && std::fs::write(data_dir().join("session.json"), &json).is_ok()
            {
                self.saved_json = json;
            }
        }
    }

    /// Puts last time's song back in the dock, paused, until something else plays.
    pub(super) fn keep_restored(&mut self) {
        let live = self.player_rx.borrow().track.is_some();
        show_restored(&mut self.now, &mut self.restored, self.restored_at, live);
    }

    /// With nothing saved from last time, shows what the account played most recently.
    pub(super) fn show_last_played(&mut self, track: &Track) {
        if self.restored.is_some() || self.now.track.is_some() {
            return;
        }
        self.source = (None, vec![track.uri.clone()]);
        self.restored_at = 0;
        self.restored = Some(now_playing(track, 200));
        self.keep_restored();
    }

    /// Handles a playback command while only the restored song is showing.
    pub(super) fn intercept(&mut self, cmd: Cmd) -> Option<Cmd> {
        let Some(track) = &self.restored else {
            return Some(cmd);
        };
        match cmd {
            Cmd::Toggle => {
                if self.now.link != Link::Ready {
                    self.say("Still connecting. Try again in a moment.");
                    return None;
                }
                let (context, mut tracks) = self.source.clone();
                if context.is_none() && tracks.is_empty() {
                    tracks.push(track.uri.clone());
                }
                Some(Cmd::Resume {
                    context,
                    tracks,
                    start: track.uri.clone(),
                    position_ms: self.restored_at,
                })
            }
            Cmd::Seek(ms) => {
                self.restored_at = ms;
                self.now.position_ms = ms;
                None
            }
            Cmd::Next | Cmd::Prev => None,
            other => Some(other),
        }
    }

    pub(super) fn push_history(&mut self) {
        self.history.push((self.page.clone(), self.known()));
        if self.history.len() > 30 {
            self.history.remove(0);
        }
        self.forward.clear();
    }

    pub(super) fn go_back(&mut self, ctx: &egui::Context) {
        if let Some((page, known)) = self.history.pop() {
            self.forward.push((self.page.clone(), self.known()));
            self.show_page(ctx, page, known);
        }
    }

    pub(super) fn go_forward(&mut self, ctx: &egui::Context) {
        if let Some((page, known)) = self.forward.pop() {
            self.history.push((self.page.clone(), self.known()));
            self.show_page(ctx, page, known);
        }
    }

    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        if !matches!(self.screen, Screen::Main) {
            return;
        }
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        let (mouse_back, mouse_forward) = ctx.input(|i| {
            (
                i.pointer.button_pressed(egui::PointerButton::Extra1),
                i.pointer.button_pressed(egui::PointerButton::Extra2),
            )
        });
        // Alt first: a plain arrow would otherwise match it too.
        if pressed(Modifiers::ALT, Key::ArrowLeft) || mouse_back {
            self.go_back(ctx);
        }
        if pressed(Modifiers::ALT, Key::ArrowRight) || mouse_forward {
            self.go_forward(ctx);
        }
        if pressed(Modifiers::COMMAND, Key::K) {
            self.leave_mini(ctx);
            self.navigate(ctx, Page::Search, None);
            self.focus_search = true;
        }
        if pressed(Modifiers::COMMAND, Key::M) {
            self.toggle_mini(ctx);
        }
        // the rest mean something else while typing
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        if pressed(Modifiers::COMMAND, Key::ArrowRight) {
            self.send(Cmd::Next);
        }
        if pressed(Modifiers::COMMAND, Key::ArrowLeft) {
            self.send(Cmd::Prev);
        }
        for (key, step) in [(Key::ArrowUp, 5i16), (Key::ArrowDown, -5)] {
            if pressed(Modifiers::COMMAND, key) {
                let v = (i16::from(self.now.volume) + step).clamp(0, 100) as u8;
                self.send(Cmd::Volume(v));
            }
        }
        if pressed(Modifiers::NONE, Key::Space) {
            self.send(Cmd::Toggle);
        }
        for (key, step) in [(Key::ArrowRight, 5000i64), (Key::ArrowLeft, -5000)] {
            if pressed(Modifiers::NONE, key) {
                if let Some(t) = &self.now.track {
                    let to = (i64::from(self.now.position()) + step)
                        .clamp(0, i64::from(t.duration_ms)) as u32;
                    self.send(Cmd::Seek(to));
                }
            }
        }
    }

    pub(super) fn toggle_mini(&mut self, ctx: &egui::Context) {
        if self.mini.is_some() {
            return self.leave_mini(ctx);
        }
        let (size, maximized) = ctx.input(|i| {
            (
                i.viewport().inner_rect.map(|r| r.size()),
                i.viewport().maximized.unwrap_or(false),
            )
        });
        self.mini = Some(Mini {
            size: size.unwrap_or(vec2(1180.0, 760.0)),
            maximized,
        });
        self.blackout = false;
        ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(360.0, 120.0)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(380.0, 128.0)));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
    }

    pub(super) fn leave_mini(&mut self, ctx: &egui::Context) {
        let Some(mini) = self.mini.take() else { return };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(900.0, 560.0)));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(mini.size));
        if mini.maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
    }

    pub(super) fn mini_player(&mut self, ui: &mut Ui, full: Rect) {
        theme::glass(ui, full.shrink(6.0), 8, |ui| {
            let area = ui.max_rect();
            let art = Rect::from_min_size(area.min, vec2(area.height(), area.height()));
            let track = self.now.track.clone();
            let cover = track.as_ref().and_then(|t| t.cover.clone());
            self.textures
                .paint(ui, &self.backend, art, cover.as_deref(), 256, 9.0);
            let left = art.right() + 12.0;
            let (title, artists) = track
                .as_ref()
                .map_or(("Nothing playing", ""), |t| (&t.title, &t.artists));
            let line = |top: f32, height: f32| {
                Rect::from_min_max(
                    pos2(left, area.top() + top),
                    pos2(area.right() - 30.0, area.top() + top + height),
                )
            };
            theme::text_at(ui, line(2.0, 20.0), Align2::LEFT_CENTER, title, 15.0, theme::text());
            theme::text_at(ui, line(22.0, 18.0), Align2::LEFT_CENTER, artists, 12.5, theme::dim());

            let button = |ui: &mut Ui, x: f32, y: f32, icon: Icon, tip: &str| {
                let rect = Rect::from_center_size(pos2(x, y), vec2(30.0, 30.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                theme::icon_button(&mut child, icon, 30.0, None, tip).clicked()
            };
            let y = area.bottom() - 30.0;
            if button(ui, left + 14.0, y, Icon::Prev, "Previous") {
                self.send(Cmd::Prev);
            }
            let icon = if self.now.playing {
                Icon::Pause
            } else {
                Icon::Play
            };
            if button(ui, left + 52.0, y, icon, "Play or pause") {
                self.send(Cmd::Toggle);
            }
            if button(ui, left + 90.0, y, Icon::Next, "Next") {
                self.send(Cmd::Next);
            }
            if let Some(t) = &track {
                let liked = self.saved.get(&t.uri).copied().unwrap_or(false);
                if button(ui, left + 132.0, y, Icon::Heart(liked), "Liked Songs") {
                    self.saved.insert(t.uri.clone(), !liked);
                    self.backend.set_saved(t.uri.clone(), !liked);
                }
                let done = self.now.position() as f32 / t.duration_ms.max(1) as f32;
                let (bar, _) = ui.allocate_exact_size(vec2(0.0, 0.0), Sense::hover());
                let _ = bar;
                let full_bar = Rect::from_min_max(
                    pos2(left, area.bottom() - 4.0),
                    pos2(area.right(), area.bottom() - 1.0),
                );
                ui.painter().rect_filled(full_bar, 2.0, theme::white(30));
                ui.painter().rect_filled(
                    full_bar.with_max_x(left + full_bar.width() * done),
                    2.0,
                    self.accent,
                );
            }
            if button(ui, area.right() - 12.0, area.top() + 12.0, Icon::Expand, "Full window (Ctrl+M)")
            {
                let ctx = ui.ctx().clone();
                self.leave_mini(&ctx);
            }
        });
    }
}

/// What the dock needs to know about a song, with artwork about `art` wide.
pub(super) fn now_playing(track: &Track, art: u32) -> NowPlaying {
    NowPlaying {
        uri: track.uri.clone(),
        title: track.name.clone(),
        artists: track.artist_line(),
        album: track
            .album
            .as_ref()
            .map(|a| a.name.clone())
            .unwrap_or_default(),
        cover: track.album.as_ref().and_then(|a| pick(&a.images, art)),
        duration_ms: track.duration_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_song_stays_until_the_player_has_one() {
        let mut now = PlayerState::default();
        let mut restored = Some(NowPlaying {
            uri: "spotify:track:1".into(),
            ..Default::default()
        });
        // every frame, then a fresh empty state from the player, then again
        show_restored(&mut now, &mut restored, 5000, false);
        show_restored(&mut now, &mut restored, 5000, false);
        now = PlayerState::default();
        show_restored(&mut now, &mut restored, 5000, false);
        assert!(restored.is_some());
        assert_eq!(now.track.as_ref().map(|t| t.uri.as_str()), Some("spotify:track:1"));
        assert_eq!(now.position_ms, 5000);
        show_restored(&mut now, &mut restored, 5000, true);
        assert!(restored.is_none());
    }
}
