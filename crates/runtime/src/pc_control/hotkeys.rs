//! Traductor de cadenas de atajos de teclado (ej. `"ctrl+shift+s"`) a códigos virtuales VK.

/// Convierte una combinación separada por `+` en su lista ordenada de virtual-key codes.
pub fn parse_hotkey_vks(combo: &str) -> Result<Vec<u16>, String> {
    let mut out = Vec::new();
    for raw in combo.split('+').map(|s| s.trim().to_ascii_lowercase()) {
        if raw.is_empty() {
            continue;
        }
        let vk = match raw.as_str() {
            "ctrl" | "control" => 0x11,
            "alt" | "menu" => 0x12,
            "shift" => 0x10,
            "win" | "super" | "meta" => 0x5B,
            "enter" | "return" => 0x0D,
            "tab" => 0x09,
            "esc" | "escape" => 0x1B,
            "space" => 0x20,
            "backspace" | "bksp" => 0x08,
            "del" | "delete" => 0x2E,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" | "pgup" => 0x21,
            "pagedown" | "pgdn" => 0x22,
            "left" => 0x25,
            "up" => 0x26,
            "right" => 0x27,
            "down" => 0x28,
            "f1" => 0x70,
            "f2" => 0x71,
            "f3" => 0x72,
            "f4" => 0x73,
            "f5" => 0x74,
            "f6" => 0x75,
            "f7" => 0x76,
            "f8" => 0x77,
            "f9" => 0x78,
            "f10" => 0x79,
            "f11" => 0x7A,
            "f12" => 0x7B,
            "printscreen" | "prtsc" => 0x2C,
            "=" | "equal" | "equals" | "plus" => 0xBB,
            "-" | "minus" | "dash" | "hyphen" => 0xBD,
            "," | "comma" => 0xBC,
            "." | "period" | "dot" => 0xBE,
            "/" | "slash" | "forwardslash" => 0xBF,
            "[" | "bracketleft" | "leftbracket" => 0xDB,
            "]" | "bracketright" | "rightbracket" => 0xDD,
            "volumemute" | "mute" => 0xAD,
            "volumedown" => 0xAE,
            "volumeup" => 0xAF,
            "medianext" => 0xB0,
            "mediaprev" => 0xB1,
            "mediaplaypause" => 0xB3,
            other if other.len() == 1 => {
                let b = other.as_bytes()[0];
                if b.is_ascii_lowercase() {
                    b.to_ascii_uppercase() as u16
                } else if b.is_ascii_digit() {
                    b as u16
                } else {
                    return Err(format!("Unknown key token `{raw}`"));
                }
            }
            _ => return Err(format!("Unknown key token `{raw}`")),
        };
        out.push(vk);
    }
    if out.is_empty() {
        return Err("Empty hotkey string".into());
    }
    Ok(out)
}
