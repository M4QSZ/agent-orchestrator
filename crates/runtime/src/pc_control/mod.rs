//! Control de escritorio y visión de pantalla para que los agentes puedan observar
//! e interactuar con el sistema operativo sin dependencias externas en tiempo de ejecución.
//!
//! En Windows utiliza Win32 nativo (`BitBlt`, `EnumWindows`, `SendInput`, UI Automation COM).
//! En macOS utiliza `screencapture`, CoreGraphics (`CGEvent`) y Accessibility (`System Events` JXA).
//! En Linux utiliza `grim`/`scrot`, `wmctrl`/`xdotool`/`hyprctl`/`swaymsg`, `ydotool`/`wtype` y AT-SPI2.

mod diff;
mod hotkeys;
pub mod ocr;
mod types;
mod ui_resolver;

#[cfg(target_os = "windows")]
mod win_capture;
#[cfg(target_os = "windows")]
mod win_ffi;
#[cfg(target_os = "windows")]
mod win_input;
#[cfg(target_os = "windows")]
mod win_uia;
#[cfg(target_os = "windows")]
mod win_uia_bg;
#[cfg(target_os = "windows")]
mod win_windows;

#[cfg(target_os = "macos")]
pub(crate) mod macos_native;
#[cfg(not(target_os = "windows"))]
mod unix_desktop;
#[cfg(not(target_os = "windows"))]
mod unix_input_extra;

#[cfg(target_os = "macos")]
pub(crate) use unix_desktop::macos_preflight_screen_capture;

#[cfg(test)]
mod tests;

pub use diff::compute_rgb_diff_bbox;
pub use hotkeys::parse_hotkey_vks;
pub use types::{
    MouseAction, ScreenCapture, ScreenDiffCapture, UiControlNode, UiTreeSnapshot, WindowInfo,
    map_image_to_screen, map_normalized_1000_to_screen,
};
pub use ocr::{ocr_screen_nodes, parse_ocr_tsv};
pub use ui_resolver::{
    act_on_ui_control, act_on_ui_control_with_confirm, cached_ui_tree, find_best_ui_node,
    is_destructive_target, is_sensitive_control, parse_element_ref_id, store_cached_ui_tree,
};

/// Returns `true` when OS accessibility control is permitted (macOS AXIsProcessTrusted; always true on Win/Linux).
pub fn is_accessibility_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos_native::is_accessibility_trusted()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Returns `true` when OS screen capture is permitted (macOS CGPreflightScreenCaptureAccess; true on Win/Linux).
pub fn is_screen_capture_granted() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos_preflight_screen_capture()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Devuelve los límites virtuales de pantalla `(x, y, ancho, alto)`.
#[allow(dead_code)]
pub fn screen_bounds() -> (i32, i32, i32, i32) {
    #[cfg(target_os = "windows")]
    {
        win_ffi::virtual_bounds()
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_desktop::screen_bounds()
    }
}

/// Captura la pantalla completa escalada a `max_width` con calidad JPEG estándar (72).
pub fn capture_screen(max_width: u32) -> Result<ScreenCapture, String> {
    capture_screen_opt(max_width, 72, None)
}

