//! Estado compartido entre procesos, geometría SDF y coordinación de Control PC.

// cockpit-size: El estado persistido y sus transiciones comparten invariantes de aborto,
// visibilidad y marcas de tiempo que dependen del mismo acceso privado a save_state.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, AtomicIsize, AtomicU32, Ordering};
use std::time::SystemTime;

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
pub const CURSOR_WINDOW_CLASS: &str = "CockpitPcCursorOverlay";
pub const TARGET_WINDOW_CLASS: &str = "CockpitPcTargetOverlay";

const STATE_FILE: &str = "pc_control_state.json";
pub(super) const IDLE_TIMEOUT_MS: i64 = 12_000;

static COCKPIT_HWND: AtomicIsize = AtomicIsize::new(0);
static COCKPIT_PID: AtomicU32 = AtomicU32::new(0);
static THEME_ACCENT_HEX: AtomicU32 = AtomicU32::new(super::cursor_render::DEFAULT_CURSOR_ACCENT_HEX);
static THEME_GLOW_HEX: AtomicU32 = AtomicU32::new(super::cursor_render::DEFAULT_CURSOR_GLOW_HEX);
static SYNTHETIC_INPUT_UNTIL_MS: AtomicI64 = AtomicI64::new(0);
static FOREGROUND_INPUT_DEPTH: AtomicU32 = AtomicU32::new(0);
static USER_YIELD_UNTIL_MS: AtomicI64 = AtomicI64::new(0);

/// RAII guard marking an active foreground physical `SendInput` burst so low-level hooks
/// ignore background/UIA3 work and never lock out the user's cursor during normal browsing.
pub struct ForegroundInputGuard;

impl Drop for ForegroundInputGuard {
    fn drop(&mut self) {
        FOREGROUND_INPUT_DEPTH.fetch_sub(1, Ordering::AcqRel);
    }
}

pub fn begin_foreground_input_guard() -> ForegroundInputGuard {
    FOREGROUND_INPUT_DEPTH.fetch_add(1, Ordering::AcqRel);
    ForegroundInputGuard
}

pub fn is_foreground_input_in_flight() -> bool {
    FOREGROUND_INPUT_DEPTH.load(Ordering::Acquire) > 0
}

pub fn mark_synthetic_input_window(duration_ms: i64) {
    let until = now_ms().saturating_add(duration_ms.max(0));
    SYNTHETIC_INPUT_UNTIL_MS.fetch_max(until, Ordering::AcqRel);
}

pub fn is_synthetic_input_active() -> bool {
    now_ms() <= SYNTHETIC_INPUT_UNTIL_MS.load(Ordering::Acquire)
}

pub fn note_user_pointer_activity(yield_ms: i64) {
    let until = now_ms().saturating_add(yield_ms.clamp(200, 5_000));
    USER_YIELD_UNTIL_MS.fetch_max(until, Ordering::AcqRel);
}

pub fn is_user_yielding() -> bool {
    now_ms() < USER_YIELD_UNTIL_MS.load(Ordering::Acquire)
}

pub fn clear_user_yield() {
    USER_YIELD_UNTIL_MS.store(0, Ordering::Release);
}

