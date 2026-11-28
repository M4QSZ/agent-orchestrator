//! Estado compartido entre procesos, geometría SDF y coordinación de Control PC.

use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

#[cfg(target_os = "windows")]
use super::{win_ffi, win_wndproc};

/// Mensaje Win32 enviado a `CockpitSystemTrayWindow` cuando un agente invoca una herramienta `pc_*`.
pub const WM_PC_CONTROL_PULSE: u32 = 0x8000 + 103;

/// Mensaje Win32 enviado a `CockpitSystemTrayWindow` para cerrar el overlay y restaurar afinidad.
pub const WM_PC_CONTROL_STOP: u32 = 0x8000 + 106;

pub const TRAY_WINDOW_CLASS: &str = "CockpitSystemTrayWindow";
pub const GLOW_WINDOW_CLASS: &str = "CockpitPcGlowOverlay";
pub const PILL_WINDOW_CLASS: &str = "CockpitPcControlPill";

const STATE_FILE: &str = "pc_control_state.json";
pub(super) const IDLE_TIMEOUT_MS: i64 = 12_000;

static COCKPIT_HWND: AtomicIsize = AtomicIsize::new(0);
static COCKPIT_PID: AtomicU32 = AtomicU32::new(0);

/// Estado persistido de la sesión activa de Control PC.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct PcControlState {
    pub active: bool,
    pub action_label: String,
    pub updated_at_ms: i64,
    pub aborted: bool,
    pub abort_reason: Option<String>,
    pub cockpit_hwnd: usize,
    pub cockpit_pid: u32,
}

fn state_path() -> PathBuf {
    app_data_dir().join(STATE_FILE)
}

pub(super) fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Carga el estado compartido de Control PC desde disco.
pub fn load_state() -> PcControlState {
    let path = state_path();
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<PcControlState>(&s).ok())
        .unwrap_or_default()
}

fn save_state(state: &PcControlState) {
    if let Ok(bytes) = serde_json::to_vec(state) {
        let _ = atomic_write_bytes(&state_path(), &bytes);
    }
}

/// Devuelve `true` si la clase de ventana pertenece a ventanas internas de Cockpit.
pub fn is_internal_overlay_class(class_name: &str) -> bool {
    matches!(
        class_name,
        GLOW_WINDOW_CLASS | PILL_WINDOW_CLASS | TRAY_WINDOW_CLASS
    )
}

