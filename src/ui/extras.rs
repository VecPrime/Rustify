//! Blackout screen, trim editor, block list and sleep timer.
use super::theme::{self, Icon};
use super::{motion, App, Undo};
use crate::player::{rules::Trim, state::Sleep, Cmd};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Ui, UiBuilder};
use std::time::{Duration, Instant};

impl App {
    pub(super) fn start_trim(&mut self, uri: &str, name: &str) {
        let rule = self.rules.trims.get(uri).cloned().unwrap_or(Trim {
            name: name.into(),
            start: 0,
            end: 0,
        });
        self.trimming = Some((uri.into(), rule));
    }

    pub(super) fn block_song(&mut self, uri: &str, name: &str) {
        self.rules.songs.insert(uri.into(), name.into());
        self.rules.save();
        self.say(format!("Blocked {name}. It will be skipped."));
        self.undo = Some(Undo::Song(uri.into()));
    }

    pub(super) fn block_artist(&mut self, name: &str) {
        if !self.rules.artists.iter().any(|a| a == name) {
            self.rules.artists.push(name.into());
            self.rules.save();
        }
        self.say(format!("Blocked {name}. Their songs will be skipped."));
        self.undo = Some(Undo::Artist(name.into()));
    }

    pub(super) fn take_back(&mut self, undo: Undo) {
        match undo {
            Undo::Song(uri) => {
                self.rules.songs.remove(&uri);
            }
            Undo::Artist(name) => self.rules.artists.retain(|a| *a != name),
        }
        self.rules.save();
        self.say("Unblocked");
    }

    pub(super) fn sleep_menu(&mut self, ui: &mut Ui) {
        let label = match self.now.sleep {
            Some(Sleep::At(at)) => {
                let left = at.saturating_duration_since(Instant::now()).as_secs();
                format!("Sleep timer: {} min left", left.div_ceil(60))
            }
            Some(Sleep::EndOfTrack) => "Sleep timer: after this song".into(),
            None => "Sleep timer".into(),
        };
        let active = self.now.sleep.map(|_| self.accent);
        let response = theme::icon_button(ui, Icon::Moon, 30.0, active, &label);
        egui::Popup::menu(&response).show(|ui| {
            ui.label(RichText::new(label).strong());
            for minutes in [5u64, 15, 30, 45, 60, 90] {
                if ui.button(format!("{minutes} minutes")).clicked() {
                    let at = Instant::now() + Duration::from_secs(minutes * 60);
                    self.send(Cmd::Sleep(Some(Sleep::At(at))));
                }
            }
            if ui.button("End of this song").clicked() {
                self.send(Cmd::Sleep(Some(Sleep::EndOfTrack)));
            }
            if self.now.sleep.is_some() && ui.button("Turn off").clicked() {
                self.send(Cmd::Sleep(None));
            }
        });
    }

    pub(super) fn extras(&mut self, ui: &mut Ui, full: Rect) {
        self.trim_window(ui.ctx().clone());
        self.blackout_screen(ui, full);
    }

    fn trim_window(&mut self, ctx: egui::Context) {
        let Some((uri, mut rule)) = self.trimming.take() else {
            return;
        };
        let (mut keep, mut save, mut remove) = (true, false, false);
        let current = self.now.track.as_ref().is_some_and(|t| t.uri == uri);
        egui::Window::new("Trim this song")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(&ctx, |ui| {
                ui.set_width(340.0);
                ui.label(RichText::new(&rule.name).strong());
                ui.add(egui::Slider::new(&mut rule.start, 0..=180).text("seconds off the start"));
                ui.add(egui::Slider::new(&mut rule.end, 0..=180).text("seconds off the end"));
                if current {
                    ui.horizontal(|ui| {
                        let now = self.now.position() / 1000;
                        let length = self.now.track.as_ref().map_or(0, |t| t.duration_ms) / 1000;
                        if ui.button("Start here").clicked() {
                            rule.start = now.min(180);
                        }
                        if ui.button("End here").clicked() {
                            rule.end = length.saturating_sub(now).min(180);
                        }
                    });
                }
                ui.horizontal(|ui| {
                    save = ui.button("Save").clicked();
                    if self.rules.trims.contains_key(&uri) {
                        remove = ui.button("Remove trim").clicked();
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            });
        if save && (rule.start > 0 || rule.end > 0) {
            self.rules.trims.insert(uri.clone(), rule.clone());
            self.rules.save();
        } else if save || remove {
            self.rules.trims.remove(&uri);
            self.rules.save();
        }
        if keep && !save && !remove {
            self.trimming = Some((uri, rule));
        }
    }

    /// Pure black, cover and names only; kind to OLED screens.
    fn blackout_screen(&mut self, ui: &mut Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        let typing = ctx.egui_wants_keyboard_input();
        if !typing && ctx.input(|i| i.key_pressed(egui::Key::B)) {
            self.blackout = !self.blackout;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.blackout = false;
        }
        let t = motion::toggle(&ctx, egui::Id::unique("blackout"), self.blackout, 0.7);
        if t <= 0.0 {
            return;
        }
        egui::Area::new(egui::Id::unique("blackout-area"))
            .order(egui::Order::Foreground)
            .fixed_pos(full.min)
            .show(&ctx, |ui| {
                let (rect, response) = ui.allocate_exact_size(full.size(), Sense::click());
                ui.multiply_opacity(t);
                ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
                if let Some(track) = self.now.track.clone() {
                    let side = (rect.height() * 0.5).min(rect.width() * 0.6);
                    let art = Rect::from_center_size(
                        rect.center() - vec2(0.0, 40.0),
                        vec2(side, side) * (0.94 + 0.06 * t),
                    );
                    self.textures
                        .paint(ui, &self.backend, art, track.cover.as_deref(), 640, 14.0);
                    for (text, dy, size, color) in [
                        (&track.title, 34.0, 26.0, Color32::from_gray(235)),
                        (&track.artists, 66.0, 17.0, Color32::from_gray(140)),
                    ] {
                        ui.painter().text(
                            pos2(rect.center().x, art.bottom() + dy),
                            Align2::CENTER_CENTER,
                            text,
                            FontId::proportional(size),
                            color.gamma_multiply(t),
                        );
                    }
                }
                let hint = Rect::from_center_size(
                    pos2(rect.center().x, rect.bottom() - 24.0),
                    vec2(320.0, 20.0),
                );
                ui.new_child(UiBuilder::new().max_rect(hint))
                    .vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Click or press Esc to leave")
                                .small()
                                .color(Color32::from_gray(70)),
                        );
                    });
                if response.clicked() {
                    self.blackout = false;
                }
            });
    }
}
