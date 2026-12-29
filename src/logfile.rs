//! Warnings, errors and crashes go to a small text file the user can send when
//! something breaks. Anything that looks like a key or token is blanked first.
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Start a fresh file past this size; one older file is kept.
const LIMIT: u64 = 512 * 1024;

struct Logger {
    file: Mutex<Option<File>>,
}

pub fn path() -> PathBuf {
    crate::config::data_dir().join("rustify.log")
}

pub fn start() {
    let path = path();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    let file = OpenOptions::new().create(true).append(true).open(&path).ok();
    let logger = Box::new(Logger {
        file: Mutex::new(file),
    });
    if log::set_boxed_logger(logger).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("crash: {info}");
        before(info);
    }));
    log::info!("Rustify {} started", crate::config::VERSION);
}

/// Long unbroken runs of token characters are replaced, as are sign-in addresses' queries.
fn redact(text: &str) -> String {
    let part = |c: char| c.is_ascii_alphanumeric() || "-_+=.~%".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.len() >= 40 {
            out.push_str("[hidden]");
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in text.chars() {
        if part(c) {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    for key in ["code=", "access_token=", "refresh_token=", "Bearer "] {
        if let Some(at) = out.find(key) {
            out.truncate(at + key.len());
            out.push_str("[hidden]");
        }
    }
    out
}

impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        // our own notes, and only warnings from everything underneath
        m.level() <= log::Level::Warn || m.target().starts_with("rustify")
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (day, secs) = (now / 86_400, now % 86_400);
        let (y, m, d) = date(day as i64);
        let line = format!(
            "{y}-{m:02}-{d:02} {:02}:{:02}:{:02}Z {} {}: {}",
            secs / 3600,
            secs / 60 % 60,
            secs % 60,
            record.level(),
            record.target(),
            redact(&record.args().to_string()),
        );
        if cfg!(debug_assertions) {
            eprintln!("{line}");
        }
        if let Ok(mut file) = self.file.lock() {
            if let Some(f) = file.as_mut() {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    fn flush(&self) {}
}

/// Calendar date for a day count since 1970-01-01.
fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_blanked() {
        let token = "BQD".repeat(30);
        assert_eq!(redact(&format!("token {token} bad")), "token [hidden] bad");
        assert_eq!(redact("GET /callback?code=abc&state=x"), "GET /callback?code=[hidden]");
        assert_eq!(redact("Authorization: Bearer abc.def"), "Authorization: Bearer [hidden]");
        assert_eq!(redact("Spotify returned 500"), "Spotify returned 500");
    }

    #[test]
    fn dates() {
        assert_eq!(date(0), (1970, 1, 1));
        assert_eq!(date(20_816), (2026, 12, 29));
    }
}