/// Yields briefly (in 30ms slices) while the user is actively moving their physical cursor or typing
/// right before a foreground `SendInput` burst—never locking `paused_by_user` and exiting immediately on `Esc`.
pub fn wait_if_user_yielding(max_wait_ms: u64) -> Result<(), String> {
    let deadline = std::time::Instant::now()
        + std::time::Duration::from_millis(max_wait_ms.min(3_000));
    while is_user_yielding() {
        check_not_aborted()?;
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    check_not_aborted()
}
/// Serializes read-modify-write cycles on `pc_control_state.json` so low-level hooks (`Esc` / mouse takeover)
/// can never be overwritten by a concurrent `begin_pc_action` or `set_cursor_target` save.
static STATE_IO_LOCK: Mutex<()> = Mutex::new(());

fn update_state<R>(f: impl FnOnce(&mut PcControlState) -> (bool, R)) -> R {
    let _guard = STATE_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = load_state();
    let (dirty, ret) = f(&mut st);
    if dirty {
        save_state(&st);
    }
    ret
}

fn default_true() -> bool {
    true
}

fn default_accent_hex() -> u32 {
    super::cursor_render::DEFAULT_CURSOR_ACCENT_HEX
}

fn default_glow_hex() -> u32 {
    super::cursor_render::DEFAULT_CURSOR_GLOW_HEX
}

fn default_speed_preset() -> u8 {
    1
}

/// Estado persistido de la sesión activa de Control PC, cursor animado y colores del tema.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PcControlState {
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub action_label: String,
    #[serde(default)]
    pub updated_at_ms: i64,
    #[serde(default)]
    pub aborted: bool,
    #[serde(default)]
    pub abort_reason: Option<String>,
    #[serde(default)]
    pub paused_by_user: bool,
    #[serde(default)]
    pub pause_reason: Option<String>,
    #[serde(default)]
    pub guide_only: bool,
    /// Velocidad de ejecución/vuelo del cursor: `0 = Precise`, `1 = Default`, `2 = Fastest`.
    #[serde(default = "default_speed_preset")]
    pub speed_preset: u8,
    #[serde(default)]
    pub annotation_rect: Option<[i32; 4]>,
    #[serde(default)]
    pub annotation_label: String,
    #[serde(default)]
    pub annotation_expires_ms: i64,
    #[serde(default)]
    pub cockpit_hwnd: usize,
    #[serde(default)]
    pub cockpit_pid: u32,
    #[serde(default)]
    pub cursor_x: i32,
    #[serde(default)]
    pub cursor_y: i32,
    #[serde(default)]
    pub cursor_visible: bool,
    #[serde(default)]
    pub click_seq: u64,
    #[serde(default)]
    pub cursor_action: String,
    #[serde(default)]
    pub target_rect: Option<[i32; 4]>,
    #[serde(default = "default_accent_hex")]
    pub theme_accent_hex: u32,
    #[serde(default = "default_glow_hex")]
    pub theme_glow_hex: u32,
    #[serde(default = "default_true")]
    pub theme_is_dark: bool,
    #[serde(default = "default_true")]
    pub custom_cursor_enabled: bool,
    #[serde(default = "default_true")]
    pub cursor_glow_enabled: bool,
    #[serde(default = "default_true")]
    pub confirm_destructive: bool,
    #[serde(default)]
    pub voice_active: bool,
    /// Cuando `true`, el HUD flotante GPUI de mascota reemplaza la píldora oscura nativa en Modo Dive In.
    #[serde(default)]
    pub dive_in_pet_hud: bool,
}

impl Default for PcControlState {
    fn default() -> Self {
        Self {
            active: false,
            action_label: String::new(),
            updated_at_ms: 0,
            aborted: false,
            abort_reason: None,
            paused_by_user: false,
            pause_reason: None,
            guide_only: false,
            speed_preset: default_speed_preset(),
            annotation_rect: None,
            annotation_label: String::new(),
            annotation_expires_ms: 0,
            cockpit_hwnd: 0,
            cockpit_pid: 0,
            cursor_x: 0,
            cursor_y: 0,
            cursor_visible: false,
            click_seq: 0,
            cursor_action: String::new(),
            target_rect: None,
            theme_accent_hex: default_accent_hex(),
            theme_glow_hex: default_glow_hex(),
            theme_is_dark: true,
            custom_cursor_enabled: true,
            cursor_glow_enabled: true,
            confirm_destructive: true,
            voice_active: false,
            dive_in_pet_hud: false,
        }
    }
}

fn state_path() -> PathBuf {
    app_data_dir().join(STATE_FILE)
}

