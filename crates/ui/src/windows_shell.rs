// cockpit-size: Window discovery and icon fallback must share the native callback context and resource ownership.
//! Integración nativa con el shell de Windows (AppUserModelID e ícono de barra de tareas).
//! Compilado únicamente en `target_os = "windows"`.

#![cfg(target_os = "windows")]

mod legacy_frame;

unsafe extern "C" {
    fn cockpit_blur_sync(hwnd: isize, enable: i32);
    fn cockpit_blur_supported() -> i32;
    fn cockpit_blur_panels(rects: *const f32);
}

static GPU_BLUR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn sync_blur_panels(layout: crate::macos_glass::GlassPanelLayout) {
    let mut rects = [0.0_f32; 8];
    let w = layout.viewport_w.max(1.0);
    let h = layout.viewport_h.max(1.0);
    for (slot, panel) in rects.chunks_exact_mut(4).zip([layout.sidebar, layout.right_panel]) {
        if let Some(p) = panel {
            slot.copy_from_slice(&[
                (p.x / w) as f32,
                (p.y_top / h) as f32,
                ((p.x + p.w) / w) as f32,
                ((p.y_top + p.h) / h) as f32,
            ]);
        }
    }
    // The native layer copies both rectangles synchronously on the UI thread.
    unsafe { cockpit_blur_panels(rects.as_ptr()) };
}

pub(crate) fn gpu_blur_supported() -> bool {
    static SUPPORTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUPPORTED.get_or_init(|| unsafe { cockpit_blur_supported() != 0 })
}

pub(crate) fn gpu_blur_enabled() -> bool {
    GPU_BLUR.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn set_gpu_blur_enabled(enabled: bool) {
    let enabled = enabled && gpu_blur_supported();
    let changed = GPU_BLUR.swap(enabled, std::sync::atomic::Ordering::Relaxed) != enabled;
    let hwnd = current_main_hwnd();
    if changed && hwnd != 0 {
        legacy_frame::refresh_maximized_client(hwnd);
    }
    reapply_windows_backdrop_for_hwnd(hwnd);
}

/// Registra el AppUserModelID explícito del proceso para agrupar ícono y notificaciones en la barra de tareas.
pub(crate) fn set_windows_app_user_model_id() {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
    }
    let app_id: Vec<u16> = "Cockpit.AgentOrchestrator\0".encode_utf16().collect();
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(app_id.as_ptr());
    }
}

/// Embedded multi-size Cockpit `.ico` used as a guaranteed in-memory fallback when a dev or
/// cross-compiled build did not link `cockpit.res`.
const EMBEDDED_COCKPIT_ICO: &[u8] = include_bytes!("../assets/cockpit.ico");

/// Parses the embedded `.ico` bytes into a Win32 `GRPICONDIR` directory and resolves an `HICON`
/// via `LookupIconIdFromDirectoryEx` + `CreateIconFromResourceEx`.
unsafe fn load_embedded_ico_icon(desired_cx: i32, desired_cy: i32) -> isize {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn LookupIconIdFromDirectoryEx(
            presbits: *mut u8,
            ficon: i32,
            cxdesired: i32,
            cydesired: i32,
            flags: u32,
        ) -> i32;
        fn CreateIconFromResourceEx(
            presbits: *mut u8,
            dwressize: u32,
            ficon: i32,
            dwver: u32,
            cxdesired: i32,
            cydesired: i32,
            flags: u32,
        ) -> isize;
    }

    const LR_DEFAULTCOLOR: u32 = 0x0000;
    const ICON_RESOURCE_VERSION: u32 = 0x0003_0000;

    let ico = EMBEDDED_COCKPIT_ICO;
    if ico.len() < 6 {
        return 0;
    }
    let reserved = u16::from_le_bytes([ico[0], ico[1]]);
    let ico_type = u16::from_le_bytes([ico[2], ico[3]]);
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    if reserved != 0 || ico_type != 1 || count == 0 || ico.len() < 6 + count * 16 {
        return 0;
    }

    // Build an in-memory `GRPICONDIR` (6-byte header + 14-byte `GRPICONDIRENTRY` records)
    // where each entry's 2-byte `nId` is its 1-based index into `ico`.
    let mut grp = Vec::with_capacity(6 + count * 14);
    grp.extend_from_slice(&ico[0..6]);
    for idx in 0..count {
        let entry = &ico[6 + idx * 16..6 + (idx + 1) * 16];
        grp.extend_from_slice(&entry[0..12]);
        grp.extend_from_slice(&((idx + 1) as u16).to_le_bytes());
    }

    let id = unsafe {
        LookupIconIdFromDirectoryEx(grp.as_mut_ptr(), 1, desired_cx, desired_cy, LR_DEFAULTCOLOR)
    };
    let chosen_idx = if id >= 1 && (id as usize) <= count {
        (id as usize) - 1
    } else {
        0
    };

    let entry = &ico[6 + chosen_idx * 16..6 + (chosen_idx + 1) * 16];
    let bytes_in_res = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
    let image_offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
    let Some(end) = image_offset.checked_add(bytes_in_res) else {
        return 0;
    };
    if bytes_in_res == 0 || end > ico.len() {
        return 0;
    }

    let mut img_bytes = ico[image_offset..end].to_vec();
    unsafe {
        CreateIconFromResourceEx(
            img_bytes.as_mut_ptr(),
            bytes_in_res as u32,
            1,
            ICON_RESOURCE_VERSION,
            desired_cx,
            desired_cy,
            LR_DEFAULTCOLOR,
        )
    }
}

