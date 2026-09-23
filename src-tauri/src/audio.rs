//! WAV writing and export-path validation.
//!
//! Kokoro emits mono f32 at 24 kHz. We write 16-bit PCM because that is what
//! creators' editing tools expect.
//!
//! Path handling here is a security boundary, not a convenience: NFR-3.4
//! requires that the application writes only inside the folder the user chose,
//! and C5 requires that user text never reaches disk except in files the user
//! asked for.

use crate::engine::{Audio, SAMPLE_RATE};
use crate::error::AudioError;
use std::path::{Component, Path, PathBuf};

/// Characters that are illegal in filenames on Windows, plus separators and
/// control characters. Applied on every platform so a script written on Linux
/// still exports cleanly on Windows (NFR-4.1).
const ILLEGAL: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// Reserved device names on Windows. `CON.wav` is still the console.
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Turn a line of script into a safe filename stem.
///
/// Deliberately NOT derived from the user's text beyond a short slug: the full
/// line is their content, and a filename is a place it would otherwise leak
/// (C5). Callers pair this with a line number for uniqueness.
pub fn safe_stem(input: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_control() || ILLEGAL.contains(&ch) {
            continue;
        }
        out.push(if ch.is_whitespace() { '-' } else { ch });
    }

    // Collapse runs of dashes, and strip leading/trailing dots and spaces,
    // which Windows silently trims and which make hidden files on Unix.
    let mut collapsed = String::new();
    let mut last_dash = false;
    for ch in out.chars() {
        let is_dash = ch == '-';
        if !(is_dash && last_dash) {
            collapsed.push(ch);
        }
        last_dash = is_dash;
    }
    let trimmed = collapsed.trim_matches(|c: char| c == '.' || c == '-' || c.is_whitespace());

    let mut stem: String = trimmed.chars().take(48).collect();
    // Truncation can reintroduce a trailing dash.
    let stem_trimmed = stem.trim_end_matches('-').to_string();
    stem = stem_trimmed;

    if stem.is_empty() {
        return fallback.to_string();
    }
    // A reserved name is reserved with any extension.
    let upper = stem.to_ascii_uppercase();
    if RESERVED.contains(&upper.as_str()) {
        return format!("{stem}-file");
    }
    stem
}

/// Deterministic, collision-safe name for one rendered line (FR-4.5).
pub fn line_filename(index: usize, text: &str) -> String {
    format!("{:04}-{}.wav", index + 1, safe_stem(text, "line"))
}

/// Name for a whole script written as one file (FR-4.14), taken from its first
/// spoken line like per-line names are, so it is recognisable in a folder.
pub fn script_filename(first_line: &str) -> String {
    format!("{}.wav", safe_stem(first_line, "script"))
}

/// Resolve `name` inside `export_dir`, refusing anything that escapes it.
///
/// Guards NFR-3.4. Rejects absolute paths, parent traversal, and separators
/// embedded in the name, without requiring the target file to exist.
pub fn resolve_export_path(export_dir: &Path, name: &str) -> Result<PathBuf, AudioError> {
    if !export_dir.is_dir() {
        return Err(AudioError::ExportDirMissing {
            path: export_dir.to_path_buf(),
        });
    }

    let candidate = Path::new(name);
    let escapes = candidate.is_absolute()
        || candidate.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
        || name.contains('/')
        || name.contains('\\');

    if escapes {
        return Err(AudioError::PathEscapesExportDir {
            path: candidate.to_path_buf(),
        });
    }

    let joined = export_dir.join(candidate);

    // Belt and braces: if the directory resolves (symlinks included), the final
    // path must still sit beneath it.
    if let Ok(real_dir) = export_dir.canonicalize() {
        let parent = joined.parent().unwrap_or(&joined);
        if let Ok(real_parent) = parent.canonicalize()
            && !real_parent.starts_with(&real_dir)
        {
            return Err(AudioError::PathEscapesExportDir { path: joined });
        }
    }

    Ok(joined)
}

