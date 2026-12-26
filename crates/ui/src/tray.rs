//! Windows System Tray icon & close-to-tray background lifecycle for Cockpit.
//! Keeps queued turns, auto-resume limit timers, and running AI tasks alive in the
//! taskbar `^` overflow tray when the user clicks the window Close (`X`) button.

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
    use std::sync::{Mutex, OnceLock};

    static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
    static SINGLE_INSTANCE_MUTEX: AtomicIsize = AtomicIsize::new(0);
    static LAST_ATTENTION_COUNT: AtomicUsize = AtomicUsize::new(usize::MAX);
    static ALLOW_EXIT: AtomicBool = AtomicBool::new(false);
    static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
    static HIDDEN_IN_TRAY: AtomicBool = AtomicBool::new(false);
    static TRAY_INIT: std::sync::Once = std::sync::Once::new();
    static PENDING_NOTIFICATION: OnceLock<Mutex<Option<(String, String, bool, bool)>>> =
        OnceLock::new();

    const WM_DESTROY: u32 = 0x0002;
    const WM_CLOSE: u32 = 0x0010;
    const WM_APP: u32 = 0x8000;
    const WM_TRAY_CB: u32 = WM_APP + 101;
    const WM_SHOW_EXISTING: u32 = WM_APP + 102;
    const WM_SET_ATTENTION_BADGE: u32 = WM_APP + 107;
    const WM_SHOW_NOTIFICATION: u32 = WM_APP + 108;
    const WM_PC_CONTROL_PULSE: u32 = orchestrator_runtime::pc_overlay::WM_PC_CONTROL_PULSE;
    const WM_PC_CONTROL_STOP: u32 = orchestrator_runtime::pc_overlay::WM_PC_CONTROL_STOP;
    const _: () = assert!(
        WM_SET_ATTENTION_BADGE != WM_TRAY_CB
            && WM_SET_ATTENTION_BADGE != WM_SHOW_EXISTING
            && WM_SET_ATTENTION_BADGE != WM_PC_CONTROL_PULSE
            && WM_SET_ATTENTION_BADGE != WM_PC_CONTROL_STOP
            && WM_SHOW_NOTIFICATION != WM_SET_ATTENTION_BADGE
            && WM_SHOW_NOTIFICATION != WM_TRAY_CB
            && WM_SHOW_NOTIFICATION != WM_SHOW_EXISTING
            && WM_SHOW_NOTIFICATION != WM_PC_CONTROL_PULSE
            && WM_SHOW_NOTIFICATION != WM_PC_CONTROL_STOP
    );
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const ASFW_ANY: u32 = 0xFFFF_FFFF;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_LBUTTONDBLCLK: u32 = 0x0203;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_CONTEXTMENU: u32 = 0x007B;
    const NIN_BALLOONUSERCLICK: u32 = 0x0405;

    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_MODIFY: u32 = 0x0000_0001;
    const NIM_DELETE: u32 = 0x0000_0002;
    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const NIF_INFO: u32 = 0x0000_0010;
    const NIIF_INFO: u32 = 0x0000_0001;
    const NIIF_ERROR: u32 = 0x0000_0003;
    const NIIF_NOSOUND: u32 = 0x0000_0010;

    const SW_HIDE: i32 = 0;
    const SW_SHOW: i32 = 5;
    const SW_RESTORE: i32 = 9;

    const MF_STRING: u32 = 0x0000_0000;
    const TPM_RIGHTBUTTON: u32 = 0x0002;
    const TPM_RETURNCMD: u32 = 0x0100;
    const TPM_NONOTIFY: u32 = 0x0080;

    const IMAGE_ICON: u32 = 1;
    const LR_DEFAULTSIZE: u32 = 0x0040;
    const LR_SHARED: u32 = 0x8000;
    const IDI_APPLICATION: usize = 32512;

    const IDM_SHOW: usize = 1001;
    const IDM_EXIT: usize = 1002;

    #[repr(C)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct MSG {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: POINT,
    }

    #[repr(C)]
    struct WNDCLASSEXW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: isize,
    }

    #[repr(C)]
    struct NOTIFYICONDATAW {
        cb_size: u32,
        h_wnd: isize,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: isize,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: [u8; 16],
        h_balloon_icon: isize,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(dwMessage: u32, lpData: *const NOTIFYICONDATAW) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(
            lpMutexAttributes: *const c_void,
            bInitialOwner: i32,
            lpName: *const u16,
        ) -> isize;
        fn CloseHandle(hObject: isize) -> i32;
        fn GetLastError() -> u32;
    }

    unsafe extern "system" {
        fn GetModuleHandleW(lpModuleName: *const u16) -> isize;
        fn LoadImageW(
            hInst: isize,
            name: usize,
            r#type: u32,
            cx: i32,
            cy: i32,
            fuLoad: u32,
        ) -> isize;
        fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
        fn CreateWindowExW(
            dwExStyle: u32,
            lpClassName: *const u16,
            lpWindowName: *const u16,
            dwStyle: u32,
            X: i32,
            Y: i32,
            nWidth: i32,
            nHeight: i32,
            hWndParent: isize,
            hMenu: isize,
            hInstance: isize,
            lpParam: *const c_void,
        ) -> isize;
        fn DefWindowProcW(hWnd: isize, Msg: u32, wParam: usize, lParam: isize) -> isize;
        fn DestroyWindow(hWnd: isize) -> i32;
        fn PostQuitMessage(nExitCode: i32);
        fn GetMessageW(lpMsg: *mut MSG, hWnd: isize, wMsgFilterMin: u32, wMsgFilterMax: u32)
        -> i32;
        fn TranslateMessage(lpMsg: *const MSG) -> i32;
        fn DispatchMessageW(lpMsg: *const MSG) -> isize;
        fn PostMessageW(hWnd: isize, Msg: u32, wParam: usize, lParam: isize) -> i32;
        fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
        fn IsIconic(hWnd: isize) -> i32;
        fn BringWindowToTop(hWnd: isize) -> i32;
        fn SetForegroundWindow(hWnd: isize) -> i32;
        fn AllowSetForegroundWindow(dwProcessId: u32) -> i32;
        fn FindWindowW(lpClassName: *const u16, lpWindowName: *const u16) -> isize;
        fn CreatePopupMenu() -> isize;
        fn AppendMenuW(hMenu: isize, uFlags: u32, uIDNewItem: usize, lpNewItem: *const u16) -> i32;
        fn TrackPopupMenu(
            hMenu: isize,
            uFlags: u32,
            x: i32,
            y: i32,
            nReserved: i32,
            hWnd: isize,
            prcRect: *const c_void,
        ) -> i32;
        fn DestroyMenu(hMenu: isize) -> i32;
        fn GetCursorPos(lpPoint: *mut POINT) -> i32;
    }

    fn utf16_z(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = s.encode_utf16().collect();
        v.push(0);
        v
    }

    fn make_nid(tray_hwnd: isize, icon: isize) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cb_size: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            h_wnd: tray_hwnd,
            u_id: 1,
            u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            u_callback_message: WM_TRAY_CB,
            h_icon: icon,
            sz_tip: [0; 128],
            dw_state: 0,
            dw_state_mask: 0,
            sz_info: [0; 256],
            u_timeout_or_version: 0,
            sz_info_title: [0; 64],
            dw_info_flags: 0,
            guid_item: [0; 16],
            h_balloon_icon: 0,
        };
        let tip: Vec<u16> = "Cockpit — Trabajando en segundo plano\0".encode_utf16().collect();
        let copy_len = tip.len().min(nid.sz_tip.len());
        nid.sz_tip[..copy_len].copy_from_slice(&tip[..copy_len]);
        nid
    }

    pub fn restore_main_window() {
        let hwnd = MAIN_HWND.load(Ordering::Acquire);
        if hwnd == 0 {
            return;
        }
        HIDDEN_IN_TRAY.store(false, Ordering::Release);
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
        }
        crate::windows_shell::sync_windows_glass_active(true);
    }

    /// Ensures only one Cockpit GUI instance runs on Windows. If an instance is already alive
    /// (including hidden in the `^` system tray), restores and focuses it instead of spawning a
    /// duplicate process that would mark active turns as interrupted.
    pub fn acquire_single_instance_or_activate_existing() -> bool {
        if std::env::var_os("COCKPIT_ALLOW_MULTI_INSTANCE").is_some() {
            return true;
        }
        let mutex_name = utf16_z("Local\\CockpitAgentOrchestratorSingleInstance");
        unsafe {
            let handle = CreateMutexW(null(), 0, mutex_name.as_ptr());
            if handle != 0 && GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let tray_cls = utf16_z("CockpitSystemTrayWindow");
                let existing_tray = FindWindowW(tray_cls.as_ptr(), null());
                if existing_tray != 0 {
                    PostMessageW(existing_tray, WM_SHOW_EXISTING, 0, 0);
                } else {
                    let title = utf16_z("Cockpit");
                    let existing_main = FindWindowW(null(), title.as_ptr());
                    if existing_main != 0 {
                        ShowWindow(existing_main, SW_SHOW);
                        if IsIconic(existing_main) != 0 {
                            ShowWindow(existing_main, SW_RESTORE);
                        }
                        BringWindowToTop(existing_main);
                        SetForegroundWindow(existing_main);
                    }
                }
                return false;
            }
            if handle != 0 {
                SINGLE_INSTANCE_MUTEX.store(handle, Ordering::Release);
            }
        }
        true
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: isize,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        unsafe {
            match msg {
                WM_TRAY_CB => {
                    let event = (l_param as u32) & 0xFFFF;
                    if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK || event == NIN_BALLOONUSERCLICK {
                        restore_main_window();
                    } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                        let mut pt = POINT { x: 0, y: 0 };
                        GetCursorPos(&mut pt);
                        SetForegroundWindow(hwnd);
                        let menu = CreatePopupMenu();
                        if menu != 0 {
                            let show_lbl = utf16_z("Abrir Cockpit");
                            let exit_lbl = utf16_z("Salir completamente");
                            AppendMenuW(menu, MF_STRING, IDM_SHOW, show_lbl.as_ptr());
                            AppendMenuW(menu, MF_STRING, IDM_EXIT, exit_lbl.as_ptr());
                            let picked = TrackPopupMenu(
                                menu,
                                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                                pt.x,
                                pt.y,
                                0,
                                hwnd,
                                null(),
                            );
                            DestroyMenu(menu);
                            if picked == IDM_SHOW as i32 {
                                restore_main_window();
                            } else if picked == IDM_EXIT as i32 {
                                exit_completely();
                                let main_hwnd = MAIN_HWND.load(Ordering::Acquire);
                                if main_hwnd != 0 {
                                    PostMessageW(main_hwnd, WM_CLOSE, 0, 0);
                                }
                                DestroyWindow(hwnd);
                            }
                        }
                    }
                    0
                }
                WM_SHOW_EXISTING => {
                    restore_main_window();
                    0
                }
                WM_SET_ATTENTION_BADGE => {
                    let count = w_param;
                    let mut nid = make_nid(hwnd, 0);
                    nid.u_flags = NIF_TIP;
                    nid.sz_tip = [0; 128];
                    let label = if count == 0 {
                        "Cockpit — Trabajando en segundo plano\0".to_string()
                    } else if count == 1 {
                        "Cockpit — 1 chat requiere tu atención\0".to_string()
                    } else {
                        format!("Cockpit — {count} chats requieren tu atención\0")
                    };
                    let tip: Vec<u16> = label.encode_utf16().collect();
                    let copy_len = tip.len().min(nid.sz_tip.len());
                    nid.sz_tip[..copy_len].copy_from_slice(&tip[..copy_len]);
                    Shell_NotifyIconW(NIM_MODIFY, &nid);
                    0
                }
                WM_SHOW_NOTIFICATION => {
                    let payload = PENDING_NOTIFICATION
                        .get()
                        .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
                    if let Some((title, body, is_error, play_native_sound)) = payload {
                        let mut nid = make_nid(hwnd, 0);
                        nid.u_flags = NIF_INFO;
                        nid.dw_info_flags = if is_error { NIIF_ERROR } else { NIIF_INFO };
                        if !play_native_sound {
                            nid.dw_info_flags |= NIIF_NOSOUND;
                        }
                        let t16: Vec<u16> = title.encode_utf16().collect();
                        let tlen = t16.len().min(nid.sz_info_title.len() - 1);
                        nid.sz_info_title[..tlen].copy_from_slice(&t16[..tlen]);
                        nid.sz_info_title[tlen] = 0;
                        let b16: Vec<u16> = body.encode_utf16().collect();
                        let blen = b16.len().min(nid.sz_info.len() - 1);
                        nid.sz_info[..blen].copy_from_slice(&b16[..blen]);
                        nid.sz_info[blen] = 0;
                        Shell_NotifyIconW(NIM_MODIFY, &nid);
                    }
                    0
                }
                WM_PC_CONTROL_PULSE => {
                    orchestrator_runtime::pc_overlay::handle_tray_pulse(
                        MAIN_HWND.load(Ordering::Acquire),
                    );
                    0
                }
                WM_PC_CONTROL_STOP => {
                    orchestrator_runtime::pc_overlay::handle_tray_stop(
                        MAIN_HWND.load(Ordering::Acquire),
                    );
                    0
                }
                WM_DESTROY => {
                    orchestrator_runtime::pc_overlay::handle_tray_stop(
                        MAIN_HWND.load(Ordering::Acquire),
                    );
                    remove_tray_icon();
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, w_param, l_param),
            }
        }
    }

    pub fn remove_tray_icon() {
        let tray = TRAY_HWND.swap(0, Ordering::AcqRel);
        if tray != 0 {
            let nid = make_nid(tray, 0);
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &nid);
            }
        }
    }

    pub fn init_tray(main_hwnd: isize) {
        if std::env::var_os("COCKPIT_ALLOW_MULTI_INSTANCE").is_some() {
            return;
        }
        if main_hwnd != 0 {
            MAIN_HWND.store(main_hwnd, Ordering::Release);
            orchestrator_runtime::pc_overlay::register_cockpit_window(main_hwnd);
        }
        TRAY_INIT.call_once(|| {
            std::thread::Builder::new()
                .name("cockpit-tray".into())
                .spawn(|| unsafe {
                    let hinst = GetModuleHandleW(null());
                    let cls_name = utf16_z("CockpitSystemTrayWindow");
                    let wc = WNDCLASSEXW {
                        cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                        style: 0,
                        lpfn_wnd_proc: tray_wnd_proc,
                        cb_cls_extra: 0,
                        cb_wnd_extra: 0,
                        h_instance: hinst,
                        h_icon: 0,
                        h_cursor: 0,
                        hbr_background: 0,
                        lpsz_menu_name: null(),
                        lpsz_class_name: cls_name.as_ptr(),
                        h_icon_sm: 0,
                    };
                    RegisterClassExW(&wc);
                    let wnd = CreateWindowExW(
                        0,
                        cls_name.as_ptr(),
                        cls_name.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        hinst,
                        null_mut(),
                    );
                    if wnd == 0 {
                        return;
                    }
                    TRAY_HWND.store(wnd, Ordering::Release);
                    let custom_icon = LoadImageW(hinst, 1, IMAGE_ICON, 16, 16, LR_SHARED);
                    let fallback = LoadImageW(0, IDI_APPLICATION, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED);
                    let h_icon = if custom_icon != 0 { custom_icon } else { fallback };
                    let nid = make_nid(wnd, h_icon);
                    Shell_NotifyIconW(NIM_ADD, &nid);

                    let mut msg = MSG {
                        hwnd: 0,
                        message: 0,
                        w_param: 0,
                        l_param: 0,
                        time: 0,
                        pt: POINT { x: 0, y: 0 },
                    };
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                })
                .ok();
        });
    }

    pub fn hide_to_tray(main_hwnd: isize) {
        if main_hwnd != 0 {
            MAIN_HWND.store(main_hwnd, Ordering::Release);
            HIDDEN_IN_TRAY.store(true, Ordering::Release);
            unsafe {
                ShowWindow(main_hwnd, SW_HIDE);
            }
        }
    }

    pub fn is_hidden_in_tray() -> bool {
        HIDDEN_IN_TRAY.load(Ordering::Acquire)
    }

    pub fn allow_close_now() -> bool {
        ALLOW_EXIT.load(Ordering::Acquire) || EXIT_REQUESTED.load(Ordering::Acquire)
    }

    pub fn set_attention_badge(count: usize) {
        let tray_hwnd = TRAY_HWND.load(Ordering::Acquire);
        if tray_hwnd == 0 {
            return;
        }
        if LAST_ATTENTION_COUNT.swap(count, Ordering::AcqRel) == count {
            return;
        }
        // Dispatch to the dedicated tray thread so Shell_NotifyIconW never stalls GPUI's UI thread.
        unsafe {
            PostMessageW(tray_hwnd, WM_SET_ATTENTION_BADGE, count, 0);
        }
    }

    #[allow(dead_code)]
    pub fn send_desktop_notification(title: &str, body: &str, is_error: bool) {
        send_desktop_notification_with_sound(title, body, is_error, true);
    }

    pub fn send_desktop_notification_with_sound(
        title: &str,
        body: &str,
        is_error: bool,
        play_native_sound: bool,
    ) {
        let tray_hwnd = TRAY_HWND.load(Ordering::Acquire);
        if tray_hwnd == 0 {
            return;
        }
        let slot = PENDING_NOTIFICATION.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = slot.lock() {
            *guard = Some((
                title.chars().take(60).collect(),
                body.chars().take(240).collect(),
                is_error,
                play_native_sound,
            ));
        }
        unsafe {
            PostMessageW(tray_hwnd, WM_SHOW_NOTIFICATION, 0, 0);
        }
    }

    pub fn exit_completely() {
        orchestrator_runtime::pc_overlay::handle_tray_stop(MAIN_HWND.load(Ordering::Acquire));
        let tray = TRAY_HWND.load(Ordering::Acquire);
        remove_tray_icon();
        if tray != 0 {
            unsafe {
                PostMessageW(tray, WM_CLOSE, 0, 0);
            }
        }
        HIDDEN_IN_TRAY.store(false, Ordering::Release);
        ALLOW_EXIT.store(true, Ordering::Release);
        EXIT_REQUESTED.store(true, Ordering::Release);
        let mutex = SINGLE_INSTANCE_MUTEX.swap(0, Ordering::AcqRel);
        if mutex != 0 {
            unsafe {
                CloseHandle(mutex);
            }
        }
    }
}

#[cfg(target_os = "windows")]
#[allow(unused_imports)]
pub use win::{
    acquire_single_instance_or_activate_existing, allow_close_now, exit_completely, hide_to_tray,
    init_tray, is_hidden_in_tray, remove_tray_icon, send_desktop_notification,
    send_desktop_notification_with_sound, set_attention_badge,
};

#[cfg(not(target_os = "windows"))]
#[path = "tray_unix.rs"]
mod unix_instance;

#[cfg(not(target_os = "windows"))]
#[allow(unused_imports)]
pub use unix_instance::{
    acquire_single_instance_or_activate_existing, allow_close_now, exit_completely, hide_to_tray,
    init_tray, is_hidden_in_tray, remove_tray_icon, send_desktop_notification,
    send_desktop_notification_with_sound, set_attention_badge,
};
