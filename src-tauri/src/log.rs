//! A small rotating log (NFR-6.4), safe by construction for C5.
//!
//! An event is a fixed name and numeric fields: `&'static str` keys and `f64`
//! values. There is no way to pass a runtime string, so script text,
//! pronunciations and file paths cannot reach the log whatever a caller does.
//! That is the point: "remember not to log it" is not a control.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Kept small: the log is for troubleshooting, not history.
const MAX_BYTES: u64 = 512 * 1024;

static LOG: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<PathBuf>> {
    LOG.get_or_init(|| Mutex::new(None))
}

/// Start logging into `dir/textaudible.log`. Before this, events are dropped.
pub fn init(dir: &Path) {
    if std::fs::create_dir_all(dir).is_ok()
        && let Ok(mut s) = slot().lock()
    {
        *s = Some(dir.join("textaudible.log"));
    }
}

/// Record an event. Never fails the caller: a log that cannot be written is
/// not worth an error in front of the user.
pub fn event(name: &'static str, fields: &[(&'static str, f64)]) {
    let Some(path) = slot().lock().ok().and_then(|s| s.clone()) else {
        return;
    };
    rotate_if_full(&path);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut line = format!("{secs} {name}");
    for (k, v) in fields {
        line.push_str(&format!(" {k}={v}"));
    }
    line.push('\n');
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// One previous file is kept, so the log never exceeds twice [`MAX_BYTES`].
///
/// A plain rename, not `fsx::replace_file`: this runs on every event, and
/// retrying while Windows has `log.1` held would stall each one. A rotation
/// that fails is simply tried again on the next event.
fn rotate_if_full(path: &Path) {
    if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) >= MAX_BYTES {
        let _ = std::fs::rename(path, path.with_extension("log.1"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_written_and_the_file_stays_bounded() {
        let dir = std::env::temp_dir().join(format!("ta-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        init(&dir);
        event("render_finished", &[("lines", 12.0), ("output_secs", 59.7)]);
        let body = std::fs::read_to_string(dir.join("textaudible.log")).expect("log");
        assert!(
            body.contains("render_finished lines=12 output_secs=59.7"),
            "{body}"
        );

        for _ in 0..20_000 {
            event("filler", &[("n", 1.0)]);
        }
        let main = std::fs::metadata(dir.join("textaudible.log")).map_or(0, |m| m.len());
        let old = std::fs::metadata(dir.join("textaudible.log.1")).map_or(0, |m| m.len());
        assert!(main <= MAX_BYTES + 128 && old <= MAX_BYTES + 128);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
