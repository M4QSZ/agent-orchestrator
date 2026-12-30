//! Estado estático del hilo Win32 del overlay y hooks globales `WH_KEYBOARD_LL` (`Escape`)
//! + `WH_MOUSE_LL` (takeover físico instantáneo al mover el ratón real).

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicIsize, Ordering};
use std::sync::{Mutex, Once, OnceLock};

use super::confirm_gate::{
    approve_pending_confirmation, deny_pending_confirmation, has_pending_confirmation,
};
use super::state::{
    abort_pc_control, is_synthetic_input_active, note_user_pointer_activity, now_ms,
};
use super::win_ffi::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
    LLMHF_INJECTED, MSLLHOOKSTRUCT, VK_ESCAPE, VK_RETURN, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN,
    WM_MOUSEMOVE, WM_SYSKEYDOWN,
};

pub(super) static OVERLAY_ACTIVE: AtomicBool = AtomicBool::new(false);
pub(super) static PILL_HOVERED: AtomicBool = AtomicBool::new(false);
pub(super) static OVERLAY_THREAD_READY: Once = Once::new();
pub(super) static GLOW_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static PILL_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static CURSOR_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static TRACKED_MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static KB_HOOK: AtomicIsize = AtomicIsize::new(0);
static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
static LAST_PHYS_X: AtomicI32 = AtomicI32::new(i32::MIN);
static LAST_PHYS_Y: AtomicI32 = AtomicI32::new(i32::MIN);
static LAST_PHYS_MS: AtomicI64 = AtomicI64::new(0);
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

fn is_modifier_vk(vk: u32) -> bool {
    matches!(
        vk,
        0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5 | 0x14 // Shift, Ctrl, Alt, Win, CapsLock
    )
}

unsafe extern "system" fn kb_ll_hook_proc(n_code: i32, w_param: usize, l_param: isize) -> isize {
    unsafe {
        if n_code >= 0
            && OVERLAY_ACTIVE.load(Ordering::Acquire)
            && (w_param == WM_KEYDOWN || w_param == WM_SYSKEYDOWN)
            && l_param != 0
        {
            let kb = &*(l_param as *const KBDLLHOOKSTRUCT);
            let is_injected = (kb.flags & LLKHF_INJECTED) != 0 || is_synthetic_input_active();
            if !is_injected {
                if has_pending_confirmation() {
                    if kb.vk_code == VK_RETURN {
                        approve_pending_confirmation();
                        return 1;
                    }
                    if kb.vk_code == VK_ESCAPE {
                        deny_pending_confirmation();
                        return 1;
                    }
                }
                if kb.vk_code == VK_ESCAPE {
                    abort_pc_control("Usuario presionó Escape");
                    return 1;
                }
                // Let the user keep typing freely; soft-yield foreground SendInput briefly without pausing UIA/Dive In.
                if !is_modifier_vk(kb.vk_code) {
                    note_user_pointer_activity(500);
                }
            }
        }
        CallNextHookEx(0, n_code, w_param, l_param)
    }
}

unsafe extern "system" fn mouse_ll_hook_proc(n_code: i32, w_param: usize, l_param: isize) -> isize {
    unsafe {
        if n_code >= 0
            && OVERLAY_ACTIVE.load(Ordering::Acquire)
            && w_param == WM_MOUSEMOVE as usize
            && l_param != 0
        {
            let ms = &*(l_param as *const MSLLHOOKSTRUCT);
            let is_injected = (ms.flags & LLMHF_INJECTED) != 0 || is_synthetic_input_active();
            if !is_injected {
                let now = now_ms();
                let prev_x = LAST_PHYS_X.swap(ms.pt.x, Ordering::AcqRel);
                let prev_y = LAST_PHYS_Y.swap(ms.pt.y, Ordering::AcqRel);
                let prev_t = LAST_PHYS_MS.swap(now, Ordering::AcqRel);
                if prev_x != i32::MIN && now.saturating_sub(prev_t) <= 250 {
                    let dx = (ms.pt.x - prev_x).abs();
                    let dy = (ms.pt.y - prev_y).abs();
                    // Soft-yield foreground SendInput briefly instead of hard-locking Dive In when the user moves their mouse.
                    if dx + dy >= 48 {
                        note_user_pointer_activity(500);
                    }
                }
            }
        }
        CallNextHookEx(0, n_code, w_param, l_param)
    }
}

pub(super) unsafe fn install_esc_hook() {
    unsafe {
        if KB_HOOK.load(Ordering::Acquire) == 0 {
            let h = SetWindowsHookExW(WH_KEYBOARD_LL, kb_ll_hook_proc, 0, 0);
            if h != 0 {
                KB_HOOK.store(h, Ordering::Release);
            }
        }
        if MOUSE_HOOK.load(Ordering::Acquire) == 0 {
            LAST_PHYS_X.store(i32::MIN, Ordering::Release);
            LAST_PHYS_Y.store(i32::MIN, Ordering::Release);
            LAST_PHYS_MS.store(0, Ordering::Release);
            let hm = SetWindowsHookExW(WH_MOUSE_LL, mouse_ll_hook_proc, 0, 0);
            if hm != 0 {
                MOUSE_HOOK.store(hm, Ordering::Release);
            }
        }
    }
}

pub(super) unsafe fn uninstall_esc_hook() {
    unsafe {
        let h = KB_HOOK.swap(0, Ordering::AcqRel);
        if h != 0 {
            let _ = UnhookWindowsHookEx(h);
        }
        let hm = MOUSE_HOOK.swap(0, Ordering::AcqRel);
        if hm != 0 {
            let _ = UnhookWindowsHookEx(hm);
        }
    }
}
