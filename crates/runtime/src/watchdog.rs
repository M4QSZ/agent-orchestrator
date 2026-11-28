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
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }

    pub fn acquire() {
        unsafe {
            let _ = SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        }
    }

    pub fn release() {
        unsafe {
            let _ = SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}

/// Guardia RAII anti-suspensión multiplataforma (Windows `SetThreadExecutionState`,
/// macOS `caffeinate -i` y Linux `systemd-inhibit`). Seguro ante hilos concurrentes.
pub struct SleepGuard {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    inhibit_child: Option<std::process::Child>,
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
            Self { _private: () }
        }
        #[cfg(target_os = "linux")]
        {
            let _ = prev;
            let child = std::process::Command::new("systemd-inhibit")
                .args([
                    "--what=idle:sleep",
                    "--who=Cockpit",
                    &format!("--why={}", reason.chars().take(80).collect::<String>()),
                    "sleep",
                    "86400",
                ])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();
            Self {
                inhibit_child: child,
                _private: (),
            }
        }
        #[cfg(target_os = "macos")]
        {
            let _ = (prev, reason);
            let child = std::process::Command::new("caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();
            Self {
                inhibit_child: child,
                _private: (),
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
        {
            let _ = (prev, reason);
            Self { _private: () }
        }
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
            let _ = prev;
            if let Some(mut child) = self.inhibit_child.take() {
                let _ = child.kill();
                let _ = child.wait();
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
