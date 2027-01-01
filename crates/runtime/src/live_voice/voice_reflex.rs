//! Ultra-fast (<10ms) deterministic local voice reflex router (English & Spanish).
//!
//! Dive In Mode fast-action vs. deep-planning split (macOS, Windows & Linux desktop):
//! - Emergency stops ("stop", "abort", "para", "detente") fire immediately on incoming transcript.
//! - Pre-recorded local commands (Opensky / Skydive parity in EN & ES): scroll + follow-up,
//!   browser/tab/edit/navigation/media hotkeys, open apps & folders, switch window, click cursor
//!   or `#id`/label, overlay label, screenshot, and type text without a cloud LLM round-trip.

use crate::pc_control::{self, MouseAction};

mod apps;
mod browser;
mod browser_exec;
mod natural;
mod shortcuts;
#[cfg(test)]
mod tests;

use apps::normalize_app_target;
pub use browser::{BrowserTabAction, SearchEngine};
use browser::parse_browser_reflex;
use browser_exec::execute_browser_tab;
use natural::{canonicalize_similar_phrase, normalize_enclitic_prefix, strip_natural_fillers};
use shortcuts::{parse_hotkey_reflex, parse_scroll_reflex, record_scroll_direction};

/// A deterministic local desktop/browser action parsed directly from speech.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceReflex {
    Abort,
    Scroll { delta: i32 },
    Hotkey { keys: String, label: String },
    BrowserTab { action: BrowserTabAction },
    ShowNumbers,
    LaunchApp { target: String },
    FocusWindow { query: String },
    ClickTarget { target: String },
    MouseAtCursor { action: MouseAction, label: String },
    AnnotateLabel { text: String },
    Screenshot,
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

