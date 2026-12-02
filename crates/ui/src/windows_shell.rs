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
    if found.visible != 0 {
        found.visible
    } else {
        found.any
    }
}
