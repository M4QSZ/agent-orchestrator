//! Shared desktop and web telemetry. The GPU worker parks between visits.
use std::sync::{Mutex, OnceLock};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod windows;

static LAST_VIEW: Mutex<Option<Instant>> = Mutex::new(None);
static SAMPLER: OnceLock<Thread> = OnceLock::new();
static GPU: Mutex<Option<f32>> = Mutex::new(None);

pub(super) fn register_sampler() {
    let _ = SAMPLER.set(thread::current());
}

pub(super) fn watching() -> bool {
    LAST_VIEW
        .lock()
        .unwrap()
        .is_some_and(|t| t.elapsed() < Duration::from_secs(6))
}

#[derive(serde::Serialize)]
pub struct Performance {
    #[serde(flatten)]
    pub resources: super::Resources,
    pub gpu_pct: Option<f32>,
}

pub fn performance_snapshot() -> Performance {
    static WORKER: OnceLock<Thread> = OnceLock::new();
    let first = !watching();
    LAST_VIEW.lock().unwrap().replace(Instant::now());
    if first {
        if let Some(cpu) = SAMPLER.get() {
            cpu.unpark();
        }
        let worker = WORKER.get_or_init(|| thread::spawn(sample_gpu).thread().clone());
        worker.unpark();
    }
    Performance {
        resources: super::snapshot(),
        gpu_pct: *GPU.lock().unwrap(),
    }
}

fn sample_gpu() {
    loop {
        thread::park();
        #[cfg(windows)]
        let query = windows::Query::open();
        while watching() {
            #[cfg(windows)]
            let usage = query.as_ref().and_then(windows::Query::read);
            #[cfg(not(windows))]
            let usage = unix_usage();
            *GPU.lock().unwrap() = usage.filter(|v| (0.0..=100.0).contains(v));
            thread::sleep(Duration::from_secs(2));
        }
        *GPU.lock().unwrap() = None;
    }
}

// Compiled exclusively on Unix. Windows uses PDH in-process, without creation_flags(0x0800_0000).
#[cfg(not(windows))]
fn unix_usage() -> Option<f32> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("/usr/sbin/ioreg")
            .args(["-r", "-c", "IOAccelerator", "-l", "-w", "0"])
            .output()
            .ok()?;
        String::from_utf8_lossy(&output.stdout)
            .split("\"Device Utilization %\"=")
            .skip(1)
            .filter_map(|s| {
                s.trim()
                    .split(|c: char| !c.is_ascii_digit())
                    .next()?
                    .parse()
                    .ok()
            })
            .reduce(f32::max)
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(load) = std::fs::read_dir("/sys/class/drm")
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| std::fs::read_to_string(e.path().join("device/gpu_busy_percent")).ok())
            .filter_map(|s| s.trim().parse().ok())
            .reduce(f32::max)
        {
            return Some(load);
        }
        let output = std::process::Command::new("nvidia-smi")
            .args([
                "--query-gpu=utilization.gpu",
                "--format=csv,noheader,nounits",
            ])
            .output()
            .ok()?;
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|s| s.trim().parse().ok())
            .reduce(f32::max)
    }
}
