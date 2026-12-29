//! Manejadores de finalización (`Completed`) y fallo (`Error`) de turnos de agente.

use super::*;

mod compaction;
mod completed;
mod errors;
#[cfg(test)]
mod opencode_recovery_tests;

const OPENCODE_DRAIN_RETRY_REASON: &str = "⚡ OpenCode · sesión reiniciada (reintentando en sesión limpia)";
const AGY_STALE_SESSION_RETRY_REASON: &str = "⚡ Antigravity · sesión reiniciada (reintentando en sesión limpia)";
pub(in crate::app) const SHORT_NARRATION_RETRY_LIMIT_CHARS: usize = 400;

pub(in crate::app) fn is_opencode_drain_session_error(message: &str) -> bool {
    message.to_ascii_lowercase().contains("failed to drain session")
}

pub(in crate::app) fn is_agy_stale_session_error(message: &str) -> bool {
    let low = message.to_ascii_lowercase();
    low.contains("invalid_argument")
        || low.contains("invalid argument")
        || low.contains("code 400")
        || low.contains("code: 400")
        || low.contains("status 400")
}

pub(in crate::app) fn is_invalid_model_selection_error(message: &str) -> bool {
    let low = message.to_ascii_lowercase();
    low.contains("model unavailable")
        || low.contains("model not found")
        || low.contains("invalid model")
        || low.contains("not recognized as a known model")
        || low.contains("unsupported model")
        || low.contains("unknown model")
        || low.contains("not available")
}

pub(in crate::app) fn is_agy_interrupted_error(message: &str) -> bool {
    let trimmed = message.trim().to_ascii_lowercase();
    trimmed == "interrupted"
        || trimmed.ends_with(": interrupted")
        || trimmed.contains("devolvió 'interrupted'")
        || trimmed.contains("returned 'interrupted'")
}

pub(in crate::app) fn stale_session_retry_allowed(
    turn_kind: AgentKind,
    err_text: &str,
    markdown_text: &str,
) -> bool {
    let trimmed_chars = markdown_text.trim().chars().count();
    match turn_kind {
        AgentKind::OpenCode if is_opencode_drain_session_error(err_text) => trimmed_chars == 0,
        AgentKind::Antigravity
            if is_agy_stale_session_error(err_text) || is_agy_interrupted_error(err_text) =>
        {
            trimmed_chars < SHORT_NARRATION_RETRY_LIMIT_CHARS
        }
        _ => false,
    }
}

pub(in crate::app) fn cache_hit_ratio_pct(kind: AgentKind, input: u64, cache: u64) -> f32 {
    let denom = if kind == AgentKind::CodexCli {
        input.max(cache)
    } else {
        input.saturating_add(cache)
    };
    if denom > 0 {
        ((cache as f64 / denom as f64) * 100.0).clamp(0.0, 100.0) as f32
    } else {
        0.0
    }
}

pub(in crate::app) fn is_valid_silent_persistent_step(
    is_user: bool,
    exit_code: Option<i32>,
    has_error_text: bool,
    markdown_text: &str,
    executed_work: bool,
    persistent_mode: bool,
    has_actionable_plan: bool,
) -> bool {
    !is_user
        && exit_code == Some(0)
        && !has_error_text
        && markdown_text.trim().is_empty()
        && executed_work
        && persistent_mode
        && has_actionable_plan
}

/// Decide si al terminar un turno debe despacharse inmediatamente el siguiente mensaje en cola.
///
/// - Cuando el usuario pulsa **Enviar de una vez / Interrumpir y enviar** (`interrupted = true`),
///   `manually_stopped` también es `true` (para suprimir errores falsos), pero **sí** debe avanzar
///   la cola inmediatamente.
/// - Cuando el usuario pulsa **Detener** (`manually_stopped = true`, `interrupted = false`),
///   la cola queda en pausa y NO avanza.
pub(in crate::app) fn should_advance_queue_on_complete(
    interrupted: bool,
    manually_stopped: bool,
    queue_paused: bool,
    editing_queue: bool,
    has_queued: bool,
    scheduled_resume: bool,
    failed_over: bool,
) -> bool {
    has_queued
        && !editing_queue
        && !scheduled_resume
        && !failed_over
        && (interrupted || (!manually_stopped && !queue_paused))
}

impl AgentCockpitApp {
    /// Dispara una notificación nativa del sistema operativo (Windows, macOS y Linux)
    /// cuando un chat termina o requiere atención mientras la ventana está inactiva,
    /// oculta en la bandeja o el usuario está mirando otro chat.
    fn notify_desktop_turn_outcome(
        &self,
        thread_id: ThreadId,
        turn_ix: usize,
        is_active: bool,
        is_error: bool,
        error_hint: Option<&str>,
    ) {
        let should_notify = !self.window_active || crate::tray::is_hidden_in_tray() || !is_active;
        let focused_and_active = !should_notify;
        let played_in_app = self
            .notify_pet_turn_outcome(thread_id, is_error, focused_and_active)
            .unwrap_or_else(|| {
                let cue = if is_error {
                    orchestrator_runtime::ui_sounds::SoundCue::TurnError
                } else {
                    orchestrator_runtime::ui_sounds::SoundCue::TurnComplete
                };
                orchestrator_runtime::ui_sounds::play_for_event(cue, focused_and_active)
            });
        if !should_notify {
            return;
        }
        let Some(th) = self.threads.iter().find(|t| t.id == thread_id) else {
            return;
        };
        let english = matches!(self.ui_language, crate::i18n::UiLanguage::En);
        let raw_title = th.title.trim();
        let chat_name = if raw_title.is_empty() {
            if english { "Chat" } else { "Chat" }
        } else {
            raw_title
        };
        let title = if is_error {
            if english {
                format!("Attention · {chat_name}")
            } else {
                format!("Atención · {chat_name}")
            }
        } else if english {
            format!("Chat complete · {chat_name}")
        } else {
            format!("Chat completado · {chat_name}")
        };
        let preview = error_hint
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                th.turns.get(turn_ix).and_then(|tu| {
                    tu.markdown_text
                        .lines()
                        .map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', '`', ' ']))
                        .find(|l| !l.is_empty())
                })
            })
            .unwrap_or(if is_error {
                if english {
                    "The turn ended with an error."
                } else {
                    "El turno terminó con un error."
                }
            } else if english {
                "Your agent has finished replying."
            } else {
                "Tu agente terminó de responder."
            });
        crate::tray::send_desktop_notification_with_sound(
            &title,
            preview,
            is_error,
            !played_in_app,
        );
    }
}
