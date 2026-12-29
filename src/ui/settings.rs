//! The settings tabs.
use super::{motion, theme, widgets, App};
use crate::config::*;
use crate::platform;
use crate::player::{dsp, sink, Cmd};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Ui};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tab {
    #[default]
    Appearance,
    Playback,
    Sound,
    General,
    Storage,
}

const ACCENTS: [[u8; 3]; 9] = [
    [96, 170, 255],
    [138, 116, 255],
    [224, 92, 222],
    [255, 92, 138],
    [255, 92, 92],
    [255, 150, 66],
    [244, 200, 60],
    [52, 211, 120],
    [38, 208, 206],
];

const DARK_BASES: [[u8; 3]; 6] = [
    [11, 13, 20],
    [0, 0, 0],
    [24, 10, 22],
    [8, 22, 20],
    [26, 14, 10],
    [14, 16, 40],
];
const LIGHT_BASES: [[u8; 3]; 6] = [
    [232, 236, 246],
    [248, 248, 248],
    [250, 234, 240],
    [228, 244, 238],
    [249, 241, 228],
    [234, 232, 252],
];

const EQ_PRESETS: [(&str, [f32; 6]); 22] = [
    ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Acoustic", [4.0, 3.0, 1.0, 1.0, 2.0, 2.0]),
    ("Bass booster", [7.0, 5.0, 2.0, 0.0, 0.0, 0.0]),
    ("Bass reducer", [-7.0, -5.0, -2.0, 0.0, 0.0, 0.0]),
    ("Classical", [4.0, 2.0, 0.0, 0.0, 2.0, 3.0]),
    ("Dance", [5.0, 6.0, 1.0, 0.0, 3.0, 2.0]),
    ("Deep", [5.0, 3.0, 1.0, 0.0, -2.0, -4.0]),
    ("Electronic", [5.0, 3.0, -1.0, 1.0, 2.0, 5.0]),
    ("HipHop", [6.0, 4.0, 0.0, -1.0, 1.0, 3.0]),
    ("Jazz", [3.0, 2.0, 0.0, -1.0, 1.0, 3.0]),
    ("Latin", [4.0, 2.0, -1.0, -1.0, 1.0, 5.0]),
    ("Loudness", [5.0, 3.0, 0.0, 0.0, 2.0, 5.0]),
    ("Lounge", [-3.0, -1.0, 2.0, 2.0, 0.0, 1.0]),
    ("Piano", [2.0, 1.0, 0.0, 3.0, 2.0, 3.0]),
    ("Pop", [-1.0, 1.0, 4.0, 4.0, 2.0, -1.0]),
    ("RnB", [4.0, 6.0, 2.0, -2.0, 2.0, 3.0]),
    ("Rock", [5.0, 3.0, -1.0, 0.0, 2.0, 4.0]),
    ("Small speakers", [6.0, 5.0, 3.0, 0.0, -2.0, -3.0]),
    ("Spoken word", [-4.0, -1.0, 1.0, 4.0, 4.0, -1.0]),
    ("Treble booster", [0.0, 0.0, 0.0, 1.0, 4.0, 7.0]),
    ("Treble reducer", [0.0, 0.0, 0.0, -1.0, -4.0, -7.0]),
    ("Vocal booster", [-2.0, -1.0, 2.0, 5.0, 3.0, 0.0]),
];

/// What a change needs beyond saving.
#[derive(Default)]
struct Effects {
    save: bool,
    reconnect: bool,
}

