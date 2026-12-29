//! Transient pet activity state (`done` / `error`) that celebrates briefly and
//! returns cleanly to `idle` so pets never stay stuck in "Completed" forever.
use crate::app::{AgentStatus, ChatThread, ThreadId};
use gpui::{App, Global};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const DONE_ACTIVE_TTL: Duration = Duration::from_secs(4);
const DONE_BG_TTL: Duration = Duration::from_secs(12);
const DONE_ACK_TTL: Duration = Duration::from_millis(2200);
const ERROR_ACTIVE_TTL: Duration = Duration::from_secs(6);
const ERROR_BG_TTL: Duration = Duration::from_secs(24);
const ERROR_ACK_TTL: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum OutcomeKind {
    Done,
    Error,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    kind: OutcomeKind,
    expires_at: Instant,
    acked: bool,
}

#[derive(Default)]
struct PetOutcomeClock {
    entries: HashMap<ThreadId, Entry>,
}

impl Global for PetOutcomeClock {}

fn active_entry(entries: &HashMap<ThreadId, Entry>, thread: ThreadId, now: Instant) -> Option<OutcomeKind> {
    entries
        .get(&thread)
        .filter(|entry| now < entry.expires_at)
        .map(|entry| entry.kind)
}

pub(in crate::app) fn resolve_live_state(
    status: Option<AgentStatus>,
    is_running: bool,
    approval: bool,
    transient: Option<OutcomeKind>,
) -> &'static str {
    if approval {
        return "permission";
    }
    if is_running || matches!(status, Some(AgentStatus::Thinking)) {
        return "thinking";
    }
    if matches!(status, Some(AgentStatus::Waiting)) {
        return "permission";
    }
    match (status, transient) {
        (Some(AgentStatus::Error), Some(OutcomeKind::Error)) => "error",
        (Some(AgentStatus::Completed), Some(OutcomeKind::Done)) => "done",
        _ => "idle",
    }
}

pub(in crate::app) fn resolve_status_for_thread(
    cx: &App,
    thread: ThreadId,
    raw: Option<AgentStatus>,
    is_running: bool,
) -> Option<AgentStatus> {
    let transient = cx
        .try_global::<PetOutcomeClock>()
        .and_then(|clock| active_entry(&clock.entries, thread, Instant::now()));
    match resolve_live_state(raw, is_running, false, transient) {
        "thinking" => Some(AgentStatus::Thinking),
        "permission" => Some(AgentStatus::Waiting),
        "error" => Some(AgentStatus::Error),
        "done" => Some(AgentStatus::Completed),
        _ => None,
    }
}

/// Computes the pet's live state for UI rendering. Historical completed/error
/// threads loaded from disk rest cleanly in `"idle"` instead of locking the pet
/// in `"done"` forever.
pub(in crate::app) fn live_state(
    cx: &App,
    thread: Option<&ChatThread>,
    approval: bool,
) -> &'static str {
    let now = Instant::now();
    let Some(thread) = thread else {
        return resolve_live_state(None, false, approval, None);
    };
    let transient = cx
        .try_global::<PetOutcomeClock>()
        .and_then(|clock| active_entry(&clock.entries, thread.id, now));
    resolve_live_state(thread.status(), thread.is_running(), approval, transient)
}

pub(in crate::app) fn record_outcome(
    cx: &mut App,
    thread: ThreadId,
    is_error: bool,
    is_active: bool,
) {
    let kind = if is_error { OutcomeKind::Error } else { OutcomeKind::Done };
    let ttl = match (kind, is_active) {
        (OutcomeKind::Done, true) => DONE_ACTIVE_TTL,
        (OutcomeKind::Done, false) => DONE_BG_TTL,
        (OutcomeKind::Error, true) => ERROR_ACTIVE_TTL,
        (OutcomeKind::Error, false) => ERROR_BG_TTL,
    };
    let expires_at = Instant::now() + ttl;
    let clock = cx.default_global::<PetOutcomeClock>();
    clock.entries.insert(thread, Entry { kind, expires_at, acked: is_active });
    schedule_expiry(cx, thread, expires_at);
}

pub(in crate::app) fn acknowledge(cx: &mut App, thread: ThreadId) {
    let now = Instant::now();
    if !cx.has_global::<PetOutcomeClock>() {
        return;
    }
    let reschedule = {
        let clock = cx.global_mut::<PetOutcomeClock>();
        let Some(entry) = clock.entries.get_mut(&thread) else { return };
        if now >= entry.expires_at {
            clock.entries.remove(&thread);
            return;
        }
        if entry.acked {
            return;
        }
        entry.acked = true;
        let cap = match entry.kind {
            OutcomeKind::Done => now + DONE_ACK_TTL,
            OutcomeKind::Error => now + ERROR_ACK_TTL,
        };
        if entry.expires_at > cap {
            entry.expires_at = cap;
            Some(cap)
        } else {
            None
        }
    };
    if let Some(cap) = reschedule {
        schedule_expiry(cx, thread, cap);
    }
}

pub(in crate::app) fn clear(cx: &mut App, thread: ThreadId) {
    if cx.has_global::<PetOutcomeClock>() {
        cx.global_mut::<PetOutcomeClock>().entries.remove(&thread);
    }
}

fn schedule_expiry(cx: &mut App, thread: ThreadId, expires_at: Instant) {
    let wait = expires_at
        .saturating_duration_since(Instant::now())
        .saturating_add(Duration::from_millis(60));
    cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        let _ = cx.update(|cx| {
            let now = Instant::now();
            if cx.has_global::<PetOutcomeClock>() {
                let clock = cx.global_mut::<PetOutcomeClock>();
                if clock.entries.get(&thread).is_some_and(|e| now >= e.expires_at) {
                    clock.entries.remove(&thread);
                }
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historical_completed_and_error_threads_rest_in_idle_until_fresh_outcome() {
        assert_eq!(resolve_live_state(Some(AgentStatus::Completed), false, false, None), "idle");
        assert_eq!(resolve_live_state(Some(AgentStatus::Error), false, false, None), "idle");
        assert_eq!(
            resolve_live_state(Some(AgentStatus::Completed), false, false, Some(OutcomeKind::Done)),
            "done"
        );
        assert_eq!(
            resolve_live_state(Some(AgentStatus::Error), false, false, Some(OutcomeKind::Error)),
            "error"
        );
        assert_eq!(
            resolve_live_state(Some(AgentStatus::Completed), true, false, Some(OutcomeKind::Done)),
            "thinking"
        );
        assert_eq!(
            resolve_live_state(Some(AgentStatus::Completed), false, true, Some(OutcomeKind::Done)),
            "permission"
        );
    }

    #[test]
    fn transient_entries_expire_cleanly_after_ttl() {
        let now = Instant::now();
        let tid = orchestrator_core::AgentId::new();
        let mut map = HashMap::new();
        map.insert(tid, Entry { kind: OutcomeKind::Done, expires_at: now + Duration::from_secs(2), acked: true });
        assert_eq!(active_entry(&map, tid, now), Some(OutcomeKind::Done));
        assert_eq!(active_entry(&map, tid, now + Duration::from_secs(3)), None);
    }
}