fn cached_embedded_ico_handles() -> (isize, isize) {
    static EMBEDDED_HANDLES: std::sync::OnceLock<(isize, isize)> = std::sync::OnceLock::new();
    *EMBEDDED_HANDLES.get_or_init(|| unsafe {
        let big48 = load_embedded_ico_icon(48, 48);
        let h_big = if big48 != 0 {
            big48
        } else {
            load_embedded_ico_icon(32, 32)
        };
        let small16 = load_embedded_ico_icon(16, 16);
        let h_small = if small16 != 0 { small16 } else { h_big };
        (h_big, h_small)
    })
}

/// Asigna el ícono embebido del ejecutable a la ventana principal de GPUI y devuelve su `HWND`.
pub(crate) fn apply_windows_taskbar_icon() -> isize {
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetModuleHandleW(lpModuleName: *const u16) -> isize;
        fn IsWindowVisible(hWnd: isize) -> i32;
        fn LoadImageW(
            hInst: isize,
            name: usize,
            r#type: u32,
            cx: i32,
            cy: i32,
            fuLoad: u32,
        ) -> isize;
        fn EnumThreadWindows(
            dwThreadId: u32,
            lpfn: unsafe extern "system" fn(isize, isize) -> i32,
            lParam: isize,
        ) -> i32;
        fn SendMessageW(hWnd: isize, Msg: u32, wParam: usize, lParam: isize) -> isize;
        fn SetClassLongPtrW(hWnd: isize, nIndex: i32, dwNewLong: isize) -> isize;
        fn SetWindowTextW(hWnd: isize, lpString: *const u16) -> i32;
        fn GetWindowLongW(hWnd: isize, nIndex: i32) -> i32;
    }
    const IMAGE_ICON: u32 = 1;
    const LR_DEFAULTSIZE: u32 = 0x0040;
    const LR_SHARED: u32 = 0x8000;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;
    const ICON_SMALL2: usize = 2;
    const GCLP_HICON: i32 = -14;
    const GCLP_HICONSM: i32 = -34;
    const GWL_STYLE: i32 = -16;
    const WS_THICKFRAME: i32 = 0x0004_0000;

    struct FoundWindows {
        visible_main: isize,
        any_main: isize,
        visible: isize,
        any: isize,
    }

    unsafe extern "system" fn enum_cb(hwnd: isize, lparam: isize) -> i32 {
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            if hwnd != 0 && hinst != 0 {
                let is_main = (GetWindowLongW(hwnd, GWL_STYLE) & WS_THICKFRAME) != 0;
                let is_vis = IsWindowVisible(hwnd) != 0;
                if is_main {
                    let big = LoadImageW(hinst, 1, IMAGE_ICON, 48, 48, LR_SHARED);
                    let big32 = LoadImageW(hinst, 1, IMAGE_ICON, 32, 32, LR_SHARED);
                    let fallback = LoadImageW(hinst, 1, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED);
                    let small = LoadImageW(hinst, 1, IMAGE_ICON, 16, 16, LR_SHARED);
                    let mut h_big = if big != 0 {
                        big
                    } else if big32 != 0 {
                        big32
                    } else {
                        fallback
                    };
                    let mut h_small = if small != 0 { small } else { h_big };
                    if h_big == 0 || h_small == 0 {
                        let (emb_big, emb_small) = cached_embedded_ico_handles();
                        if h_big == 0 {
                            h_big = emb_big;
                        }
                        if h_small == 0 {
                            h_small = if emb_small != 0 { emb_small } else { h_big };
                        }
                    }
                    h_big = crate::app_icon::windows::selected(1).unwrap_or(h_big);
                    h_small = crate::app_icon::windows::selected(0).unwrap_or(h_small);
                    if h_big != 0 {
                        SetClassLongPtrW(hwnd, GCLP_HICON, h_big);
                        SendMessageW(hwnd, WM_SETICON, ICON_BIG, h_big);
                    }
                    if h_small != 0 {
                        SetClassLongPtrW(hwnd, GCLP_HICONSM, h_small);
                        SendMessageW(hwnd, WM_SETICON, ICON_SMALL, h_small);
                        SendMessageW(hwnd, WM_SETICON, ICON_SMALL2, h_small);
                    }
                    let title: Vec<u16> = format!("{}\0", crate::window_title()).encode_utf16().collect();
                    SetWindowTextW(hwnd, title.as_ptr());
                }
                if lparam != 0 {
                    let out = &mut *(lparam as *mut FoundWindows);
                    if is_main && is_vis && out.visible_main == 0 {
                        out.visible_main = hwnd;
                    }
                    if is_main && out.any_main == 0 {
                        out.any_main = hwnd;
                    }
                    if is_vis && out.visible == 0 {
                        out.visible = hwnd;
                    }
                    if out.any == 0 {
                        out.any = hwnd;
                    }
                }
            }
        }
        1
    }

    let mut found = FoundWindows {
        visible_main: 0,
        any_main: 0,
        visible: 0,
        any: 0,
    };
    unsafe {
        EnumThreadWindows(
            GetCurrentThreadId(),
            enum_cb,
            (&mut found as *mut FoundWindows) as isize,
        );
    }
    let hwnd = if found.visible_main != 0 {
        found.visible_main
    } else if found.any_main != 0 {
        found.any_main
    } else if found.visible != 0 {
        found.visible
    } else {
        found.any
    };
    if hwnd != 0 && (found.visible_main != 0 || found.any_main != 0) {
        register_main_hwnd(hwnd);
    }
    hwnd
}

