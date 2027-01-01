//! Search: instant matches from your own library, then Spotify, plus the recent feed.
use super::recent::{Kind, Recent};
use super::screens::empty;
use super::theme::{self, Icon};
use super::{motion, App};
use crate::api::models::*;
use crate::backend::Page;
use crate::player::Cmd;
use eframe::egui::{self, pos2, vec2, Align2, Rect, RichText, Sense, Ui, UiBuilder};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// What a pasted Spotify link or URI points at: ("track" | "album" | "artist" | "playlist", id).
pub fn parse_link(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let rest = if let Some(uri) = text.strip_prefix("spotify:") {
        uri.split_once(':')?
    } else {
        let url = text.strip_prefix("https://").unwrap_or(text);
        let mut path = url.strip_prefix("open.spotify.com/")?;
        if path.starts_with("intl-") {
            path = path.split_once('/')?.1;
        }
        path.split_once('/')?
    };
    let (kind, id) = rest;
    let id = id.split(['?', '#', '/']).next()?;
    let known = matches!(kind, "track" | "album" | "artist" | "playlist");
    (known && !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())).then_some((kind, id))
}

/// Wait this long after the last keystroke.
const DEBOUNCE: Duration = Duration::from_millis(180);

#[derive(Default)]
pub struct Search {
    pub query: String,
    typed_at: Option<Instant>,
    generation: u64,
    asked_at: Option<Instant>,
    /// Halves still on the way: (tracks, everything else).
    waiting: (bool, bool),
    pub results: SearchResults,
    /// What `results` answers.
    showing: String,
    asking: String,
    cache: Vec<(String, SearchResults)>,
    pub last_ms: Option<u128>,
}

impl Search {
    pub fn typed(&mut self) {
        self.typed_at = Some(Instant::now());
    }

    pub fn busy(&self) -> bool {
        self.waiting.0 || self.waiting.1
    }

    /// Returns the query to send once typing pauses.
    pub fn due(&mut self, ctx: &egui::Context) -> Option<(u64, String)> {
        let at = self.typed_at?;
        if at.elapsed() < DEBOUNCE {
            ctx.request_repaint_after(DEBOUNCE - at.elapsed());
            return None;
        }
        self.typed_at = None;
        self.generation += 1;
        let q = self.query.trim().to_lowercase();
        self.waiting = (false, false);
        // links are opened rather than searched for
        if parse_link(&self.query).is_some() {
            return None;
        }
        if q.is_empty() {
            self.results = Default::default();
            self.showing.clear();
            return None;
        }
        if let Some((_, hit)) = self.cache.iter().find(|(k, _)| *k == q) {
            self.results = hit.clone();
            self.showing = q;
            return None;
        }
        self.waiting = (true, true);
        self.asking = q.clone();
        self.asked_at = Some(Instant::now());
        Some((self.generation, q))
    }

    /// Takes one half of the answer. Returns false if it was for an older query.
    pub fn answer(&mut self, generation: u64, tracks: bool, r: Option<SearchResults>) -> bool {
        if generation != self.generation {
            return false;
        }
        // the first half to arrive replaces whatever the last search showed
        if self.showing != self.asking && r.is_some() {
            self.results = Default::default();
            self.showing = self.asking.clone();
        }
        let ok = r.is_some();
        if tracks {
            self.waiting.0 = false;
            if let Some(r) = r {
                self.results.tracks = r.tracks;
                self.last_ms = self.asked_at.map(|a| a.elapsed().as_millis());
            }
        } else {
            self.waiting.1 = false;
            if let Some(r) = r {
                self.results.artists = r.artists;
                self.results.albums = r.albums;
                self.results.playlists = r.playlists;
            }
        }
        if ok && !self.busy() {
            self.cache.retain(|(k, _)| *k != self.showing);
            self.cache.push((self.showing.clone(), self.results.clone()));
            if self.cache.len() > 24 {
                self.cache.remove(0);
            }
        }
        true
    }
}

fn matches(haystack: &str, words: &[&str]) -> bool {
    let h = haystack.to_lowercase();
    words.iter().all(|w| h.contains(w))
}

pub fn recent_track(t: &Track) -> Recent {
    Recent {
        kind: Kind::Track,
        id: t.uri.clone(),
        title: t.name.clone(),
        by: t.artist_line(),
        image: t.album.as_ref().and_then(|a| pick(&a.images, 64)),
    }
}

