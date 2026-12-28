//! Only the fields the app shows, all tolerant of Spotify removing things.
use serde::{Deserialize, Deserializer};

fn null_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(
    d: D,
) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Image {
    pub url: String,
    #[serde(deserialize_with = "null_default")]
    pub width: u32,
}

/// Smallest image at least `min` wide, else the largest.
pub fn pick(images: &[Image], min: u32) -> Option<String> {
    images
        .iter()
        .filter(|i| i.width >= min)
        .min_by_key(|i| i.width)
        .or_else(|| images.iter().max_by_key(|i| i.width))
        .map(|i| i.url.clone())
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ArtistRef {
    #[serde(deserialize_with = "null_default")]
    pub id: String,
    #[serde(deserialize_with = "null_default")]
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Album {
    #[serde(deserialize_with = "null_default")]
    pub id: String,
    #[serde(deserialize_with = "null_default")]
    pub uri: String,
    pub name: String,
    #[serde(deserialize_with = "null_default")]
    pub images: Vec<Image>,
    pub artists: Vec<ArtistRef>,
    pub release_date: Option<String>,
    #[serde(deserialize_with = "null_default")]
    pub album_type: String,
    pub total_tracks: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Track {
    #[serde(deserialize_with = "null_default")]
    pub uri: String,
    pub name: String,
    pub duration_ms: u32,
    pub artists: Vec<ArtistRef>,
    pub album: Option<Album>,
    pub is_local: bool,
}

impl Track {
    pub fn artist_line(&self) -> String {
        join_artists(&self.artists)
    }
}

pub fn join_artists(artists: &[ArtistRef]) -> String {
    artists
        .iter()
        .map(|a| a.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Artist {
    #[serde(deserialize_with = "null_default")]
    pub id: String,
    #[serde(deserialize_with = "null_default")]
    pub uri: String,
    pub name: String,
    #[serde(deserialize_with = "null_default")]
    pub images: Vec<Image>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Owner {
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Playlist {
    pub id: String,
    pub uri: String,
    pub name: String,
    #[serde(deserialize_with = "null_default")]
    pub images: Vec<Image>,
    pub owner: Owner,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, bound(deserialize = "T: Deserialize<'de>"))]
pub struct Page<T> {
    /// Spotify returns `null` entries for unavailable items.
    pub items: Vec<Option<T>>,
    pub next: Option<String>,
    pub total: u32,
}

impl<T> Default for Page<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next: None,
            total: 0,
        }
    }
}

impl<T> Page<T> {
    pub fn list(self) -> Vec<T> {
        self.items.into_iter().flatten().collect()
    }
}

#[derive(Debug, Deserialize)]
pub struct SavedTrack {
    pub track: Option<Track>,
}

#[derive(Debug, Deserialize)]
pub struct SavedAlbum {
    pub album: Option<Album>,
}

/// Playlist entries are `item` since February 2026 (`track` before).
#[derive(Debug, Deserialize)]
pub struct PlaylistEntry {
    #[serde(alias = "track")]
    pub item: Option<Track>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SearchResults {
    pub tracks: Page<Track>,
    pub artists: Page<Artist>,
    pub albums: Page<Album>,
    pub playlists: Page<Playlist>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerates_nulls_and_new_item_field() {
        let p: Page<PlaylistEntry> = serde_json::from_str(
            r#"{"items":[null,{"item":{"uri":"spotify:track:a","name":"A","album":{"images":null,"name":"x"}}}],"next":null,"total":2}"#,
        )
        .unwrap();
        let list = p.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].item.as_ref().unwrap().uri, "spotify:track:a");
    }

    #[test]
    fn picks_image_size() {
        let images = [640, 300, 64].map(|w| Image {
            url: w.to_string(),
            width: w,
        });
        assert_eq!(pick(&images, 200).as_deref(), Some("300"));
        assert_eq!(pick(&images, 1000).as_deref(), Some("640"));
    }
}
