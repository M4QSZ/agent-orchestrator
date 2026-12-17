//! Estado estático del hilo Win32 del overlay y hook global `WH_KEYBOARD_LL` para `Escape`.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, Ordering};
use std::sync::{Mutex, Once, OnceLock};

use super::state::abort_pc_control;
use super::win_ffi::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
    VK_ESCAPE, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};

pub(super) static OVERLAY_ACTIVE: AtomicBool = AtomicBool::new(false);
pub(super) static PILL_HOVERED: AtomicBool = AtomicBool::new(false);
pub(super) static OVERLAY_THREAD_READY: Once = Once::new();
pub(super) static GLOW_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static PILL_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static CURSOR_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static TRACKED_MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static KB_HOOK: AtomicIsize = AtomicIsize::new(0);
pub(super) static ACTION_LABEL: OnceLock<Mutex<String>> = OnceLock::new();
pub(super) static LAST_PULSE_MS: AtomicI64 = AtomicI64::new(0);

pub(super) fn is_local_overlay_active() -> bool {
    OVERLAY_ACTIVE.load(Ordering::Acquire)
}

pub(super) fn current_action_label() -> String {
    ACTION_LABEL
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

unsafe extern "system" fn kb_ll_hook_proc(n_code: i32, w_param: usize, l_param: isize) -> isize {
    unsafe {
        if n_code >= 0
            && OVERLAY_ACTIVE.load(Ordering::Acquire)
            && (w_param == WM_KEYDOWN || w_param == WM_SYSKEYDOWN)
            && l_param != 0
        {
            let kb = &*(l_param as *const KBDLLHOOKSTRUCT);
            let is_injected = (kb.flags & LLKHF_INJECTED) != 0;
            if kb.vk_code == VK_ESCAPE && !is_injected {
                abort_pc_control("Usuario presionó Escape");
                return 1;
            }
        }
        CallNextHookEx(0, n_code, w_param, l_param)
    }
}

pub(super) unsafe fn install_esc_hook() {
    unsafe {
        if KB_HOOK.load(Ordering::Acquire) != 0 {
            return;
        }
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, kb_ll_hook_proc, 0, 0);
        if h != 0 {
            KB_HOOK.store(h, Ordering::Release);
        }
    }
}

pub(super) unsafe fn uninstall_esc_hook() {
    unsafe {
        let h = KB_HOOK.swap(0, Ordering::AcqRel);
        if h != 0 {
            let _ = UnhookWindowsHookEx(h);
        }
    }
}
