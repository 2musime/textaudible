//! Which ONNX Runtime the engine runs on, on Windows.
//!
//! Linux links a CPU-only ONNX Runtime statically (scripts/fetch-onnxruntime.sh).
//! Windows has no such build, so it ships Microsoft's CPU-only onnxruntime.dll
//! and loads it at runtime through ort's `load-dynamic` feature.
//!
//! The DLL is loaded from an absolute path, and a missing DLL is an error, not
//! a search. Left to itself, ort loads a bare `onnxruntime.dll`, which the
//! Windows loader can resolve to the older copy Windows ML keeps in System32
//! (1.17 on the build machine). See SRS R-16.

use crate::error::EngineError;
use std::ffi::{CStr, c_char, c_int};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Where scripts/fetch-onnxruntime.sh puts the DLL in a workspace.
pub fn vendor_dll(workspace: &Path) -> PathBuf {
    workspace
        .join("vendor")
        .join("onnxruntime")
        .join("x86_64-pc-windows-msvc")
        .join("onnxruntime.dll")
}

/// Where the installer puts it. Joined by component, because `/` is not a
/// separator inside the `\\?\` paths Windows APIs can hand back.
pub fn bundled_dll(resource_dir: &Path) -> PathBuf {
    resource_dir.join("onnxruntime").join("onnxruntime.dll")
}

static CONFIGURED: OnceLock<PathBuf> = OnceLock::new();
static LOADED: OnceLock<Result<(), String>> = OnceLock::new();

/// Load ONNX Runtime from `path`. Call before the first engine loads; the
/// first call wins.
pub fn set_library_path(path: PathBuf) {
    let _ = CONFIGURED.set(path);
}

/// Load ONNX Runtime if it is not loaded yet, and refuse any build that
/// offers more than the CPU execution provider (SRS R-12).
pub fn ensure_loaded() -> Result<(), EngineError> {
    let path = match choose_path(CONFIGURED.get().map(PathBuf::as_path), dev_fallback()) {
        Ok(p) => p,
        Err(e) => return Err(unavailable(bundled_dll(Path::new("")), e)),
    };
    LOADED
        .get_or_init(|| load(&path))
        .clone()
        .map_err(|e| unavailable(path, e))
}

/// In a development or test build, the workspace copy. Never in a release
/// build: an installed app uses only what it was installed with.
fn dev_fallback() -> Option<PathBuf> {
    cfg!(debug_assertions).then(|| {
        vendor_dll(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap_or(Path::new(".")),
        )
    })
}

/// A path is usable only if it is absolute and exists. ort treats a relative
/// path as a bare name when it is not beside the executable, which reopens
/// the search this module exists to prevent.
fn choose_path(configured: Option<&Path>, fallback: Option<PathBuf>) -> Result<PathBuf, String> {
    let path = configured
        .map(Path::to_path_buf)
        .or(fallback)
        .ok_or("no ONNX Runtime path was configured")?;
    if !path.is_absolute() {
        return Err("the ONNX Runtime path is not absolute".into());
    }
    if !path.is_file() {
        return Err("onnxruntime.dll is missing".into());
    }
    Ok(path)
}

fn load(path: &Path) -> Result<(), String> {
    ort::init_from(path).map_err(|e| e.to_string())?.commit();
    let providers = available_providers()?;
    let verdict = check_providers(&providers);
    crate::log::event(
        "onnxruntime",
        &[
            ("providers", providers.len() as f64),
            ("azure", f64::from(u8::from(verdict == Ok(true)))),
            ("accepted", f64::from(u8::from(verdict.is_ok()))),
        ],
    );
    verdict.map(|_| ())
}

