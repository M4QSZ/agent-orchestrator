//! Cross-platform anti-sleep watchdog & CLI auto-restart policy (`amux` pattern).
//!
//! - On Windows: calls `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` while active
//!   turns or renders run, releasing on drop so OS power management resumes normally.
//! - On Linux (server/laptop): spawns `systemd-inhibit --what=idle:sleep` if available, killing it on drop.
//! - Tracks active guard count safely across concurrent turns so dropping one guard never releases
//!   the OS wake-lock while another turn is still running.

use std::sync::atomic::{AtomicUsize, Ordering};

static ACTIVE_GUARDS: AtomicUsize = AtomicUsize::new(0);

#[cfg(target_os = "windows")]
mod win {
    use std::sync::OnceLock;
    use std::sync::mpsc::{self, Sender};

    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }

    // `SetThreadExecutionState` is thread-local on Windows. Running acquire/release on a single
    // dedicated OS thread prevents Tokio worker migration from permanently latching wake-locks.
    fn sleep_guard_tx() -> &'static Sender<bool> {
        static TX: OnceLock<Sender<bool>> = OnceLock::new();
        TX.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<bool>();
            let _ = std::thread::Builder::new()
                .name("cockpit-sleep-guard".into())
                .spawn(move || {
                    while let Ok(keep_awake) = rx.recv() {
                        let flags = if keep_awake {
                            ES_CONTINUOUS | ES_SYSTEM_REQUIRED
                        } else {
                            ES_CONTINUOUS
                        };
                        unsafe {
                            let _ = SetThreadExecutionState(flags);
                        }
                    }
                });
            tx
        })
    }

    pub fn acquire() {
        let _ = sleep_guard_tx().send(true);
    }

    pub fn release() {
        let _ = sleep_guard_tx().send(false);
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix_inhibit {
    use std::process::{Child, Command, Stdio};
    use std::sync::{Mutex, OnceLock};

    fn shared_child() -> &'static Mutex<Option<Child>> {
        static CHILD: OnceLock<Mutex<Option<Child>>> = OnceLock::new();
        CHILD.get_or_init(|| Mutex::new(None))
    }

    pub fn acquire(reason: &str) {
        let Ok(mut slot) = shared_child().lock() else {
            return;
        };
        if let Some(child) = slot.as_mut()
            && child.try_wait().ok().flatten().is_none()
        {
            return;
        }
        #[cfg(target_os = "linux")]
        let spawned = Command::new("systemd-inhibit")
            .args([
                "--what=idle:sleep",
                "--who=Cockpit",
                &format!("--why={}", reason.chars().take(80).collect::<String>()),
                "sleep",
                "86400",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        #[cfg(target_os = "macos")]
        let spawned = {
            let _ = reason;
            Command::new("caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        };
        *slot = spawned;
    }

    pub fn release() {
        if let Ok(mut slot) = shared_child().lock()
            && let Some(mut child) = slot.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Guardia RAII anti-suspensión multiplataforma (Windows `SetThreadExecutionState` en hilo dedicado,
/// macOS `caffeinate -i` y Linux `systemd-inhibit` con conteo compartido). Seguro ante hilos concurrentes.
pub struct SleepGuard {
    _private: (),
}

impl SleepGuard {
    pub fn acquire(reason: &str) -> Self {
        let prev = ACTIVE_GUARDS.fetch_add(1, Ordering::AcqRel);
        #[cfg(target_os = "windows")]
        {
            let _ = reason;
            if prev == 0 {
                win::acquire();
            }
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            if prev == 0 {
                unix_inhibit::acquire(reason);
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            let _ = (prev, reason);
        }
        Self { _private: () }
    }
}

impl Drop for SleepGuard {
    fn drop(&mut self) {
        let prev = ACTIVE_GUARDS.fetch_sub(1, Ordering::AcqRel);
        #[cfg(target_os = "windows")]
        {
            if prev == 1 {
                win::release();
            }
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            if prev == 1 {
                unix_inhibit::release();
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            let _ = prev;
        }
    }
}

/// Returns how many active wake-lock guards are currently held.
pub fn active_sleep_guards() -> usize {
    ACTIVE_GUARDS.load(Ordering::Acquire)
}

/// Decides whether a crashed/disconnected CLI process should be auto-restarted and computes
/// bounded exponential backoff in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartPolicy {
    pub max_restarts: u8,
    pub base_backoff_secs: u64,
    pub max_backoff_secs: u64,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self {
            max_restarts: 2,
            base_backoff_secs: 2,
            max_backoff_secs: 20,
        }
    }
}

impl RestartPolicy {
    /// Returns `Some(delay_secs)` if a crash/disconnect should be retried, or `None` if fatal
    /// (quota/auth/user-abort) or retry budget is exhausted.
    pub fn next_backoff_secs(&self, attempt: u8, error_hint: &str) -> Option<u64> {
        if attempt >= self.max_restarts {
            return None;
        }
        let low = error_hint.to_ascii_lowercase();
        let non_retryable = low.contains("quota")
            || low.contains("rate limit")
            || low.contains("límite")
            || low.contains("401")
            || low.contains("403")
            || low.contains("unauthorized")
            || low.contains("permission")
            || low.contains("cancel")
            || low.contains("aborted");
        if non_retryable {
            return None;
        }
        let shift = u32::from(attempt.min(5));
        let delay = self
            .base_backoff_secs
            .saturating_mul(1u64 << shift)
            .min(self.max_backoff_secs);
        Some(delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_guard_tracks_active_count_and_releases_cleanly() {
        let before = active_sleep_guards();
        {
            let _g1 = SleepGuard::acquire("unit test 1");
            assert_eq!(active_sleep_guards(), before + 1);
            {
                let _g2 = SleepGuard::acquire("unit test 2");
                assert_eq!(active_sleep_guards(), before + 2);
            }
            assert_eq!(active_sleep_guards(), before + 1);
        }
        assert_eq!(active_sleep_guards(), before);
    }

    #[test]
    fn restart_policy_backs_off_on_transient_errors_and_stops_on_fatal() {
        let p = RestartPolicy::default();
        assert_eq!(p.next_backoff_secs(0, "unexpected EOF on stdout"), Some(2));
        assert_eq!(p.next_backoff_secs(1, "child terminated by sleep"), Some(4));
        assert_eq!(p.next_backoff_secs(2, "unexpected EOF"), None);
        assert_eq!(p.next_backoff_secs(0, "HTTP 403 Forbidden"), None);
        assert_eq!(p.next_backoff_secs(0, "rate limit exceeded"), None);
    }
}
