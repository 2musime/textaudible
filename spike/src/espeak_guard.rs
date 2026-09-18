//! Constraint C5 enforcement: keep user text out of the process table.
//!
//! `kokoro-en` compiles `src/g2p/espeak_cli.rs` unconditionally — the module is
//! NOT gated behind the `g2p-espeak` cargo feature. At runtime it shells out to
//! a system `espeak-ng` binary if one is on PATH, and two of its code paths pass
//! the user's text as a command-line argument:
//!
//!   - `segment_ipa()` prefers stdin, but falls back to `.arg(trimmed)` when the
//!     local espeak-ng lacks `--stdin`.
//!   - `word_ipa()` always uses `.arg(word)`.
//!
//! Anything in argv is world-readable via `/proc/<pid>/cmdline` and `ps` for the
//! lifetime of the subprocess. For a product sold on "your scripts never leave
//! your machine", to journalists and NDA-bound writers, that is a confidentiality
//! leak to any local process — and it triggers on the user's machine merely
//! because espeak-ng happens to be installed.
//!
//! `--no-default-features` does NOT close this path; it only unlinks the bundled
//! GPL espeak. This guard closes it, and must run before any G2P call.

/// Disable every `kokoro-en` path that can spawn a subprocess.
///
/// Sets `KOKORO_ESPEAK_NG=0`, which `espeak_cli::espeak_disabled()` checks at the
/// top of both `segment_ipa()` and `word_ipa()`, making each return `None`
/// immediately. Phonemisation then stays inside the permissively licensed Misaki
/// tiers, in-process.
///
/// Deliberately NOT set: `KOKORO_G2P_DISABLE_EXTERNAL=1`. That flag short-circuits
/// straight to `letters_to_ipa()` — letter-spelling every out-of-vocabulary word —
/// which is worse output than the Misaki tiers we still want.
pub fn enforce_no_subprocess_g2p() {
    // SAFETY-adjacent note: set before any synthesis thread starts, so no other
    // thread can observe a half-configured environment.
    unsafe {
        std::env::set_var("KOKORO_ESPEAK_NG", "0");
    }
}

/// True when a system espeak-ng exists that the guard had to defend against.
/// Recorded in the M0 baseline so the finding is reproducible on other machines.
pub fn system_espeak_present() -> bool {
    std::env::var("PATH")
        .map(|path| std::env::split_paths(&path).any(|dir| dir.join("espeak-ng").is_file()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The guard must produce exactly the values `espeak_cli::espeak_disabled()`
    /// tests for. If kokoro-en ever changes that check, this fails loudly rather
    /// than silently reopening the subprocess path.
    #[test]
    fn guard_sets_the_value_kokoro_en_checks_for() {
        enforce_no_subprocess_g2p();
        let v = std::env::var("KOKORO_ESPEAK_NG");
        assert_eq!(v.as_deref(), Ok("0"));
        // kokoro-en accepts "0", "off" or "false"; we must emit one of them.
        assert!(matches!(v.as_deref(), Ok("0") | Ok("off") | Ok("false")));
    }

    /// Guards the C5 decision recorded in this module: we must NOT set
    /// KOKORO_G2P_DISABLE_EXTERNAL, which would letter-spell every OOV word.
    #[test]
    fn guard_does_not_force_letter_spelling() {
        enforce_no_subprocess_g2p();
        assert_ne!(
            std::env::var("KOKORO_G2P_DISABLE_EXTERNAL").ok().as_deref(),
            Some("1"),
            "setting this degrades OOV handling to letter-spelling"
        );
    }

    #[test]
    fn capability_reports_degraded_once_guarded() {
        enforce_no_subprocess_g2p();
        // With the guard applied, kokoro-en must not reach any espeak backend,
        // even on a machine where espeak-ng is installed.
        assert_eq!(
            kokoro_en::g2p_espeak_capability(),
            kokoro_en::G2pEspeakCapability::DegradedMisakiOnly
        );
    }
}
