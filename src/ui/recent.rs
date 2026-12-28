//! The "recent searches" feed: things opened or played from search.
use crate::config::data_dir;
use serde::{Deserialize, Serialize};

const LIMIT: usize = 20;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum Kind {
    Track,
    Album,
    Artist,
    Playlist,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recent {
    pub kind: Kind,
    pub id: String,
    pub title: String,
    pub by: String,
    pub image: Option<String>,
}

#[derive(Default)]
pub struct Recents(pub Vec<Recent>);

impl Recents {
    pub fn load() -> Self {
        Self(
            std::fs::read_to_string(data_dir().join("recents.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
        )
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string(&self.0) {
            let _ = std::fs::write(data_dir().join("recents.json"), json);
        }
    }

    /// Newest first, without duplicates.
    pub fn add(&mut self, item: Recent) {
        self.0.retain(|r| r.id != item.id || r.kind != item.kind);
        self.0.insert(0, item);
        self.0.truncate(LIMIT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_duplicates() {
        let item = |id: usize| Recent {
            kind: Kind::Track,
            id: id.to_string(),
            title: String::new(),
            by: String::new(),
            image: None,
        };
        let mut r = Recents::default();
        for i in 0..30 {
            r.add(item(i));
        }
        r.add(item(20));
        assert_eq!(r.0.len(), LIMIT);
        assert_eq!(r.0[0].id, "20");
        assert_eq!(r.0.iter().filter(|x| x.id == "20").count(), 1);
    }
}
