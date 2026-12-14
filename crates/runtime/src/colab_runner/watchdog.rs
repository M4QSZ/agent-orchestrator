//! Watchdog determinista de auto-stop por inactividad y parada forzada verificada (`0.00 CU/hr`).

use super::cli::{parse_colab_sessions, query_colab_usage_with_capabilities, run_colab_cli};
use super::llm::{kill_pid_hidden, stop_session, unregister_colab_llm_models};
use super::types::{ColabRunnerState, ColabStatePhase, ColabStatusSnapshot};
use super::{load_state, save_state, status_snapshot_from_state};

/// Calcula segundos restantes antes del auto-stop cuando hay sesión activa.
pub fn idle_remaining_secs(state: &ColabRunnerState, now_utc: i64) -> Option<u64> {
    if !matches!(
        state.phase,
        ColabStatePhase::Ready | ColabStatePhase::Tunneling
    ) {
        return None;
    }
    let timeout_secs = i64::from(ColabRunnerState::clamp_idle_timeout(
        state.idle_timeout_mins,
    )) * 60;
    let anchor = if state.last_activity_utc > 0 {
        state.last_activity_utc
    } else {
        state.started_at_utc.unwrap_or(now_utc)
    };
    let elapsed = (now_utc - anchor).max(0);
    Some((timeout_secs - elapsed).max(0) as u64)
}

/// Devuelve `true` cuando una sesión activa superó el tiempo máximo de inactividad.
pub fn should_auto_stop(state: &ColabRunnerState, now_utc: i64) -> bool {
    if !matches!(
        state.phase,
        ColabStatePhase::Ready | ColabStatePhase::Tunneling
    ) {
        return false;
    }
    let timeout_secs = i64::from(ColabRunnerState::clamp_idle_timeout(
        state.idle_timeout_mins,
    )) * 60;
    let anchor = if state.last_activity_utc > 0 {
        state.last_activity_utc
    } else {
        state.started_at_utc.unwrap_or(now_utc)
    };
    (now_utc - anchor) >= timeout_secs
}

/// Evalúa el estado actual y detiene automáticamente la VM si excedió el TTL de inactividad.
pub fn check_idle_and_autostop(now_utc: i64) -> Option<ColabStatusSnapshot> {
    let state = load_state();
    if !should_auto_stop(&state, now_utc) {
        return None;
    }
    // The idle watchdog must never stop other runtimes on the account.
    // A job still holding this lock is doing work, even during a long model download.
    let _reservation = super::reserve_runner().ok()?;
    let state = load_state();
    if !should_auto_stop(&state, now_utc) {
        return None;
    }
    let sid = state.session_id.as_deref()?;
    stop_session(Some(sid)).ok()
}

/// Parada forzada de emergencia: mata túneles, detiene TODAS las sesiones Colab activas,
/// limpia modelos temporales y verifica `colab usage` = `0.00/hr`.
pub fn force_stop_all() -> Result<ColabStatusSnapshot, String> {
    let mut state = load_state();
    state.phase = ColabStatePhase::Stopping;
    let _ = save_state(&state);

    if let Some(pid) = state.tunnel_pid.take() {
        kill_pid_hidden(pid);
    }

    let mut errors = Vec::new();

    // 1. Si tenemos sesión registrada, detenerla explícitamente.
    if let Some(sid) = state.session_id.clone()
        && let Err(e) = run_colab_cli(&["stop".into(), "-s".into(), sid])
    {
        errors.push(e);
    }

    // 2. Listar cualquier otra sesión viva y detenerla también.
    if let Ok(raw_sessions) = run_colab_cli(&["sessions".into()]) {
        for sess in parse_colab_sessions(&raw_sessions) {
            if let Err(e) = run_colab_cli(&["stop".into(), "-s".into(), sess.id]) {
                errors.push(e);
            }
        }
    }

    // 3. Fallback `colab stop --all` por si quedaron sesiones huérfanas.
    let _ = run_colab_cli(&["stop".into(), "--all".into()]);

    unregister_colab_llm_models();

    // 4. Verificación estricta de consumo `0.00/hr` (preservando capacidades `eligibleGpus`).
    let usage = query_colab_usage_with_capabilities().unwrap_or_default();

    state.active_profile = None;
    state.session_id = None;
    state.gpu = None;
    state.model_id = None;
    state.started_at_utc = None;
    state.last_usage = Some(usage.clone());
    if usage.is_zero_burn() {
        state.phase = ColabStatePhase::Stopped;
        state.last_error = None;
    } else {
        state.phase = ColabStatePhase::Error;
        state.last_error = Some(format!(
            "Consumo aún activo ({:.2} CU/hr, {} sesión/es). Revisa tus runtimes en colab.research.google.com.",
            usage.cu_per_hour, usage.active_sessions
        ));
    }
    let _ = save_state(&state);

    let snap = status_snapshot_from_state(state, true);
    if !usage.is_zero_burn() && !errors.is_empty() {
        return Err(format!(
            "No se pudo verificar 0.00 CU/hr ({:.2} CU/hr). Errores: {}",
            usage.cu_per_hour,
            errors.join(" | ")
        ));
    }
    Ok(snap)
}
