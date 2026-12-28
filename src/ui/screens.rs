//! Loading splash, first-run setup, settings, banners and pop-ups.
use super::theme::{self, Icon};
use super::App;
use crate::auth::WEB_REDIRECT;
use crate::config::{APP_NAME, VERSION};
use crate::platform;
use crate::player::{sink::STATS, state::Link, Cmd};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Shape, Stroke, Ui};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

impl App {
    pub(super) fn splash(&mut self, ui: &mut Ui, full: Rect, t: f32) {
        let c = full.center() - vec2(0.0, 30.0);
        let painter = ui.painter();
        for i in 0..3 {
            let phase = (t * 0.7 + i as f32 / 3.0).fract();
            painter.circle_stroke(
                c,
                46.0 + phase * 70.0,
                Stroke::new(2.0, theme::alpha(self.accent, (1.0 - phase) * 0.55)),
            );
        }
        let tile = Rect::from_center_size(c, vec2(96.0, 96.0));
        theme::glass_shape(painter, tile, 26);
        for (i, base) in [0.30f32, 0.75, 0.5, 0.25].into_iter().enumerate() {
            let h =
                56.0 * (base * (0.75 + 0.35 * (t * 5.0 + i as f32 * 1.3).sin())).clamp(0.12, 0.95);
            let x = c.x - 24.0 + i as f32 * 16.0;
            painter.rect_filled(
                Rect::from_center_size(pos2(x, c.y), vec2(8.0, h)),
                4.0,
                theme::TEXT,
            );
        }
        let fade = (t * 2.0).min(1.0);
        painter.text(
            c + vec2(0.0, 112.0),
            Align2::CENTER_CENTER,
            APP_NAME,
            FontId::proportional(30.0),
            theme::TEXT.gamma_multiply(fade),
        );
        let status = if self.busy {
            "Reconnecting to Spotify…"
        } else {
            "Warming up…"
        };
        painter.text(
            c + vec2(0.0, 142.0),
            Align2::CENTER_CENTER,
            status,
            FontId::proportional(14.0),
            theme::DIM.gamma_multiply(fade),
        );
    }

