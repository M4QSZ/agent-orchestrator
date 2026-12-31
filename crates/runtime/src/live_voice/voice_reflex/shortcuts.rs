//! Deterministic bilingual (EN + ES) scroll and keyboard hotkey reflexes.
//! Covers Opensky / Skydive local instant commands: scrolling with modifiers & follow-up,
//! browser/tab navigation, document/line jumps, text formatting/selection, arrows, media, and chords.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::VoiceReflex;

const FOLLOWUP_SCROLL_WINDOW: Duration = Duration::from_secs(15);
static LAST_SCROLL: Mutex<Option<(i32, Instant)>> = Mutex::new(None);

pub(super) fn record_scroll_direction(delta: i32) {
    if delta != 0
        && let Ok(mut guard) = LAST_SCROLL.lock()
    {
        *guard = Some((delta.signum(), Instant::now()));
    }
}

fn recent_scroll_direction() -> Option<i32> {
    let guard = LAST_SCROLL.lock().ok()?;
    let (dir, at) = (*guard)?;
    (at.elapsed() <= FOLLOWUP_SCROLL_WINDOW).then_some(dir)
}

fn primary_mod() -> &'static str {
    if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }
}

fn platform_key(mac: &str, other: &str) -> String {
    if cfg!(target_os = "macos") { mac } else { other }.to_string()
}

pub(super) fn parse_scroll_reflex(low: &str) -> Option<VoiceReflex> {
    parse_scroll_with_followup(low, recent_scroll_direction())
}

pub(super) fn parse_scroll_with_followup(low: &str, last_dir: Option<i32>) -> Option<VoiceReflex> {
    // Follow-up continuation within 15s of a local scroll ("a little more" / "un poco mas" / "otra vez").
    if let Some(dir) = last_dir
        && matches!(
            low,
            "a little more"
                | "a bit more"
                | "scroll a little more"
                | "more"
                | "again"
                | "mas"
                | "otra vez"
                | "de nuevo"
                | "sigue"
                | "un poco mas"
                | "un poquito mas"
                | "baja un poco mas"
                | "sube un poco mas"
        )
    {
        let effective = if low.starts_with("baja") {
            -1
        } else if low.starts_with("sube") {
            1
        } else {
            dir
        };
        let mag = if matches!(low, "more" | "again" | "mas" | "otra vez" | "de nuevo" | "sigue") {
            4
        } else {
            2
        };
        return Some(VoiceReflex::Scroll { delta: effective * mag });
    }

    match low {
        "scroll down"
        | "scroll down more"
        | "scroll down again"
        | "baja"
        | "bajar"
        | "baja mas"
        | "baja la pagina"
        | "pagina abajo"
        | "desplaza hacia abajo"
        | "desplazate hacia abajo"
        | "desplazate abajo"
        | "scroll hacia abajo" => return Some(VoiceReflex::Scroll { delta: -6 }),
        "scroll up"
        | "scroll up more"
        | "scroll up again"
        | "sube"
        | "subir"
        | "sube mas"
        | "sube la pagina"
        | "pagina arriba"
        | "desplaza hacia arriba"
        | "desplazate hacia arriba"
        | "desplazate arriba"
        | "scroll hacia arriba" => return Some(VoiceReflex::Scroll { delta: 6 }),
        "scroll down a little"
        | "scroll down a bit"
        | "scroll down a little bit"
        | "baja un poco"
        | "baja un poquito"
        | "bajar un poco" => return Some(VoiceReflex::Scroll { delta: -2 }),
        "scroll up a little"
        | "scroll up a bit"
        | "scroll up a little bit"
        | "sube un poco"
        | "sube un poquito"
        | "subir un poco" => return Some(VoiceReflex::Scroll { delta: 2 }),
        _ => {}
    }

    // Numeric scroll: "scroll down 400", "scroll up 3", "baja 400", "sube 5".
    for (prefix, sign) in [("scroll down ", -1), ("baja ", -1), ("scroll up ", 1), ("sube ", 1)] {
        if let Some(rest) = low.strip_prefix(prefix)
            && let Ok(n) = rest.trim().parse::<i32>()
            && n > 0
        {
            let ticks = if n >= 100 { (n / 100).clamp(1, 30) } else { n.clamp(1, 30) };
            return Some(VoiceReflex::Scroll { delta: sign * ticks });
        }
    }
    None
}

