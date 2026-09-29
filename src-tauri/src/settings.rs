//! User settings, kept in one versioned file in the app data folder.
//!
//! Loading never fails the app. A missing file is the defaults; a corrupt one
//! is set aside as `settings.json.bad` so it can be inspected, and the
//! defaults apply. Every value is clamped to what the interface can produce,
//! so a hand-edited file cannot push the engine outside its tested range.
//!
//! Holds no script text (C5). The optional remembered script lives in its own
//! file, written only when the user turns that on.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SCHEMA: u32 = 1;

/// The only lengths the interface offers (FR-4.12). `None` is the full text.
const LIMITS: [f32; 3] = [60.0, 180.0, 300.0];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub schema: u32,
    pub voice: Option<String>,
    pub speed: f32,
    pub pause_ms: u32,
    pub limit_secs: Option<f32>,
    pub single_file: bool,
    pub export_dir: Option<String>,
    pub overwrite: bool,
    pub remember_script: bool,
    /// Open on the welcome page. On by default; the page itself offers the
    /// switch.
    pub show_welcome: bool,
    /// Which legal documents were accepted, and when.
    pub accepted: Option<Acceptance>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Acceptance {
    pub version: String,
    /// Seconds since the Unix epoch. Kept numeric so no clock or locale
    /// formatting is involved in storing it.
    pub at: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            voice: None,
            speed: 1.0,
            pause_ms: 0,
            limit_secs: Some(300.0),
            single_file: true,
            export_dir: None,
            overwrite: false,
            remember_script: false,
            show_welcome: true,
            accepted: None,
        }
    }
}

impl Settings {
    /// Bring every value inside the range the interface offers.
    pub fn sanitized(mut self) -> Self {
        self.schema = SCHEMA;
        self.speed = if self.speed.is_finite() {
            // The slider steps in 0.05.
            ((self.speed.clamp(0.5, 2.0) * 20.0).round()) / 20.0
        } else {
            1.0
        };
        self.pause_ms = (self.pause_ms.min(2000) / 50) * 50;
        // An unknown length falls back to the default, never to the full
        // text, which is the longest render there is.
        self.limit_secs = self.limit_secs.map(|l| {
            LIMITS
                .iter()
                .copied()
                .find(|x| (x - l).abs() < 0.5)
                .unwrap_or(300.0)
        });
        if self.voice.as_deref().is_some_and(|v| v.trim().is_empty()) {
            self.voice = None;
        }
        if self
            .export_dir
            .as_deref()
            .is_some_and(|d| d.trim().is_empty())
        {
            self.export_dir = None;
        }
        self
    }
}

/// What loading found, so the UI can say so when a file was set aside.
#[derive(Debug, Clone, PartialEq)]
pub enum Loaded {
    Fresh(Settings),
    Existing(Settings),
    Recovered {
        settings: Settings,
        set_aside: PathBuf,
    },
}

impl Loaded {
    pub fn settings(&self) -> &Settings {
        match self {
            Self::Fresh(s) | Self::Existing(s) | Self::Recovered { settings: s, .. } => s,
        }
    }
}

pub fn load(path: &Path) -> Loaded {
    let Ok(body) = std::fs::read_to_string(path) else {
        return Loaded::Fresh(Settings::default());
    };
    match serde_json::from_str::<Settings>(&body) {
        Ok(s) => Loaded::Existing(s.sanitized()),
        Err(_) => {
            let set_aside = path.with_extension("json.bad");
            let _ = std::fs::rename(path, &set_aside);
            Loaded::Recovered {
                settings: Settings::default(),
                set_aside,
            }
        }
    }
}

/// Write via a temporary file and rename, so a crash mid-write leaves the
/// previous settings intact rather than half a file.
pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| {
        format!(
            "Settings could not be saved: the folder {} could not be created.\nDetails: {e}",
            dir.display()
        )
    })?;
    let body = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Settings could not be saved.\nDetails: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body)
        .and_then(|()| crate::fsx::replace_file(&tmp, path))
        .map_err(|e| {
            format!(
                "Settings could not be saved to {}.\nCheck there is free disk space.\nDetails: {e}",
                path.display()
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ta-settings-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("temp dir");
        d.join("settings.json")
    }

    #[test]
    fn missing_file_is_fresh_defaults() {
        let p = temp("missing");
        assert_eq!(load(&p), Loaded::Fresh(Settings::default()));
    }

    #[test]
    fn saved_settings_come_back() {
        let p = temp("roundtrip");
        let s = Settings {
            voice: Some("am_adam".into()),
            speed: 1.25,
            pause_ms: 300,
            limit_secs: Some(180.0),
            single_file: false,
            remember_script: true,
            ..Settings::default()
        };
        save(&p, &s).expect("save");
        assert_eq!(load(&p), Loaded::Existing(s));
    }

    #[test]
    fn a_corrupt_file_is_set_aside_not_fatal() {
        let p = temp("corrupt");
        std::fs::write(&p, "{ not json").expect("seed");
        match load(&p) {
            Loaded::Recovered {
                settings,
                set_aside,
            } => {
                assert_eq!(settings, Settings::default());
                assert!(set_aside.exists(), "the bad file should be kept");
                assert!(!p.exists());
            }
            other => panic!("expected recovery, got {other:?}"),
        }
    }

    #[test]
    fn values_are_clamped_to_what_the_interface_offers() {
        let s = Settings {
            speed: 9.0,
            pause_ms: 99_999,
            limit_secs: Some(42.0),
            voice: Some("  ".into()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(s.speed, 2.0);
        assert_eq!(s.pause_ms, 2000);
        assert_eq!(s.limit_secs, Some(300.0));
        assert_eq!(s.voice, None);
    }

    #[test]
    fn unknown_and_missing_fields_do_not_break_loading() {
        let p = temp("partial");
        std::fs::write(&p, r#"{"speed": 1.5, "somethingNew": true}"#).expect("seed");
        let s = load(&p).settings().clone();
        assert_eq!(s.speed, 1.5);
        assert!(s.single_file, "missing fields take their defaults");
    }
}