/// Registers the authoritative GPUI main `HWND` (from `HasWindowHandle` or `WS_THICKFRAME` scan)
/// and resets cached DWM probe state whenever the active main window handle changes.
pub(crate) fn register_main_hwnd(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let prev = CACHED_MAIN_HWND.swap(hwnd, std::sync::atomic::Ordering::Relaxed);
    if prev != hwnd {
        WCA_CLEARED_HWND.store(0, std::sync::atomic::Ordering::Relaxed);
        if let Ok(mut guard) = LAST_WIN_DWM_POLARITY.lock() {
            *guard = None;
        }
    }
}

/// Restores Win32 keyboard focus to GPUI's main top-level `HWND` (preventing child WebView2
/// controls from holding keyboard input after clicking back into the Cockpit chat composer).
pub(crate) fn focus_main_hwnd() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetFocus(hwnd: isize) -> isize;
    }
    let hwnd = current_main_hwnd();
    if hwnd != 0 {
        unsafe {
            let _ = SetFocus(hwnd);
        }
    }
}

static CACHED_MAIN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static WCA_CLEARED_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static LAST_WIN_GLASS_CFG: std::sync::Mutex<Option<(bool, u8, bool, u32, bool)>> =
    std::sync::Mutex::new(None);
/// Last `(glass, is_dark)` applied to DWM on Windows 11 so theme polarity switches force a
/// clean `DWMSBT_NONE -> DWMSBT_TRANSIENTWINDOW` brush refresh while slider drags stay flicker-free.
static LAST_WIN_DWM_POLARITY: std::sync::Mutex<Option<(bool, bool)>> =
    std::sync::Mutex::new(None);
