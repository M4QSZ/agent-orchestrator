//! Ultra-fast (<10ms) deterministic local voice reflex router (English & Spanish).
//!
//! Dive In Mode fast-action vs. deep-planning split (macOS, Windows & Linux desktop):
//! - Emergency stops ("stop", "abort", "para", "detente") fire immediately on incoming transcript.
//! - Simple mechanical voice commands (scroll, hotkeys, open app, switch window, click `#id`/label,
//!   type text) execute locally in milliseconds without waiting for a cloud LLM round-trip.

use crate::pc_control::{self, MouseAction};

mod apps;

use apps::normalize_app_target;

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

/// Lowercases and folds Spanish/Latin diacritics (`á->a`, `é->e`, `ñ->n`, etc.) so ASR
/// transcripts without accents still match deterministic `<10ms` reflexes.
pub(super) fn fold_latin_diacritics(raw: &str) -> String {
    raw.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

fn primary_mod() -> &'static str {
    if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }
}

/// Parses an emergency stop utterance (`"stop"`, `"para"`, `"abort"`, `"detente"`).
pub fn is_emergency_stop_utterance(raw: &str) -> bool {
    let low = fold_latin_diacritics(&clean_utterance(raw));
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
            | "deten"
            | "detener"
            | "alto"
            | "cancela"
            | "cancelar"
            | "suelta"
            | "quieto"
            | "basta"
    )
}

fn strip_folded_prefix(cleaned: &str, low: &str, prefix: &str) -> Option<String> {
    if !low.starts_with(prefix) {
        return None;
    }
    let prefix_chars = prefix.chars().count();
    let rest: String = cleaned.chars().skip(prefix_chars).collect();
    Some(rest.trim().to_string())
}

