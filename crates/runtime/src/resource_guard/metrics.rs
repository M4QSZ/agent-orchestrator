// cockpit-size: Persistence tests exercise private sampler timing and cache state together.
//! Muestreo periódico de CPU, RAM y espacio en disco en segundo plano sin shell-outs.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use sysinfo::{Disks, System};

use crate::{skills::app_data_dir, workspace_state::atomic_write_bytes};


/// In-memory file cache keyed by `(path, mtime, byte_len)` to avoid repeated disk reads.
#[derive(Debug)]
pub(super) struct MtimeFileCache<T> {
    cached: Option<(PathBuf, Option<(SystemTime, u64)>, T)>,
    #[cfg(test)]
    reads: usize,
}

impl<T: Clone> MtimeFileCache<T> {
    pub(super) const fn new() -> Self {
        Self {
            cached: None,
            #[cfg(test)]
            reads: 0,
        }
    }

    pub(super) fn get_or_load(
        &mut self,
        path: &Path,
        parse: impl FnOnce(&[u8]) -> T,
        default_val: impl FnOnce() -> T,
    ) -> T {
        let meta_key = std::fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok().map(|t| (t, m.len())));
        if let Some((cached_path, cached_meta, val)) = &self.cached
            && cached_path == path
            && *cached_meta == meta_key
        {
            return val.clone();
        }
        #[cfg(test)]
        {
            self.reads += 1;
        }
        let val = match meta_key {
            Some(_) => match std::fs::read(path) {
                Ok(bytes) => parse(&bytes),
                Err(_) => default_val(),
            },
            None => default_val(),
        };
        self.cached = Some((path.to_path_buf(), meta_key, val.clone()));
        val
    }

    pub(super) fn store_known(&mut self, path: &Path, val: T) {
        let meta_key = std::fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok().map(|t| (t, m.len())));
        self.cached = Some((path.to_path_buf(), meta_key, val));
    }

    #[cfg(test)]
    pub(super) fn disk_reads(&self) -> usize {
        self.reads
    }
}

/// Decides whether `resources.json` should be atomically rewritten on this sample.
///
/// - While idle (no active agents or queued MCP/terminal jobs): skips writes whenever
///   CPU/RAM delta is `< 5%` or `< 30s` have elapsed since the previous write.
/// - While active (or transitioning idle -> active / blocked state changes): writes
///   on `>= 5%` delta (after 3s) or every 15s heartbeat to keep the 25s staleness window fresh.
pub(crate) fn should_persist_resources(
    prev_written: Option<&Resources>,
    curr: &Resources,
    prev_blocked: Option<bool>,
    blocked_now: bool,
    was_active: bool,
    has_active_work: bool,
    elapsed_since_write: Duration,
) -> bool {
    let Some(prev) = prev_written else {
        return true;
    };
    if prev_blocked != Some(blocked_now) {
        return true;
    }
    if !was_active && has_active_work {
        return true;
    }
    let cpu_delta = (curr.cpu_pct - prev.cpu_pct).abs();
    let ram_delta = (curr.ram_used_pct - prev.ram_used_pct).abs();
    let significant_delta = cpu_delta >= 5.0 || ram_delta >= 5.0;

    if has_active_work {
        if significant_delta {
            return elapsed_since_write >= Duration::from_secs(3);
        }
        return elapsed_since_write >= Duration::from_secs(15);
    }

    elapsed_since_write >= Duration::from_secs(30) && significant_delta
}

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

static PERSISTED_CACHE: OnceLock<Mutex<MtimeFileCache<Resources>>> = OnceLock::new();

/// Lee la instantánea persistida en disco (útil desde subprocesos MCP independientes),
/// cacheada por `(path, mtime, len)` para evitar releer/parsear `resources.json` en cada sondeo.
pub fn persisted_snapshot() -> Resources {
    let path = app_data_dir().join("resources.json");
    let cache = PERSISTED_CACHE.get_or_init(|| Mutex::new(MtimeFileCache::new()));
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    guard.get_or_load(
        &path,
        |bytes| serde_json::from_slice(bytes).unwrap_or_default(),
        Resources::default,
    )
}