/// Calcula el alfa cuadrático del halo de borde (0..=255) según distancia al borde y pulso.
pub fn compute_glow_edge_alpha(edge_dist: u32, border_thickness: u32, pulse: f32) -> u8 {
    if border_thickness == 0 || edge_dist >= border_thickness {
        return 0;
    }
    let norm = 1.0 - (edge_dist as f32 / border_thickness as f32);
    let shape = if edge_dist < 2 {
        0.92
    } else {
        norm * norm * 0.72
    };
    let intensity = shape * (0.62 + 0.38 * pulse.clamp(0.0, 1.0));
    (intensity.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Formatea el subtítulo secundario mostrado dentro de la píldora flotante superior.
pub fn format_overlay_subtitle(action_label: &str) -> String {
    let trimmed = action_label.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("Pulsa Esc para salir") {
        "IA activa".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Función de distancia con signo (SDF) analítica para un rectángulo redondeado en píxeles.
pub fn sd_round_rect(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = 0.5 * (x0 + x1);
    let cy = 0.5 * (y0 + y1);
    let hx = (0.5 * (x1 - x0)).max(0.0);
    let hy = (0.5 * (y1 - y0)).max(0.0);
    let rc = r.min(hx).min(hy).max(0.0);
    let qx = (px - cx).abs() - (hx - rc);
    let qy = (py - cy).abs() - (hy - rc);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rc
}

/// Registra el HWND y PID principales de Cockpit para excluirlo de capturas e inspección UIA.
pub fn register_cockpit_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let pid = std::process::id();
    COCKPIT_HWND.store(hwnd, Ordering::Release);
    COCKPIT_PID.store(pid, Ordering::Release);
    let mut st = load_state();
    st.cockpit_hwnd = hwnd as usize;
    st.cockpit_pid = pid;
    save_state(&st);
}

/// Devuelve `(cockpit_hwnd, cockpit_pid)` desde atómicos en memoria o desde el estado compartido.
pub fn cockpit_window_identity() -> (usize, u32) {
    let hwnd = COCKPIT_HWND.load(Ordering::Acquire) as usize;
    let pid = COCKPIT_PID.load(Ordering::Acquire);
    if hwnd != 0 && pid != 0 {
        return (hwnd, pid);
    }
    let st = load_state();
    (st.cockpit_hwnd, st.cockpit_pid)
}

/// Comprueba rápidamente que el usuario no haya cancelado Control PC mediante `Escape`.
pub fn check_not_aborted() -> Result<(), String> {
    let st = load_state();
    if st.aborted {
        let reason = st
            .abort_reason
            .unwrap_or_else(|| "Usuario presionó Escape".to_string());
        return Err(format!(
            "Control PC detenido por el usuario ({reason}). Detén cualquier herramienta pc_* y avisa al usuario."
        ));
    }
    Ok(())
}

/// Marca Control PC como abortado por el usuario y oculta el overlay inmediatamente.
pub fn abort_pc_control(reason: &str) {
    let mut st = load_state();
    st.active = false;
    st.aborted = true;
    st.abort_reason = Some(reason.to_string());
    st.updated_at_ms = now_ms();
    save_state(&st);

    #[cfg(target_os = "windows")]
    {
        win_wndproc::deactivate_local_overlay(COCKPIT_HWND.load(Ordering::Acquire));
        win_ffi::post_to_tray(WM_PC_CONTROL_STOP);
    }
}

/// Limpia cualquier estado previo de aborto por `Escape` al iniciar un turno nuevo.
pub fn clear_pc_control_abort() {
    let mut st = load_state();
    if st.aborted || st.abort_reason.is_some() {
        st.aborted = false;
        st.abort_reason = None;
        save_state(&st);
    }
}

/// Finaliza limpiamente el overlay de Control PC sin marcar error de aborto.
pub fn notify_stop_pc_control(clear_abort: bool) {
    let mut st = load_state();
    let was_active = st.active;
    st.active = false;
    if clear_abort {
        st.aborted = false;
        st.abort_reason = None;
    }
    st.updated_at_ms = now_ms();
    save_state(&st);

    #[cfg(target_os = "windows")]
    {
        let main_hwnd = COCKPIT_HWND.load(Ordering::Acquire);
        if was_active || win_hook::is_local_overlay_active() {
            win_wndproc::deactivate_local_overlay(main_hwnd);
            win_ffi::post_to_tray(WM_PC_CONTROL_STOP);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = was_active;
}

#[cfg(target_os = "windows")]
use super::win_hook;

/// Activa el overlay de Control PC y la exclusión de captura antes de ejecutar cualquier `pc_*`.
pub fn begin_pc_action(action_label: &str) -> Result<(), String> {
    let mut st = load_state();
    if st.aborted {
        let reason = st
            .abort_reason
            .unwrap_or_else(|| "Usuario presionó Escape".to_string());
        return Err(format!(
            "Control PC detenido por el usuario ({reason}). Detén cualquier herramienta pc_* y avisa al usuario."
        ));
    }
    let now = now_ms();
    let was_active = st.active && (now - st.updated_at_ms) < IDLE_TIMEOUT_MS;
    st.active = true;
    st.action_label = action_label.chars().take(72).collect();
    st.updated_at_ms = now;
    save_state(&st);

    #[cfg(target_os = "windows")]
    {
        if !win_ffi::send_pulse_to_tray() {
            win_wndproc::activate_local_overlay(0, &st.action_label);
        }
        if !was_active {
            std::thread::sleep(std::time::Duration::from_millis(45));
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = was_active;

    check_not_aborted()
}

/// Invocado desde `tray_wnd_proc` de la GUI al recibir `WM_PC_CONTROL_PULSE`.
pub fn handle_tray_pulse(main_hwnd: isize) {
    if main_hwnd != 0 {
        COCKPIT_HWND.store(main_hwnd, Ordering::Release);
        COCKPIT_PID.store(std::process::id(), Ordering::Release);
    }
    #[cfg(target_os = "windows")]
    {
        let st = load_state();
        if st.aborted {
            win_wndproc::deactivate_local_overlay(main_hwnd);
            return;
        }
        let label = if st.action_label.trim().is_empty() {
            "Pulsa Esc para salir".to_string()
        } else {
            st.action_label
        };
        win_wndproc::activate_local_overlay(main_hwnd, &label);
    }
}

/// Invocado desde `tray_wnd_proc` de la GUI al recibir `WM_PC_CONTROL_STOP` o salir.
pub fn handle_tray_stop(main_hwnd: isize) {
    #[cfg(target_os = "windows")]
    {
        win_wndproc::deactivate_local_overlay(main_hwnd);
    }
    #[cfg(not(target_os = "windows"))]
    let _ = main_hwnd;
}
