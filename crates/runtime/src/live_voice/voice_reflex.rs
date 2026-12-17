//! Ultra-fast (<10ms) deterministic local voice reflex router (English & Spanish).
//!
//! Dive In Mode fast-action vs. deep-planning split (macOS, Windows & Linux desktop):
//! - Emergency stops ("stop", "abort", "para", "detente") fire immediately on incoming transcript.
//! - Simple mechanical voice commands (scroll, hotkeys, open app, switch window, click `#id`/label,
//!   type text) execute locally in milliseconds without waiting for a cloud LLM round-trip.

use crate::pc_control::{self, MouseAction};

/// A deterministic local desktop/browser action parsed directly from speech.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceReflex {
    Abort,
    Scroll { delta: i32 },
    Hotkey { keys: String, label: String },
    LaunchApp { target: String },
    FocusWindow { query: String },
    ClickTarget { target: String },
    TypeText { text: String },
}

fn clean_utterance(raw: &str) -> String {
    raw.trim()
        .trim_matches(|c: char| matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | '"' | '\'' | '¡' | '¿'))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn primary_mod() -> &'static str {
    if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }
}

/// Normalizes spoken app names ("chrome", "safari", "vs code", "finder") into launchable targets.
fn normalize_app_target(raw: &str) -> String {
    let clean = clean_utterance(raw);
    let low = clean.to_ascii_lowercase();
    match low.as_str() {
        "chrome" | "google chrome" => {
            if cfg!(target_os = "macos") {
                "Google Chrome".into()
            } else if cfg!(target_os = "windows") {
                "chrome".into()
            } else {
                "google-chrome".into()
            }
        }
        "edge" | "microsoft edge" => {
            if cfg!(target_os = "windows") {
                "msedge".into()
            } else {
                "Microsoft Edge".into()
            }
        }
        "firefox" => {
            if cfg!(target_os = "macos") {
                "Firefox".into()
            } else {
                "firefox".into()
            }
        }
        "vs code" | "vscode" | "visual studio code" => {
            if cfg!(target_os = "macos") {
                "Visual Studio Code".into()
            } else {
                "code".into()
            }
        }
        "safari" => "Safari".into(),
        "finder" | "files" | "explorer" | "archivos" => {
            if cfg!(target_os = "macos") {
                "Finder".into()
            } else if cfg!(target_os = "windows") {
                "explorer".into()
            } else {
                "nautilus".into()
            }
        }
        "terminal" => {
            if cfg!(target_os = "macos") {
                "Terminal".into()
            } else if cfg!(target_os = "windows") {
                "wt".into()
            } else {
                "x-terminal-emulator".into()
            }
        }
        "notepad" | "bloc de notas" => {
            if cfg!(target_os = "windows") {
                "notepad".into()
            } else {
                clean
            }
        }
        "notes" | "notas" => "Notes".into(),
        "calendar" | "calendario" => "Calendar".into(),
        "mail" | "correo" => "Mail".into(),
        "slack" => "Slack".into(),
        "spotify" => "Spotify".into(),
        "figma" => "Figma".into(),
        "notion" => "Notion".into(),
        "discord" => "Discord".into(),
        "messages" | "mensajes" => "Messages".into(),
        "settings" | "system settings" | "ajustes" | "configuración" => {
            if cfg!(target_os = "macos") {
                "System Settings".into()
            } else {
                clean
            }
        }
        _ => clean,
    }
}

/// Parses an emergency stop utterance (`"stop"`, `"para"`, `"abort"`, `"detente"`).
pub fn is_emergency_stop_utterance(raw: &str) -> bool {
    let low = clean_utterance(raw).to_ascii_lowercase();
    matches!(
        low.as_str(),
        "stop"
            | "stop it"
            | "stop now"
            | "abort"
            | "cancel"
            | "cancel that"
            | "hands off"
            | "para"
            | "parar"
            | "detente"
            | "detén"
            | "detener"
            | "alto"
            | "cancela"
            | "cancelar"
            | "suelta"
    )
}

