//! Integración nativa con el shell de Windows (AppUserModelID e ícono de barra de tareas).
//! Compilado únicamente en `target_os = "windows"`.

#![cfg(target_os = "windows")]

mod legacy_frame;

/// Registra el AppUserModelID explícito del proceso y limpia cachés antiguos de íconos en Explorer.
pub(crate) fn set_windows_app_user_model_id() {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
        fn SHChangeNotify(
            wEventId: i32,
            uFlags: u32,
            dwItem1: *const std::ffi::c_void,
            dwItem2: *const std::ffi::c_void,
        );
    }
    let app_id: Vec<u16> = "Cockpit.AgentOrchestrator\0".encode_utf16().collect();
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(app_id.as_ptr());
        SHChangeNotify(0x0800_0000, 0x0000, std::ptr::null(), std::ptr::null());
    }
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
                    let h_big = if big != 0 {
                        big
                    } else if big32 != 0 {
                        big32
                    } else {
                        fallback
                    };
                    let h_small = if small != 0 { small } else { h_big };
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
        WIN11_CORNERS_STATE.store(0, std::sync::atomic::Ordering::Relaxed);
        NATIVE_DWM_BACKDROP_STATE.store(0, std::sync::atomic::Ordering::Relaxed);
        LAST_WIN11_CORNER_PREF.store(0, std::sync::atomic::Ordering::Relaxed);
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
/// `0` = unknown, `1` = Windows 10 (no DWM rounded corners -> needs `legacy_frame`),
/// `2` = Windows 11 (native DWM `DWMWCP_ROUND` -> MUST NOT call `SetWindowRgn`).
static WIN11_CORNERS_STATE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// `0` = unknown, `1` = legacy WCA backdrop (`< 22621`, needs `WM_NCCALCSIZE = 0` + `SetWindowRgn`),
/// `2` = native Win11 22H2+ `DWMWA_SYSTEMBACKDROP_TYPE` (`DefWindowProcW` resize frame + true `DWMWCP_ROUND`).
static NATIVE_DWM_BACKDROP_STATE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// `0` = unset, `1` = `DWMWCP_DONOTROUND`, `2` = `DWMWCP_ROUND`.
static LAST_WIN11_CORNER_PREF: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Exact DIP corner radius of Windows 11's native hardware-antialiased `DWMWCP_ROUND` frame.
#[allow(dead_code)]
pub(crate) const WIN11_CORNER_RADIUS: f32 = 8.0;
/// Clean circular DIP corner radius used by `legacy_frame` on Windows 10 (`build < 22000`).
pub(crate) const WIN10_CORNER_RADIUS: f32 = 10.0;

fn current_main_hwnd() -> isize {
    let cached = CACHED_MAIN_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    apply_windows_taskbar_icon()
}

fn set_win11_corner_pref(hwnd: isize, flat: bool) -> bool {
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

    let pref_code: u8 = if flat { 1 } else { 2 };
    let cached = WIN11_CORNERS_STATE.load(std::sync::atomic::Ordering::Relaxed);
    if cached == 1 {
        return false;
    }
    if cached == 2
        && LAST_WIN11_CORNER_PREF.load(std::sync::atomic::Ordering::Relaxed) == pref_code
    {
        return true;
    }
    let corner_pref: u32 = if flat { DWMWCP_DONOTROUND } else { DWMWCP_ROUND };
    let hr = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner_pref as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if hr == 0 {
        WIN11_CORNERS_STATE.store(2, std::sync::atomic::Ordering::Relaxed);
        LAST_WIN11_CORNER_PREF.store(pref_code, std::sync::atomic::Ordering::Relaxed);
        true
    } else {
        WIN11_CORNERS_STATE.store(1, std::sync::atomic::Ordering::Relaxed);
        false
    }
}