impl App {
    pub(super) fn settings_view(&mut self, ui: &mut Ui) {
        let before = self.tab;
        widgets::segmented(
            ui,
            "tabs",
            &[
                (Tab::Appearance, "Appearance"),
                (Tab::Playback, "Playback"),
                (Tab::Sound, "Sound"),
                (Tab::General, "General"),
                (Tab::Storage, "Storage"),
            ],
            &mut self.tab,
            self.accent,
        );
        if before != self.tab {
            motion::page_changed(ui.ctx());
        }
        ui.add_space(8.0);
        let mut fx = Effects::default();
        egui::ScrollArea::vertical()
            .id_salt(("settings", self.tab as u8))
            .auto_shrink(false)
            .show(ui, |ui| match self.tab {
                Tab::Appearance => self.appearance(ui, &mut fx),
                Tab::Playback => self.playback(ui, &mut fx),
                Tab::Sound => self.sound(ui, &mut fx),
                Tab::General => self.general(ui, &mut fx),
                Tab::Storage => self.storage(ui, &mut fx),
            });
        if fx.save || fx.reconnect {
            // sliders save when released, so dragging doesn't write the file every frame
            if ui.input(|i| i.pointer.any_down()) {
                self.unsaved = true;
                self.apply_settings(ui.ctx());
            } else {
                self.save_settings();
                self.apply_settings(ui.ctx());
            }
        }
        if fx.reconnect {
            self.reconnect_needed = true;
        }
        if self.reconnect_needed && !ui.input(|i| i.pointer.any_down()) {
            self.reconnect_needed = false;
            self.send(Cmd::Restart);
        }
    }

    fn appearance(&mut self, ui: &mut Ui, fx: &mut Effects) {
        let accent = self.accent;
        widgets::card(ui, 0, "Theme", |ui| {
            widgets::row(ui, "Mode", "", |ui| {
                if widgets::segmented(
                    ui,
                    "mode",
                    &[(false, "Dark"), (true, "Light")],
                    &mut self.settings.light,
                    accent,
                ) {
                    self.settings.base = None;
                    fx.save = true;
                }
            });
            widgets::row(ui, "Accent colour follows", "", |ui| {
                fx.save |= widgets::segmented(
                    ui,
                    "accent-mode",
                    &[
                        (AccentMode::Album, "Album art"),
                        (AccentMode::Background, "Background"),
                        (AccentMode::Custom, "My colour"),
                    ],
                    &mut self.settings.accent_mode,
                    accent,
                );
            });
            ui.horizontal_wrapped(|ui| {
                for c in ACCENTS {
                    let chosen = self.settings.accent_mode == AccentMode::Custom
                        && self.settings.accent == c;
                    if widgets::swatch(ui, rgb(c), chosen) {
                        self.settings.accent = c;
                        self.settings.accent_mode = AccentMode::Custom;
                        fx.save = true;
                    }
                }
                ui.label(RichText::new("Any colour").color(theme::dim()));
                if ui.color_edit_button_srgb(&mut self.settings.accent).changed() {
                    self.settings.accent_mode = AccentMode::Custom;
                    fx.save = true;
                }
            });
            ui.add_space(6.0);
            ui.label("Window colour");
            ui.horizontal_wrapped(|ui| {
                let bases = if self.settings.light {
                    LIGHT_BASES
                } else {
                    DARK_BASES
                };
                let current = self.settings.base.unwrap_or(bases[0]);
                for c in bases {
                    if widgets::swatch(ui, rgb(c), current == c) {
                        self.settings.base = Some(c);
                        fx.save = true;
                    }
                }
                ui.label(RichText::new("Any colour").color(theme::dim()));
                let mut custom = current;
                if ui.color_edit_button_srgb(&mut custom).changed() {
                    self.settings.base = Some(custom);
                    fx.save = true;
                }
            });
        });
        widgets::card(ui, 1, "Background picture or GIF", |ui| {
            ui.horizontal(|ui| {
                if ui.button("Choose a file…").clicked() {
                    self.pick_background();
                }
                if self.settings.background.is_some() && ui.button("Remove").clicked() {
                    self.settings.background = None;
                    if self.settings.accent_mode == AccentMode::Background {
                        self.settings.accent_mode = AccentMode::Album;
                    }
                    fx.save = true;
                }
                if self.backdrop.loading() {
                    ui.spinner();
                }
            });
            let name = match &self.settings.background {
                Some(p) => p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                None => "You can also drop a file anywhere on the window.".into(),
            };
            ui.label(RichText::new(name).small().color(theme::dim()));
            if self.settings.background.is_some() {
                widgets::row(ui, "Dim", "Darken it so text stays readable", |ui| {
                    fx.save |= ui
                        .add(egui::Slider::new(&mut self.settings.bg_dim, 0..=80).suffix("%"))
                        .changed();
                });
                widgets::row(ui, "Blur", "", |ui| {
                    fx.save |= ui
                        .add(egui::Slider::new(&mut self.settings.bg_blur, 0..=20))
                        .changed();
                });
                if self.backdrop.frames() > 1 {
                    ui.label(
                        RichText::new("Animated. It pauses while another window is in front.")
                            .small()
                            .color(theme::dim()),
                    );
                }
            }
        });
        widgets::card(ui, 2, "Glass, size and motion", |ui| {
            widgets::row(ui, "Panel opacity", "Lower shows more of the background", |ui| {
                fx.save |= ui
                    .add(egui::Slider::new(&mut self.settings.glass, 20..=100).suffix("%"))
                    .changed();
            });
            widgets::row(ui, "Animations", "", |ui| {
                fx.save |= widgets::segmented(
                    ui,
                    "animation",
                    &[
                        (Animation::Smooth, "Smooth"),
                        (Animation::Quick, "Quick"),
                        (Animation::Off, "Off"),
                    ],
                    &mut self.settings.animation,
                    accent,
                );
            });
            fx.save |= zoom_picker(ui, &mut self.settings.zoom, accent);
            fx.save |= widgets::switch_row(
                ui,
                "Compact library",
                "Tighter lists and smaller covers",
                &mut self.settings.compact,
                accent,
            );
            fx.save |= widgets::switch_row(
                ui,
                "Open Now Playing when you press play",
                "",
                &mut self.settings.now_playing_on_play,
                accent,
            );
        });
    }

