//! Hilo dedicado de mensajes Win32 (`cockpit-pc-overlay`) y `WndProc` de borde y píldora.

use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use super::state::{
    abort_pc_control, load_state_cached, now_ms, StateCache, CURSOR_WINDOW_CLASS, GLOW_WINDOW_CLASS,
    IDLE_TIMEOUT_MS, PILL_WINDOW_CLASS, TARGET_WINDOW_CLASS,
};
use super::win_cursor::CursorSurface;
use super::win_ffi::{
    set_capture_exclusion, utf16_z, virtual_screen_bounds, CreateWindowExW, DefWindowProcW,
    DispatchMessageW, GetMessageW, GetModuleHandleW, GetSystemMetrics, KillTimer, LoadCursorW,
    PostMessageW, RegisterClassExW, SetCursor, SetTimer, SetWindowDisplayAffinity, SetWindowPos,
    ShowWindow, TrackMouseEvent, TranslateMessage, HWND_TOPMOST, IDC_HAND, MA_NOACTIVATE, MSG,
    POINT, SM_CXSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, TIMER_ANIM_ID,
    TME_LEAVE, TRACKMOUSEEVENT, WDA_EXCLUDEFROMCAPTURE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSELEAVE, WM_MOUSEMOVE, WM_OVERLAY_ACTIVATE, WM_OVERLAY_DEACTIVATE,
    WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use super::win_glow::GlowSurface;
use super::win_hook::{
    current_action_label, install_esc_hook, uninstall_esc_hook, ACTION_LABEL, CURSOR_HWND,
    GLOW_HWND, LAST_PULSE_MS, OVERLAY_ACTIVE, OVERLAY_THREAD_READY, PILL_HOVERED, PILL_HWND,
    TARGET_HWND, TRACKED_MAIN_HWND,
};
use super::win_pill::PillSurface;
use super::win_target::TargetSurface;

thread_local! {
    static STATE_CACHE: std::cell::RefCell<StateCache> = const { std::cell::RefCell::new(None) };
    static SURFACE: std::cell::RefCell<Option<GlowSurface>> = const { std::cell::RefCell::new(None) };
    static PILL_SURFACE: std::cell::RefCell<Option<PillSurface>> = const { std::cell::RefCell::new(None) };
    static CURSOR_SURFACE: std::cell::RefCell<Option<CursorSurface>> = const { std::cell::RefCell::new(None) };
    static TARGET_SURFACE: std::cell::RefCell<Option<TargetSurface>> = const { std::cell::RefCell::new(None) };
}

unsafe fn update_and_show_target(phase: f32) {
    let target_hwnd = TARGET_HWND.load(Ordering::Acquire);
    if target_hwnd == 0 {
        return;
    }
    let st = STATE_CACHE.with_borrow_mut(load_state_cached);
    let now = now_ms();
    unsafe {
        if st.active
            && !st.aborted
            && let Some([rx, ry, rw, rh]) = st.active_highlight_rect(now)
            && rw >= 8
            && rh >= 8
            && rw <= 2400
            && rh <= 1600
        {
            let pad = 8i32;
            let tw = (rw + pad * 2).clamp(16, 2048);
            let th = (rh + pad * 2).clamp(16, 1440);
            TARGET_SURFACE.with(|cell| {
                let mut slot = cell.borrow_mut();
                let recreate = slot.as_ref().is_none_or(|t| t.width != tw || t.height != th);
                if recreate {
                    *slot = TargetSurface::create(tw, th);
                }
                if let Some(ts) = slot.as_mut() {
                    ts.paint_frame(target_hwnd, rx - pad, ry - pad, &st, phase);
                }
            });
        } else {
            ShowWindow(target_hwnd, SW_HIDE);
        }
    }
}

unsafe fn update_and_show_cursor(phase: f32) {
    let cursor_hwnd = CURSOR_HWND.load(Ordering::Acquire);
    if cursor_hwnd == 0 {
        return;
    }
    let st = STATE_CACHE.with_borrow_mut(load_state_cached);
    unsafe {
        if st.active && !st.aborted && st.custom_cursor_enabled && st.cursor_visible {
            CURSOR_SURFACE.with(|cell| {
                let mut slot = cell.borrow_mut();
                if slot.is_none() {
                    *slot = CursorSurface::create();
                }
                if let Some(cs) = slot.as_mut() {
                    cs.paint_frame(cursor_hwnd, &st, phase);
                }
            });
        } else {
            CURSOR_SURFACE.with(|cell| {
                if let Some(cs) = cell.borrow_mut().as_mut() {
                    cs.mark_hidden();
                }
            });
            ShowWindow(cursor_hwnd, SW_HIDE);
        }
    }
}

unsafe fn update_and_show_pill(pill: isize, screen_w: i32, phase: f32, ensure_topmost: bool) {
    let st = STATE_CACHE.with_borrow_mut(load_state_cached);
    unsafe {
        if st.dive_in_pet_hud {
            ShowWindow(pill, SW_HIDE);
            return;
        }
        let label = current_action_label();
        let hovered = PILL_HOVERED.load(Ordering::Acquire);
        PILL_SURFACE.with(|cell| {
            let mut slot = cell.borrow_mut();
            let recreate = slot.as_ref().is_none_or(|p| p.screen_w != screen_w);
            if recreate {
                *slot = PillSurface::create(screen_w);
            }
            if let Some(ps) = slot.as_mut() {
                ps.paint_frame(pill, phase, hovered, &label);
                if ensure_topmost || recreate {
                    let _ = SetWindowPos(
                        pill, HWND_TOPMOST, ps.win_x, ps.win_y, ps.width, ps.height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    let _ = SetWindowDisplayAffinity(pill, WDA_EXCLUDEFROMCAPTURE);
                    ShowWindow(pill, SW_SHOWNOACTIVATE);
                }
            }
        });
    }
}

unsafe extern "system" fn glow_wnd_proc(
    hwnd: isize, msg: u32, w_param: usize, l_param: isize,
) -> isize {
    unsafe {
        match msg {
            WM_OVERLAY_ACTIVATE => {
                let was_active = OVERLAY_ACTIVE.swap(true, Ordering::AcqRel);
                let main_hwnd = TRACKED_MAIN_HWND.load(Ordering::Acquire);
                set_capture_exclusion(main_hwnd, true);
                let (vx, vy, vw, vh) = virtual_screen_bounds();
                let primary_w = GetSystemMetrics(SM_CXSCREEN).max(640);

                let mut phase = 0.0f32;
                let mut resized = false;
                SURFACE.with(|cell| {
                    let mut slot = cell.borrow_mut();
                    let recreate = slot.as_ref().is_none_or(|s| s.width != vw || s.height != vh);
                    if recreate {
                        *slot = GlowSurface::create(vw, vh);
                        resized = true;
                    }
                    if let Some(surf) = slot.as_mut() {
                        if !was_active || resized {
                            surf.paint_frame(hwnd);
                        }
                        phase = surf.phase;
                    }
                });

                if !was_active || resized {
                    let _ = SetWindowPos(
                        hwnd, HWND_TOPMOST, vx, vy, vw, vh, SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }

                let pill = PILL_HWND.load(Ordering::Acquire);
                if pill != 0 {
                    update_and_show_pill(pill, primary_w, phase, !was_active || resized);
                }
                update_and_show_target(phase);
                update_and_show_cursor(phase);
                if !was_active {
                    install_esc_hook();
                    let _ = SetTimer(hwnd, TIMER_ANIM_ID, 33, 0);
                }
                0
            }
            WM_OVERLAY_DEACTIVATE => {
                OVERLAY_ACTIVE.store(false, Ordering::Release);
                PILL_HOVERED.store(false, Ordering::Release);
                let _ = KillTimer(hwnd, TIMER_ANIM_ID);
                uninstall_esc_hook();
                ShowWindow(hwnd, SW_HIDE);
                let pill = PILL_HWND.load(Ordering::Acquire);
                if pill != 0 {
                    ShowWindow(pill, SW_HIDE);
                }
                let cursor = CURSOR_HWND.load(Ordering::Acquire);
                if cursor != 0 {
                    ShowWindow(cursor, SW_HIDE);
                }
                let target = TARGET_HWND.load(Ordering::Acquire);
                if target != 0 {
                    ShowWindow(target, SW_HIDE);
                }
                SURFACE.with(|cell| *cell.borrow_mut() = None);
                PILL_SURFACE.with(|cell| *cell.borrow_mut() = None);
                CURSOR_SURFACE.with(|cell| *cell.borrow_mut() = None);
                TARGET_SURFACE.with(|cell| *cell.borrow_mut() = None);
                let main_hwnd = TRACKED_MAIN_HWND.load(Ordering::Acquire);
                set_capture_exclusion(main_hwnd, false);
                0
            }
            WM_TIMER => {
                if w_param == TIMER_ANIM_ID {
                    let st = STATE_CACHE.with_borrow_mut(load_state_cached);
                    let last = LAST_PULSE_MS.load(Ordering::Acquire);
                    let keep_dive = st.dive_in_pet_hud && st.active && !st.aborted;
                    if !OVERLAY_ACTIVE.load(Ordering::Acquire)
                        || (!keep_dive && now_ms().saturating_sub(last) > IDLE_TIMEOUT_MS)
                    {
                        let _ = PostMessageW(hwnd, WM_OVERLAY_DEACTIVATE, 0, 0);
                        return 0;
                    }
                    let mut phase = 0.0f32;
                    SURFACE.with(|cell| {
                        if let Some(surf) = cell.borrow_mut().as_mut() {
                            surf.paint_frame(hwnd);
                            phase = surf.phase;
                        }
                    });
                    let pill = PILL_HWND.load(Ordering::Acquire);
                    if pill != 0 {
                        if st.dive_in_pet_hud {
                            ShowWindow(pill, SW_HIDE);
                        } else {
                            let label = current_action_label();
                            let hovered = PILL_HOVERED.load(Ordering::Acquire);
                            PILL_SURFACE.with(|cell| {
                                if let Some(ps) = cell.borrow_mut().as_mut() {
                                    ps.paint_frame(pill, phase, hovered, &label);
                                }
                            });
                        }
                    }
                    update_and_show_target(phase);
                    update_and_show_cursor(phase);
                }
                0
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE,
            WM_DESTROY => {
                let _ = KillTimer(hwnd, TIMER_ANIM_ID);
                uninstall_esc_hook();
                SURFACE.with(|cell| *cell.borrow_mut() = None);
                PILL_SURFACE.with(|cell| *cell.borrow_mut() = None);
                CURSOR_SURFACE.with(|cell| *cell.borrow_mut() = None);
                TARGET_SURFACE.with(|cell| *cell.borrow_mut() = None);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }
}

unsafe extern "system" fn pill_wnd_proc(
    hwnd: isize, msg: u32, w_param: usize, l_param: isize,
) -> isize {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => MA_NOACTIVATE,
            WM_SETCURSOR => {
                let hand = LoadCursorW(0, IDC_HAND);
                if hand != 0 {
                    SetCursor(hand);
                    return 1;
                }
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_MOUSEMOVE => {
                if !PILL_HOVERED.swap(true, Ordering::AcqRel) {
                    let mut tme = TRACKMOUSEEVENT {
                        cb_size: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dw_flags: TME_LEAVE,
                        hwnd_track: hwnd,
                        dw_hover_time: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    let phase = SURFACE.with(|c| c.borrow().as_ref().map(|s| s.phase).unwrap_or(0.0));
                    let label = current_action_label();
                    PILL_SURFACE.with(|cell| {
                        if let Some(ps) = cell.borrow_mut().as_mut() {
                            ps.paint_frame(hwnd, phase, true, &label);
                        }
                    });
                }
                0
            }
            WM_MOUSELEAVE => {
                if PILL_HOVERED.swap(false, Ordering::AcqRel) {
                    let phase = SURFACE.with(|c| c.borrow().as_ref().map(|s| s.phase).unwrap_or(0.0));
                    let label = current_action_label();
                    PILL_SURFACE.with(|cell| {
                        if let Some(ps) = cell.borrow_mut().as_mut() {
                            ps.paint_frame(hwnd, phase, false, &label);
                        }
                    });
                }
                0
            }
            WM_LBUTTONUP => {
                abort_pc_control("Usuario pulsó Salir en el indicador PC");
                0
            }
            WM_ERASEBKGND => 1,
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }
}

fn ensure_overlay_thread() {
    OVERLAY_THREAD_READY.call_once(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<()>(1);
        std::thread::Builder::new()
            .name("cockpit-pc-overlay".into())
            .spawn(move || unsafe {
                let hinst = GetModuleHandleW(null());
                let glow_cls = utf16_z(GLOW_WINDOW_CLASS);
                let pill_cls = utf16_z(PILL_WINDOW_CLASS);
                let cursor_cls = utf16_z(CURSOR_WINDOW_CLASS);
                let target_cls = utf16_z(TARGET_WINDOW_CLASS);

                let wc_glow = WNDCLASSEXW {
                    cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0, lpfn_wnd_proc: glow_wnd_proc, cb_cls_extra: 0, cb_wnd_extra: 0,
                    h_instance: hinst, h_icon: 0, h_cursor: 0, hbr_background: 0,
                    lpsz_menu_name: null(), lpsz_class_name: glow_cls.as_ptr(), h_icon_sm: 0,
                };
                RegisterClassExW(&wc_glow);

                let wc_pill = WNDCLASSEXW {
                    cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0, lpfn_wnd_proc: pill_wnd_proc, cb_cls_extra: 0, cb_wnd_extra: 0,
                    h_instance: hinst, h_icon: 0, h_cursor: 0, hbr_background: 0,
                    lpsz_menu_name: null(), lpsz_class_name: pill_cls.as_ptr(), h_icon_sm: 0,
                };
                RegisterClassExW(&wc_pill);

                let wc_cursor = WNDCLASSEXW {
                    cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0, lpfn_wnd_proc: DefWindowProcW, cb_cls_extra: 0, cb_wnd_extra: 0,
                    h_instance: hinst, h_icon: 0, h_cursor: 0, hbr_background: 0,
                    lpsz_menu_name: null(), lpsz_class_name: cursor_cls.as_ptr(), h_icon_sm: 0,
                };
                RegisterClassExW(&wc_cursor);

                let wc_target = WNDCLASSEXW {
                    cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0, lpfn_wnd_proc: DefWindowProcW, cb_cls_extra: 0, cb_wnd_extra: 0,
                    h_instance: hinst, h_icon: 0, h_cursor: 0, hbr_background: 0,
                    lpsz_menu_name: null(), lpsz_class_name: target_cls.as_ptr(), h_icon_sm: 0,
                };
                RegisterClassExW(&wc_target);

                let glow_hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    glow_cls.as_ptr(), glow_cls.as_ptr(), WS_POPUP, 0, 0, 100, 100, 0, 0, hinst, null_mut(),
                );
                let pill_hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    pill_cls.as_ptr(), pill_cls.as_ptr(), WS_POPUP, 0, 0, 400, 36, 0, 0, hinst, null_mut(),
                );
                let cursor_dim = super::cursor_render::CURSOR_CANVAS_LOGICAL as i32;
                let cursor_hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    cursor_cls.as_ptr(), cursor_cls.as_ptr(), WS_POPUP, 0, 0, cursor_dim, cursor_dim, 0, 0, hinst, null_mut(),
                );
                let target_hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    target_cls.as_ptr(), target_cls.as_ptr(), WS_POPUP, 0, 0, 120, 48, 0, 0, hinst, null_mut(),
                );
                if glow_hwnd != 0 {
                    let _ = SetWindowDisplayAffinity(glow_hwnd, WDA_EXCLUDEFROMCAPTURE);
                    GLOW_HWND.store(glow_hwnd, Ordering::Release);
                }
                if pill_hwnd != 0 {
                    let _ = SetWindowDisplayAffinity(pill_hwnd, WDA_EXCLUDEFROMCAPTURE);
                    PILL_HWND.store(pill_hwnd, Ordering::Release);
                }
                if cursor_hwnd != 0 {
                    let _ = SetWindowDisplayAffinity(cursor_hwnd, WDA_EXCLUDEFROMCAPTURE);
                    CURSOR_HWND.store(cursor_hwnd, Ordering::Release);
                }
                if target_hwnd != 0 {
                    let _ = SetWindowDisplayAffinity(target_hwnd, WDA_EXCLUDEFROMCAPTURE);
                    TARGET_HWND.store(target_hwnd, Ordering::Release);
                }
                let _ = tx.send(());

                let mut msg = MSG {
                    hwnd: 0, message: 0, w_param: 0, l_param: 0, time: 0, pt: POINT::default(),
                };
                while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            })
            .ok();
        let _ = rx.recv_timeout(std::time::Duration::from_millis(500));
    });
}

pub(super) fn activate_local_overlay(main_hwnd: isize, action_label: &str) {
    if main_hwnd != 0 {
        TRACKED_MAIN_HWND.store(main_hwnd, Ordering::Release);
        set_capture_exclusion(main_hwnd, true);
    }
    LAST_PULSE_MS.store(now_ms(), Ordering::Release);
    if let Ok(mut g) = ACTION_LABEL.get_or_init(|| Mutex::new(String::new())).lock() {
        *g = action_label.to_string();
    }
    ensure_overlay_thread();
    let glow = GLOW_HWND.load(Ordering::Acquire);
    if glow != 0 {
        unsafe {
            let _ = PostMessageW(glow, WM_OVERLAY_ACTIVATE, 0, 0);
        }
    }
}

pub(super) fn deactivate_local_overlay(main_hwnd: isize) {
    let target_main = if main_hwnd != 0 {
        TRACKED_MAIN_HWND.store(main_hwnd, Ordering::Release);
        main_hwnd
    } else {
        TRACKED_MAIN_HWND.load(Ordering::Acquire)
    };
    set_capture_exclusion(target_main, false);
    OVERLAY_ACTIVE.store(false, Ordering::Release);
    let glow = GLOW_HWND.load(Ordering::Acquire);
    if glow != 0 {
        unsafe {
            let _ = PostMessageW(glow, WM_OVERLAY_DEACTIVATE, 0, 0);
        }
    }
}