/// Encode to an in-memory WAV, for preview playback in the webview.
///
/// Preview is ephemeral by design (FR-4.2): the user gets no file to manage,
/// and their text never reaches disk in a file they did not ask for (C5).
pub fn encode_wav(audio: &Audio) -> Result<Vec<u8>, AudioError> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut cursor = std::io::Cursor::new(Vec::<u8>::new());
    {
        let mut writer =
            hound::WavWriter::new(&mut cursor, spec).map_err(|e| AudioError::WriteFailed {
                path: PathBuf::from("<memory>"),
                source_message: e.to_string(),
            })?;
        for &s in &audio.samples {
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            writer
                .write_sample(v)
                .map_err(|e| AudioError::WriteFailed {
                    path: PathBuf::from("<memory>"),
                    source_message: e.to_string(),
                })?;
        }
        writer.finalize().map_err(|e| AudioError::WriteFailed {
            path: PathBuf::from("<memory>"),
            source_message: e.to_string(),
        })?;
    }
    Ok(cursor.into_inner())
}

/// A WAV file written a piece at a time, so a long render never holds its
/// whole output in memory: 30 minutes is about 170 MB as f32.
pub struct WavSink {
    path: PathBuf,
    writer: hound::WavWriter<std::io::BufWriter<std::fs::File>>,
    samples: u64,
}

impl WavSink {
    pub fn create(path: &Path, overwrite: bool) -> Result<Self, AudioError> {
        if path.exists() && !overwrite {
            return Err(AudioError::WouldOverwrite {
                path: path.to_path_buf(),
            });
        }
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: SAMPLE_RATE,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let writer = hound::WavWriter::create(path, spec).map_err(|e| AudioError::WriteFailed {
            path: path.to_path_buf(),
            source_message: e.to_string(),
        })?;
        Ok(Self {
            path: path.to_path_buf(),
            writer,
            samples: 0,
        })
    }

    pub fn append(&mut self, samples: &[f32]) -> Result<(), AudioError> {
        for &s in samples {
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            self.writer
                .write_sample(v)
                .map_err(|e| AudioError::WriteFailed {
                    path: self.path.clone(),
                    source_message: e.to_string(),
                })?;
        }
        self.samples += samples.len() as u64;
        Ok(())
    }

