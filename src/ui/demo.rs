//! Invented data for UI screenshots (`--features demo`, choose a screen with GW_VIEW).
use super::{App, Drawer, Screen};
use crate::api::models::*;
use crate::backend::{Content, Page};
use crate::lyrics::{Line, Lyrics};
use crate::player::state::{Link, NowPlaying};

const TITLES: [&str; 12] = [
    "Paper Lanterns",
    "Northbound",
    "Slow Tide",
    "Copper Sky",
    "Afterglow Avenue",
    "Glass Garden",
    "Halfway Home",
    "Quiet Engines",
    "Saltwater Hymn",
    "Midnight Orchard",
    "Static Bloom",
    "Violet Hour",
];
const BANDS: [&str; 6] = [
    "The Harbour Lights",
    "Mira Vale",
    "Low Meridian",
    "Juniper Coast",
    "Atlas & Ivy",
    "Neon Fields",
];

fn url(i: usize) -> String {
    format!("https://demo.invalid/{}", i % 6)
}

fn track(i: usize) -> Track {
    let image = Image {
        url: url(i),
        width: 300,
    };
    Track {
        uri: format!("spotify:track:demo{i}"),
        name: TITLES[i % 12].into(),
        duration_ms: 171_000 + (i as u32 * 13_700) % 90_000,
        artists: vec![ArtistRef {
            id: "x".into(),
            name: BANDS[i % 6].into(),
        }],
        album: Some(Album {
            id: "a".into(),
            name: TITLES[(i + 5) % 12].into(),
            images: vec![image],
            ..Default::default()
        }),
        is_local: false,
    }
}

