//! Process-wide runtime guards. Call [`apply_all`] once at startup, before any
//! engine or G2P work, on every entry point including tests and tools.
//!
//! # C5 — keep user text out of the process table
//!
//! `kokoro-en` compiles `src/g2p/espeak_cli.rs` unconditionally. The module is
//! NOT gated behind the `g2p-espeak` cargo feature, so `--no-default-features`
//! removes only the *linked* GPL espeak, not this runtime path. At runtime it
//! shells out to any `espeak-ng` on PATH, and two of its paths pass user text
//! as a command-line argument: `segment_ipa()` falls back to `.arg(text)` when
//! the local espeak-ng lacks `--stdin`, and `word_ipa()` always uses `.arg()`.
//!
//! Anything in argv is readable by any local process via `/proc/<pid>/cmdline`.
//! For a product sold on "your scripts never leave your machine" to NDA-bound
//! writers, that is a confidentiality leak, and it triggers merely because the
//! user happens to have espeak-ng installed.
//!
//! Demonstrated in `spike/src/leaktest.rs` with an argv canary:
//! unguarded with espeak lacking `--stdin`, the canary appeared in argv;
//! guarded, the subprocess was never spawned at all.
//!
//! Recorded as SRS R-10.

/// Disable every `kokoro-en` path that can spawn a subprocess.
///
/// Deliberately does NOT set `KOKORO_G2P_DISABLE_EXTERNAL=1`, which would
/// short-circuit to letter-spelling every out-of-vocabulary word — worse output
/// than the Misaki tiers we still want.
pub fn enforce_no_subprocess_g2p() {
    unsafe {
        std::env::set_var("KOKORO_ESPEAK_NG", "0");
    }
}

/// Pin ONNX Runtime to the CPU execution provider.
///
/// `kokoro-en` hardcodes `ort`'s `cuda`, `directml` and `coreml` features (they
/// are not optional in its manifest) and defaults to trying CUDA first. On a
/// machine without the CUDA runtime that attempt fails and prints a raw
/// `ONNXRuntimeError` to stderr before falling back to CPU. TextAudible targets
/// laptops with no GPU, so the attempt can never succeed for our users; it costs
/// load time and emits library error text NFR-2.5 forbids surfacing.
///
/// Note: `kokoro-en` writes those lines with `eprintln!`, not `log`, so the GUI
/// must capture stderr rather than rely on a log filter.
pub fn force_cpu_provider() {
    unsafe {
        std::env::set_var("KOKORO_ORT_PROVIDER", "cpu");
    }
}

/// Apply every guard. Idempotent; safe to call more than once.
pub fn apply_all() {
    enforce_no_subprocess_g2p();
    force_cpu_provider();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_sets_the_value_kokoro_en_checks_for() {
        apply_all();
        let v = std::env::var("KOKORO_ESPEAK_NG");
        // kokoro-en accepts "0", "off" or "false"; we must emit one of them.
        assert!(matches!(v.as_deref(), Ok("0") | Ok("off") | Ok("false")));
    }

    #[test]
    fn guard_does_not_force_letter_spelling() {
        apply_all();
        assert_ne!(
            std::env::var("KOKORO_G2P_DISABLE_EXTERNAL").ok().as_deref(),
            Some("1"),
            "this would degrade every OOV word to letter-spelling"
        );
    }

    #[test]
    fn cpu_provider_is_pinned() {
        apply_all();
        assert_eq!(
            std::env::var("KOKORO_ORT_PROVIDER").ok().as_deref(),
            Some("cpu")
        );
    }
}
