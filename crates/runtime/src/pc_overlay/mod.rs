//! Overlay visual nativo de Modo Dive In (cursor animado con resplandor sincronizado al tema,
//! borde perimetral, píldora flotante `"Dive In"`), interruptor global `Escape`
//! y exclusión de captura (`WDA_EXCLUDEFROMCAPTURE` en Windows / `NSWindowSharingNone` en macOS).

pub mod confirm_gate;
pub mod cursor_flight;
pub mod cursor_render;
#[cfg(target_os = "linux")]
mod linux_overlay;
#[cfg(target_os = "macos")]
mod macos_overlay;
mod state;
#[cfg(target_os = "windows")]
mod win_cursor;
#[cfg(target_os = "windows")]
pub(crate) mod win_ffi;
#[cfg(target_os = "windows")]
mod win_glow;
#[cfg(target_os = "windows")]
mod win_hook;
#[cfg(target_os = "windows")]
mod win_pill;
#[cfg(target_os = "windows")]
mod win_pill_text;
#[cfg(target_os = "windows")]
mod win_target;
#[cfg(target_os = "windows")]
mod win_wndproc;
#[cfg(test)]
mod tests;

pub use cursor_render::{
    CURSOR_CANVAS_LOGICAL, CURSOR_HOTSPOT_LOGICAL, CursorFlight, CursorRenderParams,
    DEFAULT_CURSOR_ACCENT_HEX, DEFAULT_CURSOR_GLOW_HEX, PixelFormat, cg_to_appkit_rect,
    derive_glow_hex, hex_to_rgb_f32, render_cursor_bitmap, render_target_highlight_bitmap,
    sd_cockpit_cursor,
};
pub use confirm_gate::{
    PendingConfirmation, approve_pending_confirmation, deny_pending_confirmation,
    has_pending_confirmation, is_dry_run, pending_confirmation, request_physical_confirmation,
    set_dry_run, wait_for_physical_confirmation,
};
pub use state::{
    CURSOR_WINDOW_CLASS, ForegroundInputGuard, GLOW_WINDOW_CLASS, PILL_WINDOW_CLASS,
    PcControlState, TARGET_WINDOW_CLASS, TRAY_WINDOW_CLASS, WM_PC_CONTROL_PULSE,
    WM_PC_CONTROL_STOP, abort_pc_control, activate_dive_in_presence, begin_foreground_input_guard,
    begin_pc_action, check_not_aborted, clear_annotation, clear_pc_control_abort, clear_user_yield,
    cockpit_window_identity, compute_glow_edge_alpha, current_theme_colors,
    format_overlay_subtitle, handle_tray_pulse, handle_tray_stop, is_foreground_input_in_flight,
    is_internal_overlay_class, is_synthetic_input_active, is_user_yielding, load_state,
    mark_synthetic_input_window, note_user_pointer_activity, notify_stop_pc_control,
    pause_pc_control_by_user, preflight_pause_ms, register_cockpit_window, resume_pc_control,
    sd_round_rect, set_annotation, set_cursor_preferences, set_cursor_target, set_dive_in_pet_hud,
    set_guide_only, set_speed_preset, set_theme_colors, set_voice_cursor_pulse,
    trigger_cursor_demo, wait_if_user_yielding,
};

/// Synchronizes the native desktop cursor/HUD overlay on the UI main thread (macOS & Linux).
/// Returns `true` when active (run at ~30fps) and `false` when idle (poll slowly at ~180ms).
pub fn sync_native_overlay_on_main_thread() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos_overlay::sync_macos_overlay_on_main_thread()
    }
    #[cfg(target_os = "linux")]
    {
        linux_overlay::sync_linux_overlay_on_main_thread()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Hides the native desktop overlay immediately on app shutdown.
pub fn hide_native_overlay_on_main_thread() {
    #[cfg(target_os = "macos")]
    {
        macos_overlay::hide_macos_overlay_on_main_thread();
    }
    #[cfg(target_os = "linux")]
    {
        linux_overlay::hide_linux_overlay_on_main_thread();
    }
}