    fn playback(&mut self, ui: &mut Ui, fx: &mut Effects) {
        let accent = self.accent;
        widgets::card(ui, 0, "Between songs", |ui| {
            let mut fading = self.settings.crossfade > 0;
            if widgets::switch_row(
                ui,
                "Crossfade",
                "Fade one song into the next",
                &mut fading,
                accent,
            ) {
                self.settings.crossfade = if fading { 5 } else { 0 };
                fx.save = true;
            }
            if fading {
                widgets::row(ui, "Crossfade length", "", |ui| {
                    fx.save |= ui
                        .add(egui::Slider::new(&mut self.settings.crossfade, 1..=12).suffix(" s"))
                        .changed();
                });
            }
            fx.reconnect |= widgets::switch_row(
                ui,
                "Gapless",
                "No silence between tracks (always on with crossfade)",
                &mut self.settings.gapless,
                accent,
            );
            fx.reconnect |= widgets::switch_row(
                ui,
                "Autoplay",
                "Keep playing something similar when your music ends",
                &mut self.settings.autoplay,
                accent,
            );
            fx.reconnect |= widgets::switch_row(
                ui,
                "Allow explicit content",
                "When off, explicit tracks are skipped",
                &mut self.settings.explicit,
                accent,
            );
        });
        widgets::card(ui, 1, "Shuffle", |ui| {
            widgets::row(
                ui,
                "Shuffle style",
                "Used by True shuffle and Shuffle all pinned",
                |ui| {
                    fx.save |= widgets::segmented(
                        ui,
                        "shuffle-style",
                        &[(false, "Pure random"), (true, "Spread artists")],
                        &mut self.settings.spread_artists,
                        accent,
                    );
                },
            );
        });
        widgets::card(ui, 1, "Quality", |ui| {
            widgets::row(ui, "Streaming quality", "", |ui| {
                fx.reconnect |= widgets::segmented(
                    ui,
                    "bitrate",
                    &[(96u16, "96"), (160, "160"), (320, "320 kbps")],
                    &mut self.settings.bitrate,
                    accent,
                );
            });
            fx.reconnect |= widgets::switch_row(
                ui,
                "Normalise volume",
                "Same loudness for every song",
                &mut self.settings.normalisation,
                accent,
            );
            if self.settings.normalisation {
                widgets::row(ui, "Volume level", "", |ui| {
                    fx.reconnect |= widgets::segmented(
                        ui,
                        "loudness",
                        &[
                            (Loudness::Quiet, "Quiet"),
                            (Loudness::Normal, "Normal"),
                            (Loudness::Loud, "Loud"),
                        ],
                        &mut self.settings.loudness,
                        accent,
                    );
                });
            }
            ui.label(
                RichText::new("Some changes here restart the current song's connection.")
                    .small()
                    .color(theme::dim()),
            );
        });
        self.rules_card(ui);
    }