    pub(super) fn setup(&mut self, ui: &mut Ui, full: Rect) {
        let card = Rect::from_center_size(
            full.center(),
            vec2(560.0, 500.0_f32.min(full.height() - 24.0)),
        );
        theme::glass(ui, card, 28, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.label(RichText::new(format!("Welcome to {APP_NAME}")).size(28.0).strong());
                ui.label(RichText::new("One-time setup. Spotify Premium is required.").color(theme::DIM));
                ui.add_space(8.0);
                ui.label("1.  Create a free app in the Spotify Developer Dashboard.");
                if ui.button("Open the dashboard").clicked() {
                    let _ = open::that("https://developer.spotify.com/dashboard");
                }
                ui.label("2.  Add this Redirect URI, exactly, and tick Web API:");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(WEB_REDIRECT).monospace().color(self.accent));
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(WEB_REDIRECT.to_string());
                    }
                });
                ui.label("3.  Paste the app's Client ID (not the secret):");
                let edit = egui::TextEdit::singleline(&mut self.client_input)
                    .hint_text("32-character Client ID")
                    .desired_width(f32::INFINITY)
                    .margin(vec2(12.0, 9.0));
                let field = ui.add_enabled(!self.busy, edit);
                field.context_menu(|ui| {
                    if ui.button("Paste").clicked() {
                        field.request_focus();
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                        ui.close();
                    }
                });
                if field.changed() {
                    self.setup_error = None;
                }
                let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                if self.busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(self.setup_status.as_deref().unwrap_or("Signing in…"));
                    });
                } else {
                    let button = egui::Button::new(RichText::new("Sign in with Spotify").size(16.0).strong().color(Color32::BLACK))
                        .fill(self.accent)
                        .min_size(vec2(220.0, 42.0));
                    if ui.add(button).clicked() || entered {
                        self.sign_in();
                    }
                }
                if let Some(e) = &self.setup_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(e).color(Color32::from_rgb(255, 150, 140)));
                }
                ui.add_space(10.0);
                ui.label(RichText::new("Your browser opens twice: once for your library, once for playback. Nothing but refresh tokens is stored, in Windows Credential Manager.").small().color(theme::DIM));
            });
        });
    }

    pub(super) fn banner(&mut self, ui: &mut Ui) {
        let (text, color, retry) = match self.now.link {
            Link::NeedsPremium => ("Spotify Premium is required for native streaming. You can still browse your library.", Color32::from_rgb(255, 190, 90), true),
            Link::Reconnecting => ("Connection lost. Reconnecting…", Color32::from_rgb(255, 150, 140), false),
            Link::Connecting => ("Connecting to Spotify…", theme::DIM, false),
            _ => return,
        };
        egui::Frame::new()
            .fill(theme::alpha(color, 0.14))
            .corner_radius(10)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(text).color(color));
                    if retry && ui.button("Check again").clicked() {
                        self.send(Cmd::Restart);
                    }
                });
            });
    }

    pub(super) fn settings_view(&mut self, ui: &mut Ui) {
        let mut changed = false;
        let mut restart = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.label(RichText::new("Audio").strong());
            ui.horizontal(|ui| {
                ui.label("Quality");
                for rate in [96u16, 160, 320] {
                    if ui.selectable_label(self.settings.bitrate == rate, format!("{rate} kbps")).clicked() && self.settings.bitrate != rate {
                        self.settings.bitrate = rate;
                        restart = true;
                    }
                }
            });
            restart |= ui.checkbox(&mut self.settings.normalisation, "Normalise volume between tracks").changed();
            ui.label(RichText::new("Changing audio settings reconnects the player.").small().color(theme::DIM));
            ui.add_space(12.0);
            ui.label(RichText::new("App").strong());
            changed |= ui.checkbox(&mut self.settings.close_to_tray, "Closing the window keeps playing in the tray").changed();
            changed |= ui.checkbox(&mut self.settings.reduce_motion, "Reduce motion").changed();
            changed |= ui.checkbox(&mut self.settings.discord, "Show what I'm playing on Discord").changed();
            if self.settings.discord {
                ui.horizontal(|ui| {
                    ui.label("Discord application ID");
                    changed |= ui.text_edit_singleline(&mut self.settings.discord_app_id).changed();
                });
                ui.label(RichText::new("Create one free at discord.com/developers. Its name is what Discord shows.").small().color(theme::DIM));
            }
            changed |= ui.checkbox(&mut self.settings.debug_badge, "Show debug badge (memory and audio buffer)").changed();
            ui.add_space(12.0);
            ui.label(RichText::new("Account and updates").strong());
            ui.label(format!("Version {VERSION}. Updates are checked at start and every 4 hours."));
            if self.update.is_some() && ui.button("Show the available update").clicked() {
                self.update_later = false;
            }
            if ui.button("Sign out").clicked() {
                self.sign_out();
            }
        });
        if restart {
            self.save_settings();
            self.send(Cmd::Restart);
        } else if changed {
            self.save_settings();
        }
    }

    pub(super) fn overlays(&mut self, ui: &mut Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        if self.settings.debug_badge {
            let buffer = if STATS.running.load(Relaxed) {
                format!(
                    "audio: playing, {} packets, worst gap {} ms",
                    STATS.packets.load(Relaxed),
                    STATS.worst_gap_ms.load(Relaxed)
                )
            } else {
                "audio: idle".to_string()
            };
            let text = format!(
                "RAM {:.0} MB  |  {buffer}",
                platform::memory() as f64 / 1_048_576.0
            );
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("debug"),
            ));
            let galley = painter.layout_no_wrap(text, FontId::monospace(11.0), theme::TEXT);
            let rect = Rect::from_min_size(
                pos2(full.right() - galley.size().x - 28.0, 6.0),
                galley.size() + vec2(16.0, 6.0),
            );
            painter.rect_filled(rect, 8.0, Color32::from_black_alpha(180));
            painter.galley(rect.min + vec2(8.0, 3.0), galley, theme::TEXT);
            ctx.request_repaint_after(Duration::from_secs(2));
        }

        if let Some((text, at)) = self.toast.clone() {
            let age = at.elapsed().as_secs_f32();
            if age < 5.0 {
                let show = (age * 6.0).min(1.0) * ((5.0 - age) * 3.0).min(1.0);
                egui::Area::new(egui::Id::unique("toast"))
                    .order(egui::Order::Foreground)
                    .anchor(
                        Align2::CENTER_BOTTOM,
                        vec2(0.0, -130.0 + (1.0 - show) * 12.0),
                    )
                    .show(&ctx, |ui| {
                        ui.multiply_opacity(show);
                        egui::Frame::popup(ui.style())
                            .corner_radius(12)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_max_width(460.0);
                                ui.label(text);
                            });
                    });
                let still = age > 0.2 && age < 4.6;
                ctx.request_repaint_after(Duration::from_millis(if still { 400 } else { 16 }));
            } else {
                self.toast = None;
            }
        }

        let Some(update) = self.update.clone() else {
            return;
        };
        if self.update_later {
            return;
        }
        egui::Window::new("Update available")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::RIGHT_TOP, vec2(-20.0, 36.0))
            .show(&ctx, |ui| {
                ui.set_width(320.0);
                ui.label(RichText::new(format!("{APP_NAME} {} is ready", update.version)).strong());
                egui::ScrollArea::vertical()
                    .max_height(140.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new(&update.notes).color(theme::DIM));
                    });
                ui.horizontal(|ui| {
                    if self.installing {
                        ui.spinner();
                        ui.label("Downloading and checking…");
                    } else {
                        if ui.button("Update now").clicked() {
                            self.install_update();
                        }
                        if ui.button("Later").clicked() {
                            self.update_later = true;
                        }
                    }
                });
            });
    }
}

/// Skeleton bars that shimmer while a page loads.
pub fn loading(ui: &mut Ui) {
    let t = ui.input(|i| i.time) as f32;
    let width = ui.available_width();
    for i in 0..8 {
        let (rect, _) = ui.allocate_exact_size(vec2(width, 46.0), egui::Sense::hover());
        let glow = 10.0 + 10.0 * (t * 3.0 - i as f32 * 0.4).sin().max(0.0);
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, vec2(42.0, 42.0)),
            8.0,
            theme::white(glow as u8 + 4),
        );
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min + vec2(56.0, 8.0), vec2(width * 0.35, 10.0)),
            5.0,
            theme::white(glow as u8 + 4),
        );
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min + vec2(56.0, 26.0), vec2(width * 0.2, 8.0)),
            4.0,
            theme::white(glow as u8),
        );
    }
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

pub fn empty(ui: &mut Ui, icon: Icon, text: &str) {
    ui.add_space(40.0);
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(56.0, 56.0), egui::Sense::hover());
        ui.painter()
            .add(Shape::circle_filled(rect.center(), 28.0, theme::white(12)));
        theme::paint_icon(ui.painter(), rect.center(), 22.0, icon, theme::DIM);
        ui.label(RichText::new(text).color(theme::DIM));
    });
}