fn looks_compound_instruction(folded: &str) -> bool {
    [" and ", " y ", " then ", " luego ", " despues ", " para "]
        .iter()
        .any(|sep| folded.contains(sep))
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

    let low = fold_latin_diacritics(&cleaned);
    let m = primary_mod();

    // 1. Scroll reflexes.
    match low.as_str() {
        "scroll down" | "page down" | "baja" | "bajar" | "pagina abajo" | "desplaza hacia abajo" | "scroll hacia abajo" => {
            return Some(VoiceReflex::Scroll { delta: -6 });
        }
        "scroll up" | "page up" | "sube" | "subir" | "pagina arriba" | "desplaza hacia arriba" | "scroll hacia arriba" => {
            return Some(VoiceReflex::Scroll { delta: 6 });
        }
        _ => {}
    }

    // 2. Deterministic OS/Browser hotkeys (EN + ES, accent-insensitive).
    let hotkey = match low.as_str() {
        "copy" | "copy that" | "copia" | "copiar" => Some((format!("{m}+c"), "Copy")),
        "paste" | "paste that" | "pega" | "pegar" => Some((format!("{m}+v"), "Paste")),
        "cut" | "corta" | "cortar" => Some((format!("{m}+x"), "Cut")),
        "undo" | "undo that" | "deshaz" | "deshacer" => Some((format!("{m}+z"), "Undo")),
        "redo" | "rehaz" | "rehacer" => Some((format!("{m}+shift+z"), "Redo")),
        "save" | "save file" | "guarda" | "guardar" => Some((format!("{m}+s"), "Save")),
        "select all" | "selecciona todo" | "seleccionar todo" => Some((format!("{m}+a"), "Select All")),
        "new tab" | "nueva pestana" | "abre pestana" => Some((format!("{m}+t"), "New Tab")),
        "close tab" | "cierra pestana" | "cerrar pestana" => Some((format!("{m}+w"), "Close Tab")),
        "reopen tab" | "reabrir pestana" => Some((format!("{m}+shift+t"), "Reopen Tab")),
        "new window" | "nueva ventana" => Some((format!("{m}+n"), "New Window")),
        "find" | "buscar" => Some((format!("{m}+f"), "Find")),
        "zoom in" | "acercar" | "mas grande" => Some((format!("{m}+="), "Zoom In")),
        "zoom out" | "alejar" | "mas pequeno" => Some((format!("{m}+-"), "Zoom Out")),
        "reset zoom" | "zoom normal" => Some((format!("{m}+0"), "Reset Zoom")),
        "reload" | "refresh" | "reload page" | "actualiza" | "recarga" | "recargar" => Some((format!("{m}+r"), "Reload")),
        "go back" | "back" | "atras" | "volver" => {
            let k = if cfg!(target_os = "macos") { "cmd+[" } else { "alt+left" };
            Some((k.to_string(), "Back"))
        }
        "go forward" | "forward" | "adelante" => {
            let k = if cfg!(target_os = "macos") { "cmd+]" } else { "alt+right" };
            Some((k.to_string(), "Forward"))
        }
        "press enter" | "hit enter" | "enter" | "pulsa enter" => Some(("enter".into(), "Enter")),
        "press escape" | "escape" | "pulsa escape" => Some(("escape".into(), "Escape")),
        "next window" | "switch window" | "siguiente ventana" => {
            let k = if cfg!(target_os = "macos") { "cmd+tab" } else { "alt+tab" };
            Some((k.to_string(), "Switch Window"))
        }
        "close window" | "cerrar ventana" | "cierra ventana" => {
            let k = if cfg!(target_os = "macos") { "cmd+q" } else { "alt+f4" };
            Some((k.to_string(), "Close Window"))
        }
        "minimize" | "minimizar" => {
            let k = if cfg!(target_os = "macos") { "cmd+m" } else if cfg!(target_os = "windows") { "win+down" } else { "alt+f9" };
            Some((k.to_string(), "Minimize"))
        }
        "maximize" | "maximizar" => {
            let k = if cfg!(target_os = "macos") { "ctrl+cmd+f" } else if cfg!(target_os = "windows") { "win+up" } else { "alt+f10" };
            Some((k.to_string(), "Maximize"))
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
        if let Some(rest) = low.strip_prefix(prefix)
            && let Some(target_raw) = strip_folded_prefix(&cleaned, &low, prefix)
        {
            let words = target_raw.split_whitespace().count();
            if words >= 1
                && words <= 4
                && !looks_compound_instruction(rest)
                && !rest.starts_with("a ")
                && !rest.starts_with("the ")
                && !rest.starts_with("un ")
                && !rest.starts_with("una ")
            {
                return Some(VoiceReflex::LaunchApp {
                    target: normalize_app_target(&target_raw),
                });
            }
        }
    }

    // 4. Direct window focus ("switch to <app>" / "focus <app>" / "cambia a <app>").
    for prefix in ["switch to ", "focus ", "go to ", "cambia a ", "cambiar a ", "ve a "] {
        if let Some(rest) = low.strip_prefix(prefix)
            && let Some(query) = strip_folded_prefix(&cleaned, &low, prefix)
        {
            let words = query.split_whitespace().count();
            if words >= 1 && words <= 4 && !looks_compound_instruction(rest) {
                return Some(VoiceReflex::FocusWindow {
                    query: normalize_app_target(&query),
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
        if let Some(rest) = low.strip_prefix(prefix)
            && let Some(target) = strip_folded_prefix(&cleaned, &low, prefix)
        {
            let words = target.split_whitespace().count();
            if words >= 1 && words <= 5 && !looks_compound_instruction(rest) {
                return Some(VoiceReflex::ClickTarget { target });
            }
        }
    }

    // 6. Direct typing ("type <text>" / "escribe <text>").
    for prefix in ["type ", "write ", "escribe ", "escribir "] {
        if let Some(text) = strip_folded_prefix(&cleaned, &low, prefix)
            && !text.is_empty()
        {
            return Some(VoiceReflex::TypeText { text });
        }
    }

    None
}

/// Executes a parsed [`VoiceReflex`] directly via Cockpit's low-latency OS layer (<20ms).
pub fn execute_voice_reflex(reflex: &VoiceReflex) -> Result<String, String> {
    if !matches!(reflex, VoiceReflex::Abort) {
        crate::pc_overlay::check_not_aborted()?;
    }
    match reflex {
        VoiceReflex::Abort => {
            crate::pc_overlay::abort_pc_control("Comando de voz: detener");
            Ok("Dive In Mode stopped immediately.".into())
        }
        VoiceReflex::Scroll { delta } => {
            let (sx, sy, sw, sh) = pc_control::screen_bounds();
            let cx = sx + sw / 2;
            let cy = sy + sh / 2;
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