/// Tracks whether GPUI currently considers the main window fullscreen.
static LAST_WIN_FULLSCREEN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn current_main_hwnd() -> isize {
    let cached = CACHED_MAIN_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    apply_windows_taskbar_icon()
}

/// Returns whether this HWND uses a GDI region instead of native DWM corners.
fn sync_frame_corners(hwnd: isize, fullscreen: bool) -> bool {
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const std::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWCP_ROUND: u32 = 2;
    let preference = if fullscreen { DWMWCP_DONOTROUND } else { DWMWCP_ROUND };
    unsafe {
        let hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&preference as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        // Unsupported attribute on Windows 10 (returns E_INVALIDARG or negative HRESULT).
        // Never set a GDI region on Windows 11 where DWMWA_WINDOW_CORNER_PREFERENCE succeeds.
        // Windows 10 clips the client surface, but its accent effect stays rectangular.
        let legacy = hr < 0;
        if legacy {
            legacy_frame::clip_legacy_window(hwnd, fullscreen);
        }
        legacy
    }
}

/// Applies native Windows 10 & Windows 11 full-window frosted glass:
/// - Eliminates the invisible 7–8px `WS_THICKFRAME` non-client border halo on BOTH Win10 and Win11
///   via our `WM_NCCALCSIZE` subclass (`ClientRect == WindowRect` windowed, exact `rcWork` maximized).
/// - **Windows 11 (`build >= 22621`)**: official `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW`
///   Acrylic backdrop (hardware-composited across windowed, maximized, and restore transitions) with
///   legacy WCA explicitly cleared (`ACCENT_DISABLED`) so GPUI's `Transparent` WCA never conflicts.
/// - Windows 10 uses native blur only with square corners. Windows 11 21H2 uses WCA Acrylic.
pub(crate) fn apply_windows_glass(
    glass: bool,
    glass_opacity_pct: u8,
    is_dark: bool,
    bg_hex: u32,
    is_active: bool,
) {
    let clamped = crate::theme::clamp_glass_opacity_pct(glass_opacity_pct);
    if let Ok(mut guard) = LAST_WIN_GLASS_CFG.lock() {
        *guard = Some((glass, clamped, is_dark, bg_hex, is_active));
    }
    let hwnd = current_main_hwnd();
    if hwnd == 0 {
        return;
    }
    apply_windows_backdrop_inner(hwnd, glass, clamped, is_dark, bg_hex, false);
}

pub(super) fn reapply_windows_backdrop_for_hwnd(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let cfg = LAST_WIN_GLASS_CFG.lock().ok().and_then(|g| *g);
    if let Some((glass, glass_opacity_pct, is_dark, bg_hex, _)) = cfg {
        apply_windows_backdrop_inner(hwnd, glass, glass_opacity_pct, is_dark, bg_hex, true);
    }
}

