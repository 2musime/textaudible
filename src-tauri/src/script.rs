//! Script files: open, save, and the optional remembered script.
//!
//! C5 says user text reaches disk only in files the user asked for. Open and
//! Save go only to paths the user picked in a system dialog. The remembered
//! script is written only while the user has turned that on, and is deleted
//! the moment they turn it off.

use std::path::Path;

/// Larger than any script this app can render in one sitting (30 minutes is
/// about 30,000 characters), with room to spare; stops a wrong file choice,
/// such as a video, from being read into the editor.
pub const MAX_SCRIPT_BYTES: u64 = 2 * 1024 * 1024;

const EXTENSIONS: [&str; 2] = ["txt", "md"];

fn check_extension(path: &Path) -> Result<(), String> {
    let ok = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{} is not a text script.\nChoose a .txt or .md file.",
            path.display()
        ))
    }
}

pub fn read(path: &Path) -> Result<String, String> {
    check_extension(path)?;
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("{} could not be opened.\nDetails: {e}", path.display()))?;
    if meta.len() > MAX_SCRIPT_BYTES {
        return Err(format!(
            "{} is too large to be a script ({} MB).\nChoose a text file under 2 MB.",
            path.display(),
            meta.len() / (1024 * 1024)
        ));
    }
    let bytes = std::fs::read(path)
        .map_err(|e| format!("{} could not be read.\nDetails: {e}", path.display()))?;
    let text = String::from_utf8(bytes).map_err(|_| {
        format!(
            "{} is not plain UTF-8 text.\nSave it as UTF-8 text in your editor, then open it again.",
            path.display()
        )
    })?;
    // Scripts saved on Windows end lines with CRLF, and the editor splits on
    // "\n" alone, which would leave a stray "\r" on every line.
    Ok(if text.contains('\r') {
        text.replace("\r\n", "\n")
    } else {
        text
    })
}

/// Write via a temporary file beside the target, so a failed save never
/// leaves the user's existing file half written.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    check_extension(path)?;
    let tmp = path.with_extension("textaudible-tmp");
    std::fs::write(&tmp, text)
        .and_then(|()| crate::fsx::replace_file(&tmp, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!(
                "The script could not be saved to {}.\nCheck the folder can be written to.\nDetails: {e}",
                path.display()
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ta-script-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("temp dir");
        d
    }

    #[test]
    fn saved_text_reads_back() {
        let p = dir("roundtrip").join("episode.txt");
        write(&p, "Line one.\nLine two, with é and 49 dollars.").expect("save");
        assert_eq!(
            read(&p).expect("open"),
            "Line one.\nLine two, with é and 49 dollars."
        );
    }

    #[test]
    fn windows_line_endings_read_as_plain_lines() {
        let p = dir("crlf").join("episode.txt");
        std::fs::write(&p, "Line one.\r\nLine two.\r\n").expect("seed");
        assert_eq!(read(&p).expect("open"), "Line one.\nLine two.\n");
    }

    #[test]
    fn saving_over_an_existing_script_replaces_it() {
        let p = dir("resave").join("episode.txt");
        write(&p, "First draft.").expect("save");
        write(&p, "Second draft.").expect("save again");
        assert_eq!(read(&p).expect("open"), "Second draft.");
        assert!(!p.with_extension("textaudible-tmp").exists());
    }

    #[test]
    fn only_text_scripts_are_accepted() {
        let d = dir("ext");
        assert!(read(&d.join("clip.mp4")).is_err());
        assert!(write(&d.join("clip.wav"), "x").is_err());
        assert!(write(&d.join("NOTES.MD"), "x").is_ok());
    }

    #[test]
    fn non_utf8_is_refused_with_advice() {
        let p = dir("latin1").join("old.txt");
        std::fs::write(&p, [0x43, 0x61, 0x66, 0xe9]).expect("seed");
        let e = read(&p).expect_err("not utf-8");
        assert!(e.contains("UTF-8"), "{e}");
    }

    #[test]
    fn oversized_files_are_refused() {
        let p = dir("big").join("huge.txt");
        std::fs::write(&p, vec![b'a'; (MAX_SCRIPT_BYTES + 1) as usize]).expect("seed");
        assert!(read(&p).is_err());
    }
}
