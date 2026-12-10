//! Integración nativa con el shell de Windows (AppUserModelID e ícono de barra de tareas).
//! Compilado únicamente en `target_os = "windows"`.

#![cfg(target_os = "windows")]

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

    struct FoundWindows {
        visible: isize,
        any: isize,
    }

    unsafe extern "system" fn enum_cb(hwnd: isize, lparam: isize) -> i32 {
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            if hwnd != 0 && hinst != 0 {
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
                if lparam != 0 {
                    let out = &mut *(lparam as *mut FoundWindows);
                    if out.any == 0 {
                        out.any = hwnd;
                    }
                    if IsWindowVisible(hwnd) != 0 && out.visible == 0 {
                        out.visible = hwnd;
                    }
                }
            }
        }
        1
    }

    let mut found = FoundWindows { visible: 0, any: 0 };
    unsafe {
        EnumThreadWindows(
            GetCurrentThreadId(),
            enum_cb,
            (&mut found as *mut FoundWindows) as isize,
        );
    }
    let hwnd = if found.visible != 0 {
        found.visible
    } else {
        found.any
    };
    if hwnd != 0 {
        CACHED_MAIN_HWND.store(hwnd, std::sync::atomic::Ordering::Relaxed);
    }
    hwnd
}

static CACHED_MAIN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static LAST_WIN_GLASS_CFG: std::sync::Mutex<Option<(bool, u8, bool, u32, bool)>> =
    std::sync::Mutex::new(None);
static LAST_WIN_RGN_KEY: std::sync::Mutex<Option<(i32, i32, bool)>> =
    std::sync::Mutex::new(None);

fn current_main_hwnd() -> isize {
    let cached = CACHED_MAIN_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    apply_windows_taskbar_icon()
}

/// Applies native Windows 10 & Windows 11 Liquid Glass (DWM Acrylic / Rounded Corners /
/// Dark-mode frame / borderless color match) so Cockpit's floating side panels match macOS Tahoe.
pub(crate) fn apply_windows_liquid_glass(
    glass: bool,
    glass_opacity_pct: u8,
    is_dark: bool,
    bg_hex: u32,
    is_active: bool,
) {
    if let Ok(mut guard) = LAST_WIN_GLASS_CFG.lock() {
        *guard = Some((glass, glass_opacity_pct, is_dark, bg_hex, is_active));
    }
    let hwnd = current_main_hwnd();
    if hwnd == 0 {
        return;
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
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(lp_module_name: *const u16) -> isize;
        fn GetProcAddress(h_module: isize, lp_proc_name: *const u8) -> *const std::ffi::c_void;
    }

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
    const DWMSBT_NONE: u32 = 1;
    const DWMSBT_TRANSIENTWINDOW: u32 = 3; // Acrylic glass on Windows 11
    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_DISABLED: u32 = 0;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

    let dark_val: u32 = u32::from(is_dark);
    // Disable DWM's 8px corner & rectangular 1px border so our 26pt SetWindowRgn
    // clips the HWND + Acrylic cleanly to match macOS Tahoe & Linux CSD.
    let corner_pref: u32 = DWMWCP_DONOTROUND;
    let border_none: u32 = DWMWA_COLOR_NONE;
    let r = (bg_hex >> 16) & 0xff;
    let g = (bg_hex >> 8) & 0xff;
    let b = bg_hex & 0xff;
    let eff_glass = glass && is_active;
    let backdrop: u32 = if eff_glass {
        DWMSBT_TRANSIENTWINDOW
    } else {
        DWMSBT_NONE
    };

    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_val as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner_pref as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&border_none as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let backdrop_hr = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&backdrop as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );

        // Windows 10 fallback (when DWMWA_SYSTEMBACKDROP_TYPE is unsupported, hr != 0):
        // avoid stacking SetWindowCompositionAttribute on top of Windows 11's DWM Acrylic,
        // which creates an extra translucent outer square around the window.
        if backdrop_hr != 0 {
            let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
            let h_user32 = GetModuleHandleW(user32.as_ptr());
            if h_user32 != 0 {
                let proc = GetProcAddress(h_user32, b"SetWindowCompositionAttribute\0".as_ptr());
                if !proc.is_null() {
                    type SetWcaFn =
                        unsafe extern "system" fn(isize, *mut WindowCompositionAttribData) -> i32;
                    let set_wca: SetWcaFn = std::mem::transmute(proc);
                    let t = ((f32::from(glass_opacity_pct.clamp(20, 90)) - 20.0) / 70.0).clamp(0.0, 1.0);
                    let alpha = (36.0 + 84.0 * t).round().clamp(1.0, 220.0) as u32;
                    let abgr = (alpha << 24) | (b << 16) | (g << 8) | r;
                    let mut policy = AccentPolicy {
                        accent_state: if eff_glass {
                            ACCENT_ENABLE_ACRYLICBLURBEHIND
                        } else {
                            ACCENT_DISABLED
                        },
                        accent_flags: 2,
                        gradient_color: if eff_glass { abgr } else { 0 },
                        animation_id: 0,
                    };
                    let mut data = WindowCompositionAttribData {
                        attrib: WCA_ACCENT_POLICY,
                        pv_data: (&mut policy as *mut AccentPolicy).cast(),
                        cb_data: std::mem::size_of::<AccentPolicy>(),
                    };
                    let _ = set_wca(hwnd, &mut data);
                }
            }
        }
    }
}

