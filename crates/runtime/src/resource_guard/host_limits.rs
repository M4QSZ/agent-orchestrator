//! Detección dinámica de hardware (CPU, RAM, VRAM en Windows/Linux/macOS) y techos de concurrencia.

use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use sysinfo::System;

/// Puentes GUI/3D que requieren exclusión mutua entre subagentes.
pub const EXCLUSIVE_BRIDGES: &[&str] = &["roblox-studio", "blender", "unity-mcp"];

/// Umbral crítico de memoria RAM libre por debajo del cual se bloquean tareas pesadas.
pub const CRITICAL_RAM_FREE_GB: f64 = 2.5;

/// Telemetría dinámica de hardware y límites de concurrencia calculados para el equipo actual.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HostLimits {
    pub cpu_cores: usize,
    pub ram_free_gb: f64,
    pub ram_total_gb: f64,
    pub vram_gb: f64,
    pub max_parallel_text: usize,
    pub max_parallel_heavy_3d: usize,
    pub exclusive_bridges: Vec<String>,
}

pub(super) fn round_1dp(v: f64) -> f64 {
    if !v.is_finite() || v <= 0.0 {
        0.0
    } else {
        (v * 10.0).round() / 10.0
    }
}

/// Calcula los techos de concurrencia exclusivamente a partir de las métricas detectadas del equipo.
pub fn compute_host_limits(
    cpu_cores: usize,
    ram_free_gb: f64,
    ram_total_gb: f64,
    vram_gb: f64,
) -> HostLimits {
    let cores = cpu_cores.max(1);
    let ram_free = round_1dp(ram_free_gb);
    let ram_total = round_1dp(ram_total_gb);
    let vram = round_1dp(vram_gb);
    let max_parallel_text = cores.clamp(2, 8);
    let max_parallel_heavy_3d = if vram < 8.0 || ram_free < 10.0 {
        1
    } else if vram >= 16.0 && ram_free >= 24.0 {
        3
    } else if vram >= 8.0 && ram_free >= 12.0 {
        2
    } else {
        1
    };
    HostLimits {
        cpu_cores: cores,
        ram_free_gb: ram_free,
        ram_total_gb: ram_total,
        vram_gb: vram,
        max_parallel_text,
        max_parallel_heavy_3d,
        exclusive_bridges: EXCLUSIVE_BRIDGES.iter().map(|s| (*s).to_string()).collect(),
    }
}

