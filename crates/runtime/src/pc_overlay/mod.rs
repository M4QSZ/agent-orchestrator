//! Overlay visual nativo de Control PC (borde perimetral + píldora `"Control PC"`),
//! interruptor global `Escape` (`WH_KEYBOARD_LL`) y exclusión de captura (`WDA_EXCLUDEFROMCAPTURE`).

mod state;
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
mod win_wndproc;
#[cfg(test)]
mod tests;

pub use state::{
    abort_pc_control, begin_pc_action, check_not_aborted, clear_pc_control_abort,
    cockpit_window_identity, compute_glow_edge_alpha, format_overlay_subtitle, handle_tray_pulse,
    handle_tray_stop, is_internal_overlay_class, load_state, notify_stop_pc_control,
    register_cockpit_window, sd_round_rect, PcControlState, GLOW_WINDOW_CLASS, PILL_WINDOW_CLASS,
    TRAY_WINDOW_CLASS, WM_PC_CONTROL_PULSE, WM_PC_CONTROL_STOP,
};