/// Captura la pantalla completa o una región opcional con control de ancho máximo y calidad JPEG.
pub fn capture_screen_opt(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenCapture, String> {
    #[cfg(target_os = "windows")]
    {
        win_capture::capture_screen(max_width, jpeg_quality, region)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_desktop::capture_screen(max_width, jpeg_quality, region)
    }
}

/// Captura diferencial silenciosa sin activar el overlay (para visión adaptativa de Live Voice).
pub fn capture_screen_diff_quiet(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenDiffCapture, String> {
    #[cfg(target_os = "windows")]
    {
        win_capture::capture_screen_diff_quiet(max_width, jpeg_quality, region)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_desktop::capture_screen_diff_quiet(max_width, jpeg_quality, region)
    }
}

/// Captura silenciosa de pantalla sin activar el overlay (para visión adaptativa de Live Voice).
pub fn capture_screen_opt_quiet(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenCapture, String> {
    #[cfg(target_os = "windows")]
    {
        win_capture::capture_screen_quiet(max_width, jpeg_quality, region)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_desktop::capture_screen_quiet(max_width, jpeg_quality, region)
    }
}

/// Captura diferencial de pantalla: devuelve `Unchanged` si casi no cambió o recorta el área modificada.
pub fn capture_screen_diff(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenDiffCapture, String> {
    #[cfg(target_os = "windows")]
    {
        win_capture::capture_screen_diff(max_width, jpeg_quality, region)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_desktop::capture_screen_diff(max_width, jpeg_quality, region)
    }
}

#[allow(dead_code)]
pub(crate) fn try_uia_background_act(
    window_query: Option<&str>,
    target: &str,
    control_type: Option<&str>,
    action: &str,
    text: Option<&str>,
) -> Option<Result<String, String>> {
    #[cfg(target_os = "windows")]
    {
        win_uia_bg::try_uia_background_act(window_query, target, control_type, action, text)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_desktop::try_background_act(window_query, target, control_type, action, text)
    }
}

pub(crate) fn try_uia_background_act_on_node(
    window_title: &str,
    node: &UiControlNode,
    action: &str,
    text: Option<&str>,
) -> Option<Result<String, String>> {
    #[cfg(target_os = "windows")]
    {
        win_uia_bg::try_uia_background_act_on_node(window_title, node, action, text)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_desktop::try_background_act(
            Some(window_title),
            &node.name,
            Some(&node.control_type),
            action,
            text,
        )
    }
}

/// Inspecciona el árbol UI sin disparar el overlay ni pulso visual (para contexto del agente Dive In).
pub fn inspect_ui_tree_quiet(
    window_query: Option<&str>,
    max_nodes: usize,
) -> Result<UiTreeSnapshot, String> {
    let res = {
        #[cfg(target_os = "windows")]
        {
            win_uia::inspect_ui_tree_quiet(window_query, max_nodes)
        }
        #[cfg(not(target_os = "windows"))]
        {
            unix_desktop::inspect_ui_tree(window_query, max_nodes)
        }
    };
    if let Ok(ref snap) = res {
        ui_resolver::store_cached_ui_tree(snap.clone());
    }
    res
}

/// Inspecciona el árbol de controles accesibles de la ventana activa o coincidente con `window_query`.
/// Cachea el resultado en memoria para permitir targeting instantáneo `#id` en `pc_act` sin recapturar.
pub fn inspect_ui_tree(
    window_query: Option<&str>,
    max_nodes: usize,
) -> Result<UiTreeSnapshot, String> {
    let res = {
        #[cfg(target_os = "windows")]
        {
            win_uia::inspect_ui_tree(window_query, max_nodes)
        }
        #[cfg(not(target_os = "windows"))]
        {
            unix_desktop::inspect_ui_tree(window_query, max_nodes)
        }
    };
    if let Ok(ref snap) = res {
        ui_resolver::store_cached_ui_tree(snap.clone());
    }
    res
}

/// Lista las ventanas visibles de escritorio (excluyendo la propia ventana y overlays de Cockpit).
pub fn list_windows() -> Vec<WindowInfo> {
    #[cfg(target_os = "windows")]
    {
        win_windows::list_windows()
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_desktop::list_windows()
    }
}

/// Lleva al primer plano la primera ventana visible cuyo título contenga `query`.
pub fn focus_window(query: &str) -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        win_windows::focus_window(query)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_desktop::focus_window(query)
    }
}

/// Ejecuta una acción de ratón (mover, clic, doble clic, clic derecho, arrastrar o scroll).
pub fn mouse_action(
    action: MouseAction,
    x: i32,
    y: i32,
    end_x: Option<i32>,
    end_y: Option<i32>,
    scroll_delta: i32,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win_input::mouse_action(action, x, y, end_x, end_y, scroll_delta)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let orig = (!matches!(action, MouseAction::Move)).then(unix_input_extra::cursor_position).flatten();
        let res = unix_desktop::mouse_action(action, x, y, end_x, end_y, scroll_delta);
        if res.is_ok() {
            unix_input_extra::restore_linux_cursor(orig);
        }
        res
    }
}

/// Escribe texto Unicode y/o pulsa una combinación de teclas en la ventana activa no-Cockpit.
pub fn keyboard_action(text: Option<&str>, keys: Option<&str>) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let lbl = match (keys, text) {
            (Some(k), _) => format!("Atajo {k}"),
            (None, Some(_)) => "Escribiendo texto".to_string(),
            _ => "Entrada de teclado".to_string(),
        };
        crate::pc_overlay::begin_pc_action(&lbl)?;
        win_windows::ensure_non_cockpit_foreground();
        crate::pc_overlay::wait_if_user_yielding(1_200)?;
        let _fg_guard = crate::pc_overlay::begin_foreground_input_guard();
        if let Some(t) = text {
            win_input::type_text(t);
        }
        if let Some(k) = keys {
            win_input::press_hotkey(k)?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        if text.is_none()
            && let Some(k) = keys
            && let Some(res) = unix_input_extra::try_unix_media_hotkey(k)
        {
            return res;
        }
        #[cfg(not(target_os = "macos"))]
        let normalized_keys = keys.map(unix_input_extra::normalize_linux_combo);
        #[cfg(not(target_os = "macos"))]
        let keys_ref = normalized_keys.as_deref();
        #[cfg(target_os = "macos")]
        let keys_ref = keys;
        unix_desktop::keyboard_action(text, keys_ref)
    }
}

