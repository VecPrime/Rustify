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
        match view.as_str() {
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