    fn rules_card(&mut self, ui: &mut Ui) {
        widgets::card(ui, 2, "Skipped and trimmed", |ui| {
            if self.rules.songs.is_empty()
                && self.rules.artists.is_empty()
                && self.rules.trims.is_empty()
            {
                ui.label(
                    RichText::new("Right-click any song to block it or trim its intro and outro.")
                        .color(theme::dim()),
                );
            }
            let mut changed = false;
            self.rules.artists.retain(|name| {
                let mut keep = true;
                ui.horizontal(|ui| {
                    keep = !ui.button("Unblock").clicked();
                    ui.label(format!("Artist: {name}"));
                });
                changed |= !keep;
                keep
            });
            self.rules.songs.retain(|_, name| {
                let mut keep = true;
                ui.horizontal(|ui| {
                    keep = !ui.button("Unblock").clicked();
                    ui.label(format!("Song: {name}"));
                });
                changed |= !keep;
                keep
            });
            self.rules.trims.retain(|_, t| {
                let mut keep = true;
                ui.horizontal(|ui| {
                    keep = !ui.button("Remove").clicked();
                    ui.label(format!(
                        "Trim: {} ({} s start, {} s end)",
                        t.name, t.start, t.end
                    ));
                });
                changed |= !keep;
                keep
            });
            if changed {
                self.rules.save();
            }
        });
    }

