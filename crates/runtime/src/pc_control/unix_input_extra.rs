//! Cross-platform macOS & Linux cursor-preservation and media/OEM hotkey helpers.
//! Keeps physical user cursor undisturbed on Linux (`xdotool`) and adds volume/media support
//! for voice reflexes on macOS (`osascript`) and Linux (`xdotool` XF86 keysyms).

#![cfg(not(target_os = "windows"))]

use std::process::Command;

/// Returns the current physical cursor position on macOS (`CGEvent`) or Linux (`xdotool`).
pub(super) fn cursor_position() -> Option<(i32, i32)> {
    #[cfg(target_os = "macos")]
    {
        super::macos_native::cursor_position_native()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let out = Command::new("xdotool")
            .args(["getmouselocation", "--shell"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut x = None;
        let mut y = None;
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("X=") {
                x = v.trim().parse::<i32>().ok();
            } else if let Some(v) = line.strip_prefix("Y=") {
                y = v.trim().parse::<i32>().ok();
            }
        }
        Some((x?, y?))
    }
}

/// Restores the physical mouse cursor on Linux X11 after a synthetic click/scroll so Cockpit
/// does not hijack the user's pointer.
pub(super) fn restore_linux_cursor(orig: Option<(i32, i32)>) {
    #[cfg(not(target_os = "macos"))]
    if let Some((ox, oy)) = orig {
        std::thread::sleep(std::time::Duration::from_millis(20));
        crate::pc_overlay::mark_synthetic_input_window(120);
        let _ = Command::new("xdotool")
            .args(["mousemove", &ox.to_string(), &oy.to_string()])
            .status();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = orig;
    }
}

/// Handles OS volume/media hotkeys on macOS (`osascript`) and Linux (`xdotool` XF86 keysyms).
/// Returns `Some(Ok(()))` if handled directly, or `None` to fall through to standard hotkeys.
pub(super) fn try_unix_media_hotkey(combo: &str) -> Option<Result<(), String>> {
    let key = combo.trim().to_ascii_lowercase();
    #[cfg(target_os = "macos")]
    {
        let script = match key.as_str() {
            "volumeup" => "set volume output volume ((output volume of (get volume settings)) + 10)",
            "volumedown" => "set volume output volume ((output volume of (get volume settings)) - 10)",
            "volumemute" | "mute" => {
                "set volume output muted (not (output muted of (get volume settings)))"
            }
            _ => return None,
        };
        let status = Command::new("osascript").args(["-e", script]).status();
        return Some(match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("osascript volume failed ({s})")),
            Err(e) => Err(e.to_string()),
        });
    }
    #[cfg(not(target_os = "macos"))]
    {
        let xsym = match key.as_str() {
            "volumeup" => "XF86AudioRaiseVolume",
            "volumedown" => "XF86AudioLowerVolume",
            "volumemute" | "mute" => "XF86AudioMute",
            "mediaplaypause" => "XF86AudioPlay",
            "medianext" => "XF86AudioNext",
            "mediaprev" => "XF86AudioPrev",
            _ => return None,
        };
        let ok = Command::new("xdotool")
            .args(["key", "--clearmodifiers", xsym])
            .status()
            .is_ok_and(|s| s.success());
        Some(if ok {
            Ok(())
        } else {
            Err(format!("Media key `{xsym}` requires `xdotool` on Linux X11."))
        })
    }
}

/// Normalizes key tokens (e.g. `=`, `-`, `pageup`, `enter`) into X11 keysyms for `xdotool` on Linux.
#[cfg(not(target_os = "macos"))]
pub(super) fn normalize_linux_combo(combo: &str) -> String {
    combo
        .split('+')
        .map(|part| match part.trim().to_ascii_lowercase().as_str() {
            "enter" | "return" => "Return".to_string(),
            "esc" | "escape" => "Escape".to_string(),
            "tab" => "Tab".to_string(),
            "backspace" => "BackSpace".to_string(),
            "delete" | "del" => "Delete".to_string(),
            "home" => "Home".to_string(),
            "end" => "End".to_string(),
            "pageup" | "pgup" => "Page_Up".to_string(),
            "pagedown" | "pgdn" => "Page_Down".to_string(),
            "left" => "Left".to_string(),
            "right" => "Right".to_string(),
            "up" => "Up".to_string(),
            "down" => "Down".to_string(),
            "=" | "equal" | "equals" | "plus" => "equal".to_string(),
            "-" | "minus" | "dash" => "minus".to_string(),
            "[" | "bracketleft" => "bracketleft".to_string(),
            "]" | "bracketright" => "bracketright".to_string(),
            "," | "comma" => "comma".to_string(),
            "." | "period" => "period".to_string(),
            "/" | "slash" => "slash".to_string(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}