/// Captura los HWNDs visibles de consolas del usuario para no ocultarlos por accidente.
pub fn snapshot_visible_console_hwnds() -> std::collections::HashSet<usize> {
    #[cfg(target_os = "windows")]
    {
        win_windows::snapshot_visible_console_hwnds()
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::collections::HashSet::new()
    }
}

/// Oculta ventanas de consola nuevas propiedad de `root_pids` (o sus descendientes).
pub fn hide_new_console_windows_for_roots(
    root_pids: &[u32],
    ignored_hwnds: &mut std::collections::HashSet<usize>,
) -> usize {
    #[cfg(target_os = "windows")]
    {
        win_windows::hide_new_console_windows_for_roots(root_pids, ignored_hwnds)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (root_pids, ignored_hwnds);
        0
    }
}

/// Oculta cualquier ventana de consola visible propiedad de los PIDs indicados.
#[allow(dead_code)]
pub fn hide_console_windows_for_roots(root_pids: &[u32]) -> usize {
    #[cfg(target_os = "windows")]
    {
        win_windows::hide_console_windows_for_roots(root_pids)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = root_pids;
        0
    }
}

/// Arranca en Windows un supresor reactivo (`SetWinEventHook`) que oculta al instante
/// ventanas de consola (`conhost` / Windows Terminal) nacidas de `agy` o Cockpit sin tocar terminales del usuario.
pub fn start_windows_console_suppressor() {
    #[cfg(target_os = "windows")]
    {
        win_windows::start_windows_console_suppressor();
    }
}

/// Exime del supresor de consolas en Windows a una terminal externa abierta explícitamente por el usuario.
pub fn allow_external_console_pid(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        win_windows::allow_external_console_pid(pid);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = pid;
    }
}

/// Devuelve la posición actual del cursor físico en píxeles de pantalla si el SO la expone.
pub fn cursor_position() -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        win_input::current_cursor_position()
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_input_extra::cursor_position()
    }
}

/// Abre una aplicación, archivo o URL usando el lanzador nativo del sistema operativo.
pub fn launch_app(target: &str) -> Result<(), String> {
    let clean = target.trim();
    if clean.is_empty() {
        return Err("Target application or URL cannot be empty".into());
    }
    if clean.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Err("Target application or URL contains invalid control characters".into());
    }
    crate::pc_overlay::begin_pc_action(&format!("Abriendo {clean}"))?;

    #[cfg(target_os = "windows")]
    {
        // Usar Win32 ShellExecuteW directamente evita cualquier inyección de comandos vía `cmd.exe /C start`.
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let file: Vec<u16> = clean.encode_utf16().chain(std::iter::once(0)).collect();
        let rc = unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1, // SW_SHOWNORMAL
            )
        };
        if rc > 32 {
            Ok(())
        } else {
            Err(format!("No se pudo abrir `{clean}` (ShellExecuteW={rc})."))
        }
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(clean)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(clean)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