    fn sound(&mut self, ui: &mut Ui, fx: &mut Effects) {
        let accent = self.accent;
        widgets::card(ui, 0, "Equalizer", |ui| {
            fx.save |=
                widgets::switch_row(ui, "Equalizer on", "", &mut self.settings.eq_on, accent);
            widgets::row(ui, "Presets", "", |ui| {
                let current = EQ_PRESETS
                    .iter()
                    .find(|(_, gains)| *gains == self.settings.eq)
                    .map_or("Custom", |(name, _)| *name);
                egui::ComboBox::from_id_salt("eq-preset")
                    .selected_text(current)
                    .width(180.0)
                    .height(360.0)
                    .show_ui(ui, |ui| {
                        for (name, gains) in EQ_PRESETS {
                            if ui.selectable_label(current == name, name).clicked() {
                                self.settings.eq = gains;
                                self.settings.eq_on = true;
                                fx.save = true;
                            }
                        }
                    });
            });
            ui.add_space(10.0);
            fx.save |= equalizer(ui, &mut self.settings.eq, self.settings.eq_on, accent);
            if self.settings.eq != [0.0; 6] && ui.button("Reset").clicked() {
                self.settings.eq = [0.0; 6];
                fx.save = true;
            }
        });
        widgets::card(ui, 1, "Output", |ui| {
            let devices = self.devices.get_or_insert_with(sink::devices).clone();
            widgets::row(ui, "Device", "", |ui| {
                let shown = self
                    .settings
                    .output_device
                    .clone()
                    .unwrap_or_else(|| "System default".into());
                egui::ComboBox::from_id_salt("device")
                    .selected_text(shown)
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        let device = &mut self.settings.output_device;
                        fx.reconnect |= ui
                            .selectable_value(device, None, "System default")
                            .changed();
                        for d in devices {
                            fx.reconnect |= ui
                                .selectable_value(device, Some(d.clone()), d)
                                .changed();
                        }
                    });
            });
            if ui.button("Refresh device list").clicked() {
                self.devices = None;
            }
            fx.save |= widgets::switch_row(
                ui,
                "Mono audio",
                "Both speakers play the same sound",
                &mut self.settings.mono,
                accent,
            );
        });
    }

    fn general(&mut self, ui: &mut Ui, fx: &mut Effects) {
        let accent = self.accent;
        widgets::card(ui, 0, "Startup and window", |ui| {
            widgets::row(ui, "Open when you sign in to Windows", "", |ui| {
                if widgets::segmented(
                    ui,
                    "startup",
                    &[
                        (Startup::No, "No"),
                        (Startup::Yes, "Yes"),
                        (Startup::Minimized, "Minimized"),
                    ],
                    &mut self.settings.startup,
                    accent,
                ) {
                    platform::system::set_startup(self.settings.startup);
                    fx.save = true;
                }
            });
            widgets::row(ui, "Close button", "", |ui| {
                fx.save |= widgets::segmented(
                    ui,
                    "close",
                    &[
                        (CloseAction::Tray, "Hide to tray"),
                        (CloseAction::Minimize, "Minimize"),
                        (CloseAction::Quit, "Quit"),
                    ],
                    &mut self.settings.close_action,
                    accent,
                );
            });
            fx.save |= widgets::switch_row(
                ui,
                "Notify when the song changes",
                "Only while the window isn't in front",
                &mut self.settings.notifications,
                accent,
            );
            fx.save |= widgets::switch_row(
                ui,
                "Reopen where you left off",
                "Same page, with your last song ready to play",
                &mut self.settings.resume,
                accent,
            );
            widgets::row(ui, "Windows notification settings", "", |ui| {
                if ui.button("Open").clicked() {
                    crate::platform::system::open_notification_settings();
                }
            });
        });
        widgets::card(ui, 1, "Keyboard shortcuts", |ui| {
            if widgets::switch_row(
                ui,
                "Global shortcuts",
                "Work while a game or another program is in front",
                &mut self.settings.hotkeys,
                accent,
            ) {
                fx.save = true;
                self.apply_hotkeys();
            }
            let in_app = [
                ("Space", "Play or pause"),
                ("Left / Right", "Jump 5 seconds"),
                ("Ctrl + Left / Right", "Previous or next song"),
                ("Ctrl + Up / Down", "Volume"),
                ("Ctrl + K", "Search"),
                ("Ctrl + M", "Mini player"),
                ("Alt + Left / Right", "Back or forward"),
                ("B", "Blackout screen"),
            ];
            let global = if self.settings.hotkeys {
                &platform::hotkeys::KEYS[..]
            } else {
                &[]
            };
            egui::Grid::new("keys")
                .num_columns(2)
                .spacing(vec2(24.0, 6.0))
                .show(ui, |ui| {
                    for (keys, what) in in_app.iter().chain(global) {
                        ui.label(RichText::new(*keys).strong());
                        ui.label(RichText::new(*what).color(theme::dim()));
                        ui.end_row();
                    }
                });
        });
        widgets::card(ui, 2, "Home and library", |ui| {
            fx.save |= widgets::switch_row(
                ui,
                "Show recently played",
                "",
                &mut self.settings.home_recent,
                accent,
            );
            fx.save |= widgets::switch_row(
                ui,
                "Show top artists",
                "",
                &mut self.settings.home_artists,
                accent,
            );
            fx.save |= widgets::switch_row(
                ui,
                "Put artists first",
                "",
                &mut self.settings.home_artists_first,
                accent,
            );
            fx.save |= widgets::switch_row(
                ui,
                "Original releases only",
                "Hide deluxe editions, demos and bonus tracks",
                &mut self.settings.originals_only,
                accent,
            );
        });
        widgets::card(ui, 3, "Connections", |ui| {
            widgets::row(ui, "Proxy", "Applies after restarting the app", |ui| {
                fx.save |= widgets::segmented(
                    ui,
                    "proxy",
                    &[
                        (ProxyMode::Auto, "Automatic"),
                        (ProxyMode::Off, "None"),
                        (ProxyMode::Custom, "HTTP"),
                    ],
                    &mut self.settings.proxy_mode,
                    accent,
                );
            });
            if self.settings.proxy_mode == ProxyMode::Custom {
                fx.save |= ui
                    .add(
                        egui::TextEdit::singleline(&mut self.settings.proxy_url)
                            .hint_text("http://host:port"),
                    )
                    .lost_focus();
            }
            fx.save |= widgets::switch_row(
                ui,
                "Show what I'm playing on Discord",
                "",
                &mut self.settings.discord,
                accent,
            );
            if self.settings.discord {
                ui.horizontal(|ui| {
                    ui.label("Discord application ID");
                    fx.save |= ui
                        .text_edit_singleline(&mut self.settings.discord_app_id)
                        .changed();
                });
                ui.label(
                    RichText::new(
                        "Create one free at discord.com/developers. Its name is what Discord shows.",
                    )
                    .small()
                    .color(theme::dim()),
                );
            }
        });
        widgets::card(ui, 4, "Account and updates", |ui| {
            ui.label(format!(
                "Version {VERSION}. Updates are checked at start and every 4 hours."
            ));
            fx.save |= widgets::switch_row(
                ui,
                "Debug badge",
                "Memory, audio buffer and search time",
                &mut self.settings.debug_badge,
                accent,
            );
            ui.horizontal(|ui| {
                match &self.update {
                    Some(u) => {
                        let label = format!("Update to {}", u.version);
                        if ui
                            .add_enabled(!self.installing, egui::Button::new(label))
                            .clicked()
                        {
                            self.install_update();
                            self.update_later = false;
                        }
                    }
                    None if self.checking => {
                        ui.spinner();
                        ui.label("Checking…");
                    }
                    None => {
                        if ui.button("Check for updates").clicked() {
                            self.checking = true;
                            self.backend.check_now();
                        }
                    }
                }
                if ui
                    .button("Open log")
                    .on_hover_text("Errors and crashes, to send if something breaks")
                    .clicked()
                {
                    if let Err(e) = open::that(crate::logfile::path()) {
                        log::warn!("could not open the log: {e}");
                    }
                }
                if ui.button("Sign out").clicked() {
                    self.sign_out();
                }
            });
        });
    }

    fn storage(&mut self, ui: &mut Ui, fx: &mut Effects) {
        widgets::card(ui, 0, "Cover art cache", |ui| {
            let size = *self
                .cache_size
                .get_or_insert_with(|| self.backend.cache().size());
            ui.label(format!(
                "Using {:.1} MB of 80 MB. Songs are streamed and never saved.",
                size as f64 / 1_048_576.0
            ));
            ui.label(
                RichText::new(self.settings.cache_path().display().to_string())
                    .small()
                    .color(theme::dim()),
            );
            ui.horizontal(|ui| {
                if ui.button("Clear cache").clicked() {
                    self.backend.cache().clear();
                    self.cache_size = None;
                }
                if ui.button("Change location…").clicked() {
                    self.pick_cache_folder();
                }
                if self.settings.cache_dir.is_some() && ui.button("Use the default").clicked() {
                    self.settings.cache_dir = None;
                    self.backend.set_cache_dir(self.settings.cache_path());
                    self.cache_size = None;
                    fx.save = true;
                }
            });
        });
        widgets::card(ui, 1, "Search history", |ui| {
            ui.label(format!("{} recent items", self.recents.0.len()));
            if ui.button("Clear search history").clicked() {
                self.recents.0.clear();
                self.recents.save();
            }
        });
    }
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Six draggable points joined by a filled curve.
fn equalizer(ui: &mut Ui, gains: &mut [f32; 6], on: bool, accent: Color32) -> bool {
    let width = ui.available_width().min(560.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 190.0), Sense::hover());
    let plot = Rect::from_min_max(rect.min + vec2(46.0, 8.0), rect.max - vec2(16.0, 24.0));
    let color = if on { accent } else { theme::dim() };
    let y_of = |g: f32| plot.center().y - g / 12.0 * plot.height() / 2.0;
    let mut changed = false;
    let mut points = Vec::new();
    for (i, freq) in dsp::BANDS.iter().enumerate() {
        let x = plot.left() + plot.width() * (i as f32 + 0.5) / 6.0;
        let lane = Rect::from_min_max(pos2(x - 22.0, plot.top()), pos2(x + 22.0, plot.bottom()));
        let response = ui.interact(lane, ui.scope_id().with(("eq", i)), Sense::click_and_drag());
        if response.dragged() || response.clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let g = (plot.center().y - p.y) / (plot.height() / 2.0) * 12.0;
                gains[i] = (g.clamp(-12.0, 12.0) * 2.0).round() / 2.0;
                changed = true;
            }
        }
        ui.painter()
            .vline(x, plot.y_range(), egui::Stroke::new(1.0, theme::white(20)));
        // presets glide into place
        let shown = ui.ctx().animate_value_with_time(
            response.id.with("v"),
            gains[i],
            if response.dragged() {
                0.0
            } else {
                0.35 * motion::speed()
            },
        );
        let label = if *freq >= 1000.0 {
            format!("{}k", freq / 1000.0)
        } else {
            format!("{freq}")
        };
        ui.painter().text(
            pos2(x, rect.bottom() - 8.0),
            Align2::CENTER_CENTER,
            label,
            egui::FontId::proportional(12.0),
            theme::dim(),
        );
        points.push((pos2(x, y_of(shown)), response.hovered() || response.dragged()));
    }
    for (g, label) in [(12.0, "+12"), (0.0, "0"), (-12.0, "−12")] {
        ui.painter().text(
            pos2(rect.left() + 34.0, y_of(g)),
            Align2::RIGHT_CENTER,
            label,
            egui::FontId::proportional(11.0),
            theme::dim(),
        );
    }
    let mut mesh = egui::Mesh::default();
    for (i, (p, _)) in points.iter().enumerate() {
        mesh.colored_vertex(*p, theme::alpha(color, 0.35));
        mesh.colored_vertex(pos2(p.x, plot.bottom()), Color32::TRANSPARENT);
        if i > 0 {
            let n = i as u32 * 2;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n + 1, n);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    ui.painter().add(egui::Shape::line(
        points.iter().map(|p| p.0).collect(),
        egui::Stroke::new(2.0, color),
    ));
    for (p, hot) in points {
        ui.painter()
            .circle_filled(p, if hot { 7.0 } else { 5.0 }, theme::text());
    }
    changed
}

