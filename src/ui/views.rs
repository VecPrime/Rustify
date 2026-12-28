//! Sidebar and the main content pages.
use super::screens::{empty, loading};
use super::theme::{self, Icon};
use super::App;
use crate::api::models::{join_artists, pick, Album, Artist, Playlist, Track};
use crate::backend::Page;
use crate::player::Cmd;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Ui};

const ROW: f32 = 52.0;

impl App {
    fn nav_item(&mut self, ui: &mut Ui, icon: Icon, label: &str, page: Page) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
        let selected = self.page == page;
        let hover = ui
            .ctx()
            .animate_bool_with_time(response.id, response.hovered(), 0.15);
        let on = ui
            .ctx()
            .animate_bool_with_time(response.id.with("on"), selected, 0.2);
        ui.painter()
            .rect_filled(rect, 10.0, theme::white((hover * 16.0) as u8));
        ui.painter()
            .rect_filled(rect, 10.0, theme::alpha(self.accent, on * 0.22));
        if on > 0.0 {
            let pill = Rect::from_center_size(
                pos2(rect.left() + 3.0, rect.center().y),
                vec2(3.0, 18.0 * on),
            );
            ui.painter().rect_filled(pill, 2.0, self.accent);
        }
        let color = if selected { theme::TEXT } else { theme::DIM };
        theme::paint_icon(
            ui.painter(),
            pos2(rect.left() + 22.0 + hover * 2.0, rect.center().y),
            11.0,
            icon,
            color,
        );
        theme::text_at(
            ui,
            rect.with_min_x(rect.left() + 42.0),
            Align2::LEFT_CENTER,
            label,
            14.5,
            color,
        );
        if response.clicked() {
            let ctx = ui.ctx().clone();
            self.navigate(&ctx, page, None);
        }
    }

    pub(super) fn navigation(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(crate::config::APP_NAME).size(20.0).strong());
        ui.add_space(8.0);
        self.nav_item(ui, Icon::Home, "Home", Page::Home);
        self.nav_item(ui, Icon::Search, "Search", Page::Search);
        self.nav_item(ui, Icon::Heart(false), "Liked Songs", Page::Liked);
        self.nav_item(ui, Icon::Album, "Saved Albums", Page::Albums);
        self.nav_item(ui, Icon::Artist, "Followed Artists", Page::Artists);
        self.nav_item(ui, Icon::Playlist, "Playlists", Page::Playlists);
        self.nav_item(ui, Icon::Gear, "Settings", Page::Settings);
        ui.add_space(10.0);
        ui.label(RichText::new("YOUR PLAYLISTS").small().color(theme::DIM));
        let count = self.sidebar.len();
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show_rows(ui, 28.0, count, |ui, range| {
                for i in range {
                    let Some(p) = self.sidebar.get(i).cloned() else {
                        continue;
                    };
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                    let hover =
                        ui.ctx()
                            .animate_bool_with_time(response.id, response.hovered(), 0.15);
                    ui.painter()
                        .rect_filled(rect, 8.0, theme::white((hover * 16.0) as u8));
                    let color = if self.page == Page::Playlist(p.id.clone()) {
                        self.accent
                    } else {
                        theme::DIM
                    };
                    theme::text_at(
                        ui,
                        rect.shrink2(vec2(10.0, 0.0)),
                        Align2::LEFT_CENTER,
                        &p.name,
                        13.5,
                        color,
                    );
                    if response.clicked() {
                        self.open_playlist(ui, &p);
                    }
                }
            });
    }

    fn open_playlist(&mut self, ui: &Ui, p: &Playlist) {
        let owner = p.owner.display_name.clone().unwrap_or_default();
        let known = (p.name.clone(), owner, pick(&p.images, 200));
        let ctx = ui.ctx().clone();
        self.navigate(&ctx, Page::Playlist(p.id.clone()), Some(known));
    }

    fn play_from(&mut self, context: Option<String>, tracks: &[Track], index: usize) {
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
        self.send(Cmd::Load {
            context,
            tracks: list,
            start,
        });
    }

    /// One track line. Returns true when the user asked to play it.
    fn track_row(&mut self, ui: &mut Ui, number: usize, t: &Track) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        let hover =
            ui.ctx()
                .animate_bool_with_time(response.id, ui.rect_contains_pointer(rect), 0.12);
        ui.painter()
            .rect_filled(rect, 10.0, theme::white((hover * 18.0) as u8));
        let current = self.now.track.as_ref().is_some_and(|n| n.uri == t.uri);
        let title = if current {
            self.accent
        } else if t.is_local {
            theme::DIM
        } else {
            theme::TEXT
        };
        let mid = rect.center().y;
        let number_rect = Rect::from_min_size(rect.min, vec2(34.0, ROW));
        if hover > 0.5 && !t.is_local {
            theme::paint_icon(
                ui.painter(),
                number_rect.center(),
                10.0,
                Icon::Play,
                theme::TEXT,
            );
        } else {
            theme::text_at(
                ui,
                number_rect,
                Align2::CENTER_CENTER,
                &number.to_string(),
                12.5,
                theme::DIM,
            );
        }
        let art = Rect::from_min_size(pos2(rect.left() + 38.0, mid - 20.0), vec2(40.0, 40.0));
        let cover = t.album.as_ref().and_then(|a| pick(&a.images, 64));
        self.textures
            .paint(ui, &self.backend, art, cover.as_deref(), 96, 7.0);

        let right = rect.right() - 92.0;
        let split = art.right() + (right - art.right()) * 0.62;
        let album = t.album.as_ref().map(|a| a.name.as_str()).unwrap_or("");
        let name = Rect::from_min_max(
            pos2(art.right() + 12.0, rect.top() + 7.0),
            pos2(split - 8.0, mid + 2.0),
        );
        theme::text_at(ui, name, Align2::LEFT_CENTER, &t.name, 14.5, title);
        let by = name.translate(vec2(0.0, 20.0));
        theme::text_at(
            ui,
            by,
            Align2::LEFT_CENTER,
            &t.artist_line(),
            12.5,
            theme::DIM,
        );
        theme::text_at(
            ui,
            Rect::from_min_max(pos2(split, rect.top()), pos2(right, rect.bottom())),
            Align2::LEFT_CENTER,
            album,
            12.5,
            theme::DIM,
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
            theme::DIM,
        );

        if hover > 0.5 && !t.is_local {
            let add = Rect::from_center_size(pos2(rect.right() - 70.0, mid), vec2(28.0, 28.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(add));
            if theme::icon_button(&mut child, Icon::Plus, 28.0, None, "Add to queue").clicked() {
                self.send(Cmd::Enqueue(t.uri.clone()));
                self.say(format!("Added to queue: {}", t.name));
                return false;
            }
        }
        response.context_menu(|ui| {
            if ui.button("Add to queue").clicked() {
                self.send(Cmd::Enqueue(t.uri.clone()));
                ui.close();
            }
            if ui.button("Save to Liked Songs").clicked() {
                self.backend.set_saved(t.uri.clone(), true);
                ui.close();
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
        response.clicked() && !t.is_local
    }

    /// A wrapping grid of cover cards. Returns the clicked index.
    fn cards(
        &mut self,
        ui: &mut Ui,
        items: &[(String, String, Option<String>)],
        round: bool,
    ) -> Option<usize> {
        let avail = ui.available_width();
        let columns = ((avail + 14.0) / 164.0).floor().max(2.0) as usize;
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
                let hover = ui
                    .ctx()
                    .animate_bool_with_time(response.id, response.hovered(), 0.16);
                let lift = vec2(0.0, -4.0 * hover);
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
                theme::text_at(ui, t, Align2::LEFT_CENTER, title, 13.5, theme::TEXT);
                theme::text_at(
                    ui,
                    t.translate(vec2(0.0, 18.0)),
                    Align2::LEFT_CENTER,
                    sub,
                    12.0,
                    theme::DIM,
                );
                if response.clicked() {
                    clicked = Some(i);
                }
            }
        }
        clicked
    }

    fn album_cards(&mut self, ui: &mut Ui, albums: &[Album]) {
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
        if let Some(i) = self.cards(ui, &items, false) {
            let ctx = ui.ctx().clone();
            self.navigate(&ctx, Page::Album(albums[i].id.clone()), None);
        }
    }

    fn artist_cards(&mut self, ui: &mut Ui, artists: &[Artist]) {
        let items: Vec<_> = artists
            .iter()
            .map(|a| (a.name.clone(), "Artist".to_string(), pick(&a.images, 200)))
            .collect();
        if let Some(i) = self.cards(ui, &items, true) {
            let ctx = ui.ctx().clone();
            let known = (
                artists[i].name.clone(),
                String::new(),
                pick(&artists[i].images, 200),
            );
            self.navigate(&ctx, Page::Artist(artists[i].id.clone()), Some(known));
        }
    }

    fn playlist_cards(&mut self, ui: &mut Ui, playlists: &[Playlist]) {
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
        if let Some(i) = self.cards(ui, &items, false) {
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
                    ui.label(RichText::new(problem).color(theme::DIM));
                    let retry = ui.button("Try again").clicked();
                    self.content.insert(page, content);
                    if retry {
                        self.reload();
                    }
                    return;
                }
                let before = self.page.clone();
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
                        |app, ui| app.playlist_cards(ui, &content.playlists),
                        content.playlists.is_empty(),
                    ),
                    Page::Artist(_) => {
                        heading(ui, &content.title);
                        if let Some(context) = content.context.clone() {
                            if self.play_button(ui, "Play artist") {
                                self.send(Cmd::Load {
                                    context: Some(context),
                                    tracks: Vec::new(),
                                    start: None,
                                });
                            }
                        }
                        egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .show(ui, |ui| self.album_cards(ui, &content.albums));
                    }
                    _ => self.track_page(ui, &page, &content),
                }
                let _ = before;
                self.content.insert(page, content);
            }
        }
    }

    fn play_button(&mut self, ui: &mut Ui, label: &str) -> bool {
        let button = egui::Button::new(RichText::new(label).strong().color(Color32::BLACK))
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
                if !recent.is_empty() {
                    ui.label(RichText::new("Recently played").size(17.0).strong());
                    for (i, t) in recent.iter().enumerate() {
                        if self.track_row(ui, i + 1, t) {
                            self.play_from(None, recent, i);
                        }
                    }
                }
                if !artists.is_empty() {
                    ui.add_space(14.0);
                    ui.label(RichText::new("Your top artists").size(17.0).strong());
                    self.artist_cards(ui, artists);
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
                    ui.label(RichText::new(&c.subtitle).color(theme::DIM));
                }
                if !c.tracks.is_empty() && self.play_button(ui, "Play") {
                    self.play_from(c.context.clone(), &c.tracks, 0);
                }
            });
        });
        ui.add_space(6.0);
        if c.tracks.is_empty() {
            empty(ui, Icon::Playlist, "No tracks to show.");
        }
        let count = c.tracks.len() + usize::from(c.next.is_some());
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical()
            .id_salt(page)
            .auto_shrink(false)
            .show_rows(ui, ROW, count, |ui, range| {
                for i in range {
                    match c.tracks.get(i) {
                        Some(t) => {
                            if self.track_row(ui, i + 1, t) {
                                self.play_from(c.context.clone(), &c.tracks, i);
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

    fn search_view(&mut self, ui: &mut Ui) {
        let edit = egui::TextEdit::singleline(&mut self.query)
            .hint_text("Search tracks, artists, albums, playlists")
            .desired_width(f32::INFINITY)
            .margin(vec2(14.0, 10.0));
        let response = ui.add(edit);
        if self.focus_search {
            response.request_focus();
            self.focus_search = false;
        }
        if response.changed() {
            self.typed();
        }
        if self.searching {
            ui.spinner();
        }
        let Some(results) = self.results.take() else {
            if !self.searching {
                empty(ui, Icon::Search, "Start typing to search.");
            }
            return;
        };
        let tracks: Vec<Track> = results.tracks.items.iter().flatten().cloned().collect();
        let artists: Vec<Artist> = results.artists.items.iter().flatten().cloned().collect();
        let albums: Vec<Album> = results.albums.items.iter().flatten().cloned().collect();
        let playlists: Vec<Playlist> = results.playlists.items.iter().flatten().cloned().collect();
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                if tracks.is_empty()
                    && artists.is_empty()
                    && albums.is_empty()
                    && playlists.is_empty()
                {
                    empty(ui, Icon::Search, "No matches.");
                }
                if !tracks.is_empty() {
                    section(ui, "Tracks");
                    for (i, t) in tracks.iter().enumerate() {
                        if self.track_row(ui, i + 1, t) {
                            self.play_from(None, &tracks, i);
                        }
                    }
                }
                if !artists.is_empty() {
                    section(ui, "Artists");
                    self.artist_cards(ui, &artists);
                }
                if !albums.is_empty() {
                    section(ui, "Albums");
                    self.album_cards(ui, &albums);
                }
                if !playlists.is_empty() {
                    section(ui, "Playlists");
                    self.playlist_cards(ui, &playlists);
                }
            });
        self.results = Some(results);
    }
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(26.0).strong()).truncate());
}

fn section(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(text).size(17.0).strong());
}