pub(crate) fn sync_windows_liquid_glass_active(is_active: bool) {
    if let Ok(guard) = LAST_WIN_GLASS_CFG.lock()
        && let Some((glass, pct, is_dark, bg_hex, _)) = *guard
    {
        drop(guard);
        apply_windows_liquid_glass(glass, pct, is_dark, bg_hex, is_active);
    }
}

/// Clips the Windows HWND to a true 26pt rounded rectangle (matching macOS Tahoe & Linux CSD)
/// when windowed, and restores full rectangular bounds when fullscreen or maximized.
/// Returns `true` when the window is currently rounded.
pub(crate) fn sync_windows_rounded_region(logical_w: f32, logical_h: f32, is_fullscreen: bool) -> bool {
    #[repr(C)]
    struct RectWin {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRoundRectRgn(
            x1: i32,
            y1: i32,
            x2: i32,
            y2: i32,
            w_ellipse: i32,
            h_ellipse: i32,
        ) -> isize;
        fn DeleteObject(ho: isize) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowRgn(hwnd: isize, hrgn: isize, redraw: i32) -> i32;
        fn GetWindowRect(hwnd: isize, lp_rect: *mut RectWin) -> i32;
        fn GetDpiForWindow(hwnd: isize) -> u32;
        fn IsZoomed(hwnd: isize) -> i32;
    }

    let hwnd = current_main_hwnd();
    if hwnd == 0 {
        return !is_fullscreen;
    }
    unsafe {
        let zoomed = IsZoomed(hwnd) != 0;
        let flat = is_fullscreen || zoomed;
        let mut rect = RectWin { left: 0, top: 0, right: 0, bottom: 0 };
        let (phys_w, phys_h) = if GetWindowRect(hwnd, &mut rect) != 0 {
            ((rect.right - rect.left).max(1), (rect.bottom - rect.top).max(1))
        } else {
            let dpi = GetDpiForWindow(hwnd);
            let scale = if dpi >= 96 { dpi as f32 / 96.0 } else { 1.0 };
            ((logical_w * scale).round() as i32, (logical_h * scale).round() as i32)
        };
        let key = (phys_w, phys_h, flat);
        if let Ok(mut guard) = LAST_WIN_RGN_KEY.lock() {
            if *guard == Some(key) {
                return !flat;
            }
            *guard = Some(key);
        }
        if flat {
            let _ = SetWindowRgn(hwnd, 0, 1);
            return false;
        }
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi >= 96 { dpi as f64 / 96.0 } else { 1.0 };
        let dia = (f64::from(crate::theme::radius::WINDOW) * 2.0 * scale).round() as i32;
        let rgn = CreateRoundRectRgn(0, 0, phys_w + 1, phys_h + 1, dia, dia);
        if rgn != 0 && SetWindowRgn(hwnd, rgn, 1) == 0 {
            DeleteObject(rgn);
        }
        true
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
