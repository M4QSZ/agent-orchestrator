//! Muestreo periódico de CPU, RAM y espacio en disco en segundo plano sin shell-outs.

use std::path::Path;
use std::sync::{Mutex, Once, OnceLock};

use serde::{Deserialize, Serialize};
use sysinfo::{Disks, System};

use crate::{skills::app_data_dir, workspace_state::atomic_write_bytes};

use super::queue::run_next;

/// Instantánea de recursos de CPU, memoria y disco del equipo anfitrión.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Resources {
    pub sampled_at: i64,
    pub cpu_pct: f32,
    pub ram_used_pct: f32,
    pub ram_used_gb: f64,
    pub ram_free_gb: f64,
    pub disk_free_gb: Option<f64>,
    pub disk_used_pct: Option<f32>,
}

/// Umbrales máximos permitidos antes de pausar trabajos pesados en cola.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Thresholds {
    pub ram_pct: f32,
    pub cpu_pct: f32,
    pub disk_free_gb: f64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            ram_pct: 90.,
            cpu_pct: 92.,
            disk_free_gb: 2.,
        }
    }
}

impl Resources {
    /// Devuelve `true` si las métricas están obsoletas o superan los límites configurados.
    pub fn blocked(&self, limits: &Thresholds) -> bool {
        self.sampled_at == 0
            || chrono::Utc::now().timestamp() - self.sampled_at > 25
            || self.ram_used_pct >= limits.ram_pct
            || self.cpu_pct >= limits.cpu_pct
            || self
                .disk_free_gb
                .is_none_or(|free| free < limits.disk_free_gb)
    }

    /// Small machines need room for the OS even below the percentage limit.
    pub fn heavy_blocked(&self, limits: &Thresholds) -> bool {
        self.blocked(limits)
            || !self.ram_free_gb.is_finite()
            || self.ram_free_gb < 0.75
            || !self.cpu_pct.is_finite()
    }

    pub fn build_slots(&self, cores: usize) -> usize {
        let available = (cores as f32 * (1.0 - self.cpu_pct / 100.0)) as usize;
        let memory = ((self.ram_free_gb - 0.75) / 1.25) as usize;
        available.min(cores.saturating_sub(1)).min(memory).max(1)
    }

    /// Etiqueta legible para mostrar en barra de estado o diagnósticos.
    pub fn label(&self) -> String {
        if self.sampled_at == 0 {
            return "Midiendo recursos…".into();
        }
        format!(
            "CPU {:.0}% · RAM {:.0}% ({:.1} GB libres) · Disco {}",
            self.cpu_pct,
            self.ram_used_pct,
            self.ram_free_gb,
            self.disk_free_gb
                .map(|n| format!("{n:.1} GB libres"))
                .unwrap_or_else(|| "sin dato".into())
        )
    }
}

static SNAPSHOT: OnceLock<Mutex<Resources>> = OnceLock::new();

/// Devuelve la última instantánea de recursos muestreada en memoria.
pub fn snapshot() -> Resources {
    SNAPSHOT
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .clone()
}

/// Comprobación rápida sin E/S de disco para detectar presión de espacio libre.
pub fn is_low_disk_pressure() -> bool {
    let s = snapshot();
    s.disk_free_gb.is_some_and(|free| free < 15.0)
        || s.disk_used_pct.is_some_and(|pct| pct >= 90.0)
}

/// Lee la instantánea persistida en disco (útil desde subprocesos MCP independientes).
pub fn persisted_snapshot() -> Resources {
    serde_json::from_slice(
        &std::fs::read(app_data_dir().join("resources.json")).unwrap_or_default(),
    )
    .unwrap_or_default()
}

pub(crate) fn limits() -> Thresholds {
    serde_json::from_slice(
        &std::fs::read(app_data_dir().join("resource_limits.json")).unwrap_or_default(),
    )
    .unwrap_or_default()
}

fn on_mount(path: &Path, mount: &Path) -> bool {
    if cfg!(windows) {
        let normalize = |value: &Path| {
            value
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_ascii_lowercase()
        };
        normalize(path).starts_with(&normalize(mount))
    } else {
        path.starts_with(mount)
    }
}

