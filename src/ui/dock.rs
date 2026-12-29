//! Floating now-playing bar.
use super::theme::{self, Icon};
use super::{motion, App, Drawer};
use crate::player::{state::Repeat, Cmd};
use eframe::egui::{self, pos2, vec2, Align, Align2, Layout, Rect, Ui, UiBuilder};

impl App {
    pub(super) fn dock(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let side = (rect.width() * 0.29).clamp(240.0, 350.0);
        let track = self.now.track.clone();

        // left: cover, title, like
        // a new song slides up into place
        let fresh = motion::progress(self.track_changed.elapsed().as_secs_f32(), 0.65);
        if fresh < 1.0 {
            ui.ctx().request_repaint();
        }
        let art = Rect::from_min_size(rect.min, vec2(rect.height(), rect.height()))
            .shrink((1.0 - fresh) * 10.0);
        let cover = track.as_ref().and_then(|t| t.cover.clone());
        self.textures
            .paint(ui, &self.backend, art, cover.as_deref(), 256, 12.0);
        let text = Rect::from_min_max(
            pos2(art.right() + 12.0, rect.center().y - 20.0),
            pos2(rect.left() + side - 34.0, rect.center().y),
        );
        match &track {
            Some(t) => {
                let text = text.translate(vec2(0.0, (1.0 - fresh) * 14.0));
                let opacity = ui.opacity();
                ui.multiply_opacity(fresh);
                theme::text_at(ui, text, Align2::LEFT_CENTER, &t.title, 15.0, theme::text());
                theme::text_at(
                    ui,
                    text.translate(vec2(0.0, 20.0)),
                    Align2::LEFT_CENTER,
                    &t.artists,
                    12.5,
                    theme::dim(),
                );
                ui.set_opacity(opacity);
                let saved = self.saved.get(&t.uri).copied().unwrap_or(false);
                let at = Rect::from_center_size(
                    pos2(rect.left() + side - 17.0, rect.center().y),
                    vec2(30.0, 30.0),
                );
                let mut child = ui.new_child(UiBuilder::new().max_rect(at));
                let color = saved.then_some(self.accent);
                let label = if saved {
                    "Remove from Liked Songs"
                } else {
                    "Save to Liked Songs"
                };
                if theme::icon_button(&mut child, Icon::Heart(saved), 30.0, color, label).clicked()
                {
                    self.backend.set_saved(t.uri.clone(), !saved);
                }
            }
            None => theme::text_at(
                ui,
                text.translate(vec2(0.0, 10.0)),
                Align2::LEFT_CENTER,
                "Nothing playing",
                14.0,
                theme::dim(),
            ),
        }

        // centre: transport and seek bar
        let centre = Rect::from_min_max(
            pos2(rect.left() + side + 8.0, rect.top()),
            pos2(rect.right() - side + 30.0, rect.bottom()),
        );
        let buttons = Rect::from_center_size(
            pos2(centre.center().x, centre.top() + 24.0),
            vec2(228.0, 44.0),
        );
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(buttons)
                .layout(Layout::left_to_right(Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 8.0;
        let on = |active: bool, accent| active.then_some(accent);
        let accent = self.accent;
        if theme::icon_button(
            &mut row,
            Icon::Shuffle,
            34.0,
            on(self.now.shuffle, accent),
            "Shuffle",
        )
        .clicked()
        {
            self.send(Cmd::Shuffle(!self.now.shuffle));
        }
        if theme::icon_button(&mut row, Icon::Prev, 38.0, None, "Previous").clicked() {
            self.send(Cmd::Prev);
        }
        let (icon, label) = if self.now.playing {
            (Icon::Pause, "Pause")
        } else {
            (Icon::Play, "Play")
        };
        let (play, response) = row.allocate_exact_size(vec2(44.0, 44.0), egui::Sense::click());
        let hover = motion::toggle(row.ctx(), response.id, response.hovered(), 0.22);
        let press = motion::toggle(
            row.ctx(),
            response.id.with("press"),
            response.is_pointer_button_down_on(),
            0.12,
        );
        row.painter().circle_filled(
            play.center(),
            20.0 + hover * 2.5 - press * 3.0,
            theme::text(),
        );
        if self.now.loading {
            egui::Spinner::new()
                .color(theme::base())
                .paint_at(&row, play.shrink(12.0));
        } else {
            theme::paint_icon(row.painter(), play.center(), 14.0, icon, theme::base());
        }
        if response.on_hover_text(label).clicked() {
            self.send(Cmd::Toggle);
        }
        if theme::icon_button(&mut row, Icon::Next, 38.0, None, "Next").clicked() {
            self.send(Cmd::Next);
        }
        let (repeat_icon, repeat_label) = match self.now.repeat {
            Repeat::Off => (Icon::Repeat, "Repeat off"),
            Repeat::Context => (Icon::Repeat, "Repeating all"),
            Repeat::Track => (Icon::RepeatOne, "Repeating this track"),
        };
        if theme::icon_button(
            &mut row,
            repeat_icon,
            34.0,
            on(self.now.repeat != Repeat::Off, accent),
            repeat_label,
        )
        .clicked()
        {
            self.send(Cmd::Repeat(self.now.repeat.next()));
        }

        let duration = track.as_ref().map_or(0, |t| t.duration_ms);
        let position = match self.drag_seek {
            Some(f) => (f * duration as f32) as u32,
            None => self.now.position(),
        };
        let y = centre.bottom() - 16.0;
        let stamp = |x: f32| Rect::from_min_size(pos2(x, y), vec2(40.0, 18.0));
        theme::text_at(
            ui,
            stamp(centre.left()),
            Align2::RIGHT_CENTER,
            &theme::clock(position),
            11.5,
            theme::dim(),
        );
        theme::text_at(
            ui,
            stamp(centre.right() - 40.0),
            Align2::LEFT_CENTER,
            &theme::clock(duration),
            11.5,
            theme::dim(),
        );
        let bar = Rect::from_min_max(
            pos2(centre.left() + 50.0, y),
            pos2(centre.right() - 50.0, y + 18.0),
        );
        let mut child = ui.new_child(UiBuilder::new().max_rect(bar));
        let value = if duration > 0 {
            position as f32 / duration as f32
        } else {
            0.0
        };
        let (at, done) = theme::slider(
            &mut child,
            egui::Id::unique("seek"),
            bar.width(),
            value,
            accent,
        );
        if duration > 0 {
            self.drag_seek = at;
            if done {
                if let Some(f) = self.drag_seek.take() {
                    self.send(Cmd::Seek((f * duration as f32) as u32));
                }
            }
        }

        // right: drawers and volume
        let right = Rect::from_min_max(
            pos2(rect.right() - side + 40.0, rect.center().y - 18.0),
            pos2(rect.right(), rect.center().y + 18.0),
        );
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(right)
                .layout(Layout::right_to_left(Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 4.0;
        let volume = self.drag_volume.unwrap_or(self.now.volume);
        let width = (right.width() - 178.0).clamp(40.0, 110.0);
        let slider = row.scope(|ui| {
            theme::slider(
                ui,
                egui::Id::unique("volume"),
                width,
                volume as f32 / 100.0,
                accent,
            )
        });
        let (at, done) = slider.inner;
        // scrolling over the bar nudges the volume
        if row.rect_contains_pointer(slider.response.rect.expand(8.0)) {
            let turned: f32 = row.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel { delta, .. } => Some(delta.y),
                        _ => None,
                    })
                    .sum()
            });
            if turned != 0.0 {
                let step = if turned > 0.0 { 5 } else { -5 };
                let v = (i16::from(volume) + step).clamp(0, 100) as u8;
                self.send(Cmd::Volume(v));
                self.settings.volume = v;
                self.save_settings();
            }
        }
        if let Some(v) = at {
            let v = (v * 100.0).round() as u8;
            // apply while dragging, but only when the step changes
            if self.drag_volume != Some(v) {
                self.send(Cmd::Volume(v));
            }
            self.drag_volume = Some(v);
        }
        if done {
            if let Some(v) = self.drag_volume.take() {
                self.settings.volume = v;
                self.save_settings();
            }
        }
        let muted = volume == 0;
        if theme::icon_button(
            &mut row,
            if muted { Icon::Mute } else { Icon::Volume },
            30.0,
            None,
            "Mute",
        )
        .clicked()
        {
            let to = if muted { self.before_mute.max(10) } else { 0 };
            if !muted {
                self.before_mute = volume;
            }
            self.send(Cmd::Volume(to));
        }
        self.sleep_menu(&mut row);
        for (drawer, icon, label) in [
            (Drawer::Queue, Icon::Queue, "Queue"),
            (Drawer::Lyrics, Icon::Lyrics, "Lyrics"),
            (Drawer::NowPlaying, Icon::Album, "Now playing"),
        ] {
            if theme::icon_button(
                &mut row,
                icon,
                32.0,
                on(self.drawer == Some(drawer), accent),
                label,
            )
            .clicked()
            {
                self.drawer = if self.drawer == Some(drawer) {
                    None
                } else {
                    Some(drawer)
                };
                self.lyric_line = None;
            }
        }
    }
}