impl App {
    pub(super) fn demo(&mut self) {
        let view = std::env::var("GW_VIEW").unwrap_or_default();
        self.busy = false;
        self.signed_in = !matches!(view.as_str(), "setup" | "splash");
        self.busy = view == "splash";
        self.sidebar = (0..9)
            .map(|i| Playlist {
                id: format!("p{i}"),
                name: [
                    "Late drives",
                    "Focus",
                    "Sunday kitchen",
                    "Gym",
                    "Rainy windows",
                    "2026 favourites",
                    "Road trip",
                    "Jazz-ish",
                    "New finds",
                ][i]
                    .into(),
                ..Default::default()
            })
            .collect();
        let tracks: Vec<Track> = (0..24).map(track).collect();
        for t in &tracks {
            self.names.insert(t.uri.clone(), t.clone());
        }
        let artists = (0..6)
            .map(|i| Artist {
                id: format!("r{i}"),
                name: BANDS[i].into(),
                images: vec![Image {
                    url: url(i + 2),
                    width: 300,
                }],
                ..Default::default()
            })
            .collect();
        self.content.insert(
            Page::Home,
            Content {
                tracks: tracks[..5].to_vec(),
                artists,
                ..Default::default()
            },
        );
        self.content.insert(
            Page::Liked,
            Content {
                title: "Liked Songs".into(),
                tracks: tracks.clone(),
                ..Default::default()
            },
        );
        let t = &tracks[0];
        self.now.link = Link::Ready;
        self.now.track = Some(NowPlaying {
            uri: t.uri.clone(),
            title: t.name.clone(),
            artists: t.artist_line(),
            album: "Glass Garden".into(),
            cover: Some(url(0)),
            duration_ms: t.duration_ms,
        });
        self.now.anchor(61_000, true);
        self.now.volume = 70;
        self.now.shuffle = true;
        self.now.upcoming = (1..10).map(|i| (tracks[i].uri.clone(), i < 3)).collect();
        self.saved.insert(t.uri.clone(), true);
        self.last_uri = t.uri.clone();
        let words = [
            "Lanterns on the water",
            "drifting where they please",
            "I kept one for the morning",
            "tucked inside my sleeve",
            "",
            "Hold the light a little",
            "longer than you should",
            "every road is quiet",
            "every sign is wood",
        ];
        self.lyrics = Some((
            t.uri.clone(),
            Some(Lyrics::Synced(
                words
                    .iter()
                    .enumerate()
                    .map(|(i, w)| Line {
                        at_ms: 40_000 + i as u32 * 7000,
                        text: w.to_string(),
                    })
                    .collect(),
            )),
        ));
        if let Ok(path) = std::env::var("GW_BG") {
            self.settings.background = Some(path.into());
            self.settings.accent_mode = crate::config::AccentMode::Background;
        }
        self.settings.light = std::env::var("GW_LIGHT").is_ok();
        self.light = if self.settings.light { 1.0 } else { 0.0 };
        self.settings.pins = self
            .sidebar
            .iter()
            .take(3)
            .enumerate()
            .map(|(i, p)| crate::config::Pin {
                id: p.id.clone(),
                name: p.name.clone(),
                owner: String::new(),
                image: Some(url(i + 1)),
            })
            .collect();
        self.recents.0 = (0..5)
            .map(|i| super::search::recent_track(&tracks[i]))
            .collect();
        match view.as_str() {
            "search" => self.page = Page::Search,
            "results" => {
                self.page = Page::Search;
                self.search.query = "lantern".into();
            }
            "playback" | "sound" | "general" | "storage" | "appearance" => {
                self.page = Page::Settings;
                self.tab = match view.as_str() {
                    "playback" => super::settings::Tab::Playback,
                    "sound" => super::settings::Tab::Sound,
                    "general" => super::settings::Tab::General,
                    "storage" => super::settings::Tab::Storage,
                    _ => super::settings::Tab::Appearance,
                };
                self.settings.eq_on = true;
                self.settings.eq = [6.0, 3.0, 0.0, -2.0, 2.0, 5.0];
            }
            "artist" => {
                self.page = Page::Artist("r".into());
                let album = |i: usize, kind: &str, n: u32| Album {
                    id: format!("al{i}"),
                    name: TITLES[i].into(),
                    album_type: kind.into(),
                    total_tracks: n,
                    images: vec![Image {
                        url: url(i),
                        width: 300,
                    }],
                    ..Default::default()
                };
                self.content.insert(
                    self.page.clone(),
                    Content {
                        title: BANDS[0].into(),
                        albums: vec![
                            album(0, "album", 11),
                            album(1, "album", 10),
                            album(2, "single", 5),
                            album(3, "single", 1),
                            album(4, "single", 2),
                        ],
                        ..Default::default()
                    },
                );
            }
            "filter" => {
                self.page = Page::Liked;
                self.filter.in_lyrics = true;
                self.filter.text = "hold the light".into();
                for i in [0, 4, 7] {
                    self.lyric_index
                        .insert(format!("spotify:track:demo{i}"), "hold the light".into());
                }
            }
            "blackout" => self.blackout = true,
            "trim" => {
                self.start_trim("spotify:track:demo0", "Paper Lanterns");
            }
            "newlist" => self.new_playlist = Some(("Road trip".into(), None)),
            "mini" => self.mini = Some(Default::default()),
            "sorted" => {
                self.page = Page::Liked;
                self.sort = super::library::Sort::Title;
                self.history.push((Page::Home, None));
            }
            "keys" => {
                self.page = Page::Settings;
                self.tab = super::settings::Tab::General;
                self.settings.hotkeys = true;
            }
            "undo" => self.block_song("demo-nothing", "Paper Lanterns"),
            "nowplaying" => self.drawer = Some(Drawer::NowPlaying),
            "paused" => self.now.playing = false,
            "liked" => self.page = Page::Liked,
            "settings" => {
                self.page = Page::Settings;
                self.settings.debug_badge = true;
            }
            "queue" => {
                self.page = Page::Liked;
                self.drawer = Some(Drawer::Queue);
            }
            "lyrics" => self.drawer = Some(Drawer::Lyrics),
            "update" => {
                self.update = Some(crate::update::Update::sample());
            }
            _ => {}
        }
        if view == "setup" {
            self.client_input.clear();
        }
        self.screen = Screen::Splash;
    }
}
