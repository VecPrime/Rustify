//! Sidebar and the main content pages.
use super::screens::{empty, loading};
use super::theme::{self, Icon};
use super::recent::{Kind, Recent};
use super::{motion, App};
use crate::config::Pin;
use crate::api::models::{join_artists, pick, Album, Artist, Playlist, Track};
use crate::backend::Page;
use crate::player::Cmd;
use eframe::egui::{self, pos2, vec2, Align2, Rect, RichText, Sense, Ui};


impl App {
    fn nav_item(&mut self, ui: &mut Ui, icon: Icon, label: &str, page: Page) -> Rect {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
        let selected = self.page == page;
        let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), 0.22);
        let on = motion::toggle(ui.ctx(), response.id.with("on"), selected, 0.35);
        ui.painter()
            .rect_filled(rect, 10.0, theme::white((hover * 18.0) as u8));
        let color = theme::lerp(theme::dim(), theme::text(), on.max(hover));
        theme::paint_icon(
            ui.painter(),
            pos2(rect.left() + 22.0 + hover * 3.0, rect.center().y),
            11.0 + on,
            icon,
            theme::lerp(color, self.accent, on),
        );
        theme::text_at(
            ui,
            rect.with_min_x(rect.left() + 42.0 + hover * 2.0),
            Align2::LEFT_CENTER,
            label,
            14.5,
            color,
        );
        if response.clicked() {
            let ctx = ui.ctx().clone();
            self.navigate(&ctx, page, None);
        }
        rect
    }

    pub(super) fn navigation(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            if let Some((_, logo)) = &self.logo {
                ui.add(egui::Image::new((logo.id(), vec2(26.0, 26.0))));
            }
            ui.label(RichText::new(crate::config::APP_NAME).size(20.0).strong());
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let ctx = ui.ctx().clone();
            let faded = |on: bool| if on { None } else { Some(theme::dim().gamma_multiply(0.4)) };
            let back = faded(!self.history.is_empty());
            if theme::icon_button(ui, Icon::Back, 26.0, back, "Back (Alt + Left)").clicked() {
                self.go_back(&ctx);
            }
            let forward = faded(!self.forward.is_empty());
            if theme::icon_button(ui, Icon::Forward, 26.0, forward, "Forward (Alt + Right)")
                .clicked()
            {
                self.go_forward(&ctx);
            }
            if theme::icon_button(ui, Icon::Mini, 26.0, None, "Mini player (Ctrl + M)").clicked() {
                self.toggle_mini(&ctx);
            }
        });
        ui.add_space(4.0);
        // reserved first so the sliding highlight sits behind the labels
        let pill = ui.painter().add(egui::Shape::Noop);
        let mut at = None;
        for (icon, label, page) in [
            (Icon::Home, "Home", Page::Home),
            (Icon::Search, "Search", Page::Search),
            (Icon::Heart(false), "Liked Songs", Page::Liked),
            (Icon::Album, "Saved Albums", Page::Albums),
            (Icon::Artist, "Followed Artists", Page::Artists),
            (Icon::Playlist, "Playlists", Page::Playlists),
            (Icon::Gear, "Settings", Page::Settings),
        ] {
            let selected = self.page == page;
            let rect = self.nav_item(ui, icon, label, page);
            if selected {
                at = Some(rect);
            }
        }
        let shown = motion::toggle(
            ui.ctx(),
            egui::Id::unique("pill-shown"),
            at.is_some(),
            0.3,
        );
        if let Some(rect) = at {
            self.pill_y = rect.top();
        }
        let y = ui.ctx().animate_value_with_time(
            egui::Id::unique("pill-y"),
            self.pill_y,
            0.38 * motion::speed(),
        );
        let slab = Rect::from_min_size(
            pos2(ui.max_rect().left(), y),
            vec2(ui.available_width(), 38.0),
        );
        ui.painter().set(
            pill,
            egui::Shape::rect_filled(slab, 10.0, theme::alpha(self.accent, shown * 0.22)),
        );
        if shown > 0.0 {
            ui.painter().rect_filled(
                Rect::from_center_size(
                    pos2(slab.left() + 3.0, slab.center().y),
                    vec2(3.0, 18.0 * shown),
                ),
                2.0,
                self.accent,
            );
        }
        self.pinned(ui);
    }

    fn pinned(&mut self, ui: &mut Ui) {
        ui.add_space(14.0);
        ui.label(RichText::new("PINNED").small().color(theme::dim()));
        if self.settings.pins.is_empty() {
            ui.add_space(2.0);
            ui.label(
                RichText::new("Right-click a playlist to pin it here.")
                    .small()
                    .color(theme::dim()),
            );
            return;
        }
        let pins = self.settings.pins.clone();
        if ui
            .button("Shuffle all pinned")
            .on_hover_text("One true shuffle across every pinned playlist")
            .clicked()
        {
            self.say("Gathering your pinned playlists…");
            let pages = pins.iter().map(|p| Page::Playlist(p.id.clone())).collect();
            self.backend.shuffle_all(pages, Vec::new(), self.settings.spread_artists);
        }
        let (mut open, mut remove, mut up) = (None, None, None);
        egui::ScrollArea::vertical()
            .id_salt("pins")
            .auto_shrink(false)
            .show(ui, |ui| {
                for (i, p) in pins.iter().enumerate() {
                    let t = motion::cascade(ui, i);
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                    let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), 0.22);
                    let selected = self.page == Page::Playlist(p.id.clone());
                    ui.painter().rect_filled(
                        rect,
                        9.0,
                        theme::white((hover * 18.0 + if selected { 14.0 } else { 0.0 }) as u8),
                    );
                    let art = Rect::from_min_size(rect.min + vec2(5.0, 5.0), vec2(32.0, 32.0))
                        .translate(vec2((1.0 - t) * -16.0 + hover * 2.0, 0.0));
                    self.textures
                        .paint(ui, &self.backend, art, p.image.as_deref(), 96, 6.0);
                    theme::text_at(
                        ui,
                        Rect::from_min_max(pos2(art.right() + 9.0, rect.top()), rect.max),
                        Align2::LEFT_CENTER,
                        &p.name,
                        13.5,
                        if selected { self.accent } else { theme::text() },
                    );
                    response.context_menu(|ui| {
                        if i > 0 && ui.button("Move up").clicked() {
                            up = Some(i);
                            ui.close();
                        }
                        if ui.button("Unpin").clicked() {
                            remove = Some(i);
                            ui.close();
                        }
                    });
                    if response.clicked() {
                        open = Some(p.clone());
                    }
                }
            });
        if let Some(i) = up {
            self.settings.pins.swap(i, i - 1);
            self.save_settings();
        }
        if let Some(i) = remove {
            self.settings.pins.remove(i);
            self.save_settings();
        }
        if let Some(p) = open {
            let ctx = ui.ctx().clone();
            self.navigate(
                &ctx,
                Page::Playlist(p.id),
                Some((p.name, p.owner, p.image)),
            );
        }
    }

    pub(super) fn is_pinned(&self, id: &str) -> bool {
        self.settings.pins.iter().any(|p| p.id == id)
    }

    pub(super) fn toggle_pin(&mut self, pin: Pin) {
        if self.is_pinned(&pin.id) {
            self.settings.pins.retain(|p| p.id != pin.id);
        } else {
            self.say(format!("Pinned {}", pin.name));
            self.settings.pins.push(pin);
        }
        self.save_settings();
    }

    fn open_playlist(&mut self, ui: &Ui, p: &Playlist) {
        let owner = p.owner.display_name.clone().unwrap_or_default();
        let known = (p.name.clone(), owner, pick(&p.images, 200));
        let ctx = ui.ctx().clone();
        self.navigate(&ctx, Page::Playlist(p.id.clone()), Some(known));
    }

    pub(super) fn play_from(&mut self, context: Option<String>, tracks: &[Track], index: usize) {
        let start = tracks.get(index).map(|t| t.uri.clone());
        let list: Vec<String> = if context.is_some() {
            Vec::new()
        } else {
            tracks
                .iter()
                .filter(|t| !t.is_local)
                .map(|t| t.uri.clone())
                .take(500)
                .collect()
        };
        if self.settings.now_playing_on_play {
            self.drawer = Some(super::Drawer::NowPlaying);
        }
        if let Some(track) = tracks.get(index).filter(|t| !t.is_local) {
            let shown = super::session::now_playing(track, 300);
            self.send(Cmd::Preview(Box::new(shown)));
        }
        self.send(Cmd::Load {
            context,
            tracks: list,
            start,
        });
    }

    /// One track line. Returns true when the user asked to play it.
    pub(super) fn track_row(&mut self, ui: &mut Ui, number: usize, t: &Track) -> bool {
        let height = self.row_height();
        let compact = self.settings.compact;
        let appear = motion::cascade(ui, number.saturating_sub(1));
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
        let over = ui.rect_contains_pointer(rect);
        let hover = motion::toggle(ui.ctx(), response.id, over, 0.08);
        let rect = rect.translate(vec2((1.0 - appear) * 26.0, 0.0));
        let opacity = ui.opacity();
        ui.multiply_opacity(appear);
        ui.painter()
            .rect_filled(rect, 10.0, theme::white((hover * 20.0) as u8));
        let current = self.now.track.as_ref().is_some_and(|n| n.uri == t.uri);
        let blocked = self.rules.blocks(&t.uri, &t.artist_line());
        let title = if current {
            self.accent
        } else if t.is_local || blocked {
            theme::dim()
        } else {
            theme::text()
        };
        let mid = rect.center().y;
        let number_rect = Rect::from_min_size(rect.min, vec2(34.0, height));
        if hover > 0.5 && !t.is_local {
            theme::paint_icon(
                ui.painter(),
                number_rect.center(),
                10.0,
                Icon::Play,
                theme::text(),
            );
        } else {
            theme::text_at(
                ui,
                number_rect,
                Align2::CENTER_CENTER,
                &number.to_string(),
                12.5,
                theme::dim(),
            );
        }
        let side = if compact { 0.0 } else { 40.0 };
        let art = Rect::from_min_size(
            pos2(rect.left() + 38.0 + hover * 3.0, mid - side / 2.0),
            vec2(side, side),
        );
        if !compact {
            let cover = t.album.as_ref().and_then(|a| pick(&a.images, 64));
            self.textures
                .paint(ui, &self.backend, art, cover.as_deref(), 96, 7.0);
        }

        let right = rect.right() - 92.0;
        let split = art.right() + (right - art.right()) * 0.62;
        let album = t.album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
        let left = art.right() + 12.0;
        let (name, by) = if compact {
            let half = left + (split - left) * 0.55;
            (
                Rect::from_min_max(pos2(left, rect.top()), pos2(half - 8.0, rect.bottom())),
                Rect::from_min_max(pos2(half, rect.top()), pos2(split - 8.0, rect.bottom())),
            )
        } else {
            let name = Rect::from_min_max(
                pos2(left, rect.top() + 7.0),
                pos2(split - 8.0, mid + 2.0),
            );
            (name, name.translate(vec2(0.0, 20.0)))
        };
        theme::text_at(ui, name, Align2::LEFT_CENTER, &t.name, 14.5, title);
        theme::text_at(
            ui,
            by,
            Align2::LEFT_CENTER,
            &t.artist_line(),
            12.5,
            theme::dim(),
        );
        theme::text_at(
            ui,
            Rect::from_min_max(pos2(split, rect.top()), pos2(right, rect.bottom())),
            Align2::LEFT_CENTER,
            album,
            12.5,
            theme::dim(),
        );
        theme::text_at(
            ui,
            Rect::from_min_max(
                pos2(rect.right() - 50.0, rect.top()),
                pos2(rect.right() - 8.0, rect.bottom()),
            ),
            Align2::RIGHT_CENTER,
            &theme::clock(t.duration_ms),
            12.5,
            theme::dim(),
        );

        if hover > 0.5 && !t.is_local {
            let add = Rect::from_center_size(pos2(rect.right() - 70.0, mid), vec2(28.0, 28.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(add));
            if theme::icon_button(&mut child, Icon::Plus, 28.0, None, "Add to queue").clicked() {
                self.send(Cmd::Enqueue(t.uri.clone()));
                self.say(format!("Added to queue: {}", t.name));
                ui.set_opacity(opacity);
                return false;
            }
        }
        response.context_menu(|ui| {
            if ui.button("Play next").clicked() {
                self.send(Cmd::PlayNext(t.uri.clone()));
                self.say(format!("Playing next: {}", t.name));
                ui.close();
            }
            if ui.button("Add to queue").clicked() {
                self.send(Cmd::Enqueue(t.uri.clone()));
                ui.close();
            }
            if ui.button("Save to Liked Songs").clicked() {
                self.backend.set_saved(t.uri.clone(), true);
                ui.close();
            }
            ui.menu_button("Add to playlist", |ui| {
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        if ui.button("New playlist…").clicked() {
                            self.new_playlist = Some((String::new(), Some(t.uri.clone())));
                            ui.close();
                        }
                        ui.separator();
                        for p in &self.sidebar {
                            if ui.button(&p.name).clicked() {
                                self.backend.add_to_playlist(
                                    p.id.clone(),
                                    p.name.clone(),
                                    t.uri.clone(),
                                );
                                ui.close();
                            }
                        }
                    });
            });
            if let Page::Playlist(id) = &self.page {
                if ui
                    .button("Remove from this playlist")
                    .on_hover_text("Takes out every copy of this song")
                    .clicked()
                {
                    self.backend.remove_from_playlist(id.clone(), t.uri.clone());
                    ui.close();
                }
            }
            if let Some(id) = t.uri.strip_prefix("spotify:track:") {
                if ui.button("Copy song link").clicked() {
                    ui.ctx()
                        .copy_text(format!("https://open.spotify.com/track/{id}"));
                    self.say("Link copied");
                    ui.close();
                }
            }
            if ui.button("Trim intro or outro…").clicked() {
                self.start_trim(&t.uri, &t.name);
                ui.close();
            }
            if ui.button("Block this song").clicked() {
                self.block_song(&t.uri, &t.name);
                ui.close();
            }
            if let Some(a) = t.artists.first() {
                if ui.button(format!("Block {}", a.name)).clicked() {
                    self.block_artist(&a.name);
                    ui.close();
                }
            }
            if let Some(id) = t
                .album
                .as_ref()
                .map(|a| a.id.clone())
                .filter(|i| !i.is_empty())
            {
                if ui.button("Go to album").clicked() {
                    let ctx = ui.ctx().clone();
                    self.navigate(&ctx, Page::Album(id), None);
                    ui.close();
                }
            }
            if let Some(a) = t.artists.first().filter(|a| !a.id.is_empty()) {
                if ui.button("Go to artist").clicked() {
                    let ctx = ui.ctx().clone();
                    self.navigate(
                        &ctx,
                        Page::Artist(a.id.clone()),
                        Some((a.name.clone(), String::new(), None)),
                    );
                    ui.close();
                }
            }
        });
        ui.set_opacity(opacity);
        response.clicked() && !t.is_local
    }

    pub(super) fn row_height(&self) -> f32 {
        if self.settings.compact {
            34.0
        } else {
            54.0
        }
    }

    /// A wrapping grid of cover cards. Returns the clicked index.
    /// Returns the clicked index. `pins` adds a right-click "pin" menu.
    fn cards(
        &mut self,
        ui: &mut Ui,
        items: &[(String, String, Option<String>)],
        round: bool,
        pins: Option<&[Playlist]>,
    ) -> Option<usize> {
        let smallest = if self.settings.compact { 128.0 } else { 164.0 };
        let avail = ui.available_width();
        let columns = ((avail + 14.0) / smallest).floor().max(2.0) as usize;
        let w = (avail - 14.0 * (columns - 1) as f32) / columns as f32;
        let mut clicked = None;
        for (row, chunk) in items.chunks(columns).enumerate() {
            let (line, _) = ui.allocate_exact_size(vec2(avail, w + 50.0), Sense::hover());
            if !ui.is_rect_visible(line) {
                continue;
            }
            for (col, (title, sub, cover)) in chunk.iter().enumerate() {
                let i = row * columns + col;
                let rect = Rect::from_min_size(
                    line.min + vec2(col as f32 * (w + 14.0), 0.0),
                    vec2(w, w + 50.0),
                );
                let response =
                    ui.interact(rect, ui.scope_id().with(("card", i, title)), Sense::click());
                let hover = motion::toggle(ui.ctx(), response.id, response.hovered(), 0.28);
                let press = motion::toggle(
                    ui.ctx(),
                    response.id.with("press"),
                    response.is_pointer_button_down_on(),
                    0.15,
                );
                let appear = motion::cascade(ui, i);
                let lift = vec2(0.0, -6.0 * hover + 3.0 * press + 24.0 * (1.0 - appear));
                let opacity = ui.opacity();
                ui.multiply_opacity(appear);
                ui.painter().rect_filled(
                    rect.translate(lift),
                    14.0,
                    theme::white(8 + (hover * 18.0) as u8),
                );
                let art = Rect::from_min_size(
                    rect.min + vec2(10.0, 10.0) + lift,
                    vec2(w - 20.0, w - 20.0),
                );
                self.textures.paint(
                    ui,
                    &self.backend,
                    art,
                    cover.as_deref(),
                    200,
                    if round { w } else { 10.0 },
                );
                let t = Rect::from_min_size(
                    pos2(art.left(), art.bottom() + 8.0),
                    vec2(art.width(), 18.0),
                );
                theme::text_at(ui, t, Align2::LEFT_CENTER, title, 13.5, theme::text());
                theme::text_at(
                    ui,
                    t.translate(vec2(0.0, 18.0)),
                    Align2::LEFT_CENTER,
                    sub,
                    12.0,
                    theme::dim(),
                );
                ui.set_opacity(opacity);
                if let Some(p) = pins.and_then(|p| p.get(i)) {
                    let pinned = self.is_pinned(&p.id);
                    response.context_menu(|ui| {
                        let label = if pinned {
                            "Unpin from sidebar"
                        } else {
                            "Pin to sidebar"
                        };
                        if ui.button(label).clicked() {
                            self.toggle_pin(pin_of(p));
                            ui.close();
                        }
                    });
                }
                if response.clicked() {
                    clicked = Some(i);
                }
            }
        }
        clicked
    }

    pub(super) fn album_cards(&mut self, ui: &mut Ui, albums: &[Album]) {
        let items: Vec<_> = albums
            .iter()
            .map(|a| {
                let year = a
                    .release_date
                    .as_deref()
                    .and_then(|d| d.get(..4))
                    .unwrap_or("");
                let sub = if a.artists.is_empty() {
                    year.to_string()
                } else {
                    join_artists(&a.artists)
                };
                (a.name.clone(), sub, pick(&a.images, 200))
            })
            .collect();
        if let Some(i) = self.cards(ui, &items, false, None) {
            let ctx = ui.ctx().clone();
            if self.page == Page::Search {
                let a = &albums[i];
                self.remember(Recent {
                    kind: Kind::Album,
                    id: a.id.clone(),
                    title: a.name.clone(),
                    by: join_artists(&a.artists),
                    image: pick(&a.images, 64),
                });
            }
            self.navigate(&ctx, Page::Album(albums[i].id.clone()), None);
        }
    }

    pub(super) fn artist_cards(&mut self, ui: &mut Ui, artists: &[Artist]) {
        let items: Vec<_> = artists
            .iter()
            .map(|a| (a.name.clone(), "Artist".to_string(), pick(&a.images, 200)))
            .collect();
        if let Some(i) = self.cards(ui, &items, true, None) {
            if self.page == Page::Search {
                let a = &artists[i];
                self.remember(Recent {
                    kind: Kind::Artist,
                    id: a.id.clone(),
                    title: a.name.clone(),
                    by: String::new(),
                    image: pick(&a.images, 64),
                });
            }
            let ctx = ui.ctx().clone();
            let known = (
                artists[i].name.clone(),
                String::new(),
                pick(&artists[i].images, 200),
            );
            self.navigate(&ctx, Page::Artist(artists[i].id.clone()), Some(known));
        }
    }

    pub(super) fn playlist_cards(&mut self, ui: &mut Ui, playlists: &[Playlist]) {
        let items: Vec<_> = playlists
            .iter()
            .map(|p| {
                (
                    p.name.clone(),
                    p.owner.display_name.clone().unwrap_or_default(),
                    pick(&p.images, 200),
                )
            })
            .collect();
        if let Some(i) = self.cards(ui, &items, false, Some(playlists)) {
            if self.page == Page::Search {
                let p = &playlists[i];
                self.remember(Recent {
                    kind: Kind::Playlist,
                    id: p.id.clone(),
                    title: p.name.clone(),
                    by: p.owner.display_name.clone().unwrap_or_default(),
                    image: pick(&p.images, 64),
                });
            }
            self.open_playlist(ui, &playlists[i]);
        }
    }

    pub(super) fn view(&mut self, ui: &mut Ui) {
        match self.page.clone() {
            Page::Settings => {
                heading(ui, "Settings");
                self.settings_view(ui);
            }
            Page::Search => self.search_view(ui),
            page => {
                // Taken out so rows can borrow the app mutably, then put back.
                let Some(content) = self.content.remove(&page) else {
                    loading(ui);
                    return;
                };
                if let Some(problem) = &content.problem {
                    heading(ui, "Couldn't load this page");
                    ui.label(RichText::new(problem).color(theme::dim()));
                    let retry = ui.button("Try again").clicked();
                    self.content.insert(page, content);
                    if retry {
                        self.reload();
                    }
                    return;
                }
                match &page {
                    Page::Home => self.home(ui, &content.tracks, &content.artists),
                    Page::Albums => self.grid_page(
                        ui,
                        "Saved Albums",
                        |app, ui| app.album_cards(ui, &content.albums),
                        content.albums.is_empty(),
                    ),
                    Page::Artists => self.grid_page(
                        ui,
                        "Followed Artists",
                        |app, ui| app.artist_cards(ui, &content.artists),
                        content.artists.is_empty(),
                    ),
                    Page::Playlists => self.grid_page(
                        ui,
                        "Your Playlists",
                        |app, ui| {
                            if ui.button("New playlist").clicked() {
                                app.new_playlist = Some((String::new(), None));
                            }
                            ui.add_space(8.0);
                            app.playlist_cards(ui, &content.playlists)
                        },
                        content.playlists.is_empty(),
                    ),
                    Page::Artist(_) => self.artist_page(ui, &content),
                    _ => self.track_page(ui, &page, &content),
                }
                self.content.insert(page, content);
            }
        }
    }

    fn play_button(&mut self, ui: &mut Ui, label: &str) -> bool {
        let button = egui::Button::new(RichText::new(label).strong().color(theme::on(self.accent)))
            .fill(self.accent)
            .corner_radius(18)
            .min_size(vec2(110.0, 36.0));
        ui.add(button).clicked()
    }

    fn grid_page(
        &mut self,
        ui: &mut Ui,
        title: &str,
        body: impl FnOnce(&mut Self, &mut Ui),
        is_empty: bool,
    ) {
        heading(ui, title);
        egui::ScrollArea::vertical()
            .id_salt(title)
            .auto_shrink(false)
            .show(ui, |ui| {
                if is_empty {
                    empty(ui, Icon::Album, "Nothing here yet.");
                }
                body(self, ui);
            });
    }

    fn home(&mut self, ui: &mut Ui, recent: &[Track], artists: &[Artist]) {
        heading(ui, "Home");
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if recent.is_empty() && artists.is_empty() {
                    empty(ui, Icon::Home, "Play something and it will show up here.");
                }
                let artists_first = self.settings.home_artists_first;
                for second in [false, true] {
                    if second != artists_first {
                        if self.settings.home_artists && !artists.is_empty() {
                            ui.add_space(10.0);
                            ui.label(RichText::new("Your top artists").size(17.0).strong());
                            self.artist_cards(ui, artists);
                        }
                    } else if self.settings.home_recent && !recent.is_empty() {
                        ui.add_space(10.0);
                        ui.label(RichText::new("Recently played").size(17.0).strong());
                        for (i, t) in recent.iter().enumerate() {
                            if self.track_row(ui, i + 1, t) {
                                self.play_from(None, recent, i);
                            }
                        }
                    }
                }
            });
    }

    fn artist_page(&mut self, ui: &mut Ui, c: &crate::backend::Content) {
        heading(ui, &c.title);
        ui.horizontal(|ui| {
            if let Some(context) = c.context.clone() {
                if self.play_button(ui, "Play artist") {
                    self.send(Cmd::Load {
                        context: Some(context),
                        tracks: Vec::new(),
                        start: None,
                    });
                }
            }
            if ui
                .checkbox(&mut self.settings.originals_only, "Hide deluxe and reissues")
                .changed()
            {
                self.save_settings();
                motion::page_changed(ui.ctx());
            }
        });
        let albums = if self.settings.originals_only {
            super::library::originals(&c.albums)
        } else {
            c.albums.clone()
        };
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for (i, name) in super::library::SHELVES.iter().enumerate() {
                    let shelf: Vec<Album> = albums
                        .iter()
                        .filter(|a| super::library::shelf(a) == i)
                        .cloned()
                        .collect();
                    if !shelf.is_empty() {
                        ui.add_space(8.0);
                        ui.label(RichText::new(*name).size(17.0).strong());
                        ui.push_id(*name, |ui| self.album_cards(ui, &shelf));
                    }
                }
            });
    }

    fn track_page(&mut self, ui: &mut Ui, page: &Page, c: &crate::backend::Content) {
        ui.horizontal(|ui| {
            if c.cover.is_some() {
                let (rect, _) = ui.allocate_exact_size(vec2(112.0, 112.0), Sense::hover());
                self.textures
                    .paint(ui, &self.backend, rect, c.cover.as_deref(), 256, 12.0);
            }
            ui.vertical(|ui| {
                let title = if c.title.is_empty() {
                    "Playlist"
                } else {
                    &c.title
                };
                heading(ui, title);
                if !c.subtitle.is_empty() {
                    ui.label(RichText::new(&c.subtitle).color(theme::dim()));
                }
                ui.horizontal(|ui| {
                    // a list Spotify won't show can still be played by its address
                    let playable = !c.tracks.is_empty()
                        || (matches!(page, Page::Playlist(_)) && c.context.is_some());
                    if playable && self.play_button(ui, "Play") {
                        self.play_from(c.context.clone(), &c.tracks, 0);
                    }
                    let playing = self.now.track.as_ref().map(|t| t.uri.clone());
                    if let Some(uri) = playing {
                        // long lists load in pieces, so it may be further down than loaded
                        let here = c.tracks.iter().any(|t| t.uri == uri) || c.next.is_some();
                        if here && ui.button("Jump to playing").clicked() {
                            self.filter.clear();
                            self.jump = Some(uri);
                        }
                    }
                    if matches!(page, Page::Liked | Page::Playlist(_)) && !c.tracks.is_empty() {
                        let label = if self.filter.active() {
                            "Shuffle these"
                        } else {
                            "True shuffle"
                        };
                        let tip = "Every song has the same chance, and none repeats";
                        if ui.button(label).on_hover_text(tip).clicked() {
                            if self.filter.active() {
                                let picked: Vec<Track> = self
                                    .filter
                                    .apply(&c.tracks, &self.lyric_index)
                                    .into_iter()
                                    .map(|i| c.tracks[i].clone())
                                    .collect();
                                self.backend.shuffle_all(Vec::new(), picked, self.settings.spread_artists);
                            } else {
                                self.say("Shuffling the whole list…");
                                let spread = self.settings.spread_artists;
                                self.backend
                                    .shuffle_all(vec![page.clone()], Vec::new(), spread);
                            }
                        }
                    }
                    if let Page::Playlist(id) = page {
                        let label = if self.is_pinned(id) {
                            "Unpin"
                        } else {
                            "Pin to sidebar"
                        };
                        if ui.button(label).clicked() {
                            self.toggle_pin(Pin {
                                id: id.clone(),
                                name: c.title.clone(),
                                owner: c.subtitle.clone(),
                                image: c.cover.clone(),
                            });
                        }
                    }
                });
            });
        });
        ui.add_space(6.0);
        if matches!(page, Page::Liked | Page::Playlist(_)) && !c.tracks.is_empty() {
            self.filter_bar(ui, page, c);
        }
        if c.tracks.is_empty() {
            let why = if matches!(page, Page::Playlist(_)) {
                "No songs to list. Spotify only shows them for playlists you own or \
                 collaborate on, but Play still works."
            } else {
                "No tracks to show."
            };
            empty(ui, Icon::Playlist, why);
        }
        let hide_extras = self.settings.originals_only && matches!(page, Page::Album(_));
        let filtering = self.filter.active() || self.sort != Default::default();
        let mut rows: Vec<usize> = if self.filter.active() {
            self.filter.apply(&c.tracks, &self.lyric_index)
        } else {
            (0..c.tracks.len())
                .filter(|i| !hide_extras || !super::library::is_extra_track(&c.tracks[*i].name))
                .collect()
        };
        super::library::sort(&mut rows, &c.tracks, self.sort);
        // a filter has to see the whole list, not just what's been scrolled to
        if filtering {
            if let (Some(url), false) = (&c.next, self.loading_more) {
                self.loading_more = true;
                self.backend.more(page.clone(), url.clone());
            }
        }
        let count = rows.len() + usize::from(c.next.is_some());
        let row = self.row_height();
        ui.spacing_mut().item_spacing.y = 2.0;
        let mut area = egui::ScrollArea::vertical()
            .id_salt(page)
            .auto_shrink(false);
        if let Some(uri) = self.jump.clone() {
            match rows.iter().position(|&at| c.tracks[at].uri == uri) {
                Some(i) => {
                    let above = (ui.available_height() - row) / 2.0;
                    area = area.vertical_scroll_offset((i as f32 * (row + 2.0) - above).max(0.0));
                    self.jump = None;
                }
                None => match &c.next {
                    Some(url) if !self.loading_more => {
                        self.loading_more = true;
                        self.backend.more(page.clone(), url.clone());
                    }
                    Some(_) => {}
                    None => {
                        self.jump = None;
                        self.say("The playing song isn't in this list.");
                    }
                },
            }
        }
        area.show_rows(ui, row, count, |ui, range| {
                for i in range {
                    match rows.get(i).map(|&at| (at, &c.tracks[at])) {
                        Some((at, t)) => {
                            if self.track_row(ui, i + 1, t) {
                                if filtering {
                                    let list: Vec<Track> =
                                        rows.iter().map(|&r| c.tracks[r].clone()).collect();
                                    self.play_from(None, &list, i);
                                } else {
                                    self.play_from(c.context.clone(), &c.tracks, at);
                                }
                            }
                        }
                        None => {
                            // the last row scrolling into view fetches the next batch
                            ui.spinner();
                            if let (Some(url), false) = (&c.next, self.loading_more) {
                                self.loading_more = true;
                                self.backend.more(page.clone(), url.clone());
                            }
                        }
                    }
                }
            });
    }

    fn filter_bar(&mut self, ui: &mut Ui, page: &Page, c: &crate::backend::Content) {
        ui.horizontal(|ui| {
            let hint = if self.filter.in_lyrics {
                "Type a line you remember"
            } else {
                "Filter by song, artist or album"
            };
            ui.add(
                egui::TextEdit::singleline(&mut self.filter.text)
                    .hint_text(hint)
                    .desired_width(260.0)
                    .margin(vec2(10.0, 6.0)),
            );
            if *page == Page::Liked
                && ui
                    .selectable_label(self.filter.in_lyrics, "Search lyrics")
                    .clicked()
            {
                self.filter.in_lyrics = !self.filter.in_lyrics;
            }
            let artists = self.filter.artists.len();
            let label = if artists == 0 {
                "Artists".to_string()
            } else {
                format!("Artists ({artists})")
            };
            ui.menu_button(label, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(280.0)
                    .show(ui, |ui| {
                        for name in super::library::top_artists(&c.tracks, 60) {
                            let mut on = self.filter.artists.contains(&name);
                            if ui.checkbox(&mut on, &name).changed() {
                                if on {
                                    self.filter.artists.insert(name);
                                } else {
                                    self.filter.artists.remove(&name);
                                }
                            }
                        }
                    });
            });
            let current = super::library::SORTS
                .iter()
                .find(|(s, _)| *s == self.sort)
                .map_or("", |(_, name)| *name);
            egui::ComboBox::from_id_salt("sort")
                .selected_text(format!("Sort: {current}"))
                .show_ui(ui, |ui| {
                    for (by, name) in super::library::SORTS {
                        ui.selectable_value(&mut self.sort, by, name);
                    }
                });
            if self.filter.active() && ui.button("Clear").clicked() {
                self.filter.clear();
            }
        });
        if self.filter.in_lyrics {
            let missing: Vec<Track> = c
                .tracks
                .iter()
                .filter(|t| !t.is_local && !self.lyric_index.contains_key(&t.uri))
                .cloned()
                .collect();
            ui.horizontal(|ui| {
                if let Some(left) = self.indexing {
                    ui.spinner();
                    ui.label(format!("Collecting lyrics… {left} to go"));
                } else if !missing.is_empty() {
                    if ui
                        .button(format!("Collect lyrics for {} songs", missing.len()))
                        .on_hover_text("Looked up once on lrclib.net, then searched on this PC")
                        .clicked()
                    {
                        self.indexing = Some(missing.len());
                        self.backend.index_lyrics(missing);
                    }
                } else if c.next.is_some() {
                    ui.label(
                        RichText::new("Scroll further to load more of the list.")
                            .small()
                            .color(theme::dim()),
                    );
                }
            });
        }
    }
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(26.0).strong()).truncate());
}

fn pin_of(p: &Playlist) -> Pin {
    Pin {
        id: p.id.clone(),
        name: p.name.clone(),
        owner: p.owner.display_name.clone().unwrap_or_default(),
        image: pick(&p.images, 64),
    }
}