fn apply_windows_backdrop_inner(
    hwnd: isize,
    glass: bool,
    glass_opacity_pct: u8,
    is_dark: bool,
    bg_hex: u32,
    force_reapply: bool,
) {
    #[repr(C)]
    struct Margins {
        cx_left_width: i32,
        cx_right_width: i32,
        cy_top_height: i32,
        cy_bottom_height: i32,
    }

    #[repr(C)]
    struct AccentPolicy {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }

    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: u32,
        pv_data: *mut std::ffi::c_void,
        cb_data: usize,
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const std::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const std::ffi::c_void;
    }

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;
    const DWMSBT_NONE: u32 = 1;
    const DWMSBT_TRANSIENTWINDOW: u32 = 3; // Official Win11 22621+ Desktop Acrylic backdrop
    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_DISABLED: u32 = 0;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
    const ACCENT_FLAG_GRADIENT_TINT: u32 = 2;

    let dark_val: u32 = u32::from(is_dark);
    let border_default: u32 = DWMWA_COLOR_DEFAULT;
    let backdrop_type: u32 = if glass {
        DWMSBT_TRANSIENTWINDOW
    } else {
        DWMSBT_NONE
    };
    let r = (bg_hex >> 16) & 0xff;
    let g = (bg_hex >> 8) & 0xff;
    let b = bg_hex & 0xff;
    let full_sheet = Margins {
        cx_left_width: -1,
        cx_right_width: -1,
        cy_top_height: -1,
        cy_bottom_height: -1,
    };

    let apply_wca = |accent_state: u32, accent_flags: u32, gradient_color: u32| unsafe {
        let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
        let h_user32 = GetModuleHandleW(user32.as_ptr());
        if h_user32 == 0 {
            return;
        }
        let proc = GetProcAddress(h_user32, b"SetWindowCompositionAttribute\0".as_ptr());
        if proc.is_null() {
            return;
        }
        type SetWcaFn =
            unsafe extern "system" fn(isize, *mut WindowCompositionAttribData) -> i32;
        let set_wca: SetWcaFn = std::mem::transmute(proc);
        let mut policy = AccentPolicy {
            accent_state,
            accent_flags,
            gradient_color,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: (&mut policy as *mut AccentPolicy).cast(),
            cb_data: std::mem::size_of::<AccentPolicy>(),
        };
        let _ = set_wca(hwnd, &mut data);
    };

    let is_fullscreen = LAST_WIN_FULLSCREEN.load(std::sync::atomic::Ordering::Relaxed);
    legacy_frame::install_and_sync(hwnd, is_fullscreen);
    // Always enforce rounded corners (Win11 DWMWCP_ROUND / Win10 CreateRoundRectRgn) on
    // startup, theme switch, opacity change, restore, and resize — not just force_reapply.
    let legacy = sync_frame_corners(hwnd, is_fullscreen);

    let prev_polarity = LAST_WIN_DWM_POLARITY.lock().ok().and_then(|g| *g);
    let polarity_changed = prev_polarity != Some((glass, is_dark));
    let dark_flipped = prev_polarity.is_some_and(|(prev_glass, prev_dark)| prev_glass && glass && prev_dark != is_dark);

    unsafe {
        if WCA_CLEARED_HWND.swap(hwnd, std::sync::atomic::Ordering::Relaxed) != hwnd
        {
            apply_wca(ACCENT_DISABLED, 0, 0);
        }
        let _ = DwmExtendFrameIntoClientArea(hwnd, &full_sheet);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&border_default as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let native_dwm_backdrop_ok = if legacy {
            false
        } else if force_reapply || polarity_changed {
            if dark_flipped {
                // Pulse DWMSBT_NONE -> DWMSBT_TRANSIENTWINDOW so DWM immediately rebuilds its
                // dark/light Desktop Acrylic brush when switching themes instead of dropping blur.
                let none_val = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    (&none_val as *const u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
            }
            let hr = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&backdrop_type as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let applied = hr == 0;
            if let Ok(mut guard) = LAST_WIN_DWM_POLARITY.lock() {
                *guard = applied.then_some((glass, is_dark));
            }
            if applied && (dark_flipped || prev_polarity.is_none()) && !force_reapply {
                legacy_frame::schedule_reapply_backdrop(hwnd);
            }
            applied
        } else {
            true
        };

        if !native_dwm_backdrop_ok {
            // On Win10 both WCA accent blur modes sample outside SetWindowRgn in windowed mode.
            // When opt-in GPU blur is enabled, run it across BOTH windowed and maximized states
            // so the creamy macOS-like blur never drops when maximizing/restoring.
            let rounded = legacy && !is_fullscreen && legacy_frame::IsZoomed(hwnd) == 0;
            let want_gpu_blur = legacy && glass && !is_fullscreen && gpu_blur_enabled();
            if legacy {
                cockpit_blur_sync(hwnd, i32::from(want_gpu_blur));
            }
            if want_gpu_blur {
                apply_wca(ACCENT_DISABLED, 0, 0);
            } else if glass && !rounded {
                // Maximized Win10 (no SetWindowRgn active, zero drag lag) or Win11 21H2:
                // use Acrylic blur behind so the backdrop stays heavily blurred AND capturable,
                // keeping WCA tint alpha restrained so GPUI's 2-depth surface owns exact color.
                let t = crate::theme::glass_opacity_t(glass_opacity_pct);
                let smooth_t = t * t * (3.0 - 2.0 * t);
                let wca_alpha = ((16.0 + 36.0 * smooth_t).round() as u32).clamp(0x10, 0x34);
                let abgr = (wca_alpha << 24) | (b << 16) | (g << 8) | r;
                if legacy {
                    apply_wca(ACCENT_ENABLE_ACRYLICBLURBEHIND, ACCENT_FLAG_GRADIENT_TINT, abgr);
                } else {
                    apply_wca(ACCENT_ENABLE_ACRYLICBLURBEHIND, 0, abgr);
                }
            } else {
                apply_wca(ACCENT_DISABLED, 0, 0);
            }
        }
    }
}

