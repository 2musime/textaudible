//! How many engines to run, and with how many threads each.
//!
//! Chosen from measurement, not from core counts alone. `scripts/bench-sizing.sh`
//! on the i7-1255U (23 Sep 2026, two passes, desktop in use) found:
//!
//! - Two engines beat one on every layout: four E-cores, two P plus two E, and
//!   all twelve threads.
//! - On four cores, ONNX Runtime's default thread count beat an explicit one,
//!   by up to 2x. Explicit counts only paid off with more cores to share.
//! - On twelve threads, two engines of six matched or beat two at the default.
//!   A third engine gained nothing measurable and cost about 630 MB.
//! - Peak memory is about 0.9 GB per engine during a render.

use crate::engine::EngineOptions;

/// Engines for a render, and the threading each gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineProfile {
    pub engines: usize,
    pub options: EngineOptions,
}

/// Below this, a second engine's ~0.9 GB peak competes with the rest of the
/// machine. 8 GB machines still get two: measured peak for two is 1.8 GB.
const TWO_ENGINE_RAM_GB: f64 = 7.0;

/// Above this many logical CPUs, cores are divided between engines rather
/// than left to the runtime default, which assumes it has the machine alone.
const SPLIT_ABOVE_CPUS: usize = 8;

/// Pure policy, so it can be tested for any machine.
pub fn choose(logical_cpus: usize, ram_gb: Option<f64>) -> EngineProfile {
    let engines = match ram_gb {
        Some(gb) if gb < TWO_ENGINE_RAM_GB => 1,
        _ => 2,
    };
    let intra_threads =
        (engines > 1 && logical_cpus > SPLIT_ABOVE_CPUS).then(|| (logical_cpus / engines).max(1));
    EngineProfile {
        engines,
        options: EngineOptions {
            intra_threads,
            intra_spinning: None,
        },
    }
}

/// What the policy was chosen from, for the Settings page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Machine {
    pub cpus: usize,
    pub ram_gb: Option<f64>,
}

/// This machine. Logical CPUs respect affinity and cgroup limits on Linux, so
/// a container or `taskset` sees its real allowance.
pub fn machine() -> Machine {
    Machine {
        cpus: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4),
        ram_gb: total_ram_gb(),
    }
}

/// The profile for this machine.
pub fn detect() -> EngineProfile {
    let m = machine();
    choose(m.cpus, m.ram_gb)
}

/// Installed memory, where the platform makes it cheap to read. Unknown means
/// assume enough, since the product targets 16 GB machines.
#[cfg(not(windows))]
fn total_ram_gb() -> Option<f64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb: f64 = info
        .lines()
        .find(|l| l.starts_with("MemTotal:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    Some(kb / 1024.0 / 1024.0)
}

#[cfg(windows)]
fn total_ram_gb() -> Option<f64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..unsafe { std::mem::zeroed() }
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return None;
    }
    Some(status.ullTotalPhys as f64 / 1024.0 / 1024.0 / 1024.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_cores_use_two_engines_at_the_default() {
        let p = choose(4, Some(16.0));
        assert_eq!(p.engines, 2);
        assert_eq!(p.options.intra_threads, None);
    }

    #[test]
    fn twelve_threads_are_split_between_two_engines() {
        let p = choose(12, Some(16.0));
        assert_eq!(p.engines, 2);
        assert_eq!(p.options.intra_threads, Some(6));
    }

    #[test]
    fn little_memory_means_one_engine() {
        let p = choose(8, Some(3.8));
        assert_eq!(p.engines, 1);
        assert_eq!(p.options.intra_threads, None);
    }

    #[test]
    fn unknown_memory_assumes_the_target_machine() {
        assert_eq!(choose(4, None).engines, 2);
    }

    #[cfg(windows)]
    #[test]
    fn windows_reports_installed_memory() {
        let gb = total_ram_gb().expect("GlobalMemoryStatusEx should succeed");
        assert!((0.5..16384.0).contains(&gb), "implausible RAM: {gb} GB");
    }
}