fn parse_tab_digit(tok: &str) -> Option<char> {
    match tok.trim() {
        "1" | "one" | "uno" | "primera" => Some('1'),
        "2" | "two" | "dos" | "segunda" => Some('2'),
        "3" | "three" | "tres" | "tercera" => Some('3'),
        "4" | "four" | "cuatro" | "cuarta" => Some('4'),
        "5" | "five" | "cinco" | "quinta" => Some('5'),
        "6" | "six" | "seis" | "sexta" => Some('6'),
        "7" | "seven" | "siete" | "septima" => Some('7'),
        "8" | "eight" | "ocho" | "octava" => Some('8'),
        "9" | "nine" | "nueve" | "novena" => Some('9'),
        _ => None,
    }
}

fn hk(keys: impl Into<String>, label: &'static str) -> VoiceReflex {
    VoiceReflex::Hotkey {
        keys: keys.into(),
        label: label.into(),
    }
}

pub(super) fn parse_hotkey_reflex(low: &str) -> Option<VoiceReflex> {
    let m = primary_mod();

    // Direct tab 1..9 ("tab 3", "switch to tab 2", "pestana 4", "ir a la pestana 2").
    for prefix in [
        "switch to tab ",
        "go to tab ",
        "tab ",
        "cambia a la pestana ",
        "cambia a pestana ",
        "ir a la pestana ",
        "ir a pestana ",
        "ve a la pestana ",
        "pestana ",
    ] {
        if let Some(rest) = low.strip_prefix(prefix)
            && let Some(d) = parse_tab_digit(rest)
        {
            return Some(hk(format!("{m}+{d}"), "Switch Tab"));
        }
    }

    let exact: Option<(String, &'static str)> = match low {
        // Clipboard & edit
        "copy" | "copy that" | "copy selection" | "copy the selection" | "copy selected text"
        | "copia" | "copiar" | "copiar seleccion" | "copia la seleccion" | "copiar texto seleccionado" => {
            Some((format!("{m}+c"), "Copy"))
        }
        "paste" | "paste that" | "pega" | "pegar" => Some((format!("{m}+v"), "Paste")),
        "cut" | "corta" | "cortar" => Some((format!("{m}+x"), "Cut")),
        "undo" | "undo that" | "deshaz" | "deshacer" => Some((format!("{m}+z"), "Undo")),
        "redo" | "rehaz" | "rehacer" => Some((format!("{m}+shift+z"), "Redo")),
        "save" | "save file" | "guarda" | "guardar" => Some((format!("{m}+s"), "Save")),
        "select all" | "selecciona todo" | "seleccionar todo" => Some((format!("{m}+a"), "Select All")),
        // Formatting
        "bold" | "bold the selection" | "bold selected text" | "negrita" | "poner en negrita" => {
            Some((format!("{m}+b"), "Bold"))
        }
        "italic" | "italicize" | "italicize the selection" | "italicize selected text" | "cursiva"
        | "poner en cursiva" => Some((format!("{m}+i"), "Italic")),
        "underline" | "underline the selection" | "underline selected text" | "subrayar" | "subrayado" => {
            Some((format!("{m}+u"), "Underline"))
        }
        // Browser & tabs
        "new tab" | "open a new tab" | "open new tab" | "nueva pestana" | "abre pestana"
        | "abre nueva pestana" | "abrir nueva pestana" | "abrir pestana" => Some((format!("{m}+t"), "New Tab")),
        "close tab" | "cierra pestana" | "cerrar pestana" | "cierra la pestana" => {
            Some((format!("{m}+w"), "Close Tab"))
        }
        "reopen tab" | "reopen closed tab" | "reopen the last tab" | "reabrir pestana"
        | "reabrir pestana cerrada" | "reabrir ultima pestana" => Some((format!("{m}+shift+t"), "Reopen Tab")),
        "next tab" | "go to next tab" | "go to the next tab" | "switch to next tab"
        | "switch to the next tab" | "siguiente pestana" | "pestana siguiente"
        | "ir a la siguiente pestana" | "cambia a la siguiente pestana" => Some(("ctrl+tab".into(), "Next Tab")),
        "previous tab" | "prev tab" | "go to previous tab" | "go to the previous tab"
        | "switch to previous tab" | "switch to the previous tab" | "pestana anterior"
        | "anterior pestana" | "ir a la pestana anterior" => Some(("ctrl+shift+tab".into(), "Previous Tab")),
        "last tab" | "go to last tab" | "go to the last tab" | "switch to last tab"
        | "ultima pestana" | "ir a la ultima pestana" => Some((format!("{m}+9"), "Last Tab")),
        "address bar" | "select the address bar" | "focus the address bar" | "barra de direcciones"
        | "ir a la barra de direcciones" | "seleccionar barra de direcciones" => {
            Some((format!("{m}+l"), "Address Bar"))
        }
        "new window" | "nueva ventana" | "abrir nueva ventana" => Some((format!("{m}+n"), "New Window")),
        "find" | "find on page" | "find on this page" | "buscar" | "buscar en la pagina"
        | "buscar en esta pagina" => Some((format!("{m}+f"), "Find")),
        "zoom in" | "acercar" | "mas grande" => Some((format!("{m}+="), "Zoom In")),
        "zoom out" | "alejar" | "mas pequeno" => Some((format!("{m}+-"), "Zoom Out")),
        "reset zoom" | "actual size" | "zoom normal" | "tamano real" | "tamano normal"
        | "restablecer zoom" => Some((format!("{m}+0"), "Reset Zoom")),
        "reload" | "refresh" | "reload page" | "actualiza" | "recarga" | "recargar"
        | "recargar pagina" => Some((format!("{m}+r"), "Reload")),
        "go back" | "back" | "atras" | "volver" => Some((platform_key("cmd+[", "alt+left"), "Back")),
        "go forward" | "forward" | "adelante" => Some((platform_key("cmd+]", "alt+right"), "Forward")),
        // Document, paging & line navigation
        "page down" | "avanzar pagina" | "pagina siguiente" => Some(("pagedown".into(), "Page Down")),
        "page up" | "retroceder pagina" | "pagina anterior" => Some(("pageup".into(), "Page Up")),
        "scroll to the top" | "scroll to top" | "go to top" | "ir arriba" | "ir al inicio"
        | "subir al inicio" | "inicio de pagina" | "principio de pagina" => {
            Some((platform_key("cmd+up", "ctrl+home"), "Top"))
        }
        "scroll to the bottom" | "scroll to bottom" | "go to bottom" | "ir abajo" | "ir al final"
        | "bajar al final" | "final de pagina" => Some((platform_key("cmd+down", "ctrl+end"), "Bottom")),
        "start of line" | "beginning of line" | "inicio de linea" | "principio de linea" => {
            Some((platform_key("cmd+left", "home"), "Start of Line"))
        }
        "end of line" | "final de linea" | "fin de linea" => {
            Some((platform_key("cmd+right", "end"), "End of Line"))
        }
        "select to the start of the line" | "select to start of line"
        | "seleccionar hasta el inicio de linea" | "seleccionar al inicio de linea" => {
            Some((platform_key("cmd+shift+left", "shift+home"), "Select to Start"))
        }
        "select to the end of the line" | "select to end of line"
        | "seleccionar hasta el final de linea" | "seleccionar al final de linea" => {
            Some((platform_key("cmd+shift+right", "shift+end"), "Select to End"))
        }
        "select previous word" | "seleccionar palabra anterior" => {
            Some((platform_key("alt+shift+left", "ctrl+shift+left"), "Select Previous Word"))
        }
        "select next word" | "seleccionar palabra siguiente" | "seleccionar siguiente palabra" => {
            Some((platform_key("alt+shift+right", "ctrl+shift+right"), "Select Next Word"))
        }
        // Arrows & basic keys
        "press left arrow" | "press the left arrow" | "press left arrow key" | "flecha izquierda"
        | "pulsa flecha izquierda" => Some(("left".into(), "Left")),
        "press right arrow" | "press the right arrow" | "press right arrow key" | "flecha derecha"
        | "pulsa flecha derecha" => Some(("right".into(), "Right")),
        "press up arrow" | "press the up arrow" | "press up arrow key" | "flecha arriba"
        | "pulsa flecha arriba" => Some(("up".into(), "Up")),
        "press down arrow" | "press the down arrow" | "press down arrow key" | "flecha abajo"
        | "pulsa flecha abajo" => Some(("down".into(), "Down")),
        "press enter" | "hit enter" | "enter" | "pulsa enter" | "presiona enter" => {
            Some(("enter".into(), "Enter"))
        }
        "press escape" | "escape" | "pulsa escape" | "presiona escape" => Some(("escape".into(), "Escape")),
        "press tab" | "tab" | "pulsa tab" | "tabulador" => Some(("tab".into(), "Tab")),
        "press space" | "space" | "spacebar" | "espacio" | "pulsa espacio" | "barra espaciadora" => {
            Some(("space".into(), "Space"))
        }
        "press backspace" | "backspace" | "retroceso" | "pulsa borrar" => {
            Some(("backspace".into(), "Backspace"))
        }
        "press delete" | "delete" | "suprimir" | "pulsa suprimir" => Some(("delete".into(), "Delete")),
        // Window management
        "next window" | "switch window" | "switch apps" | "siguiente ventana" | "cambiar ventana"
        | "cambiar de ventana" | "cambiar app" | "cambiar de app" => {
            Some((platform_key("cmd+tab", "alt+tab"), "Switch Window"))
        }
        "close window" | "cerrar ventana" | "cierra ventana" | "cierra la ventana" => {
            Some((platform_key("cmd+q", "alt+f4"), "Close Window"))
        }
        "minimize" | "minimizar" | "minimiza" => {
            let k = if cfg!(target_os = "macos") {
                "cmd+m"
            } else if cfg!(target_os = "windows") {
                "win+down"
            } else {
                "alt+f9"
            };
            Some((k.into(), "Minimize"))
        }
        "maximize" | "maximizar" | "maximiza" => {
            let k = if cfg!(target_os = "macos") {
                "ctrl+cmd+f"
            } else if cfg!(target_os = "windows") {
                "win+up"
            } else {
                "alt+f10"
            };
            Some((k.into(), "Maximize"))
        }
        "snap left" | "window left" | "ventana izquierda" | "ventana a la izquierda"
        | "mitad izquierda" => Some(("win+left".into(), "Snap Left")),
        "snap right" | "window right" | "ventana derecha" | "ventana a la derecha"
        | "mitad derecha" => Some(("win+right".into(), "Snap Right")),
        "show desktop" | "ver escritorio" | "ir al escritorio" | "muestra el escritorio" => {
            Some((platform_key("cmd+f3", "win+d"), "Show Desktop"))
        }
        "task view" | "vista de tareas" | "ver ventanas" | "todas las ventanas" => {
            Some((platform_key("ctrl+up", "win+tab"), "Task View"))
        }
        // Volume & media
        "volume up" | "subir volumen" | "sube el volumen" | "mas volumen" => {
            Some(("volumeup".into(), "Volume Up"))
        }
        "volume down" | "bajar volumen" | "baja el volumen" | "menos volumen" => {
            Some(("volumedown".into(), "Volume Down"))
        }
        "mute" | "unmute" | "silenciar" | "silencio" | "quitar sonido" => {
            Some(("volumemute".into(), "Mute"))
        }
        "play pause" | "reproducir" | "pausar" | "pausa" => Some(("mediaplaypause".into(), "Play/Pause")),
        "next track" | "next song" | "siguiente cancion" | "proxima cancion" => {
            Some(("medianext".into(), "Next Track"))
        }
        "previous track" | "previous song" | "cancion anterior" => {
            Some(("mediaprev".into(), "Previous Track"))
        }
        _ => None,
    };
    if let Some((keys, label)) = exact {
        return Some(hk(keys, label));
    }

    // Explicit chord: "press ctrl+shift+p", "pulsa alt+f4", "presiona cmd+l".
    for prefix in ["press ", "pulsa ", "presiona "] {
        if let Some(rest) = low.strip_prefix(prefix)
            && let Some(chord) = normalize_spoken_chord(rest)
        {
            return Some(hk(chord, "Shortcut"));
        }
    }
    None
}

fn normalize_spoken_chord(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if !trimmed.contains('+') && !trimmed.contains('-') {
        return None;
    }
    let m = primary_mod();
    let normalized = trimmed
        .replace('-', "+")
        .split('+')
        .map(|part| match part.trim() {
            "primary" | "command" | "cmd" => m,
            "control" | "ctl" => "ctrl",
            "option" | "opt" => "alt",
            "windows" | "super" | "meta" => "win",
            "return" => "enter",
            "esc" => "escape",
            "del" => "delete",
            "pgup" => "pageup",
            "pgdn" => "pagedown",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+");
    let parts: Vec<&str> = normalized.split('+').collect();
    if parts.len() < 2 || parts.len() > 5 || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let is_mod = |t: &str| matches!(t, "ctrl" | "alt" | "shift" | "cmd" | "win");
    if !parts[..parts.len() - 1].iter().all(|t| is_mod(t)) {
        return None;
    }
    let final_key = *parts.last()?;
    if is_mod(final_key) {
        return None;
    }
    crate::pc_control::parse_hotkey_vks(&normalized).ok()?;
    Some(normalized)
}
