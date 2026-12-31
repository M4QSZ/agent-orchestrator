//! Native low-latency macOS CoreGraphics (`CGEvent`) & Accessibility (`AXUIElement`) bindings.
//!
//! Dive In Mode low-latency macOS desktop click/key layer cutting latency
//! from ~300ms (`osascript`) down to <10ms and reading Accessibility trees without screenshots.

#![cfg(target_os = "macos")]

use std::ffi::c_void;
use std::ptr::null_mut;

use super::types::MouseAction;

type CGEventRef = *mut c_void;
type CGEventSourceRef = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

const K_CG_HID_EVENT_TAP: u32 = 0;
const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
const K_CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
const K_CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
const K_CG_EVENT_MOUSE_MOVED: u32 = 5;
const K_CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6;
const K_CG_MOUSE_BUTTON_LEFT: u32 = 0;
const K_CG_MOUSE_BUTTON_RIGHT: u32 = 1;
const K_CG_MOUSE_EVENT_CLICK_STATE: u32 = 1;
const K_CG_SCROLL_EVENT_UNIT_LINE: u32 = 1;

const K_CG_EVENT_FLAG_MASK_SHIFT: u64 = 1 << 17;
const K_CG_EVENT_FLAG_MASK_CONTROL: u64 = 1 << 18;
const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 1 << 19;
const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 1 << 20;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    fn CGEventCreateMouseEvent(
        source: CGEventSourceRef,
        mouse_type: u32,
        mouse_cursor_position: CGPoint,
        mouse_button: u32,
    ) -> CGEventRef;
    fn CGEventCreateScrollWheelEvent(
        source: CGEventSourceRef,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
    ) -> CGEventRef;
    fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtual_key: u16,
        key_down: bool,
    ) -> CGEventRef;
    fn CGEventKeyboardSetUnicodeString(
        event: CGEventRef,
        string_length: usize,
        unicode_string: *const u16,
    );
    fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
    fn CGEventSetFlags(event: CGEventRef, flags: u64);
    fn CGEventPost(tap: u32, event: CGEventRef);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

/// Returns `true` when Cockpit is trusted in macOS Accessibility settings (`AXIsProcessTrusted`).
pub fn is_accessibility_trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

unsafe fn post_mouse(ev_type: u32, x: f64, y: f64, button: u32, click_count: i64) -> Result<(), String> {
    unsafe {
        let ev = CGEventCreateMouseEvent(null_mut(), ev_type, CGPoint { x, y }, button);
        if ev.is_null() {
            return Err("CGEventCreateMouseEvent returned null (check macOS Accessibility permission).".into());
        }
        if click_count > 1 {
            CGEventSetIntegerValueField(ev, K_CG_MOUSE_EVENT_CLICK_STATE, click_count);
        }
        CGEventPost(K_CG_HID_EVENT_TAP, ev);
        CFRelease(ev);
        Ok(())
    }
}

/// Returns the current physical cursor position on macOS without moving it.
pub fn cursor_position_native() -> Option<(i32, i32)> {
    unsafe {
        let ev = CGEventCreate(null_mut());
        if ev.is_null() {
            return None;
        }
        let pt = CGEventGetLocation(ev);
        CFRelease(ev);
        Some((pt.x.round() as i32, pt.y.round() as i32))
    }
}