/// Enriquece `resources` con el espacio libre/usado del volumen que contiene `path`.
pub fn for_path(mut resources: Resources, path: &Path) -> Resources {
    let disks = Disks::new_with_refreshed_list();
    let disk = disks
        .iter()
        .filter(|d| on_mount(path, d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len());
    resources.disk_free_gb = disk.map(|d| d.available_space() as f64 / 1_073_741_824.);
    resources.disk_used_pct = disk
        .filter(|d| d.total_space() > 0)
        .map(|d| 100. * (1. - d.available_space() as f32 / d.total_space() as f32));
    resources
}

/// Inicia (una sola vez por proceso) los hilos de muestreo de recursos y cola de comandos.
pub fn start() {
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::spawn(|| {
            let mut system = System::new();
            // The first CPU reading has no baseline. Never admit new work on that zero.
            system.refresh_cpu_usage();
            std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
            let mut last_disk_at = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap_or_else(std::time::Instant::now);
            let mut cached_disk: (Option<f64>, Option<f32>) = (None, None);
            let mut last_write_at = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap_or_else(std::time::Instant::now);
            let mut last_blocked: Option<bool> = None;
            let data_dir = app_data_dir();
            let resources_path = data_dir.join("resources.json");
            loop {
                system.refresh_cpu_usage();
                system.refresh_memory();
                let total = system.total_memory();
                let used = system.used_memory();
                if last_disk_at.elapsed() >= std::time::Duration::from_secs(30)
                    || cached_disk.0.is_none()
                {
                    let sampled = for_path(Resources::default(), &data_dir);
                    cached_disk = (sampled.disk_free_gb, sampled.disk_used_pct);
                    last_disk_at = std::time::Instant::now();
                }
                let resources = Resources {
                    sampled_at: chrono::Utc::now().timestamp(),
                    cpu_pct: system.global_cpu_usage(),
                    ram_used_pct: if total == 0 {
                        100.
                    } else {
                        100. * used as f32 / total as f32
                    },
                    ram_used_gb: used as f64 / 1_073_741_824.,
                    ram_free_gb: system.available_memory() as f64 / 1_073_741_824.,
                    disk_free_gb: cached_disk.0,
                    disk_used_pct: cached_disk.1,
                };
                *SNAPSHOT.get_or_init(Default::default).lock().unwrap() = resources.clone();
                let blocked_now = resources.heavy_blocked(&limits());
                let should_write = last_blocked != Some(blocked_now)
                    || last_write_at.elapsed() >= std::time::Duration::from_secs(10);
                if should_write {
                    if let Ok(data) = serde_json::to_vec(&resources) {
                        let _ = atomic_write_bytes(&resources_path, &data);
                    }
                    last_write_at = std::time::Instant::now();
                    last_blocked = Some(blocked_now);
                }
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
        });
        // The second desktop worker sleeps unless cross-chat processing is enabled.
        // Each stdio bridge already has its own worker and may exit with its client.
        if !std::env::args_os().any(|arg| arg == "--mcp-bridge") {
            std::thread::spawn(|| loop {
                if super::queue::parallel_chats() {
                    let _ = run_next();
                }
                std::thread::sleep(std::time::Duration::from_secs(2));
            });
        }
        std::thread::spawn(|| {
            let queue_dir = app_data_dir().join("command_queue");
            let mut last_dir_mtime: Option<std::time::SystemTime> = None;
            let mut had_pending = true;
            loop {
                let dir_mtime = std::fs::metadata(&queue_dir)
                    .and_then(|m| m.modified())
                    .ok();
                if had_pending || dir_mtime != last_dir_mtime {
                    last_dir_mtime = dir_mtime;
                    had_pending = run_next().unwrap_or(false);
                }
                // Checking the directory timestamp is cheap. Rescan jobs only on change.
                std::thread::sleep(std::time::Duration::from_millis(if had_pending { 500 } else { 350 }));
            }
        });
    });
}