/// Accept the CPU provider, plus Azure, and nothing else. Returns whether
/// Azure is present.
///
/// Microsoft's CPU release builds Azure into the same DLL. It forwards
/// inference to a cloud endpoint only for a session that registers it with an
/// endpoint and a token; kokoro-en registers the CPU provider alone
/// (KOKORO_ORT_PROVIDER=cpu), and the 1.28.0 DLL imports no networking library
/// at all (dumpbin /imports: no WinHTTP, Winsock or WinINet). Any other
/// provider means a GPU or vendor build, which SRS R-12 rules out.
fn check_providers(providers: &[String]) -> Result<bool, String> {
    const CPU: &str = "CPUExecutionProvider";
    const AZURE: &str = "AzureExecutionProvider";
    if !providers.iter().any(|p| p == CPU) {
        return Err("this onnxruntime.dll has no CPU provider".into());
    }
    if providers.iter().any(|p| p != CPU && p != AZURE) {
        return Err("this onnxruntime.dll is not the CPU-only build".into());
    }
    Ok(providers.iter().any(|p| p == AZURE))
}

/// The execution providers compiled into the loaded ONNX Runtime. ort keeps
/// its own copy of this query private, so it is made through the C API.
pub fn available_providers() -> Result<Vec<String>, String> {
    let api = ort::api();
    let mut list: *mut *mut c_char = std::ptr::null_mut();
    let mut len: c_int = 0;
    let status = unsafe { (api.GetAvailableProviders)(&mut list, &mut len) };
    if !status.0.is_null() {
        let message = unsafe { CStr::from_ptr((api.GetErrorMessage)(status.0)) }
            .to_string_lossy()
            .into_owned();
        unsafe { (api.ReleaseStatus)(status.0) };
        return Err(message);
    }
    if list.is_null() {
        return Ok(Vec::new());
    }
    let names = (0..len as usize)
        .map(|i| {
            unsafe { CStr::from_ptr(*list.add(i)) }
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let status = unsafe { (api.ReleaseAvailableProviders)(list, len) };
    if !status.0.is_null() {
        unsafe { (api.ReleaseStatus)(status.0) };
    }
    Ok(names)
}

fn unavailable(path: PathBuf, source_message: String) -> EngineError {
    EngineError::RuntimeUnavailable {
        path,
        source_message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_path_is_refused() {
        let err = choose_path(Some(Path::new("onnxruntime.dll")), None).unwrap_err();
        assert!(err.contains("not absolute"), "{err}");
    }

    #[test]
    fn a_missing_file_is_refused_not_searched_for() {
        let missing = std::env::temp_dir()
            .join("no-such-dir")
            .join("onnxruntime.dll");
        assert!(choose_path(Some(&missing), None).is_err());
    }

    #[test]
    fn nothing_configured_is_refused() {
        assert!(choose_path(None, None).is_err());
    }

    #[test]
    fn the_configured_path_wins_over_the_fallback() {
        let exe = std::env::current_exe().unwrap();
        let chosen = choose_path(Some(&exe), Some(PathBuf::from("C:\\other.dll"))).unwrap();
        assert_eq!(chosen, exe);
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn cpu_alone_or_with_azure_is_accepted() {
        assert_eq!(
            check_providers(&names(&["CPUExecutionProvider"])),
            Ok(false)
        );
        assert_eq!(
            check_providers(&names(&["AzureExecutionProvider", "CPUExecutionProvider"])),
            Ok(true)
        );
    }

    #[test]
    fn any_gpu_provider_is_refused() {
        for gpu in [
            "DmlExecutionProvider",
            "CUDAExecutionProvider",
            "TensorrtExecutionProvider",
            "ROCMExecutionProvider",
            "WebGpuExecutionProvider",
        ] {
            assert!(
                check_providers(&names(&[gpu, "CPUExecutionProvider"])).is_err(),
                "{gpu} must be refused"
            );
        }
    }

    #[test]
    fn a_build_without_cpu_is_refused() {
        assert!(check_providers(&names(&["AzureExecutionProvider"])).is_err());
        assert!(check_providers(&[]).is_err());
    }

    #[test]
    fn the_pinned_dll_offers_only_accepted_providers() {
        if !dev_fallback().is_some_and(|p| p.is_file()) {
            eprintln!("SKIPPING: onnxruntime.dll not vendored, run scripts/fetch-onnxruntime.sh");
            return;
        }
        ensure_loaded().expect("pinned onnxruntime.dll should load");
        let providers = available_providers().unwrap();
        assert!(check_providers(&providers).is_ok(), "{providers:?}");
    }
}
