//! Filtering inside long lists, lyric search, and cleaner discographies.
use crate::api::models::{Album, Track};
use crate::config::data_dir;
use crate::lyrics::normalise;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Default)]
pub struct Filter {
    pub text: String,
    pub artists: BTreeSet<String>,
    pub in_lyrics: bool,
}

impl Filter {
    pub fn active(&self) -> bool {
        !self.text.trim().is_empty() || !self.artists.is_empty()
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.artists.clear();
    }

    /// Positions in `tracks` that pass.
    pub fn apply(&self, tracks: &[Track], lyrics: &HashMap<String, String>) -> Vec<usize> {
        let needle = if self.in_lyrics {
            normalise(&self.text)
        } else {
            self.text.trim().to_lowercase()
        };
        tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                self.artists.is_empty() || t.artists.iter().any(|a| self.artists.contains(&a.name))
            })
            .filter(|(_, t)| {
                if needle.is_empty() {
                    true
                } else if self.in_lyrics {
                    lyrics.get(&t.uri).is_some_and(|l| l.contains(&needle))
                } else {
                    let album = t.album.as_ref().map_or("", |a| a.name.as_str());
                    format!("{} {} {album}", t.name, t.artist_line())
                        .to_lowercase()
                        .contains(&needle)
                }
            })
            .map(|(i, _)| i)
            .collect()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Sort {
    #[default]
    Listed,
    Title,
    Artist,
    Album,
    Length,
}

pub const SORTS: [(Sort, &str); 5] = [
    (Sort::Listed, "As listed"),
    (Sort::Title, "Title"),
    (Sort::Artist, "Artist"),
    (Sort::Album, "Album"),
    (Sort::Length, "Length"),
];

/// Reorders row positions; equal keys keep their listed order.
pub fn sort(rows: &mut [usize], tracks: &[Track], by: Sort) {
    match by {
        Sort::Listed => {}
        Sort::Title => rows.sort_by_cached_key(|&i| tracks[i].name.to_lowercase()),
        Sort::Artist => rows.sort_by_cached_key(|&i| tracks[i].artist_line().to_lowercase()),
        Sort::Album => rows.sort_by_cached_key(|&i| {
            tracks[i]
                .album
                .as_ref()
                .map_or(String::new(), |a| a.name.to_lowercase())
        }),
        Sort::Length => rows.sort_by_key(|&i| tracks[i].duration_ms),
    }
}

/// The artists that appear most in a list.
pub fn top_artists(tracks: &[Track], limit: usize) -> Vec<String> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for a in tracks.iter().flat_map(|t| &t.artists) {
        if !a.name.is_empty() {
            *count.entry(&a.name).or_default() += 1;
        }
    }
    let mut all: Vec<_> = count.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    all.into_iter().take(limit).map(|(n, _)| n.into()).collect()
}

const EXTRAS: [&str; 7] = [
    "deluxe",
    "expanded",
    "anniversary",
    "remaster",
    "bonus",
    "special edition",
    "collector",
];

/// "Name (Deluxe Edition)" → "name".
fn plain_name(name: &str) -> String {
    let lower = name.to_lowercase();
    let cut = lower
        .find(['(', '['])
        .into_iter()
        .chain(lower.find(" - "))
        .min()
        .unwrap_or(lower.len());
    lower[..cut].trim().to_string()
}

fn is_reissue(name: &str) -> bool {
    let lower = name.to_lowercase();
    EXTRAS.iter().any(|w| lower.contains(w))
}

/// Drops deluxe and reissued copies of anything that also has a plain release.
pub fn originals(albums: &[Album]) -> Vec<Album> {
    let plain: BTreeSet<String> = albums
        .iter()
        .filter(|a| !is_reissue(&a.name))
        .map(|a| plain_name(&a.name))
        .collect();
    let mut seen = BTreeSet::new();
    albums
        .iter()
        .filter(|a| !is_reissue(&a.name) || !plain.contains(&plain_name(&a.name)))
        .filter(|a| seen.insert((a.name.to_lowercase(), a.album_type.clone())))
        .cloned()
        .collect()
}

/// Demos, bonus tracks and commentary.
pub fn is_extra_track(name: &str) -> bool {
    let lower = name.to_lowercase();
    ["- demo", "(demo", "bonus track", "commentary", "[demo"]
        .iter()
        .any(|w| lower.contains(w))
}

/// Which shelf a release belongs on. Spotify files EPs under singles.
pub fn shelf(a: &Album) -> usize {
    match a.album_type.as_str() {
        "single" if a.total_tracks >= 4 => 1,
        "single" => 2,
        "compilation" => 3,
        _ => 0,
    }
}

pub const SHELVES: [&str; 4] = ["Albums", "EPs", "Singles", "Compilations"];

pub fn load_lyrics() -> HashMap<String, String> {
    std::fs::read_to_string(data_dir().join("lyrics-index.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_lyrics(index: &HashMap<String, String>) {
    if let Ok(json) = serde_json::to_string(index) {
        let _ = std::fs::write(data_dir().join("lyrics-index.json"), json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::models::ArtistRef;

    fn album(name: &str, kind: &str, tracks: u32) -> Album {
        Album {
            name: name.into(),
            album_type: kind.into(),
            total_tracks: tracks,
            ..Default::default()
        }
    }

    #[test]
    fn hides_deluxe_only_when_the_original_exists() {
        let list = [
            album("Night", "album", 10),
            album("Night (Deluxe Edition)", "album", 16),
            album("Dawn - Remastered", "album", 9),
        ];
        let names: Vec<_> = originals(&list).into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["Night", "Dawn - Remastered"]);
        assert_eq!(shelf(&album("x", "single", 5)), 1);
        assert_eq!(shelf(&album("x", "single", 1)), 2);
    }

    #[test]
    fn sorts_rows_by_length_and_title() {
        let track = |name: &str, ms: u32| Track {
            name: name.into(),
            duration_ms: ms,
            ..Default::default()
        };
        let tracks = [track("b", 3), track("C", 1), track("a", 2)];
        let mut rows = vec![0, 1, 2];
        sort(&mut rows, &tracks, Sort::Title);
        assert_eq!(rows, [2, 0, 1]);
        sort(&mut rows, &tracks, Sort::Length);
        assert_eq!(rows, [1, 2, 0]);
    }

    #[test]
    fn filters_by_artist_and_lyric() {
        let track = |uri: &str, by: &str| Track {
            uri: uri.into(),
            name: uri.into(),
            artists: vec![ArtistRef {
                id: String::new(),
                name: by.into(),
            }],
            ..Default::default()
        };
        let tracks = [track("a", "One"), track("b", "Two"), track("c", "One")];
        let mut f = Filter::default();
        f.artists.insert("One".into());
        assert_eq!(f.apply(&tracks, &HashMap::new()), [0, 2]);
        f.in_lyrics = true;
        f.text = "Hold the light!".into();
        let lyrics = HashMap::from([("c".to_string(), "so hold the light tonight".to_string())]);
        assert_eq!(f.apply(&tracks, &lyrics), [2]);
        assert_eq!(top_artists(&tracks, 1), ["One"]);
    }
}