/// Attempts to map a short spoken command into an instant zero-LLM-latency [`VoiceReflex`].
/// Returns `None` for complex multi-step or conversational utterances so the reasoning model handles them.
pub fn parse_voice_reflex(raw: &str) -> Option<VoiceReflex> {
    let cleaned = clean_utterance(raw);
    if cleaned.is_empty() || cleaned.len() > 120 {
        return None;
    }
    if is_emergency_stop_utterance(&cleaned) {
        return Some(VoiceReflex::Abort);
    }

    let low = cleaned.to_ascii_lowercase();
    let m = primary_mod();

    // 1. Scroll reflexes.
    match low.as_str() {
        "scroll down" | "page down" | "baja" | "bajar" | "desplaza hacia abajo" | "scroll hacia abajo" => {
            return Some(VoiceReflex::Scroll { delta: -6 });
        }
        "scroll up" | "page up" | "sube" | "subir" | "desplaza hacia arriba" | "scroll hacia arriba" => {
            return Some(VoiceReflex::Scroll { delta: 6 });
        }
        _ => {}
    }

    // 2. Deterministic OS/Browser hotkeys.
    let hotkey = match low.as_str() {
        "copy" | "copy that" | "copia" | "copiar" => Some((format!("{m}+c"), "Copy")),
        "paste" | "paste that" | "pega" | "pegar" => Some((format!("{m}+v"), "Paste")),
        "cut" | "corta" | "cortar" => Some((format!("{m}+x"), "Cut")),
        "undo" | "undo that" | "deshaz" | "deshacer" => Some((format!("{m}+z"), "Undo")),
        "redo" | "rehaz" | "rehacer" => Some((format!("{m}+shift+z"), "Redo")),
        "save" | "save file" | "guarda" | "guardar" => Some((format!("{m}+s"), "Save")),
        "select all" | "selecciona todo" | "seleccionar todo" => Some((format!("{m}+a"), "Select All")),
        "new tab" | "nueva pestaña" => Some((format!("{m}+t"), "New Tab")),
        "close tab" | "cierra pestaña" | "cerrar pestaña" => Some((format!("{m}+w"), "Close Tab")),
        "reload" | "refresh" | "recarga" | "recargar" => Some((format!("{m}+r"), "Reload")),
        "go back" | "back" | "atrás" | "volver" => {
            let k = if cfg!(target_os = "macos") { "cmd+[" } else { "alt+left" };
            Some((k.to_string(), "Back"))
        }
        "go forward" | "forward" | "adelante" => {
            let k = if cfg!(target_os = "macos") { "cmd+]" } else { "alt+right" };
            Some((k.to_string(), "Forward"))
        }
        "press enter" | "hit enter" | "enter" | "pulsa enter" | "enviar" => Some(("enter".into(), "Enter")),
        "press escape" | "escape" | "pulsa escape" => Some(("escape".into(), "Escape")),
        "next window" | "switch window" | "siguiente ventana" => {
            let k = if cfg!(target_os = "macos") { "cmd+tab" } else { "alt+tab" };
            Some((k.to_string(), "Switch Window"))
        }
        _ => None,
    };
    if let Some((keys, label)) = hotkey {
        return Some(VoiceReflex::Hotkey {
            keys,
            label: label.into(),
        });
    }

    // 3. Direct app launch ("open <app>" / "abre <app>" — max 4 words so we don't catch essays).
    for prefix in ["open ", "launch ", "abre ", "abrir "] {
        if let Some(rest) = low.strip_prefix(prefix) {
            let target_raw = cleaned[prefix.len()..].trim();
            let words = target_raw.split_whitespace().count();
            if words >= 1
                && words <= 4
                && !rest.starts_with("a ")
                && !rest.starts_with("the ")
                && !rest.starts_with("un ")
                && !rest.starts_with("una ")
            {
                return Some(VoiceReflex::LaunchApp {
                    target: normalize_app_target(target_raw),
                });
            }
        }
    }

    // 4. Direct window focus ("switch to <app>" / "focus <app>" / "cambia a <app>").
    for prefix in ["switch to ", "focus ", "go to ", "cambia a ", "cambiar a ", "ve a "] {
        if low.starts_with(prefix) {
            let query = cleaned[prefix.len()..].trim();
            let words = query.split_whitespace().count();
            if words >= 1 && words <= 4 {
                return Some(VoiceReflex::FocusWindow {
                    query: normalize_app_target(query),
                });
            }
        }
    }

    // 5. Direct UI element click ("click <target>" / "haz clic en <target>" / "clic en <target>").
    for prefix in [
        "click on ",
        "click ",
        "tap ",
        "press ",
        "haz clic en ",
        "clic en ",
        "pulsa en ",
        "pulsa ",
    ] {
        if low.starts_with(prefix) {
            let target = cleaned[prefix.len()..].trim();
            let words = target.split_whitespace().count();
            if words >= 1 && words <= 5 {
                return Some(VoiceReflex::ClickTarget {
                    target: target.to_string(),
                });
            }
        }
    }

    // 6. Direct typing ("type <text>" / "escribe <text>").
    for prefix in ["type ", "write ", "escribe ", "escribir "] {
        if low.starts_with(prefix) {
            let text = cleaned[prefix.len()..].trim();
            if !text.is_empty() {
                return Some(VoiceReflex::TypeText {
                    text: text.to_string(),
                });
            }
        }
    }

    None
}

/// Executes a parsed [`VoiceReflex`] directly via Cockpit's low-latency OS layer (<20ms).
pub fn execute_voice_reflex(reflex: &VoiceReflex) -> Result<String, String> {
    match reflex {
        VoiceReflex::Abort => {
            crate::pc_overlay::abort_pc_control("Comando de voz: detener");
            Ok("Dive In Mode stopped immediately.".into())
        }
        VoiceReflex::Scroll { delta } => {
            let (_, _, sw, sh) = pc_control::screen_bounds();
            let cx = sw / 2;
            let cy = sh / 2;
            pc_control::mouse_action(MouseAction::Scroll, cx, cy, None, None, *delta)?;
            Ok(if *delta < 0 {
                "Scrolled down.".into()
            } else {
                "Scrolled up.".into()
            })
        }
        VoiceReflex::Hotkey { keys, label } => {
            pc_control::keyboard_action(None, Some(keys))?;
            Ok(format!("Triggered `{label}` ({keys})."))
        }
        VoiceReflex::LaunchApp { target } => {
            #[cfg(target_os = "macos")]
            {
                let res = std::process::Command::new("open")
                    .args(["-a", target])
                    .spawn();
                if res.is_ok() {
                    let _ = crate::pc_overlay::begin_pc_action(&format!("Abriendo {target}"));
                    return Ok(format!("Opened `{target}`."));
                }
            }
            pc_control::launch_app(target)?;
            Ok(format!("Opened `{target}`."))
        }
        VoiceReflex::FocusWindow { query } => pc_control::focus_window(query),
        VoiceReflex::ClickTarget { target } => {
            pc_control::act_on_ui_control(None, target, None, "click", None)
        }
        VoiceReflex::TypeText { text } => {
            pc_control::keyboard_action(Some(text), None)?;
            Ok(format!("Typed `{}`.", text.chars().take(48).collect::<String>()))
        }
    }
}