static LIMITS_CACHE: OnceLock<Mutex<MtimeFileCache<Thresholds>>> = OnceLock::new();

pub(crate) fn limits() -> Thresholds {
    let path = app_data_dir().join("resource_limits.json");
    let cache = LIMITS_CACHE.get_or_init(|| Mutex::new(MtimeFileCache::new()));
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    guard.get_or_load(
        &path,
        |bytes| serde_json::from_slice(bytes).unwrap_or_default(),
        Thresholds::default,
    )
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

/// Enriquece `resources` con el espacio libre/usado del volumen que contiene `path`,
/// cacheando la lista de volúmenes durante 20s para evitar refrescos continuos del SO.
pub fn for_path(mut resources: Resources, path: &Path) -> Resources {
    const DISK_CACHE_TTL: Duration = Duration::from_secs(20);
    static DISK_CACHE: OnceLock<Mutex<(Instant, Vec<(PathBuf, u64, u64)>)>> = OnceLock::new();
    let sample_disks = || -> Vec<(PathBuf, u64, u64)> {
        let disks = Disks::new_with_refreshed_list();
        disks
            .iter()
            .map(|d| {
                (
                    d.mount_point().to_path_buf(),
                    d.available_space(),
                    d.total_space(),
                )
            })
            .collect()
    };
    let lock = DISK_CACHE.get_or_init(|| Mutex::new((Instant::now(), sample_disks())));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if guard.0.elapsed() >= DISK_CACHE_TTL {
        guard.1 = sample_disks();
        guard.0 = Instant::now();
    }
    let disk = guard
        .1
        .iter()
        .filter(|(mount, _, _)| on_mount(path, mount))
        .max_by_key(|(mount, _, _)| mount.as_os_str().len());
    resources.disk_free_gb = disk.map(|(_, avail, _)| *avail as f64 / 1_073_741_824.);
    resources.disk_used_pct = disk
        .filter(|(_, _, total)| *total > 0)
        .map(|(_, avail, total)| 100. * (1. - *avail as f32 / *total as f32));
    resources
}

/// Inicia (una sola vez por proceso) los hilos de muestreo de recursos y cola de comandos.
pub fn start() {
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::spawn(|| {
            super::performance::register_sampler();
            let mut system = System::new();
            // The first CPU reading has no baseline. Never admit new work on that zero.
            system.refresh_cpu_usage();
            std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
            let mut last_disk_at = Instant::now()
                .checked_sub(Duration::from_secs(60))
                .unwrap_or_else(Instant::now);
            let mut cached_disk: (Option<f64>, Option<f32>) = (None, None);
            let mut last_write_at = Instant::now()
                .checked_sub(Duration::from_secs(60))
                .unwrap_or_else(Instant::now);
            let mut last_written: Option<Resources> = None;
            let mut last_blocked: Option<bool> = None;
            let mut last_active = false;
            let data_dir = app_data_dir();
            let resources_path = data_dir.join("resources.json");
            loop {
                system.refresh_cpu_usage();
                system.refresh_memory();
                let total = system.total_memory();
                let used = system.used_memory();
                if last_disk_at.elapsed() >= Duration::from_secs(30) || cached_disk.0.is_none() {
                    let sampled = for_path(Resources::default(), &data_dir);
                    cached_disk = (sampled.disk_free_gb, sampled.disk_used_pct);
                    last_disk_at = Instant::now();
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
                let cpu_pct = resources.cpu_pct;
                let blocked_now = resources.heavy_blocked(&limits());
                let active_now = super::queue::has_active_work();
                let should_write = should_persist_resources(
                    last_written.as_ref(),
                    &resources,
                    last_blocked,
                    blocked_now,
                    last_active,
                    active_now,
                    last_write_at.elapsed(),
                );
                if should_write {
                    if let Ok(data) = serde_json::to_vec(&resources) {
                        let _ = atomic_write_bytes(&resources_path, &data);
                        if let Some(cache) = PERSISTED_CACHE.get() {
                            cache
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .store_known(&resources_path, resources.clone());
                        }
                    }
                    last_write_at = Instant::now();
                    last_written = Some(resources);
                    last_blocked = Some(blocked_now);
                }
                last_active = active_now;
                // Adaptive idle backoff: 3s while heavy/active work runs, 10s normal, 25s deep idle
                // to cut background CPU wakeups & battery draw on Windows/macOS/Linux laptops.
                let sleep_secs = if active_now || blocked_now || cpu_pct >= 55.0 {
                    3
                } else if cpu_pct >= 25.0 {
                    10
                } else {
                    25
                };
                let delay = if super::performance::watching() { 2 } else { sleep_secs };
                std::thread::park_timeout(Duration::from_secs(delay));
            }
        });
        // Primary queue worker runs on every process. When `parallel_chats` is enabled on
        // desktop, `ensure_parallel_lane_worker()` lazily spawns Lane 2 (also triggered
        // immediately from `set_parallel_chats(true)` if Lane 1 is blocked).
        std::thread::spawn(move || {
            let queue_dir = app_data_dir().join("command_queue");
            let mut last_dir_mtime: Option<SystemTime> = None;
            let mut had_pending = true;
            let mut wakeup_seq = super::queue::queue_wakeup_seq();
            loop {
                if super::queue::parallel_chats() {
                    ensure_parallel_lane_worker();
                }
                let dir_mtime = std::fs::metadata(&queue_dir)
                    .and_then(|m| m.modified())
                    .ok();
                let mut wait_dur = Duration::from_secs(8);
                if had_pending || dir_mtime != last_dir_mtime {
                    match super::queue::run_next_step() {
                        Ok(super::queue::QueueStep::Ran) => {
                            had_pending = true;
                            wait_dur = Duration::from_millis(500);
                        }
                        Ok(super::queue::QueueStep::Blocked) | Err(_) => {
                            // Keep retrying so crashed external workers (lock release without
                            // dir mtime change) or transient I/O errors never strand jobs.
                            had_pending = true;
                            wait_dur = Duration::from_secs(5);
                        }
                        Ok(super::queue::QueueStep::Idle) => {
                            last_dir_mtime = dir_mtime;
                            had_pending = false;
                            wait_dur = Duration::from_secs(8);
                        }
                    }
                }
                super::queue::set_queue_busy(had_pending);
                // Local enqueue wakes immediately via Condvar.
                let (next_seq, woken) = super::queue::wait_queue_wakeup(wakeup_seq, wait_dur);
                wakeup_seq = next_seq;
                if woken {
                    had_pending = true;
                }
            }
        });
    });
}