impl App {
    /// Tracks and playlists already in memory that match, for results with no wait at all.
    fn local_matches(&self, query: &str) -> (Vec<Track>, Vec<Playlist>) {
        let words: Vec<&str> = query.split_whitespace().collect();
        let mut seen = HashSet::new();
        let tracks = self
            .content
            .values()
            .flat_map(|c| c.tracks.iter())
            .chain(self.names.values())
            .filter(|t| matches(&format!("{} {}", t.name, t.artist_line()), &words))
            .filter(|t| seen.insert(t.uri.clone()))
            .take(4)
            .cloned()
            .collect();
        let playlists = self
            .sidebar
            .iter()
            .filter(|p| matches(&p.name, &words))
            .take(6)
            .cloned()
            .collect();
        (tracks, playlists)
    }

    pub(super) fn search_view(&mut self, ui: &mut Ui) {
        let edit = egui::TextEdit::singleline(&mut self.search.query)
            .hint_text("What do you want to play? You can paste a Spotify link too.")
            .desired_width(f32::INFINITY)
            .margin(vec2(40.0, 12.0))
            .font(egui::FontId::proportional(16.0));
        let response = ui.add(edit);
        theme::paint_icon(
            ui.painter(),
            pos2(response.rect.left() + 20.0, response.rect.center().y),
            12.0,
            Icon::Search,
            theme::dim(),
        );
        if self.focus_search {
            response.request_focus();
            self.focus_search = false;
        }
        if response.changed() {
            self.search.typed();
            if let Some((kind, id)) = parse_link(&self.search.query) {
                let (kind, id) = (kind.to_string(), id.to_string());
                self.search.query.clear();
                let ctx = ui.ctx().clone();
                match kind.as_str() {
                    "track" => {
                        self.say("Opening the song…");
                        self.backend.linked_track(id);
                    }
                    "album" => self.navigate(&ctx, Page::Album(id), None),
                    "artist" => self.navigate(&ctx, Page::Artist(id), None),
                    _ => self.navigate(&ctx, Page::Playlist(id), None),
                }
                return;
            }
        }
        // a thin bar sweeps under the box while Spotify is answering
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 2.0), Sense::hover());
        if self.search.busy() {
            let t = (ui.input(|i| i.time) as f32 * 0.9).fract();
            let w = line.width() * 0.28;
            let x = line.left() - w + (line.width() + w) * t;
            ui.painter().with_clip_rect(line).rect_filled(
                Rect::from_min_size(pos2(x, line.top()), vec2(w, 2.0)),
                1.0,
                self.accent,
            );
            ui.ctx().request_repaint();
        }
        let query = self.search.query.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("search")
            .auto_shrink(false)
            .show(ui, |ui| {
                if query.is_empty() {
                    self.recent_feed(ui);
                } else {
                    self.results_list(ui, &query);
                }
            });
    }

    fn results_list(&mut self, ui: &mut Ui, query: &str) {
        let (mine, my_playlists) = self.local_matches(query);
        let r = self.search.results.clone();
        let tracks: Vec<Track> = r.tracks.items.into_iter().flatten().collect();
        let artists: Vec<Artist> = r.artists.items.into_iter().flatten().collect();
        let albums: Vec<Album> = r.albums.items.into_iter().flatten().collect();
        let playlists: Vec<Playlist> = r.playlists.items.into_iter().flatten().collect();
        let nothing =
            tracks.is_empty() && artists.is_empty() && albums.is_empty() && playlists.is_empty();
        if nothing && !mine.is_empty() {
            section(ui, "From your library");
            self.tracks_section(ui, &mine);
        }
        if nothing && !my_playlists.is_empty() {
            section(ui, "Your playlists");
            self.playlist_cards(ui, &my_playlists);
        }
        if nothing && !self.search.busy() && mine.is_empty() && my_playlists.is_empty() {
            empty(ui, Icon::Search, "No matches.");
        }
        if !tracks.is_empty() {
            section(ui, "Songs");
            self.tracks_section(ui, &tracks);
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
    }

    fn tracks_section(&mut self, ui: &mut Ui, tracks: &[Track]) {
        for (i, t) in tracks.iter().enumerate() {
            if self.track_row(ui, i + 1, t) {
                self.remember(recent_track(t));
                self.play_from(None, tracks, i);
            }
        }
    }

    pub(super) fn remember(&mut self, item: Recent) {
        self.recents.add(item);
        self.recents.save();
    }

    fn recent_feed(&mut self, ui: &mut Ui) {
        if self.recents.0.is_empty() {
            empty(ui, Icon::Search, "Things you open from search show up here.");
            return;
        }
        let mut clear = false;
        ui.horizontal(|ui| {
            section(ui, "Recent searches");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Max), |ui| {
                clear = ui.button("Clear all").clicked();
            });
        });
        let items = self.recents.0.clone();
        let (mut open, mut remove) = (None, None);
        for (i, item) in items.iter().enumerate() {
            let t = motion::cascade(ui, i);
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 58.0), Sense::click());
            let over = ui.rect_contains_pointer(rect);
            let hover = motion::toggle(ui.ctx(), response.id, over, 0.08);
            let rect = rect.translate(vec2((1.0 - t) * 24.0 + hover * 4.0, 0.0));
            ui.scope(|ui| {
                ui.multiply_opacity(t);
                ui.painter()
                    .rect_filled(rect, 12.0, theme::white((hover * 20.0) as u8));
                let art = Rect::from_min_size(rect.min + vec2(6.0, 5.0), vec2(48.0, 48.0));
                let radius = if item.kind == Kind::Artist { 24.0 } else { 8.0 };
                self.textures
                    .paint(ui, &self.backend, art, item.image.as_deref(), 96, radius);
                let line = Rect::from_min_max(
                    pos2(art.right() + 12.0, rect.top() + 9.0),
                    pos2(rect.right() - 44.0, rect.center().y),
                );
                theme::text_at(ui, line, Align2::LEFT_CENTER, &item.title, 15.0, theme::text());
                let kind = match item.kind {
                    Kind::Track => "Song",
                    Kind::Album => "Album",
                    Kind::Artist => "Artist",
                    Kind::Playlist => "Playlist",
                };
                let sub = if item.by.is_empty() {
                    kind.to_string()
                } else {
                    format!("{kind} • {}", item.by)
                };
                theme::text_at(
                    ui,
                    line.translate(vec2(0.0, 21.0)),
                    Align2::LEFT_CENTER,
                    &sub,
                    12.5,
                    theme::dim(),
                );
                if over {
                    let at =
                        Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), vec2(28.0, 28.0));
                    let mut child = ui.new_child(UiBuilder::new().max_rect(at));
                    if theme::icon_button(&mut child, Icon::Close, 28.0, None, "Remove").clicked() {
                        remove = Some(i);
                    }
                }
            });
            if response.clicked() && remove.is_none() {
                open = Some(item.clone());
            }
        }
        if clear {
            self.recents.0.clear();
            self.recents.save();
        } else if let Some(i) = remove {
            self.recents.0.remove(i);
            self.recents.save();
        } else if let Some(item) = open {
            self.open_recent(ui.ctx().clone(), item);
        }
    }

    fn open_recent(&mut self, ctx: egui::Context, item: Recent) {
        let known = (item.title.clone(), item.by.clone(), item.image.clone());
        self.remember(item.clone());
        match item.kind {
            Kind::Track => self.send(Cmd::Load {
                context: None,
                tracks: vec![item.id.clone()],
                start: Some(item.id),
            }),
            Kind::Album => self.navigate(&ctx, Page::Album(item.id), None),
            Kind::Artist => self.navigate(&ctx, Page::Artist(item.id), Some(known)),
            Kind::Playlist => self.navigate(&ctx, Page::Playlist(item.id), Some(known)),
        }
    }
}

fn section(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).size(17.0).strong());
}

#[cfg(test)]
mod tests {
    use super::parse_link;

    #[test]
    fn spotify_links() {
        assert_eq!(
            parse_link(" https://open.spotify.com/track/4iV5W9uY?si=abc "),
            Some(("track", "4iV5W9uY"))
        );
        assert_eq!(
            parse_link("open.spotify.com/intl-de/album/1A2b"),
            Some(("album", "1A2b"))
        );
        assert_eq!(parse_link("spotify:playlist:37i9"), Some(("playlist", "37i9")));
        assert_eq!(parse_link("https://example.com/track/1"), None);
        assert_eq!(parse_link("track/abc"), None);
        assert_eq!(parse_link("spotify:track:../x"), None);
    }
}
