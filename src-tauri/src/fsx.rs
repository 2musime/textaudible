//! Replacing a file in place, on every platform.

use std::path::Path;

/// Move `tmp` over `target`, replacing it: the last step of a write to a
/// temporary file, so a failed save never leaves a half-written target.
///
/// On Windows, `std::fs::rename` replaces an existing file, but fails while
/// another process holds the target open without delete sharing. A virus
/// scanner, the search indexer or a sync client does that for a moment after
/// every write, so the rename is retried for about a second before giving up,
/// and the temporary file is removed if it never succeeds. Elsewhere this is
/// exactly `std::fs::rename`.
pub fn replace_file(tmp: &Path, target: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        const ACCESS_DENIED: i32 = 5;
        const SHARING_VIOLATION: i32 = 32;
        const LOCK_VIOLATION: i32 = 33;
        const ATTEMPTS: u32 = 20;
        let mut attempt = 1;
        loop {
            match std::fs::rename(tmp, target) {
                Ok(()) => return Ok(()),
                Err(e)
                    if attempt < ATTEMPTS
                        && matches!(
                            e.raw_os_error(),
                            Some(ACCESS_DENIED | SHARING_VIOLATION | LOCK_VIOLATION)
                        ) =>
                {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => {
                    let _ = std::fs::remove_file(tmp);
                    return Err(e);
                }
            }
        }
    }
    #[cfg(not(windows))]
    std::fs::rename(tmp, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ta-fsx-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn replaces_an_existing_file() {
        let dir = scratch("replace");
        let (tmp, target) = (dir.join("a.tmp"), dir.join("a.json"));
        std::fs::write(&target, "old").unwrap();
        std::fs::write(&tmp, "new").unwrap();
        replace_file(&tmp, &target).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        assert!(!tmp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Opens `path` the way a scanner or editor might: readable by others,
    /// but not deletable or renamable while held.
    #[cfg(windows)]
    fn hold_without_delete_sharing(path: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_WRITE: u32 = 2;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(path)
            .unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn plain_rename_fails_while_the_target_is_held() {
        let dir = scratch("held");
        let (tmp, target) = (dir.join("a.tmp"), dir.join("a.json"));
        std::fs::write(&target, "old").unwrap();
        std::fs::write(&tmp, "new").unwrap();
        let held = hold_without_delete_sharing(&target);
        assert!(std::fs::rename(&tmp, &target).is_err());
        drop(held);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_brief_hold_is_waited_out() {
        let dir = scratch("brief");
        let (tmp, target) = (dir.join("a.tmp"), dir.join("a.json"));
        std::fs::write(&target, "old").unwrap();
        std::fs::write(&tmp, "new").unwrap();
        let held = hold_without_delete_sharing(&target);
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            drop(held);
        });
        replace_file(&tmp, &target).unwrap();
        release.join().unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_lasting_hold_fails_and_cleans_up() {
        let dir = scratch("lasting");
        let (tmp, target) = (dir.join("a.tmp"), dir.join("a.json"));
        std::fs::write(&target, "old").unwrap();
        std::fs::write(&tmp, "new").unwrap();
        let held = hold_without_delete_sharing(&target);
        assert!(replace_file(&tmp, &target).is_err());
        assert!(!tmp.exists(), "the temporary file must not be left behind");
        drop(held);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