/// Applies native Windows 10 & Windows 11 full-window frosted glass:
/// - Eliminates the invisible 7–8px `WS_THICKFRAME` non-client border halo on BOTH Win10 and Win11
///   via our `WM_NCCALCSIZE` subclass (`ClientRect == WindowRect` windowed, exact `rcWork` maximized).
/// - **Windows 11 (`build >= 22621`)**: official `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_TRANSIENTWINDOW`
///   Acrylic backdrop (hardware-composited across windowed, maximized, and restore transitions) with
///   legacy WCA explicitly cleared (`ACCENT_DISABLED`) so GPUI's `Transparent` WCA never conflicts.
/// - **Windows 10 / Win11 21H2 (`build < 22621`)**: `SetWindowCompositionAttribute` Acrylic modulated
///   by `glass_opacity_pct` + GDI `CreateRoundRectRgn` (`10pt`) clipped to `ClientRect`.
/// - **Windows 11 (`build >= 22000`)**: hardware-composited `DWMWCP_ROUND` (`8pt`) without
///   `SetWindowRgn` (zero corner jump on drag, native Win11 drop shadow).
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

    #[link(name = "user32")]
    unsafe extern "system" {
        fn IsZoomed(hwnd: isize) -> i32;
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
    let is_flat = is_fullscreen || unsafe { IsZoomed(hwnd) != 0 };
    let win11_corners = set_win11_corner_pref(hwnd, is_flat);

    let prev_polarity = LAST_WIN_DWM_POLARITY.lock().ok().and_then(|g| *g);
    let polarity_changed = prev_polarity != Some((glass, is_dark));
    let dark_flipped = prev_polarity.is_some_and(|(prev_glass, prev_dark)| prev_glass && glass && prev_dark != is_dark);

    unsafe {
        let mut native_dwm_backdrop_ok = false;
        if win11_corners {
            // CRITICAL: Clear legacy WCA (`ACCENT_DISABLED`) strictly *BEFORE* calling
            // `DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE, ...)` — never after!
            // Calling `SetWindowCompositionAttribute` after `DWMWA_SYSTEMBACKDROP_TYPE` resets
            // Windows 11's DWM Acrylic compositor and drops the blur into raw clear transparency.
            if WCA_CLEARED_HWND.swap(hwnd, std::sync::atomic::Ordering::Relaxed) != hwnd {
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
            if force_reapply || polarity_changed {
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
                native_dwm_backdrop_ok = hr == 0;
                if native_dwm_backdrop_ok {
                    if let Ok(mut guard) = LAST_WIN_DWM_POLARITY.lock() {
                        *guard = Some((glass, is_dark));
                    }
                    if dark_flipped {
                        legacy_frame::schedule_reapply_backdrop(hwnd);
                    }
                }
            } else {
                // Already latched with matching `(glass, is_dark)` (e.g. slider drag): keep DWM
                // untouched so the Acrylic blur never flickers while GPUI updates frosted alpha.
                native_dwm_backdrop_ok =
                    NATIVE_DWM_BACKDROP_STATE.load(std::sync::atomic::Ordering::Relaxed) == 2;
            }
        } else {
            let _ = DwmExtendFrameIntoClientArea(hwnd, &full_sheet);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_val as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }

        let use_native_dwm_frame = win11_corners && native_dwm_backdrop_ok;
        NATIVE_DWM_BACKDROP_STATE.store(
            if use_native_dwm_frame { 2 } else { 1 },
            std::sync::atomic::Ordering::Relaxed,
        );
        // Install/sync frame subclass AFTER probing `DWMWA_SYSTEMBACKDROP_TYPE` so:
        // - Windows 11 22H2+ (`use_native_dwm_frame = true`) delegates `WM_NCCALCSIZE` to
        //   `DefWindowProcW` (preserving the standard left/right/bottom resize frame while
        //   restoring `rgrc[0].top`), which lets DWM render true hardware-antialiased 8px
        //   `DWMWCP_ROUND` corners, 1px border, and native drop shadow with ZERO translucent
        //   corner wedges and ZERO 7px halo.
        // - Windows 10 & Win11 21H2 (`use_native_dwm_frame = false`) use `WM_NCCALCSIZE = 0` +
        //   GDI `SetWindowRgn` clipping so WCA Acrylic has rounded corners and zero halo.
        let _ = legacy_frame::install_and_sync(
            hwnd,
            Some(is_fullscreen),
            use_native_dwm_frame,
        );
        if use_native_dwm_frame {
            // Re-assert corner preference after SWP_FRAMECHANGED so DWM latches `DWMWCP_ROUND`.
            LAST_WIN11_CORNER_PREF.store(0, std::sync::atomic::Ordering::Relaxed);
            let _ = set_win11_corner_pref(hwnd, is_flat);
        }

        if !native_dwm_backdrop_ok {
            if glass {
                // Windows 10 & Windows 11 21H2 (< 22621): use WCA Acrylic Gaussian blur with a
                // legible theme-tinted frost floor (never 100% clear) modulated smoothly by slider.
                let t = crate::theme::glass_opacity_t(glass_opacity_pct);
                let wca_alpha = ((84.0 + 72.0 * t).round() as u32).clamp(0x54, 0x9c);
                let abgr = (wca_alpha << 24) | (b << 16) | (g << 8) | r;
                apply_wca(ACCENT_ENABLE_ACRYLICBLURBEHIND, 0, abgr);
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
    LAST_WIN11_CORNER_PREF.store(0, std::sync::atomic::Ordering::Relaxed);
    let win11_corners = set_win11_corner_pref(hwnd, is_fullscreen);
    let use_native_dwm_frame = win11_corners
        && NATIVE_DWM_BACKDROP_STATE.load(std::sync::atomic::Ordering::Relaxed) != 1;
    let _ = legacy_frame::install_and_sync(hwnd, Some(is_fullscreen), use_native_dwm_frame);
    reapply_windows_backdrop_for_hwnd(hwnd);
    // GPUI's `toggle_fullscreen` applies `SetWindowLongW` + `SetWindowPos` asynchronously;
    // schedule a deferred reapply so Desktop Acrylic blur and Win11 rounded corners survive.
    legacy_frame::schedule_reapply_backdrop(hwnd);
}

/// Synchronizes Windows 10/11 outer corner geometry with DWM / `SetWindowRgn` and returns
/// `(0.0, false)` so GPUI paints its frosted/opaque surface edge-to-edge across `ClientRect`
/// while the OS compositor (`DWMWCP_ROUND` on Win11 22H2+, `CreateRoundRectRgn` on Win10 /
/// Win11 21H2) clips BOTH the Acrylic backdrop and GPUI's swapchain with ONE unified rounded
/// mask — guaranteeing zero translucent corner wedges at any DPI or window size.
pub(crate) fn sync_windows_rounded_region(
    _logical_w: f32,
    _logical_h: f32,
    is_fullscreen: bool,
) -> (f32, bool) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn IsZoomed(hwnd: isize) -> i32;
    }
    let hwnd = current_main_hwnd();
    if hwnd == 0 {
        return (0.0, false);
    }
    let flat = is_fullscreen || unsafe { IsZoomed(hwnd) != 0 };
    let prev_pref = LAST_WIN11_CORNER_PREF.load(std::sync::atomic::Ordering::Relaxed);
    let win11_corners = set_win11_corner_pref(hwnd, flat);
    let next_pref = LAST_WIN11_CORNER_PREF.load(std::sync::atomic::Ordering::Relaxed);
    let use_native_dwm_frame = win11_corners
        && NATIVE_DWM_BACKDROP_STATE.load(std::sync::atomic::Ordering::Relaxed) != 1;
    let _ = legacy_frame::install_and_sync(hwnd, Some(is_fullscreen), use_native_dwm_frame);
    if win11_corners && prev_pref != 0 && prev_pref != next_pref {
        reapply_windows_backdrop_for_hwnd(hwnd);
    }
    (0.0, false)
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
