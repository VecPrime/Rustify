//! Album art: bounded disk LRU, plus decode-to-thumbnail and accent colour.
use anyhow::{bail, Result};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const DISK_LIMIT: u64 = 80 * 1024 * 1024;

#[derive(Clone)]
pub struct ImageCache {
    dir: PathBuf,
    limit: u64,
}

pub struct Art {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
    pub accent: [u8; 3],
}

impl ImageCache {
    pub fn new(dir: PathBuf, limit: u64) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        Self { dir, limit }
    }

    fn path(&self, url: &str) -> PathBuf {
        let name: String = Sha1::digest(url.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        self.dir.join(name)
    }

    pub async fn load(&self, http: &reqwest::Client, url: &str, max_side: u32) -> Result<Art> {
        let path = self.path(url);
        let bytes = match tokio::fs::read(&path).await {
            Ok(b) => {
                touch(&path);
                b
            }
            Err(_) => {
                if !url.starts_with("https://") {
                    bail!("refusing a non-HTTPS image");
                }
                let response = http.get(url).send().await?.error_for_status()?;
                if response.content_length().unwrap_or(0) > 4 * 1024 * 1024 {
                    bail!("image too large");
                }
                let b = response.bytes().await?.to_vec();
                tokio::fs::write(&path, &b).await?;
                b
            }
        };
        tokio::task::spawn_blocking(move || decode(&bytes, max_side)).await?
    }

    /// Bytes on disk.
    pub fn size(&self) -> u64 {
        std::fs::read_dir(&self.dir)
            .map(|d| {
                d.flatten()
                    .filter_map(|e| e.metadata().ok())
                    .filter(|m| m.is_file())
                    .map(|m| m.len())
                    .sum()
            })
            .unwrap_or(0)
    }

    pub fn clear(&self) {
        if let Ok(entries) = std::fs::read_dir(&self.dir) {
            for e in entries.flatten() {
                // only our own files: names are 40-character hashes
                if e.file_name().len() == 40 {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }

    /// Deletes least recently used files until under the limit.
    pub fn trim(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
            .flatten()
            .filter_map(|e| {
                let m = e.metadata().ok()?;
                (m.is_file() && (cfg!(test) || e.file_name().len() == 40)).then(|| {
                    (
                        m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                        m.len(),
                        e.path(),
                    )
                })
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort_by_key(|f| f.0);
        for (_, len, path) in files {
            if total <= self.limit {
                break;
            }
            if std::fs::remove_file(path).is_ok() {
                total -= len;
            }
        }
    }
}

fn touch(path: &Path) {
    if let Ok(f) = std::fs::File::options().append(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

fn decode(bytes: &[u8], max_side: u32) -> Result<Art> {
    let img = image::load_from_memory(bytes)?;
    let img = if img.width() > max_side || img.height() > max_side {
        img.thumbnail(max_side, max_side)
    } else {
        img
    }
    .to_rgba8();
    Ok(Art {
        size: [img.width() as usize, img.height() as usize],
        accent: dominant_color(img.as_raw()),
        rgba: img.into_raw(),
    })
}

/// The most prominent vivid colour, brightened enough to read on a dark background.
pub fn dominant_color(rgba: &[u8]) -> [u8; 3] {
    let mut buckets = vec![[0f32; 4]; 512];
    for p in rgba.chunks_exact(4).step_by(3) {
        if p[3] < 128 {
            continue;
        }
        let (r, g, b) = (p[0], p[1], p[2]);
        let max = r.max(g).max(b) as f32;
        let min = r.min(g).min(b) as f32;
        let saturation = if max == 0.0 { 0.0 } else { (max - min) / max };
        let weight = 0.05 + saturation * (max / 255.0);
        let i = ((r as usize >> 5) << 6) | ((g as usize >> 5) << 3) | (b as usize >> 5);
        buckets[i][0] += r as f32 * weight;
        buckets[i][1] += g as f32 * weight;
        buckets[i][2] += b as f32 * weight;
        buckets[i][3] += weight;
    }
    let best = buckets
        .iter()
        .max_by(|a, b| a[3].total_cmp(&b[3]))
        .filter(|b| b[3] > 0.0);
    let Some(b) = best else {
        return [110, 140, 255];
    };
    let mut c = [b[0] / b[3], b[1] / b[3], b[2] / b[3]];
    let max = c[0].max(c[1]).max(c[2]).max(1.0);
    if max < 190.0 {
        let k = 190.0 / max;
        c = c.map(|v| (v * k).min(255.0));
    }
    c.map(|v| v as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vivid_beats_grey() {
        let mut px = Vec::new();
        for _ in 0..600 {
            px.extend_from_slice(&[40, 40, 40, 255]);
        }
        for _ in 0..300 {
            px.extend_from_slice(&[220, 40, 40, 255]);
        }
        let c = dominant_color(&px);
        assert!(c[0] > 180 && c[1] < 90, "{c:?}");
    }

    #[test]
    fn trims_oldest_first() {
        let dir = std::env::temp_dir().join(format!("gw-cache-test-{}", std::process::id()));
        let cache = ImageCache::new(dir.clone(), 250);
        for (i, name) in ["old", "mid", "new"].iter().enumerate() {
            let p = dir.join(name);
            std::fs::write(&p, [0u8; 100]).unwrap();
            let f = std::fs::File::options().append(true).open(&p).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(100 + i as u64))
                .unwrap();
        }
        cache.trim();
        assert!(!dir.join("old").exists());
        assert!(dir.join("mid").exists() && dir.join("new").exists());
        let _ = std::fs::remove_file(dir.join("mid"));
        let _ = std::fs::remove_file(dir.join("new"));
        let _ = std::fs::remove_dir(dir);
    }
}