/// Spawns the 2nd desktop queue lane worker lazily once `parallel_chats` is enabled.
/// Calling from both the primary worker loop and `set_parallel_chats(true)` ensures
/// enabling parallel chats mid-build immediately starts Lane 2 even if Lane 1 is blocked.
pub(super) fn ensure_parallel_lane_worker() {
    if std::env::args_os().any(|arg| arg == "--mcp-bridge") {
        return;
    }
    static PARALLEL_LANE_STARTED: Once = Once::new();
    PARALLEL_LANE_STARTED.call_once(|| {
        std::thread::spawn(|| {
            let mut lane_seq = super::queue::queue_wakeup_seq();
            loop {
                let parallel_on = super::queue::parallel_chats();
                let wait_dur = if !parallel_on {
                    Duration::from_secs(30)
                } else {
                    match super::queue::run_next_step() {
                        Ok(super::queue::QueueStep::Ran) => Duration::from_millis(500),
                        Ok(super::queue::QueueStep::Blocked) | Err(_) => Duration::from_secs(5),
                        Ok(super::queue::QueueStep::Idle) => Duration::from_secs(5),
                    }
                };
                let (next_seq, _) = super::queue::wait_queue_wakeup(lane_seq, wait_dur);
                lane_seq = next_seq;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mtime_file_cache_skips_reread_until_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("resource_limits.json");
        let mut cache = MtimeFileCache::new();

        // Missing file is cached as default without repeated reads.
        let d1 = cache.get_or_load(
            &path,
            |b| serde_json::from_slice(b).unwrap_or_default(),
            Thresholds::default,
        );
        let d2 = cache.get_or_load(
            &path,
            |b| serde_json::from_slice(b).unwrap_or_default(),
            Thresholds::default,
        );
        assert_eq!(d1.ram_pct, Thresholds::default().ram_pct);
        assert_eq!(d2.ram_pct, Thresholds::default().ram_pct);
        assert_eq!(cache.disk_reads(), 1);

        // Creating the file invalidates the cache and reads once.
        std::fs::write(&path, r#"{"ram_pct":80.0,"cpu_pct":85.0,"disk_free_gb":4.0}"#).unwrap();
        let v1 = cache.get_or_load(
            &path,
            |b| serde_json::from_slice(b).unwrap_or_default(),
            Thresholds::default,
        );
        let v2 = cache.get_or_load(
            &path,
            |b| serde_json::from_slice(b).unwrap_or_default(),
            Thresholds::default,
        );
        assert_eq!(v1.ram_pct, 80.0);
        assert_eq!(v2.cpu_pct, 85.0);
        assert_eq!(cache.disk_reads(), 2);

        // Changing content length/mtime triggers a reload.
        std::fs::write(&path, r#"{"ram_pct":75.5,"cpu_pct":88.25,"disk_free_gb":10.5}"#).unwrap();
        let v3 = cache.get_or_load(
            &path,
            |b| serde_json::from_slice(b).unwrap_or_default(),
            Thresholds::default,
        );
        assert_eq!(v3.ram_pct, 75.5);
        assert_eq!(v3.disk_free_gb, 10.5);
        assert_eq!(cache.disk_reads(), 3);
    }

    #[test]
    fn should_persist_resources_skips_idle_low_delta_and_writes_on_active_or_transition() {
        let base = Resources {
            sampled_at: 100,
            cpu_pct: 20.0,
            ram_used_pct: 50.0,
            ram_free_gb: 8.0,
            disk_free_gb: Some(40.0),
            ..Default::default()
        };

        // First sample always writes.
        assert!(should_persist_resources(
            None,
            &base,
            None,
            false,
            false,
            false,
            Duration::from_secs(0),
        ));

        // Idle with small delta (<5%) is skipped even after 30s+.
        let mut small_delta = base.clone();
        small_delta.cpu_pct = 23.0;
        small_delta.ram_used_pct = 52.0;
        assert!(!should_persist_resources(
            Some(&base),
            &small_delta,
            Some(false),
            false,
            false,
            false,
            Duration::from_secs(60),
        ));

        // Idle with >=5% delta is still rate-limited to at most once every 30s.
        let mut big_delta = base.clone();
        big_delta.cpu_pct = 35.0;
        assert!(!should_persist_resources(
            Some(&base),
            &big_delta,
            Some(false),
            false,
            false,
            false,
            Duration::from_secs(15),
        ));
        assert!(should_persist_resources(
            Some(&base),
            &big_delta,
            Some(false),
            false,
            false,
            false,
            Duration::from_secs(30),
        ));

        // Blocked transition or idle->active transition writes immediately.
        assert!(should_persist_resources(
            Some(&base),
            &small_delta,
            Some(false),
            true,
            false,
            false,
            Duration::from_secs(3),
        ));
        assert!(should_persist_resources(
            Some(&base),
            &small_delta,
            Some(false),
            false,
            false,
            true,
            Duration::from_secs(3),
        ));

        // While active, heartbeat writes at >=15s even with <5% delta.
        assert!(!should_persist_resources(
            Some(&base),
            &small_delta,
            Some(false),
            false,
            true,
            true,
            Duration::from_secs(10),
        ));
        assert!(should_persist_resources(
            Some(&base),
            &small_delta,
            Some(false),
            false,
            true,
            true,
            Duration::from_secs(15),
        ));
    }
}