fn file_stamp(meta: &std::fs::Metadata) -> (Option<SystemTime>, u64, u64) {
    #[cfg(unix)]
    let ino = {
        use std::os::unix::fs::MetadataExt;
        meta.ino()
    };
    #[cfg(not(unix))]
    let ino = 0u64;
    (meta.modified().ok(), meta.len(), ino)
}

fn load_state_from_path(path: &Path) -> PcControlState {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<PcControlState>(&s).ok())
        .unwrap_or_default()
}

pub(super) fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl PcControlState {
    /// Returns `true` when Dive In Mode is actively live at timestamp `now_ms`.
    pub fn is_live_at(&self, now_ms: i64) -> bool {
        if !self.active || self.aborted {
            return false;
        }
        self.dive_in_pet_hud || (now_ms.saturating_sub(self.updated_at_ms) <= IDLE_TIMEOUT_MS)
    }

    /// Returns `true` when Dive In Mode is actively live right now.
    pub fn is_live_now(&self) -> bool {
        self.is_live_at(now_ms())
    }

    /// Returns the active bounding-box highlight rect (explicit `pc_annotate` callout if not expired,
    /// otherwise the current Accessibility `target_rect`).
    pub fn active_highlight_rect(&self, now_ms: i64) -> Option<[i32; 4]> {
        if let Some(rect) = self.annotation_rect
            && self.annotation_expires_ms > now_ms
        {
            return Some(rect);
        }
        self.target_rect
    }

    /// Cheap metadata stamp `(modified, len, ino)` for `pc_control_state.json`, or `None` if absent.
    pub fn current_file_stamp() -> Option<(Option<SystemTime>, u64, u64)> {
        std::fs::metadata(state_path()).ok().map(|m| file_stamp(&m))
    }

    /// Off-thread probe for `path`: skips opening/parsing JSON when the file is absent or its
    /// metadata stamp matches `last_inactive_stamp` from a prior inactive read.
    pub fn probe_path_is_live(
        path: &Path,
        last_inactive_stamp: &mut Option<(Option<SystemTime>, u64, u64)>,
        now_ms: i64,
    ) -> bool {
        let Ok(meta) = std::fs::metadata(path) else {
            *last_inactive_stamp = None;
            return false;
        };
        let stamp = file_stamp(&meta);
        if last_inactive_stamp.as_ref() == Some(&stamp) {
            return false;
        }
        let st = load_state_from_path(path);
        if st.is_live_at(now_ms) {
            *last_inactive_stamp = None;
            true
        } else {
            *last_inactive_stamp = Some(stamp);
            false
        }
    }

    /// Off-thread probe for Cockpit's `pc_control_state.json` (zero main-thread wakeups while idle).
    pub fn background_probe_is_live(
        last_inactive_stamp: &mut Option<(Option<SystemTime>, u64, u64)>,
    ) -> bool {
        Self::probe_path_is_live(&state_path(), last_inactive_stamp, now_ms())
    }
}

/// Carga el estado compartido de Control PC desde disco.
pub fn load_state() -> PcControlState {
    load_state_from_path(&state_path())
}

pub(super) type StateCache = Option<(Option<(Option<SystemTime>, u64, u64)>, PcControlState)>;

pub(super) fn load_state_cached_from_path(
    path: &Path,
    cache: &mut StateCache,
) -> PcControlState {
    let stamp = std::fs::metadata(path).ok().map(|m| file_stamp(&m));
    if let Some((cached_stamp, cached_state)) = cache.as_ref()
        && *cached_stamp == stamp
    {
        return cached_state.clone();
    }
    let state = if stamp.is_some() {
        load_state_from_path(path)
    } else {
        PcControlState::default()
    };
    *cache = Some((stamp, state.clone()));
    state
}

pub(super) fn load_state_cached(cache: &mut StateCache) -> PcControlState {
    load_state_cached_from_path(&state_path(), cache)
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
        GLOW_WINDOW_CLASS
            | PILL_WINDOW_CLASS
            | TRAY_WINDOW_CLASS
            | CURSOR_WINDOW_CLASS
            | TARGET_WINDOW_CLASS
    )
}