/// Parses an emergency stop utterance (`"stop"`, `"para"`, `"abort"`, `"detente"`).
pub fn is_emergency_stop_utterance(raw: &str) -> bool {
    let low = fold_latin_diacritics(&clean_utterance(raw));
    matches!(
        low.as_str(),
        "stop"
            | "stop it"
            | "stop now"
            | "stop listening"
            | "abort"
            | "cancel"
            | "cancel that"
            | "hands off"
            | "para"
            | "parar"
            | "detente"
            | "deten"
            | "detener"
            | "deja de escuchar"
            | "dejar de escuchar"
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
    [" and ", " y ", " then ", " luego ", " despues ", " para ", " pero ", " porque "]
        .iter()
        .any(|sep| folded.contains(sep))
}

fn is_visual_or_ui_object_phrase(folded: &str) -> bool {
    let trimmed = folded.trim();
    [
        "esta ", "este ", "esa ", "ese ", "esto ", "aquel ", "aquella ",
        "this ", "that ", "the first ", "the second ", "la primer", "el primer",
        "miniatura", "thumbnail", "imagen", "foto", "picture", "image", "video",
        "enlace", "link", "boton", "button", "tarjeta", "card", "banner",
        "icono", "icon", "pantalla", "captura", "menu", "opcion", "archivo",
    ]
    .iter()
    .any(|kw| trimmed.contains(kw))
}

fn strip_command_punctuation(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | '"' | '\'' | '¡' | '¿') {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Attempts to map a short spoken command into an instant zero-LLM-latency [`VoiceReflex`].
/// Returns `None` for complex multi-step or conversational utterances so the reasoning model handles them.
pub fn parse_voice_reflex(raw: &str) -> Option<VoiceReflex> {
    let raw_cleaned = clean_utterance(raw);
    if raw_cleaned.is_empty() || raw_cleaned.len() > 120 {
        return None;
    }
    if is_emergency_stop_utterance(&raw_cleaned) {
        return Some(VoiceReflex::Abort);
    }

    // Preserve literal typing & overlay labels before stripping punctuation/fillers.
    let raw_low = fold_latin_diacritics(&raw_cleaned);
    for prefix in ["type ", "write ", "escribe ", "escribir ", "dicta "] {
        if let Some(text) = strip_folded_prefix(&raw_cleaned, &raw_low, prefix)
            && !text.is_empty()
        {
            return Some(VoiceReflex::TypeText { text });
        }
    }
    for prefix in ["label ", "etiqueta "] {
        if let Some(text) = strip_folded_prefix(&raw_cleaned, &raw_low, prefix)
            && !text.is_empty()
        {
            return Some(VoiceReflex::AnnotateLabel { text });
        }
    }

    // Strip internal ASR punctuation ("Abre, Chrome.", "Sube, un poco.") so pre-recorded
    // local commands never fall through to the AI because of TinyASR punctuation passes.
    let depunct = strip_command_punctuation(&raw_cleaned);
    if depunct.is_empty() {
        return None;
    }
    let cleaned_raw = normalize_enclitic_prefix(&strip_natural_fillers(&depunct));
    let raw_folded = fold_latin_diacritics(&cleaned_raw);
    let (cleaned, low) = if let Some(canon) = canonicalize_similar_phrase(&raw_folded) {
        (canon.to_string(), canon.to_string())
    } else {
        (cleaned_raw, raw_folded)
    };

    // 1. Scroll & follow-up scroll (EN + ES).
    if let Some(scroll) = parse_scroll_reflex(&low) {
        return Some(scroll);
    }

    // 2. Screenshot & direct cursor clicks (EN + ES).
    match low.as_str() {
        "screenshot"
        | "take a screenshot"
        | "copy a screenshot"
        | "captura"
        | "captura de pantalla"
        | "toma una captura"
        | "tomar captura"
        | "hacer captura" => return Some(VoiceReflex::Screenshot),
        "click" | "clic" | "haz clic" => {
            return Some(VoiceReflex::MouseAtCursor {
                action: MouseAction::Click,
                label: "Click".into(),
            });
        }
        "double click" | "double-click" | "doble clic" | "haz doble clic" => {
            return Some(VoiceReflex::MouseAtCursor {
                action: MouseAction::DoubleClick,
                label: "Double Click".into(),
            });
        }
        "right click" | "right-click" | "clic derecho" | "haz clic derecho" => {
            return Some(VoiceReflex::MouseAtCursor {
                action: MouseAction::RightClick,
                label: "Right Click".into(),
            });
        }
        _ => {}
    }

    // 2b. Numbered UI overlay ("muestra numeros" / "show numbers") & numbered clicks ("clic 3").
    if matches!(
        low.as_str(),
        "show numbers"
            | "display numbers"
            | "muestra numeros"
            | "mostrar numeros"
            | "ver numeros"
            | "pon numeros"
            | "enumera"
            | "enumerar"
    ) {
        return Some(VoiceReflex::ShowNumbers);
    }
    for prefix in ["clic ", "click ", "numero ", "number ", "pulsa ", "elige ", "pick "] {
        if let Some(rest) = low.strip_prefix(prefix)
            && let Ok(n) = rest.trim().parse::<u32>()
            && (1..=60).contains(&n)
        {
            return Some(VoiceReflex::ClickTarget {
                target: format!("#{n}"),
            });
        }
    }

    // 3. Browser tabs, direct web search & CDP navigation BEFORE generic hotkeys/LaunchApp.
    if let Some(browser) = parse_browser_reflex(&cleaned, &low) {
        return Some(browser);
    }

    // 4. Deterministic OS/Browser/Edit/Media hotkeys & chords (EN + ES).
    if let Some(hotkey) = parse_hotkey_reflex(&low) {
        return Some(hotkey);
    }

    // 4. Direct app or folder launch ("open <app/folder>" / "abre el navegador" / "abrir descargas").
    for prefix in ["open ", "launch ", "abre ", "abrir "] {
        if let Some(rest) = low.strip_prefix(prefix)
            && let Some(target_raw) = strip_folded_prefix(&cleaned, &low, prefix)
        {
            let words = target_raw.split_whitespace().count();
            if words >= 1
                && words <= 4
                && !looks_compound_instruction(rest)
                && !is_visual_or_ui_object_phrase(rest)
                && !rest.starts_with("a ")
                && !rest.starts_with("un ")
                && !rest.starts_with("una ")
            {
                return Some(VoiceReflex::LaunchApp {
                    target: normalize_app_target(&target_raw),
                });
            }
        }
    }

    // 5. Direct window focus ("switch to <app>" / "focus <app>" / "cambia a <app>").
    for prefix in ["switch to ", "focus ", "go to ", "cambia a ", "cambiar a ", "ve a "] {
        if let Some(rest) = low.strip_prefix(prefix)
            && let Some(query) = strip_folded_prefix(&cleaned, &low, prefix)
        {
            let words = query.split_whitespace().count();
            if words >= 1
                && words <= 4
                && !looks_compound_instruction(rest)
                && !is_visual_or_ui_object_phrase(rest)
            {
                return Some(VoiceReflex::FocusWindow {
                    query: normalize_app_target(&query),
                });
            }
        }
    }

    // 6. Direct UI element click ("click <target>" / "haz clic en <target>" / "clic en <target>").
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

    None
}

/// Returns `true` when a live ASR partial is already a closed, unambiguous local reflex
/// that can safely fire after ~260ms of stability (Opensky fast-cut pattern) without waiting
/// for a full 1.2s end-of-utterance pause.
pub fn is_fast_cut_reflex(partial: &str) -> bool {
    let Some(reflex) = parse_voice_reflex(partial) else {
        return false;
    };
    matches!(
        reflex,
        VoiceReflex::Abort
            | VoiceReflex::Scroll { .. }
            | VoiceReflex::Screenshot
            | VoiceReflex::ShowNumbers
            | VoiceReflex::MouseAtCursor { .. }
            | VoiceReflex::Hotkey { .. }
            | VoiceReflex::BrowserTab {
                action: BrowserTabAction::New
                    | BrowserTabAction::Close
                    | BrowserTabAction::Reopen
                    | BrowserTabAction::Next
                    | BrowserTabAction::Prev
                    | BrowserTabAction::Duplicate
                    | BrowserTabAction::Incognito
                    | BrowserTabAction::SwitchNumber(_),
            }
    )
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
            let (cx, cy) = pc_control::cursor_position().unwrap_or((sx + sw / 2, sy + sh / 2));
            pc_control::mouse_action(MouseAction::Scroll, cx, cy, None, None, *delta)?;
            record_scroll_direction(*delta);
            Ok(if *delta < 0 { "Scrolled down.".into() } else { "Scrolled up.".into() })
        }
        VoiceReflex::Hotkey { keys, label } => {
            let _ = crate::pc_overlay::begin_pc_action(label);
            pc_control::keyboard_action(None, Some(keys))?;
            Ok(format!("Triggered `{label}` ({keys})."))
        }
        VoiceReflex::BrowserTab { action } => execute_browser_tab(action),
        VoiceReflex::ShowNumbers => {
            let snap = pc_control::inspect_ui_tree(None, 24)?;
            if let Some(first) = snap.nodes.first() {
                let rect = [first.x, first.y, first.width.max(24), first.height.max(20)];
                crate::pc_overlay::set_annotation(
                    rect,
                    &format!("#1 {}", first.name.chars().take(24).collect::<String>()),
                    6_000,
                );
            }
            let summary: String = snap
                .nodes
                .iter()
                .take(8)
                .map(|n| format!("#{} {}", n.id, n.name.chars().take(16).collect::<String>()))
                .collect::<Vec<_>>()
                .join(" · ");
            Ok(if summary.is_empty() {
                "No numbered controls found.".into()
            } else {
                format!("Controles: {summary}")
            })
        }
        VoiceReflex::LaunchApp { target } => {
            #[cfg(target_os = "macos")]
            {
                if !target.starts_with("http") && !target.starts_with('/') {
                    let res = std::process::Command::new("open").args(["-a", target]).spawn();
                    if res.is_ok() {
                        let _ = crate::pc_overlay::begin_pc_action(&format!("Abriendo {target}"));
                        return Ok(format!("Opened `{target}`."));
                    }
                }
            }
            pc_control::launch_app(target)?;
            Ok(format!("Opened `{target}`."))
        }
        VoiceReflex::FocusWindow { query } => pc_control::focus_window(query),
        VoiceReflex::ClickTarget { target } => {
            pc_control::act_on_ui_control(None, target, None, "click", None)
        }
        VoiceReflex::MouseAtCursor { action, label } => {
            let (sx, sy, sw, sh) = pc_control::screen_bounds();
            let (cx, cy) = pc_control::cursor_position().unwrap_or((sx + sw / 2, sy + sh / 2));
            pc_control::mouse_action(*action, cx, cy, None, None, 0)?;
            Ok(format!("Executed `{label}` at cursor ({cx}, {cy})."))
        }
        VoiceReflex::AnnotateLabel { text } => {
            let (sx, sy, sw, sh) = pc_control::screen_bounds();
            let rect = [sx + sw / 2 - 120, sy + sh / 2 - 24, 240, 48];
            crate::pc_overlay::set_annotation(rect, text, 4000);
            Ok(format!("Displayed label `{text}`."))
        }
        VoiceReflex::Screenshot => {
            let cap = pc_control::capture_screen(1280)?;
            Ok(format!("Captured screenshot ({}x{}).", cap.screen_width, cap.screen_height))
        }
        VoiceReflex::TypeText { text } => {
            pc_control::keyboard_action(Some(text), None)?;
            Ok(format!("Typed `{}`.", text.chars().take(48).collect::<String>()))
        }
    }
}
