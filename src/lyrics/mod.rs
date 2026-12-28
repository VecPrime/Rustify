//! Time-synced lyrics from LRCLIB.
use anyhow::Result;
use serde::Deserialize;

const BASE: &str = "https://lrclib.net/api";

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub at_ms: u32,
    pub text: String,
}

#[derive(Debug, Clone)]
pub enum Lyrics {
    Synced(Vec<Line>),
    Plain(Vec<String>),
    Instrumental,
    None,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    duration: f64,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

impl Record {
    fn into_lyrics(self) -> Lyrics {
        if self.instrumental {
            return Lyrics::Instrumental;
        }
        if let Some(lines) = self.synced_lyrics.as_deref().map(parse_lrc) {
            if !lines.is_empty() {
                return Lyrics::Synced(lines);
            }
        }
        match self.plain_lyrics {
            Some(p) if !p.trim().is_empty() => {
                Lyrics::Plain(p.lines().map(str::to_string).collect())
            }
            _ => Lyrics::None,
        }
    }
}

impl Lyrics {
    /// Words only, lowercased, for searching.
    pub fn searchable(&self) -> String {
        let lines: Vec<&str> = match self {
            Lyrics::Synced(l) => l.iter().map(|l| l.text.as_str()).collect(),
            Lyrics::Plain(l) => l.iter().map(String::as_str).collect(),
            _ => Vec::new(),
        };
        normalise(&lines.join(" "))
    }
}

/// Lowercase with punctuation and extra spaces removed.
pub fn normalise(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn parse_lrc(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(inner) = rest.strip_prefix('[') {
            let Some((tag, after)) = inner.split_once(']') else {
                break;
            };
            if let Some(ms) = parse_stamp(tag) {
                stamps.push(ms);
            }
            rest = after;
        }
        for at_ms in stamps {
            lines.push(Line {
                at_ms,
                text: rest.trim().to_string(),
            });
        }
    }
    lines.sort_by_key(|l| l.at_ms);
    lines
}

fn parse_stamp(tag: &str) -> Option<u32> {
    let (min, sec) = tag.split_once(':')?;
    let min: u32 = min.parse().ok()?;
    let sec: f64 = sec.parse().ok()?;
    if !(0.0..60.0).contains(&sec) || min > 999 {
        return None;
    }
    Some(min * 60_000 + (sec * 1000.0).round() as u32)
}

/// Index of the line being sung at `position_ms`.
pub fn active_line(lines: &[Line], position_ms: u32) -> Option<usize> {
    lines
        .partition_point(|l| l.at_ms <= position_ms)
        .checked_sub(1)
}

pub async fn fetch(
    http: &reqwest::Client,
    title: &str,
    artists: &str,
    album: &str,
    duration_ms: u32,
) -> Result<Lyrics> {
    let artist = artists.split(", ").next().unwrap_or(artists);
    let duration = (duration_ms / 1000).to_string();
    let exact = http
        .get(format!("{BASE}/get"))
        .query(&[
            ("track_name", title),
            ("artist_name", artist),
            ("album_name", album),
            ("duration", duration.as_str()),
        ])
        .send()
        .await?;
    if exact.status().is_success() {
        return Ok(exact.json::<Record>().await?.into_lyrics());
    }
    let found: Vec<Record> = http
        .get(format!("{BASE}/search"))
        .query(&[("track_name", title), ("artist_name", artist)])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let want = duration_ms as f64 / 1000.0;
    Ok(found
        .into_iter()
        .filter(|r| (r.duration - want).abs() <= 3.0)
        .max_by_key(|r| r.synced_lyrics.is_some())
        .map(Record::into_lyrics)
        .unwrap_or(Lyrics::None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_tracks_active_line() {
        let l = parse_lrc("[ar:x]\n[00:10.50]two\n[00:01.00][00:20.00]one\nnoise");
        assert_eq!(
            l.iter().map(|l| l.at_ms).collect::<Vec<_>>(),
            [1000, 10500, 20000]
        );
        assert_eq!(active_line(&l, 0), None);
        assert_eq!(active_line(&l, 10500), Some(1));
        assert_eq!(active_line(&l, 99999), Some(2));
    }
}
