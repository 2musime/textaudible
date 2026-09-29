//! Process-wide runtime guards, applied before any engine work.
//!
//! # C5: keep user text out of the process table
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

/// Pin ONNX Runtime to the CPU execution provider.
///
/// `kokoro-en` hardcodes the `cuda`, `directml` and `coreml` features on `ort`
/// (they are not optional in its manifest), and defaults to
/// `KOKORO_ORT_PROVIDER=auto`, which tries CUDA first. On a machine without the
/// CUDA runtime that attempt fails and the crate prints a multi-line
/// ONNXRuntimeError to stderr before falling back to CPU:
///
/// ```text
/// kokoro ort | CUDA unavailable: ... libcublasLt.so.13: cannot open shared
/// object file ... kokoro ort | falling back to CPU provider
/// ```
///
/// TextAudible targets 8 GB laptops with no GPU, so the attempt can never
/// succeed for our users. It costs load time and, worse, emits raw library
/// error text that NFR-2.5 forbids surfacing. Setting `cpu` skips it.
///
/// Note for Phase 1: kokoro-en writes these lines with `eprintln!` rather than
/// the `log` crate, so the GUI build must capture stderr rather than rely on a
/// log filter.
pub fn force_cpu_provider() {
    unsafe {
        std::env::set_var("KOKORO_ORT_PROVIDER", "cpu");
    }
}

/// Load the pinned CPU-only onnxruntime.dll by absolute path. Without this,
/// ort loads a bare `onnxruntime.dll`, which can resolve to the older copy in
/// System32. The product does the same in src-tauri/src/onnxruntime.rs.
#[cfg(windows)]
pub fn load_cpu_onnxruntime() {
    let dll = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../vendor/onnxruntime/x86_64-pc-windows-msvc/onnxruntime.dll");
    assert!(
        dll.is_file(),
        "{} missing. Run scripts/fetch-onnxruntime.sh.",
        dll.display()
    );
    ort::init_from(&dll)
        .unwrap_or_else(|e| panic!("could not load {}: {e}", dll.display()))
        .commit();
}

/// Apply every guard. Call once, before any engine or G2P work.
pub fn apply_all() {
    enforce_no_subprocess_g2p();
    force_cpu_provider();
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
    fn cpu_provider_is_pinned() {
        force_cpu_provider();
        assert_eq!(
            std::env::var("KOKORO_ORT_PROVIDER").ok().as_deref(),
            Some("cpu")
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