pub(crate) fn sync_windows_glass_active(is_active: bool) {
    if let Ok(mut guard) = LAST_WIN_GLASS_CFG.lock()
        && let Some((_, _, _, _, active)) = guard.as_mut()
    {
        *active = is_active;
    }
    if is_active {
        let hwnd = current_main_hwnd();
        if hwnd != 0 {
            reapply_windows_backdrop_for_hwnd(hwnd);
        }
    }
}

pub(crate) fn sync_windows_glass_fullscreen(is_fullscreen: bool) {
    LAST_WIN_FULLSCREEN.store(is_fullscreen, std::sync::atomic::Ordering::Relaxed);
    let hwnd = current_main_hwnd();
    if hwnd == 0 {
        return;
    }
    legacy_frame::install_and_sync(hwnd, is_fullscreen);
    reapply_windows_backdrop_for_hwnd(hwnd);
    legacy_frame::schedule_reapply_backdrop(hwnd);
}

pub(crate) fn sync_windows_frame(is_fullscreen: bool) {
    let hwnd = current_main_hwnd();
    if hwnd != 0 {
        legacy_frame::install_and_sync(hwnd, is_fullscreen);
        sync_frame_corners(hwnd, is_fullscreen);
    }
}

/// Ensures standard Windows Git & developer tool directories are present on `PATH`
/// for GUI-launched Cockpit processes and all child agents/git commands.
pub(crate) fn ensure_windows_dev_tools_in_path() {
    let mut candidates: Vec<std::path::PathBuf> = vec![
        std::path::PathBuf::from(r"C:\Program Files\Git\cmd"),
        std::path::PathBuf::from(r"C:\Program Files\Git\bin"),
        std::path::PathBuf::from(r"C:\Program Files\Git\usr\bin"),
        std::path::PathBuf::from(r"C:\Program Files (x86)\Git\cmd"),
        std::path::PathBuf::from(r"C:\Program Files (x86)\Git\bin"),
        std::path::PathBuf::from(r"C:\Program Files\GitHub CLI"),
        std::path::PathBuf::from(r"C:\Program Files\nodejs"),
    ];
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        let base = std::path::PathBuf::from(local_app_data);
        candidates.push(base.join("Programs").join("Git").join("cmd"));
        candidates.push(base.join("Programs").join("Git").join("bin"));
        candidates.push(base.join("GitHubDesktop").join("bin"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let base = std::path::PathBuf::from(profile);
        candidates.push(base.join("scoop").join("shims"));
        candidates.push(base.join(".cargo").join("bin"));
    }

    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut entries: Vec<std::path::PathBuf> = std::env::split_paths(&current).collect();
    let mut changed = false;
    for dir in candidates {
        if dir.is_dir()
            && !entries
                .iter()
                .any(|e| e.to_string_lossy().eq_ignore_ascii_case(&dir.to_string_lossy()))
        {
            entries.push(dir);
            changed = true;
        }
    }
    if changed && let Ok(joined) = std::env::join_paths(entries) {
        // SAFETY: Called once at process startup before spawning worker threads/runtime.
        unsafe {
            std::env::set_var("PATH", joined);
        }
    }
    if std::env::var_os("GIT_TERMINAL_PROMPT").is_none() {
        // SAFETY: Called once at process startup before spawning worker threads/runtime.
        unsafe {
            std::env::set_var("GIT_TERMINAL_PROMPT", "0");
        }
    }
}