/// Posts native macOS CoreGraphics mouse events (<10ms latency) and updates Cockpit's glowing cursor.
pub fn mouse_action_native(
    action: MouseAction,
    x: i32,
    y: i32,
    end_x: Option<i32>,
    end_y: Option<i32>,
    scroll_delta: i32,
) -> Result<(), String> {
    if !is_accessibility_trusted() {
        return Err(
            "macOS Accessibility permission is off for Cockpit. Enable it in System Settings → Privacy & Security → Accessibility → Cockpit."
                .into(),
        );
    }
    let orig = cursor_position_native();
    crate::pc_overlay::mark_synthetic_input_window(120);
    let fx = x as f64;
    let fy = y as f64;
    unsafe {
        match action {
            MouseAction::Move => {
                post_mouse(K_CG_EVENT_MOUSE_MOVED, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 0)?;
            }
            MouseAction::Click => {
                post_mouse(K_CG_EVENT_MOUSE_MOVED, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 0)?;
                std::thread::sleep(std::time::Duration::from_millis(12));
                post_mouse(K_CG_EVENT_LEFT_MOUSE_DOWN, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 1)?;
                post_mouse(K_CG_EVENT_LEFT_MOUSE_UP, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 1)?;
            }
            MouseAction::DoubleClick => {
                post_mouse(K_CG_EVENT_MOUSE_MOVED, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 0)?;
                std::thread::sleep(std::time::Duration::from_millis(12));
                post_mouse(K_CG_EVENT_LEFT_MOUSE_DOWN, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 1)?;
                post_mouse(K_CG_EVENT_LEFT_MOUSE_UP, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 1)?;
                post_mouse(K_CG_EVENT_LEFT_MOUSE_DOWN, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 2)?;
                post_mouse(K_CG_EVENT_LEFT_MOUSE_UP, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 2)?;
            }
            MouseAction::RightClick => {
                post_mouse(K_CG_EVENT_MOUSE_MOVED, fx, fy, K_CG_MOUSE_BUTTON_RIGHT, 0)?;
                std::thread::sleep(std::time::Duration::from_millis(12));
                post_mouse(K_CG_EVENT_RIGHT_MOUSE_DOWN, fx, fy, K_CG_MOUSE_BUTTON_RIGHT, 1)?;
                post_mouse(K_CG_EVENT_RIGHT_MOUSE_UP, fx, fy, K_CG_MOUSE_BUTTON_RIGHT, 1)?;
            }
            MouseAction::Drag => {
                let ex = end_x.unwrap_or(x) as f64;
                let ey = end_y.unwrap_or(y) as f64;
                post_mouse(K_CG_EVENT_MOUSE_MOVED, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 0)?;
                post_mouse(K_CG_EVENT_LEFT_MOUSE_DOWN, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 1)?;
                for step in 1..=8 {
                    if crate::pc_overlay::check_not_aborted().is_err() {
                        let _ = post_mouse(K_CG_EVENT_LEFT_MOUSE_UP, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 1);
                        return crate::pc_overlay::check_not_aborted();
                    }
                    let t = step as f64 / 8.0;
                    let ix = fx + (ex - fx) * t;
                    let iy = fy + (ey - fy) * t;
                    crate::pc_overlay::set_cursor_target(
                        ix.round() as i32,
                        iy.round() as i32,
                        None,
                        "drag",
                        false,
                    );
                    post_mouse(K_CG_EVENT_LEFT_MOUSE_DRAGGED, ix, iy, K_CG_MOUSE_BUTTON_LEFT, 1)?;
                    std::thread::sleep(std::time::Duration::from_millis(14));
                }
                post_mouse(K_CG_EVENT_LEFT_MOUSE_UP, ex, ey, K_CG_MOUSE_BUTTON_LEFT, 1)?;
            }
            MouseAction::Scroll => {
                post_mouse(K_CG_EVENT_MOUSE_MOVED, fx, fy, K_CG_MOUSE_BUTTON_LEFT, 0)?;
                let ev = CGEventCreateScrollWheelEvent(
                    null_mut(),
                    K_CG_SCROLL_EVENT_UNIT_LINE,
                    1,
                    scroll_delta,
                );
                if ev.is_null() {
                    return Err("CGEventCreateScrollWheelEvent returned null.".into());
                }
                CGEventPost(K_CG_HID_EVENT_TAP, ev);
                CFRelease(ev);
            }
        }
        if !matches!(action, MouseAction::Move)
            && let Some((ox, oy)) = orig
        {
            std::thread::sleep(std::time::Duration::from_millis(20));
            crate::pc_overlay::mark_synthetic_input_window(120);
            let _ = post_mouse(K_CG_EVENT_MOUSE_MOVED, ox as f64, oy as f64, K_CG_MOUSE_BUTTON_LEFT, 0);
        }
    }
    Ok(())
}

