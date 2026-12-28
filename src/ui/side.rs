//! Right-hand drawer: queue and lyrics.
use super::screens::empty;
use super::theme::{self, Icon};
use super::{App, Drawer};
use crate::api::models::pick;
use crate::lyrics::{active_line, Lyrics};
use crate::player::Cmd;
use eframe::egui::{self, pos2, vec2, Align2, Rect, RichText, Sense, Ui, UiBuilder};

/// Indices to keep after moving or removing row `i` of `n`.
pub fn reorder(n: usize, i: usize, to: Option<usize>) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    if i < n {
        let item = order.remove(i);
        if let Some(to) = to {
            order.insert(to.min(order.len()), item);
        }
    }
    order
}

impl App {
    pub(super) fn drawer_view(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let title = match self.drawer_shown {
                Drawer::Queue => "Queue",
                Drawer::Lyrics => "Lyrics",
                Drawer::NowPlaying => "Now playing",
            };
            ui.label(RichText::new(title).size(19.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::icon_button(ui, Icon::Close, 26.0, None, "Close").clicked() {
                    self.drawer = None;
                }
            });
        });
        match self.drawer_shown {
            Drawer::Queue => self.queue(ui),
            Drawer::Lyrics => self.lyrics_view(ui),
            Drawer::NowPlaying => self.now_playing(ui),
        }
    }

    fn now_playing(&mut self, ui: &mut Ui) {
        let Some(track) = self.now.track.clone() else {
            empty(ui, Icon::Album, "Nothing playing.");
            return;
        };
        let t = super::motion::progress(self.track_changed.elapsed().as_secs_f32(), 0.7);
        if t < 1.0 {
            ui.ctx().request_repaint();
        }
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let side = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                ui.multiply_opacity(t);
                self.textures.paint(
                    ui,
                    &self.backend,
                    rect.shrink((1.0 - t) * 14.0),
                    track.cover.as_deref(),
                    640,
                    16.0,
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Blackout (B)").clicked() {
                        self.blackout = true;
                    }
                    if ui.button("Trim…").clicked() {
                        self.start_trim(&track.uri, &track.title);
                    }
                    if ui.button("Block").clicked() {
                        self.block_song(&track.uri, &track.title);
                    }
                });
                ui.label(RichText::new(&track.title).size(20.0).strong());
                ui.label(RichText::new(&track.artists).color(theme::dim()));
                ui.label(RichText::new(&track.album).small().color(theme::dim()));
                let next = self.now.upcoming.first().and_then(|(u, _)| self.names.get(u));
                if let Some(n) = next {
                    ui.add_space(14.0);
                    ui.label(RichText::new("Next up").strong());
                    ui.label(format!("{} — {}", n.name, n.artist_line()));
                }
            });
    }

    fn queue(&mut self, ui: &mut Ui) {
        let shown: Vec<(String, bool)> = self.now.upcoming.iter().take(30).cloned().collect();
        if shown.is_empty() {
            empty(ui, Icon::Queue, "Nothing queued up.");
            return;
        }
        let uris: Vec<String> = shown.iter().map(|(u, _)| u.clone()).collect();
        let n = shown.len();
        let mut change = None;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let mut was_queued = None;
                for (i, (uri, queued)) in shown.iter().enumerate() {
                    if was_queued != Some(*queued) {
                        was_queued = Some(*queued);
                        let text = if *queued { "Added by you" } else { "Next up" };
                        ui.label(RichText::new(text).small().color(theme::dim()));
                    }
                    let (rect, response) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 46.0),
                        Sense::click_and_drag(),
                    );
                    let over = ui.rect_contains_pointer(rect);
                    let hover = ui.ctx().animate_bool_with_time(response.id, over, 0.12);
                    ui.painter()
                        .rect_filled(rect, 9.0, theme::white((hover * 18.0) as u8));
                    let known = self.names.get(uri);
                    let cover = known
                        .and_then(|t| t.album.as_ref())
                        .and_then(|a| pick(&a.images, 64));
                    let name = known.map_or("Loading…".to_string(), |t| t.name.clone());
                    let by = known.map_or(String::new(), |t| t.artist_line());
                    let art = Rect::from_min_size(rect.min + vec2(4.0, 5.0), vec2(36.0, 36.0));
                    self.textures
                        .paint(ui, &self.backend, art, cover.as_deref(), 96, 6.0);
                    let end = rect.right() - if over { 90.0 } else { 6.0 };
                    let line = Rect::from_min_max(
                        pos2(art.right() + 10.0, rect.top() + 5.0),
                        pos2(end, rect.top() + 24.0),
                    );
                    theme::text_at(ui, line, Align2::LEFT_CENTER, &name, 13.5, theme::text());
                    theme::text_at(
                        ui,
                        line.translate(vec2(0.0, 18.0)),
                        Align2::LEFT_CENTER,
                        &by,
                        11.5,
                        theme::dim(),
                    );
                    // drag a row onto another to move it
                    response.dnd_set_drag_payload(i);
                    if let Some(from) = response.dnd_release_payload::<usize>() {
                        change = Some(reorder(n, *from, Some(i)));
                    }
                    if response.dnd_hover_payload::<usize>().is_some() {
                        ui.painter().hline(
                            rect.x_range(),
                            rect.top(),
                            egui::Stroke::new(2.0, self.accent),
                        );
                    }
                    if over {
                        let tools = Rect::from_min_max(
                            pos2(rect.right() - 86.0, rect.top() + 9.0),
                            pos2(rect.right() - 2.0, rect.bottom() - 9.0),
                        );
                        let mut t = ui.new_child(
                            UiBuilder::new()
                                .max_rect(tools)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        );
                        t.spacing_mut().item_spacing.x = 0.0;
                        if theme::icon_button(&mut t, Icon::Up, 28.0, None, "Move up").clicked()
                            && i > 0
                        {
                            change = Some(reorder(n, i, Some(i - 1)));
                        }
                        if theme::icon_button(&mut t, Icon::Down, 28.0, None, "Move down").clicked()
                            && i + 1 < n
                        {
                            change = Some(reorder(n, i, Some(i + 1)));
                        }
                        if theme::icon_button(&mut t, Icon::Close, 28.0, None, "Remove").clicked() {
                            change = Some(reorder(n, i, None));
                        }
                    }
                }
            });
        if let Some(order) = change {
            self.send(Cmd::Reorder { shown: uris, order });
        }
    }

    fn lyrics_view(&mut self, ui: &mut Ui) {
        if self.now.track.is_none() {
            empty(ui, Icon::Lyrics, "Play something to see lyrics.");
            return;
        }
        let Some((_, Some(lyrics))) = self.lyrics.take_if(|(_, l)| l.is_some()) else {
            ui.spinner();
            return;
        };
        let uri = self
            .now
            .track
            .as_ref()
            .map(|t| t.uri.clone())
            .unwrap_or_default();
        match &lyrics {
            Lyrics::None => empty(ui, Icon::Lyrics, "No lyrics found for this track."),
            Lyrics::Instrumental => empty(ui, Icon::Lyrics, "Instrumental."),
            Lyrics::Plain(lines) => {
                ui.label(RichText::new("Not time-synced").small().color(theme::dim()));
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        for l in lines {
                            ui.label(RichText::new(l).size(15.0));
                        }
                    });
            }
            Lyrics::Synced(lines) => {
                let active = active_line(lines, self.now.position());
                let moved = active != self.lyric_line;
                self.lyric_line = active;
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.add_space(ui.available_height() * 0.3);
                        for (i, l) in lines.iter().enumerate() {
                            let on = Some(i) == active;
                            let glow = ui.ctx().animate_bool_with_time(
                                ui.scope_id().with(("lyric", i)),
                                on,
                                0.25,
                            );
                            let past = active.is_some_and(|a| i < a);
                            let base = if past {
                                theme::dim().gamma_multiply(0.6)
                            } else {
                                theme::dim()
                            };
                            let color = if on { theme::text() } else { base };
                            let text = if l.text.is_empty() {
                                "· · ·"
                            } else {
                                &l.text
                            };
                            let label = egui::Label::new(
                                RichText::new(text)
                                    .size(16.0 + glow * 4.0)
                                    .color(color)
                                    .strong(),
                            )
                            .wrap()
                            .sense(Sense::click());
                            let response = ui.add(label);
                            if on && moved {
                                response.scroll_to_me(Some(egui::Align::Center));
                            }
                            if response.clicked() {
                                self.send(Cmd::Seek(l.at_ms));
                            }
                            ui.add_space(6.0);
                        }
                        ui.add_space(ui.available_height().max(200.0));
                    });
            }
        }
        self.lyrics = Some((uri, Some(lyrics)));
    }
}

#[cfg(test)]
mod tests {
    use super::reorder;

    #[test]
    fn move_and_remove() {
        assert_eq!(reorder(4, 3, Some(0)), [3, 0, 1, 2]);
        assert_eq!(reorder(4, 0, Some(2)), [1, 2, 0, 3]);
        assert_eq!(reorder(3, 1, None), [0, 2]);
        assert_eq!(reorder(3, 9, None), [0, 1, 2]);
    }
}
