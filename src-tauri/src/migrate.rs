//! Carrying user data across the change of app ID.
//!
//! Up to 1.2.0 the app ID was `com.sokrab.textaudible`, and the data folder
//! (settings, pronunciations, logs, the Linux webview store) is named after
//! the ID. Without this step an update would start with empty settings.

use std::path::Path;

pub const OLD_IDENTIFIER: &str = "com.sokrab.textaudible";

/// Rename the old data folder to `new` once, when only the old one exists.
/// Returns true if it moved. A failure leaves both folders as they were, and
/// the app starts with defaults rather than refusing to start.
pub fn adopt_old_data_dir(new: &Path) -> bool {
    let Some(parent) = new.parent() else {
        return false;
    };
    let old = parent.join(OLD_IDENTIFIER);
    if new.exists() || !old.is_dir() {
        return false;
    }
    match std::fs::rename(&old, new) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("could not move settings from {}: {e}", old.display());
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ta-migrate-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn moves_old_folder_when_new_is_missing() {
        let root = scratch("move");
        std::fs::create_dir(root.join(OLD_IDENTIFIER)).unwrap();
        std::fs::write(root.join(OLD_IDENTIFIER).join("settings.json"), "{}").unwrap();
        let new = root.join("io.github.2musime.textaudible");

        assert!(adopt_old_data_dir(&new));
        assert!(new.join("settings.json").is_file());
        assert!(!root.join(OLD_IDENTIFIER).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn leaves_both_alone_when_new_exists() {
        let root = scratch("keep");
        std::fs::create_dir(root.join(OLD_IDENTIFIER)).unwrap();
        let new = root.join("io.github.2musime.textaudible");
        std::fs::create_dir(&new).unwrap();

        assert!(!adopt_old_data_dir(&new));
        assert!(root.join(OLD_IDENTIFIER).is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn does_nothing_on_a_fresh_install() {
        let root = scratch("fresh");
        let new = root.join("io.github.2musime.textaudible");

        assert!(!adopt_old_data_dir(&new));
        assert!(!new.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