/// Sincroniza el color de acento y resplandor del tema activo de Cockpit hacia el cursor y overlay.
pub fn set_theme_colors(accent_hex: u32, is_dark: bool) {
    let accent = accent_hex & 0x00ff_ffff;
    let glow = super::cursor_render::derive_glow_hex(accent);
    THEME_ACCENT_HEX.store(accent, Ordering::Release);
    THEME_GLOW_HEX.store(glow, Ordering::Release);
    let mut st = load_state();
    if st.theme_accent_hex != accent || st.theme_glow_hex != glow || st.theme_is_dark != is_dark {
        st.theme_accent_hex = accent;
        st.theme_glow_hex = glow;
        st.theme_is_dark = is_dark;
        save_state(&st);
    }
}

/// Devuelve `(accent_hex, glow_hex)` del tema sincronizado.
pub fn current_theme_colors() -> (u32, u32) {
    let a = THEME_ACCENT_HEX.load(Ordering::Acquire);
    let g = THEME_GLOW_HEX.load(Ordering::Acquire);
    if a != 0 {
        return (a, g);
    }
    let st = load_state();
    (st.theme_accent_hex, st.theme_glow_hex)
}

/// Actualiza las preferencias persistidas del cursor personalizado de Cockpit y seguridad.
pub fn set_cursor_preferences(
    custom_cursor_enabled: bool,
    cursor_glow_enabled: bool,
    confirm_destructive: bool,
) {
    let mut st = load_state();
    if st.custom_cursor_enabled != custom_cursor_enabled
        || st.cursor_glow_enabled != cursor_glow_enabled
        || st.confirm_destructive != confirm_destructive
    {
        st.custom_cursor_enabled = custom_cursor_enabled;
        st.cursor_glow_enabled = cursor_glow_enabled;
        st.confirm_destructive = confirm_destructive;
        save_state(&st);
    }
}

/// Actualiza si Voz en Vivo está controlando/escuchando activamente para pulsar el halo del cursor.
pub fn set_voice_cursor_pulse(active: bool) {
    update_state(|st| {
        if st.voice_active != active {
            st.voice_active = active;
            (true, ())
        } else {
            (false, ())
        }
    });
}