pub(super) fn parse_nvidia_smi_vram_gb(stdout: &str) -> Option<f64> {
    stdout
        .lines()
        .filter_map(|line| line.trim().parse::<f64>().ok())
        .filter(|mib| *mib > 0.0)
        .map(|mib| mib / 1024.0)
        .fold(None, |acc: Option<f64>, v| Some(acc.map_or(v, |a| a.max(v))))
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn parse_windows_reg_vram_bytes(stdout: &str) -> Option<u64> {
    let mut best: Option<u64> = None;
    for line in stdout.lines() {
        if !line.to_ascii_lowercase().contains("qwmemorysize") {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(val_str) = tokens.last().copied() else {
            continue;
        };
        let bytes =
            if let Some(hex) = val_str.strip_prefix("0x").or_else(|| val_str.strip_prefix("0X")) {
                u64::from_str_radix(hex, 16).ok()
            } else if tokens.iter().any(|t| t.eq_ignore_ascii_case("REG_BINARY"))
                && val_str.len() == 16
            {
                let mut raw = [0u8; 8];
                let mut ok = true;
                for (i, slot) in raw.iter_mut().enumerate() {
                    if let Ok(b) = u8::from_str_radix(&val_str[i * 2..i * 2 + 2], 16) {
                        *slot = b;
                    } else {
                        ok = false;
                        break;
                    }
                }
                ok.then(|| u64::from_le_bytes(raw))
            } else {
                val_str.parse::<u64>().ok()
            };
        if let Some(b) = bytes
            && b > 0
        {
            best = Some(best.map_or(b, |prev| prev.max(b)));
        }
    }
    best
}

fn detect_dedicated_vram_gb_once() -> f64 {
    if cfg!(test) {
        return 0.0;
    }
    // 1. Sonda NVIDIA multiplataforma (`nvidia-smi` devuelve MiB).
    let mut nvsmi = Command::new("nvidia-smi");
    nvsmi
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        nvsmi.creation_flags(0x0800_0000);
    }
    if let Ok(out) = nvsmi.output()
        && out.status.success()
        && let Some(gb) = parse_nvidia_smi_vram_gb(&String::from_utf8_lossy(&out.stdout))
    {
        return gb;
    }

    // 2. Registro de adaptadores de pantalla en Windows (QWORD de 64 bits).
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut reg = Command::new("reg");
        reg.args([
            "query",
            r"HKLM\SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
            "/s",
            "/v",
            "HardwareInformation.qwMemorySize",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000);
        if let Ok(out) = reg.output()
            && out.status.success()
            && let Some(bytes) = parse_windows_reg_vram_bytes(&String::from_utf8_lossy(&out.stdout))
        {
            return bytes as f64 / 1_073_741_824.0;
        }
    }

    // 3. Linux DRM sysfs (`mem_info_vram_total`, sin procesos externos).
    #[cfg(target_os = "linux")]
    {
        let mut max_bytes = 0u64;
        if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
            for entry in entries.flatten() {
                let p = entry.path().join("device").join("mem_info_vram_total");
                if let Ok(raw) = std::fs::read_to_string(p)
                    && let Ok(bytes) = raw.trim().parse::<u64>()
                {
                    max_bytes = max_bytes.max(bytes);
                }
            }
        }
        if max_bytes > 0 {
            return max_bytes as f64 / 1_073_741_824.0;
        }
    }

    // 4. macOS Apple Silicon: memoria unificada disponible para GPU Metal (~65% del total).
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        let (_, total_gb) = current_ram_gb();
        if total_gb > 0.0 {
            return total_gb * 0.65;
        }
    }

    0.0
}

fn detected_vram_gb() -> f64 {
    static VRAM_GB: OnceLock<f64> = OnceLock::new();
    *VRAM_GB.get_or_init(detect_dedicated_vram_gb_once)
}

/// Muestrea la RAM libre y total actual en GiB mediante `sysinfo` nativo,
/// reutilizando una única instancia `System` con caché breve de 1s.
pub fn current_ram_gb() -> (f64, f64) {
    static RAM_SYS: OnceLock<Mutex<(System, Option<(std::time::Instant, (f64, f64))>)>> =
        OnceLock::new();
    let lock = RAM_SYS.get_or_init(|| Mutex::new((System::new(), None)));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, vals)) = guard.1
        && at.elapsed() < std::time::Duration::from_secs(1)
    {
        return vals;
    }
    guard.0.refresh_memory();
    let free = guard.0.available_memory() as f64 / 1_073_741_824.0;
    let total = guard.0.total_memory() as f64 / 1_073_741_824.0;
    guard.1 = Some((std::time::Instant::now(), (free, total)));
    (free, total)
}

/// Devuelve la telemetría de hardware y techos de concurrencia cacheados durante 30 segundos.
pub fn host_limits_cached() -> HostLimits {
    static CACHE: OnceLock<Mutex<(std::time::Instant, HostLimits)>> = OnceLock::new();
    let lock = CACHE.get_or_init(|| {
        let (free, total) = current_ram_gb();
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        Mutex::new((
            std::time::Instant::now(),
            compute_host_limits(cores, free, total, detected_vram_gb()),
        ))
    });
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if guard.0.elapsed() >= std::time::Duration::from_secs(30) {
        let (free, total) = current_ram_gb();
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        *guard = (
            std::time::Instant::now(),
            compute_host_limits(cores, free, total, detected_vram_gb()),
        );
    }
    guard.1.clone()
}