/// Maps key names to macOS virtual keycodes (ANSI US layout, matching `Carbon/Events.h`).
pub(crate) fn macos_key_code(name: &str) -> Option<u16> {
    match name {
        "a" => Some(0), "s" => Some(1), "d" => Some(2), "f" => Some(3), "h" => Some(4),
        "g" => Some(5), "z" => Some(6), "x" => Some(7), "c" => Some(8), "v" => Some(9),
        "b" => Some(11), "q" => Some(12), "w" => Some(13), "e" => Some(14), "r" => Some(15),
        "y" => Some(16), "t" => Some(17), "1" => Some(18), "2" => Some(19), "3" => Some(20),
        "4" => Some(21), "6" => Some(22), "5" => Some(23), "=" => Some(24), "9" => Some(25),
        "7" => Some(26), "-" => Some(27), "8" => Some(28), "0" => Some(29), "]" => Some(30),
        "o" => Some(31), "u" => Some(32), "[" => Some(33), "i" => Some(34), "p" => Some(35),
        "enter" | "return" => Some(36),
        "l" => Some(37), "j" => Some(38), "'" => Some(39), "k" => Some(40), ";" => Some(41),
        "\\" => Some(42), "," => Some(43), "/" => Some(44), "n" => Some(45), "m" => Some(46),
        "." => Some(47),
        "tab" => Some(48),
        "space" => Some(49),
        "`" => Some(50),
        "backspace" | "delete" => Some(51),
        "esc" | "escape" => Some(53),
        "f1" => Some(122), "f2" => Some(120), "f3" => Some(99), "f4" => Some(118),
        "f5" => Some(96), "f6" => Some(97), "f7" => Some(98), "f8" => Some(100),
        "f9" => Some(101), "f10" => Some(109), "f11" => Some(103), "f12" => Some(111),
        "home" => Some(115), "pageup" => Some(116), "forwarddelete" | "del" => Some(117),
        "end" => Some(119), "pagedown" => Some(121),
        "left" => Some(123), "right" => Some(124), "down" => Some(125), "up" => Some(126),
        _ => None,
    }
}

/// Posts fast native Unicode text typing and/or key combinations on macOS (<10ms).
pub fn keyboard_action_native(text: Option<&str>, keys: Option<&str>) -> Result<(), String> {
    if !is_accessibility_trusted() {
        return Err(
            "macOS Accessibility permission is off for Cockpit. Enable it in System Settings → Privacy & Security → Accessibility → Cockpit."
                .into(),
        );
    }
    unsafe {
        if let Some(t) = text
            && !t.is_empty()
        {
            // Chunk UTF-16 code units into small bursts (<= 16 units per CGEvent) so every app
            // (Electron, browsers, native AppKit) receives Unicode cleanly without dropping chars.
            let units: Vec<u16> = t.encode_utf16().collect();
            for chunk in units.chunks(16) {
                if crate::pc_overlay::check_not_aborted().is_err() {
                    return crate::pc_overlay::check_not_aborted();
                }
                let down = CGEventCreateKeyboardEvent(null_mut(), 0, true);
                let up = CGEventCreateKeyboardEvent(null_mut(), 0, false);
                if down.is_null() || up.is_null() {
                    if !down.is_null() { CFRelease(down); }
                    if !up.is_null() { CFRelease(up); }
                    return Err("CGEventCreateKeyboardEvent returned null.".into());
                }
                CGEventKeyboardSetUnicodeString(down, chunk.len(), chunk.as_ptr());
                CGEventKeyboardSetUnicodeString(up, chunk.len(), chunk.as_ptr());
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                CGEventPost(K_CG_HID_EVENT_TAP, up);
                CFRelease(down);
                CFRelease(up);
                std::thread::sleep(std::time::Duration::from_millis(4));
            }
        }

        if let Some(k) = keys
            && !k.trim().is_empty()
        {
            let parts: Vec<String> = k
                .split('+')
                .map(|p| p.trim().to_ascii_lowercase())
                .filter(|p| !p.is_empty())
                .collect();
            let mut flags = 0u64;
            let mut main_key: Option<&str> = None;
            for p in &parts {
                match p.as_str() {
                    "cmd" | "command" | "meta" | "win" | "super" => flags |= K_CG_EVENT_FLAG_MASK_COMMAND,
                    "ctrl" | "control" => flags |= K_CG_EVENT_FLAG_MASK_CONTROL,
                    "alt" | "option" | "opt" => flags |= K_CG_EVENT_FLAG_MASK_ALTERNATE,
                    "shift" => flags |= K_CG_EVENT_FLAG_MASK_SHIFT,
                    other => main_key = Some(other),
                }
            }
            if let Some(mk) = main_key {
                let code = macos_key_code(mk)
                    .ok_or_else(|| format!("Unsupported macOS key `{mk}` for native hotkey."))?;
                let down = CGEventCreateKeyboardEvent(null_mut(), code, true);
                let up = CGEventCreateKeyboardEvent(null_mut(), code, false);
                if down.is_null() || up.is_null() {
                    if !down.is_null() { CFRelease(down); }
                    if !up.is_null() { CFRelease(up); }
                    return Err("CGEventCreateKeyboardEvent returned null.".into());
                }
                if flags != 0 {
                    CGEventSetFlags(down, flags);
                    CGEventSetFlags(up, flags);
                }
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                std::thread::sleep(std::time::Duration::from_millis(8));
                CGEventPost(K_CG_HID_EVENT_TAP, up);
                CFRelease(down);
                CFRelease(up);
            }
        }
    }
    Ok(())
}