    pub fn samples(&self) -> u64 {
        self.samples
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Close the file. A file that received no audio is removed rather than
    /// left as a valid WAV holding nothing (FR-2.6).
    pub fn finish(self) -> Result<Option<PathBuf>, AudioError> {
        let (path, empty) = (self.path.clone(), self.samples == 0);
        self.writer
            .finalize()
            .map_err(|e| AudioError::WriteFailed {
                path: path.clone(),
                source_message: e.to_string(),
            })?;
        if empty {
            let _ = std::fs::remove_file(&path);
            return Ok(None);
        }
        Ok(Some(path))
    }
}

/// Write mono 16-bit PCM. Refuses to clobber an existing file unless told to
/// (FR-4.8).
pub fn write_wav(path: &Path, audio: &Audio, overwrite: bool) -> Result<(), AudioError> {
    if path.exists() && !overwrite {
        return Err(AudioError::WouldOverwrite {
            path: path.to_path_buf(),
        });
    }

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut writer = hound::WavWriter::create(path, spec).map_err(|e| AudioError::WriteFailed {
        path: path.to_path_buf(),
        source_message: e.to_string(),
    })?;

    for &s in &audio.samples {
        // Clamp before scaling: Kokoro can overshoot [-1, 1] slightly, and
        // wrapping instead of clipping turns a loud peak into a loud click.
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        writer
            .write_sample(v)
            .map_err(|e| AudioError::WriteFailed {
                path: path.to_path_buf(),
                source_message: e.to_string(),
            })?;
    }

    writer.finalize().map_err(|e| AudioError::WriteFailed {
        path: path.to_path_buf(),
        source_message: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stem_strips_illegal_characters() {
        assert_eq!(safe_stem("hello/world", "x"), "helloworld");
        assert_eq!(safe_stem("a<b>c:d\"e|f?g*h", "x"), "abcdefgh");
        assert_eq!(safe_stem("tabs\tand\nnewlines", "x"), "tabsandnewlines");
    }

    #[test]
    fn stem_collapses_and_trims() {
        assert_eq!(safe_stem("hello   world", "x"), "hello-world");
        assert_eq!(
            safe_stem("  ...leading and trailing...  ", "x"),
            "leading-and-trailing"
        );
    }

    #[test]
    fn stem_falls_back_when_nothing_usable_remains() {
        assert_eq!(safe_stem("", "line"), "line");
        assert_eq!(safe_stem("///", "line"), "line");
        assert_eq!(safe_stem("...", "line"), "line");
    }

    #[test]
    fn stem_avoids_windows_reserved_names() {
        assert_eq!(safe_stem("CON", "x"), "CON-file");
        assert_eq!(safe_stem("nul", "x"), "nul-file");
    }

    #[test]
    fn stem_is_length_capped_without_trailing_dash() {
        let s = safe_stem(&"word ".repeat(40), "x");
        assert!(s.len() <= 48, "got {} chars", s.len());
        assert!(!s.ends_with('-'));
    }

    #[test]
    fn filenames_are_ordered_and_unique() {
        assert_eq!(line_filename(0, "First line"), "0001-First-line.wav");
        assert_eq!(line_filename(41, "Another"), "0042-Another.wav");
        // Identical text on different lines must not collide.
        assert_ne!(line_filename(0, "same"), line_filename(1, "same"));
    }

    #[test]
    fn export_path_rejects_traversal() {
        let dir = std::env::temp_dir();
        for hostile in [
            "../escape.wav",
            "../../etc/passwd",
            "sub/dir.wav",
            "a\\b.wav",
        ] {
            assert!(
                resolve_export_path(&dir, hostile).is_err(),
                "must reject {hostile:?}"
            );
        }
    }

    #[test]
    fn export_path_rejects_absolute() {
        let dir = std::env::temp_dir();
        assert!(resolve_export_path(&dir, "/etc/passwd").is_err());
    }

    #[test]
    fn export_path_accepts_a_plain_name() {
        let dir = std::env::temp_dir();
        let p = resolve_export_path(&dir, "0001-line.wav").expect("plain name must be allowed");
        assert!(p.starts_with(&dir));
    }

    #[test]
    fn missing_export_dir_is_reported() {
        let missing = Path::new("/nonexistent-dir-for-tests");
        assert!(matches!(
            resolve_export_path(missing, "a.wav"),
            Err(AudioError::ExportDirMissing { .. })
        ));
    }

    #[test]
    fn wav_roundtrips_and_refuses_to_clobber() {
        let dir = std::env::temp_dir().join(format!("ta-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("t.wav");

        let audio = Audio {
            samples: (0..2400).map(|i| (i as f32 * 0.1).sin() * 0.5).collect(),
        };
        write_wav(&path, &audio, false).expect("first write");

        let reader = hound::WavReader::open(&path).expect("readable wav");
        assert_eq!(reader.spec().sample_rate, SAMPLE_RATE);
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.len() as usize, audio.samples.len());

        assert!(
            matches!(
                write_wav(&path, &audio, false),
                Err(AudioError::WouldOverwrite { .. })
            ),
            "must not clobber without permission"
        );
        write_wav(&path, &audio, true).expect("overwrite when allowed");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encoded_wav_is_a_valid_readable_stream() {
        let audio = Audio {
            samples: (0..2400).map(|i| (i as f32 * 0.1).sin() * 0.5).collect(),
        };
        let bytes = encode_wav(&audio).expect("encode");
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");

        let reader = hound::WavReader::new(std::io::Cursor::new(bytes)).expect("parse");
        assert_eq!(reader.spec().sample_rate, SAMPLE_RATE);
        assert_eq!(reader.len() as usize, audio.samples.len());
    }

    #[test]
    fn peaks_are_clamped_not_wrapped() {
        let dir = std::env::temp_dir().join(format!("ta-clamp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("loud.wav");

        // Overshoot beyond [-1, 1]; wrapping would flip the sign.
        write_wav(
            &path,
            &Audio {
                samples: vec![1.8, -1.8],
            },
            true,
        )
        .expect("write");
        let samples: Vec<i16> = hound::WavReader::open(&path)
            .expect("read")
            .into_samples::<i16>()
            .flatten()
            .collect();
        assert!(samples[0] > 30000, "positive peak flipped: {}", samples[0]);
        assert!(samples[1] < -30000, "negative peak flipped: {}", samples[1]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