/// Dense, Default and Spacious pictures over the seven zoom steps.
fn zoom_picker(ui: &mut Ui, zoom: &mut f32, accent: Color32) -> bool {
    let mut percent = (*zoom * 10.0).round() as u8 * 10;
    let before = percent;
    ui.label("Zoom level");
    ui.label(
        RichText::new("You can also press Ctrl + or Ctrl −")
            .small()
            .color(theme::dim()),
    );
    ui.columns(3, |columns| {
        for (column, (name, value, cells)) in
            columns
                .iter_mut()
                .zip([("Dense", 70u8, 5), ("Default", 100, 4), ("Spacious", 130, 3)])
        {
            column.vertical_centered(|ui| {
                let (rect, response) = ui.allocate_exact_size(vec2(84.0, 62.0), Sense::click());
                let chosen = percent == value;
                let ink = if chosen { accent } else { theme::dim() };
                let painter = ui.painter();
                painter.rect_filled(rect, 6.0, ink.gamma_multiply(0.14));
                let inner = rect.shrink(6.0);
                let width = (inner.width() - (cells - 1) as f32 * 3.0) / cells as f32;
                for i in 0..cells {
                    let x = inner.left() + i as f32 * (width + 3.0);
                    for (top, height) in [(0.0, 7.0), (10.0, 7.0), (21.0, inner.height() - 21.0)] {
                        painter.rect_filled(
                            Rect::from_min_size(pos2(x, inner.top() + top), vec2(width, height)),
                            2.0,
                            ink.gamma_multiply(if chosen { 1.0 } else { 0.55 }),
                        );
                    }
                }
                if response.clicked() {
                    percent = value;
                }
                ui.label(RichText::new(name).small());
            });
        }
    });
    ui.horizontal(|ui| {
        let options = [70, 80, 90, 100, 110, 120, 130].map(|p| (p, format!("{p}%")));
        let options: Vec<(u8, &str)> = options.iter().map(|(p, l)| (*p, l.as_str())).collect();
        widgets::segmented(ui, "zoom", &options, &mut percent, accent);
        if ui.button("Reset").clicked() {
            percent = 100;
        }
    });
    if percent != before {
        *zoom = f32::from(percent) / 100.0;
    }
    percent != before
}
