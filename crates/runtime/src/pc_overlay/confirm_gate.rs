//! Non-bypassable local physical confirmation gate for destructive or payment actions
//! (inspired by DeskDive's OS-level human approval gate).
//!
//! External MCP clients and LLMs cannot approve a pending gate — only a physical
//! non-injected keypress (`Enter` via `WH_KEYBOARD_LL`) or an explicit click in Cockpit UI
//! can call [`approve_pending_confirmation`].

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::state::{begin_pc_action, clear_annotation, now_ms, set_annotation};

/// Pending destructive/payment action awaiting local physical human approval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingConfirmation {
    pub id: u64,
    pub summary: String,
    pub target: String,
    pub action: String,
    pub window_title: String,
    pub target_rect: Option<[i32; 4]>,
    pub created_ms: i64,
    pub expires_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GateDecision {
    Pending,
    Approved,
    Denied,
}

#[derive(Debug)]
struct GateEntry {
    pending: PendingConfirmation,
    decision: GateDecision,
}

static NEXT_GATE_ID: AtomicU64 = AtomicU64::new(1);
static GATE_PENDING_FLAG: AtomicBool = AtomicBool::new(false);
static DRY_RUN_ENABLED: AtomicBool = AtomicBool::new(false);
static ACTIVE_GATE: OnceLock<Mutex<Option<GateEntry>>> = OnceLock::new();

/// Returns `true` when Dive In Dry-Run (visual preview without injecting OS input) is enabled.
pub fn is_dry_run() -> bool {
    DRY_RUN_ENABLED.load(Ordering::Acquire)
}

/// Enables or disables Dive In Dry-Run preview mode.
pub fn set_dry_run(enabled: bool) {
    DRY_RUN_ENABLED.store(enabled, Ordering::Release);
}

fn gate_lock() -> &'static Mutex<Option<GateEntry>> {
    ACTIVE_GATE.get_or_init(|| Mutex::new(None))
}

/// Lock-free check for low-level OS hooks (`WH_KEYBOARD_LL`) to test if a confirmation gate is open.
pub fn has_pending_confirmation() -> bool {
    GATE_PENDING_FLAG.load(Ordering::Acquire)
}

/// Returns the active pending confirmation (if any and not yet expired).
pub fn pending_confirmation() -> Option<PendingConfirmation> {
    let Ok(g) = gate_lock().lock() else {
        return None;
    };
    let entry = g.as_ref()?;
    if entry.decision == GateDecision::Pending && now_ms() <= entry.pending.expires_ms {
        Some(entry.pending.clone())
    } else {
        None
    }
}

/// Opens a new local physical confirmation gate and highlights the target on screen.
pub fn request_physical_confirmation(
    summary: &str,
    target: &str,
    action: &str,
    window_title: &str,
    target_rect: Option<[i32; 4]>,
    timeout_ms: u64,
) -> u64 {
    let id = NEXT_GATE_ID.fetch_add(1, Ordering::AcqRel);
    let now = now_ms();
    let clamped_ttl = timeout_ms.clamp(3_000, 30_000);
    let pending = PendingConfirmation {
        id,
        summary: summary.trim().to_string(),
        target: target.trim().to_string(),
        action: action.trim().to_string(),
        window_title: window_title.trim().to_string(),
        target_rect,
        created_ms: now,
        expires_ms: now.saturating_add(clamped_ttl as i64),
    };
    if let Ok(mut g) = gate_lock().lock() {
        *g = Some(GateEntry {
            pending,
            decision: GateDecision::Pending,
        });
    }
    GATE_PENDING_FLAG.store(true, Ordering::Release);

    let prompt = format!(
        "Confirmar [Enter] / [Esc] · {}",
        target.trim().chars().take(28).collect::<String>()
    );
    if let Some(rect) = target_rect {
        set_annotation(rect, &prompt, clamped_ttl);
    } else {
        let _ = begin_pc_action(&prompt);
    }
    id
}

/// Approves the currently pending confirmation gate.
/// Must ONLY be called from physical non-injected OS input or explicit Cockpit UI click.
pub fn approve_pending_confirmation() -> bool {
    let Ok(mut g) = gate_lock().lock() else {
        return false;
    };
    if let Some(entry) = g.as_mut()
        && entry.decision == GateDecision::Pending
    {
        entry.decision = GateDecision::Approved;
        GATE_PENDING_FLAG.store(false, Ordering::Release);
        return true;
    }
    false
}

/// Denies the currently pending confirmation gate.
pub fn deny_pending_confirmation() -> bool {
    let Ok(mut g) = gate_lock().lock() else {
        return false;
    };
    if let Some(entry) = g.as_mut()
        && entry.decision == GateDecision::Pending
    {
        entry.decision = GateDecision::Denied;
        GATE_PENDING_FLAG.store(false, Ordering::Release);
        return true;
    }
    false
}

/// Blocks the tool worker thread until the user physically approves/denies or the timeout elapses.
pub fn wait_for_physical_confirmation(id: u64, timeout: Duration) -> Result<(), String> {
    let started = Instant::now();
    loop {
        if let Ok(mut g) = gate_lock().lock()
            && let Some(entry) = g.as_ref()
            && entry.pending.id == id
        {
            match entry.decision {
                GateDecision::Approved => {
                    *g = None;
                    GATE_PENDING_FLAG.store(false, Ordering::Release);
                    clear_annotation();
                    return Ok(());
                }
                GateDecision::Denied => {
                    let target = entry.pending.target.clone();
                    *g = None;
                    GATE_PENDING_FLAG.store(false, Ordering::Release);
                    clear_annotation();
                    return Err(format!(
                        "Physical confirmation denied by user for `{target}`."
                    ));
                }
                GateDecision::Pending => {}
            }
        } else {
            GATE_PENDING_FLAG.store(false, Ordering::Release);
            return Err("Confirmation gate was superseded or cleared.".into());
        }

        if started.elapsed() >= timeout {
            if let Ok(mut g) = gate_lock().lock()
                && g.as_ref().is_some_and(|e| e.pending.id == id)
            {
                *g = None;
            }
            GATE_PENDING_FLAG.store(false, Ordering::Release);
            clear_annotation();
            return Err("Physical confirmation timed out (press Enter on keyboard or click Approve in Cockpit).".into());
        }
        std::thread::sleep(Duration::from_millis(35));
    }
}