/// Mueve el cursor animado de Cockpit al destino `(x, y)` (en coordenadas de pantalla top-left),
/// opcionalmente destacando un rectángulo de control accesible `[x, y, w, h]` y disparando onda de clic.
pub fn set_cursor_target(
    x: i32,
    y: i32,
    target_rect: Option<[i32; 4]>,
    action_kind: &str,
    is_click: bool,
) {
    let Some(label) = update_state(|st| {
        if st.aborted || st.paused_by_user {
            return (false, None);
        }
        st.active = true;
        st.cursor_visible = st.custom_cursor_enabled;
        st.cursor_x = x;
        st.cursor_y = y;
        st.target_rect = target_rect;
        st.cursor_action = action_kind.chars().take(24).collect();
        if is_click {
            st.click_seq = st.click_seq.saturating_add(1);
        }
        st.updated_at_ms = now_ms();
        (true, Some(st.action_label.clone()))
    }) else {
        return;
    };

    #[cfg(target_os = "windows")]
    {
        if !win_ffi::send_pulse_to_tray() {
            win_wndproc::activate_local_overlay(0, &label);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = label;
}

/// Ejecuta una demostración corta del cursor con resplandor en pantalla (sin hacer clic real).
pub fn trigger_cursor_demo(x: i32, y: i32, action_label: &str) {
    clear_pc_control_abort();
    let mut st = load_state();
    st.active = true;
    st.aborted = false;
    st.abort_reason = None;
    st.cursor_visible = true;
    st.cursor_x = x;
    st.cursor_y = y;
    st.target_rect = Some([x.saturating_sub(24), y.saturating_sub(16), 140, 44]);
    st.cursor_action = "demo".into();
    st.action_label = action_label.chars().take(72).collect();
    st.click_seq = st.click_seq.saturating_add(1);
    st.updated_at_ms = now_ms();
    save_state(&st);

    #[cfg(target_os = "windows")]
    {
        if !win_ffi::send_pulse_to_tray() {
            win_wndproc::activate_local_overlay(0, &st.action_label);
        }
    }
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

/// Actualiza si Modo Guía (solo señalar/anotar, sin clics ni teclado) está activo.
pub fn set_guide_only(guide_only: bool) {
    let mut st = load_state();
    if st.guide_only != guide_only {
        st.guide_only = guide_only;
        save_state(&st);
    }
}

/// Actualiza la velocidad de vuelo del cursor (`0 = Precise`, `1 = Default`, `2 = Fastest`).
pub fn set_speed_preset(preset: u8) {
    let clamped = preset.min(2);
    let mut st = load_state();
    if st.speed_preset != clamped {
        st.speed_preset = clamped;
        save_state(&st);
    }
}

/// Muestra una anotación visual (caja brillante + etiqueta corta + cursor guía) sin hacer clic.
pub fn set_annotation(rect: [i32; 4], label: &str, ttl_ms: u64) {
    let Some(action_label) = update_state(|st| {
        if st.aborted {
            return (false, None);
        }
        let now = now_ms();
        let ttl = (ttl_ms.clamp(1_000, 15_000)) as i64;
        let clean_lbl: String = label.trim().chars().take(48).collect();
        st.active = true;
        st.annotation_rect = Some(rect);
        st.annotation_label = clean_lbl.clone();
        st.annotation_expires_ms = now.saturating_add(ttl);
        st.cursor_x = rect[0].saturating_add(rect[2] / 2);
        st.cursor_y = rect[1].saturating_add(rect[3] / 2);
        st.cursor_visible = st.custom_cursor_enabled;
        st.cursor_action = "guide".into();
        st.action_label = if clean_lbl.is_empty() {
            "Guía · Elemento destacado".into()
        } else {
            format!("Guía · {clean_lbl}")
        };
        st.updated_at_ms = now;
        (true, Some(st.action_label.clone()))
    }) else {
        return;
    };

    #[cfg(target_os = "windows")]
    {
        if !win_ffi::send_pulse_to_tray() {
            win_wndproc::activate_local_overlay(0, &action_label);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = action_label;
}

/// Limpia cualquier anotación activa en pantalla.
pub fn clear_annotation() {
    update_state(|st| {
        if st.annotation_rect.is_some() || !st.annotation_label.is_empty() {
            st.annotation_rect = None;
            st.annotation_label.clear();
            st.annotation_expires_ms = 0;
            (true, ())
        } else {
            (false, ())
        }
    });
}

/// Activa/desactiva el modo HUD GPUI de mascota en Modo Dive In (suprime la píldora oscura nativa).
pub fn set_dive_in_pet_hud(active: bool) {
    update_state(|st| {
        if st.dive_in_pet_hud != active {
            st.dive_in_pet_hud = active;
            (true, ())
        } else {
            (false, ())
        }
    });
}

/// Activa la presencia viva de Modo Dive In (borde + cursor luminoso en reposo/escucha)
/// para que el usuario vea el overlay y cursor desde el primer instante sin expirar a los 12s.
pub fn activate_dive_in_presence(x: i32, y: i32, label: &str) {
    let saved_label = update_state(|st| {
        let now = now_ms();
        let clean: String = label.trim().chars().take(64).collect();
        st.aborted = false;
        st.abort_reason = None;
        st.paused_by_user = false;
        st.pause_reason = None;
        st.active = true;
        st.dive_in_pet_hud = true;
        st.voice_active = true;
        st.cursor_x = x;
        st.cursor_y = y;
        st.cursor_visible = st.custom_cursor_enabled;
        st.cursor_action = "listening".into();
        st.action_label = if clean.is_empty() {
            "Dive In · Escuchando".into()
        } else {
            clean
        };
        st.updated_at_ms = now;
        (true, st.action_label.clone())
    });

    #[cfg(target_os = "windows")]
    {
        if !win_ffi::send_pulse_to_tray() {
            win_wndproc::activate_local_overlay(0, &saved_label);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = saved_label;
}

/// Pausa de pre-vuelo (ms) antes de disparar un clic físico para que el usuario vea volar
/// el cursor luminoso y el recuadro objetivo antes de la pulsación.
pub fn preflight_pause_ms() -> u64 {
    match load_state().speed_preset {
        0 => 180,
        2 => 60,
        _ => 125,
    }
}

/// Pausa Control PC inmediatamente cuando el usuario toma el control físico del ratón/teclado.
pub fn pause_pc_control_by_user(reason: &str) {
    update_state(|st| {
        if !st.active || st.aborted || st.paused_by_user {
            return (false, ());
        }
        st.paused_by_user = true;
        st.pause_reason = Some(reason.to_string());
        st.action_label = "Pausado · Control humano".into();
        st.updated_at_ms = now_ms();
        (true, ())
    });
}

/// Reanuda Control PC tras una pausa por intervención humana.
pub fn resume_pc_control() {
    update_state(|st| {
        if st.paused_by_user || st.pause_reason.is_some() {
            st.paused_by_user = false;
            st.pause_reason = None;
            st.updated_at_ms = now_ms();
            (true, ())
        } else {
            (false, ())
        }
    });
}

/// Comprueba rápidamente que el usuario no haya cancelado ni pausado Control PC.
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
    if st.paused_by_user {
        let reason = st
            .pause_reason
            .unwrap_or_else(|| "Usuario movió el ratón".to_string());
        return Err(format!(
            "Control PC pausado por intervención humana ({reason}). Cede el control y espera a que el usuario indique continuar."
        ));
    }
    Ok(())
}

/// Marca Control PC como abortado por el usuario y oculta el overlay inmediatamente.
pub fn abort_pc_control(reason: &str) {
    update_state(|st| {
        st.active = false;
        st.cursor_visible = false;
        st.target_rect = None;
        st.aborted = true;
        st.abort_reason = Some(reason.to_string());
        st.updated_at_ms = now_ms();
        (true, ())
    });

    #[cfg(target_os = "windows")]
    {
        win_wndproc::deactivate_local_overlay(COCKPIT_HWND.load(Ordering::Acquire));
        win_ffi::post_to_tray(WM_PC_CONTROL_STOP);
    }
}

/// Limpia cualquier estado previo de aborto o pausa al iniciar un turno nuevo.
pub fn clear_pc_control_abort() {
    update_state(|st| {
        if st.aborted || st.abort_reason.is_some() || st.paused_by_user || st.pause_reason.is_some() {
            st.aborted = false;
            st.abort_reason = None;
            st.paused_by_user = false;
            st.pause_reason = None;
            (true, ())
        } else {
            (false, ())
        }
    });
}

/// Finaliza limpiamente el overlay de Control PC sin marcar error de aborto.
pub fn notify_stop_pc_control(clear_abort: bool) {
    let was_active = update_state(|st| {
        let prev = st.active;
        st.active = false;
        st.cursor_visible = false;
        st.target_rect = None;
        if clear_abort {
            st.aborted = false;
            st.abort_reason = None;
        }
        st.updated_at_ms = now_ms();
        (true, prev)
    });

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
    let (was_active, saved_label) = update_state(|st| {
        if st.aborted {
            let reason = st
                .abort_reason
                .clone()
                .unwrap_or_else(|| "Usuario presionó Escape".to_string());
            return (
                false,
                Err(format!(
                    "Control PC detenido por el usuario ({reason}). Detén cualquier herramienta pc_* y avisa al usuario."
                )),
            );
        }
        if st.paused_by_user {
            let reason = st
                .pause_reason
                .clone()
                .unwrap_or_else(|| "Usuario movió el ratón".to_string());
            return (
                false,
                Err(format!(
                    "Control PC pausado por intervención humana ({reason}). Cede el control y espera a que el usuario indique continuar."
                )),
            );
        }
        let now = now_ms();
        let prev = st.active && (now - st.updated_at_ms) < IDLE_TIMEOUT_MS;
        st.active = true;
        st.action_label = action_label.chars().take(72).collect();
        st.updated_at_ms = now;
        (true, Ok((prev, st.action_label.clone())))
    })?;

    #[cfg(target_os = "windows")]
    {
        if !win_ffi::send_pulse_to_tray() {
            win_wndproc::activate_local_overlay(0, &saved_label);
        }
        if !was_active {
            std::thread::sleep(std::time::Duration::from_millis(45));
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (was_active, saved_label);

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

#[cfg(test)]
mod overlay_state_tests {
    use super::*;

    #[test]
    fn is_live_at_respects_active_aborted_and_idle_timeout() {
        let mut st = PcControlState::default();
        assert!(!st.is_live_at(10_000));

        st.active = true;
        st.updated_at_ms = 10_000;
        assert!(st.is_live_at(10_000));
        assert!(st.is_live_at(10_000 + IDLE_TIMEOUT_MS));
        assert!(!st.is_live_at(10_000 + IDLE_TIMEOUT_MS + 1));

        st.aborted = true;
        assert!(!st.is_live_at(10_000));
    }

    #[test]
    fn probe_path_is_live_caches_inactive_stamp_and_detects_live_transitions() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_pc_overlay_probe_{}_{}",
            std::process::id(),
            now_ms()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("pc_control_state.json");
        let mut inactive_stamp = None;

        // Absent file -> false, stamp remains None.
        assert!(!PcControlState::probe_path_is_live(&path, &mut inactive_stamp, 50_000));
        assert!(inactive_stamp.is_none());

        // Inactive file -> false, caches stamp so subsequent polls skip JSON parse.
        let inactive = PcControlState {
            active: false,
            updated_at_ms: 50_000,
            ..Default::default()
        };
        atomic_write_bytes(&path, &serde_json::to_vec(&inactive).unwrap()).unwrap();
        assert!(!PcControlState::probe_path_is_live(&path, &mut inactive_stamp, 50_000));
        let first_stamp = inactive_stamp;
        assert!(first_stamp.is_some());
        assert!(!PcControlState::probe_path_is_live(&path, &mut inactive_stamp, 50_500));
        assert_eq!(inactive_stamp, first_stamp);

        // Transition to active -> probe returns true and clears inactive stamp.
        let active = PcControlState {
            active: true,
            action_label: "Click button".into(),
            updated_at_ms: 60_000,
            ..Default::default()
        };
        atomic_write_bytes(&path, &serde_json::to_vec(&active).unwrap()).unwrap();
        assert!(PcControlState::probe_path_is_live(&path, &mut inactive_stamp, 61_000));
        assert!(inactive_stamp.is_none());

        // Once expired past IDLE_TIMEOUT_MS -> returns false and caches stamp again.
        assert!(!PcControlState::probe_path_is_live(
            &path,
            &mut inactive_stamp,
            60_000 + IDLE_TIMEOUT_MS + 100
        ));
        assert!(inactive_stamp.is_some());

        // Cached loader reflects disk updates and returns default once removed.
        let mut cache = None;
        let loaded = load_state_cached_from_path(&path, &mut cache);
        assert_eq!(loaded.action_label, "Click button");
        let _ = std::fs::remove_file(&path);
        let loaded_missing = load_state_cached_from_path(&path, &mut cache);
        assert!(!loaded_missing.active);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
