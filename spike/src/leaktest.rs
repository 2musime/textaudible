//! C5 verification: does user text reach the process table?
//!
//! SRS NFR-3.5 and constraint C5 require that user script text is never written
//! to logs, temp files, or command-line arguments. `kokoro-en`'s `espeak_cli`
//! module spawns a subprocess for out-of-vocabulary phonemisation, and two of
//! its paths pass text via `.arg()`.
//!
//! Rather than reason about it, this test substitutes a fake `espeak-ng` via
//! `KOKORO_ESPEAK_NG_BIN`, which records its own argv, then runs a canary string
//! through G2P and checks whether the canary appears in the recorded arguments.
//!
//! Run unguarded on purpose: this is the control that shows what the guard in
//! `espeak_guard` is preventing.

use anyhow::{Context, Result};
use std::fs;
use std::os::unix::fs::PermissionsExt;

/// Distinctive enough that a false positive is implausible, and shaped like the
/// confidential script text the product is sold to protect.
const CANARY: &str = "Zarquon Pharmaceutical acquisition memo blorptastic";

pub fn run(guarded: bool, stdin_supported: bool) -> Result<()> {
    let dir = std::env::temp_dir().join(format!("textaudible-c5-{}", std::process::id()));
    fs::create_dir_all(&dir).context("creating probe dir")?;
    let log = dir.join("argv.log");
    let fake = dir.join("espeak-ng");

    // Fake espeak-ng: record every argument, then emit plausible IPA so kokoro-en
    // treats the call as successful. When `stdin_supported` is false it refuses
    // `--stdin`, reproducing the older//minimal espeak builds that make
    // `segment_ipa()` fall back to passing text through argv.
    let script = if stdin_supported {
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" >> {log}\necho 'kəneəri'\n",
            log = log.display()
        )
    } else {
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" >> {log}\n\
             for a in \"$@\"; do [ \"$a\" = --stdin ] && exit 1; done\necho 'kəneəri'\n",
            log = log.display()
        )
    };
    fs::write(&fake, script).context("writing fake espeak-ng")?;
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755))
        .context("chmod fake espeak-ng")?;

    unsafe {
        std::env::set_var("KOKORO_ESPEAK_NG_BIN", &fake);
        if guarded {
            // The production setting.
            std::env::set_var("KOKORO_ESPEAK_NG", "0");
        } else {
            // Control: the crate's own default behaviour, guard removed.
            std::env::remove_var("KOKORO_ESPEAK_NG");
        }
    }

    let _ = kokoro_en::g2p(CANARY, false);

    let recorded = fs::read_to_string(&log).unwrap_or_default();
    let leaked = recorded.contains("Zarquon")
        || recorded.contains("blorptastic")
        || recorded.contains("Pharmaceutical");

    let label = match (guarded, stdin_supported) {
        (true, _) => "GUARDED            ",
        (false, true) => "UNGUARDED + stdin  ",
        (false, false) => "UNGUARDED, no stdin",
    };
    println!(
        "[{label}] fake espeak-ng invoked: {}",
        !recorded.trim().is_empty()
    );
    println!("[{label}] canary text found in subprocess argv: {leaked}");
    if leaked {
        let sample: Vec<&str> = recorded.lines().take(6).collect();
        println!("[{label}] recorded argv sample: {sample:?}");
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
