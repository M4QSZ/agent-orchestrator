//! Natural & similar phrasing normalizer (EN + ES) for deterministic local voice reflexes.
//!
//! Maps everyday spoken variations ("ábreme el navegador", "baja la pantalla", "pon otra pestaña",
//! "súbele al volumen", "saca un pantallazo", "dale clic a Guardar") onto canonical reflex forms,
//! while leaving multi-step or conversational instructions untouched so the AI handles them.

use super::fold_latin_diacritics;

/// Strips conversational filler prefixes & suffixes ("me puedes", "quiero", "porfa", "just", etc.).
pub(super) fn strip_natural_fillers(cleaned: &str) -> String {
    let mut s = cleaned.to_string();
    for _ in 0..4 {
        let low = fold_latin_diacritics(&s);
        let next = [
            "hey cockpit",
            "oye cockpit",
            "ok cockpit",
            "hola cockpit",
            "oye",
            "por favor",
            "porfa",
            "porfis",
            "me puedes",
            "me podrias",
            "puedes",
            "podrias",
            "quiero que",
            "quiero",
            "necesito",
            "ayudame a",
            "can you please",
            "could you please",
            "can you",
            "could you",
            "would you",
            "please",
            "go ahead and",
            "i want to",
            "just",
        ]
        .iter()
        .find_map(|p| {
            let tail = low.strip_prefix(p)?;
            let first = tail.chars().next()?;
            if !matches!(first, ' ' | ',' | '.' | '!' | '?' | '¡' | '¿') {
                return None;
            }
            Some(
                s.chars()
                    .skip(p.chars().count())
                    .collect::<String>()
                    .trim_start_matches(|c: char| matches!(c, ',' | '.' | '!' | '?' | '¡' | '¿' | ' '))
                    .to_string(),
            )
        });
        match next {
            Some(v) if !v.is_empty() => s = v,
            _ => break,
        }
    }
    let low = fold_latin_diacritics(&s);
    for suffix in [" por favor", " porfa", " porfis", " please"] {
        if low.ends_with(suffix) {
            let keep = s.chars().count().saturating_sub(suffix.chars().count());
            let trimmed: String = s.chars().take(keep).collect();
            let trimmed = trimmed.trim_end_matches(|c: char| matches!(c, ',' | ' '));
            if !trimmed.is_empty() {
                s = trimmed.to_string();
                break;
            }
        }
    }
    s
}

/// Normalizes Spanish enclitic verbs ("ábreme X" -> "abre X", "bájame X" -> "baja X", etc.)
/// preserving the original casing of the tail.
pub(super) fn normalize_enclitic_prefix(cleaned: &str) -> String {
    let low = fold_latin_diacritics(cleaned);
    for (enclitic, canonical) in [
        ("abreme ", "abre "),
        ("cierrame ", "cierra "),
        ("bajame ", "baja "),
        ("subeme ", "sube "),
        ("copiame ", "copia "),
        ("pegame ", "pega "),
        ("guardame ", "guarda "),
        ("buscame ", "busca "),
        ("cambiamelo a ", "cambia a "),
        ("cambiame a ", "cambia a "),
        ("hazle clic a ", "haz clic en "),
        ("hazle clic en ", "haz clic en "),
        ("dale clic a ", "haz clic en "),
        ("dale clic en ", "haz clic en "),
        ("dale a ", "haz clic en "),
        ("toca en ", "haz clic en "),
        ("toca ", "haz clic en "),
        ("aprieta ", "pulsa "),
        ("lanza ", "abre "),
        ("inicia ", "abre "),
    ] {
        if low.starts_with(enclitic) {
            let rest: String = cleaned.chars().skip(enclitic.chars().count()).collect();
            return format!("{canonical}{}", rest.trim());
        }
    }
    cleaned.to_string()
}

/// Maps similar/colloquial short phrases (EN + ES) onto canonical reflex phrases.
/// Returns `None` if the phrase doesn't match a known natural synonym.
pub(super) fn canonicalize_similar_phrase(low: &str) -> Option<&'static str> {
    match low {
        // Scroll down / up synonyms
        "baja esto" | "baja la pantalla" | "bajar la pantalla" | "mas abajo" | "para abajo"
        | "hacia abajo" | "mueve hacia abajo" | "mover hacia abajo" | "desliza abajo"
        | "desliza hacia abajo" | "go down" | "move down" => Some("scroll down"),
        "sube esto" | "sube la pantalla" | "subir la pantalla" | "mas arriba" | "para arriba"
        | "hacia arriba" | "mueve hacia arriba" | "mover hacia arriba" | "desliza arriba"
        | "desliza hacia arriba" | "go up" | "move up" => Some("scroll up"),
        "baja poquito" | "un poco para abajo" | "a bit down" | "down a bit" | "down a little" => {
            Some("scroll down a little")
        }
        "sube poquito" | "un poco para arriba" | "a bit up" | "up a bit" | "up a little" => {
            Some("scroll up a little")
        }
        "hasta arriba" | "todo arriba" | "ve arriba" | "ve al principio" | "al principio"
        | "al inicio" | "top of page" | "back to top" => Some("scroll to the top"),
        "hasta abajo" | "todo abajo" | "ve abajo" | "ve al final" | "al final"
        | "bottom of page" => Some("scroll to the bottom"),
        // Browser & tabs synonyms
        "pon otra pestana" | "otra pestana" | "abre otra pestana" | "pestana nueva"
        | "abre una pestana" | "abrir una pestana" | "abre una nueva pestana"
        | "abrir una nueva pestana" | "open a new tab" | "open a tab"
        | "create new tab" | "another tab" => Some("new tab"),
        "abre un navegador" | "abrir un navegador" | "open a browser" => Some("open browser"),
        "cierra esta pestana" | "cerrar esta pestana" | "quita esta pestana" | "quita la pestana"
        | "close this tab" => Some("close tab"),
        "pasa a la siguiente pestana" | "cambia de pestana" | "otra pestana siguiente" => {
            Some("next tab")
        }
        "vuelve a la pestana anterior" | "regresa a la pestana anterior" => Some("previous tab"),
        "vuelve atras" | "regresa" | "regresar" | "devuelvete" | "ir atras" => Some("go back"),
        "avanza" | "ir adelante" => Some("go forward"),
        "refresca" | "refrescar" | "actualiza la pagina" | "recarga esto" | "refresh page" => {
            Some("reload")
        }
        "haz zoom" | "acerca mas" | "mas zoom" | "agranda" | "agrandar" => Some("zoom in"),
        "aleja un poco" | "menos zoom" | "achica" | "achicar" => Some("zoom out"),
        "quita el zoom" | "quitar zoom" => Some("reset zoom"),
        // Edit & window synonyms
        "copia eso" | "copia esto" => Some("copy"),
        "pega eso" | "pega esto" => Some("paste"),
        "deshaz eso" | "deshacer eso" | "control z" => Some("undo"),
        "guarda esto" | "guarda el archivo" | "guardar archivo" => Some("save"),
        "otra ventana" | "siguiente app" => Some("switch window"),
        "cierra esto" | "cierra esta ventana" | "cerrar esta ventana" | "close this window" => {
            Some("close window")
        }
        "minimiza esto" | "minimiza la ventana" | "minimize window" => Some("minimize"),
        "maximiza esto" | "maximiza la ventana" | "pantalla completa" | "maximize window" => {
            Some("maximize")
        }
        // Volume & media synonyms
        "subele al volumen" | "subele" | "mas fuerte" | "louder" | "turn up the volume"
        | "turn volume up" => Some("volume up"),
        "bajale al volumen" | "bajale" | "mas bajo" | "quieter" | "turn down the volume"
        | "turn volume down" => Some("volume down"),
        "pon silencio" | "ponlo en silencio" | "sin sonido" | "quita el sonido"
        | "mute audio" | "mute sound" => Some("mute"),
        "dale play" | "pon pausa" | "pausa la musica" | "reanudar" | "pause music"
        | "play music" => Some("play pause"),
        // Capture & browser open synonyms
        "saca una captura" | "saca un pantallazo" | "haz una captura" | "pantallazo"
        | "foto de pantalla" | "capture screen" => Some("screenshot"),
        _ => None,
    }
}
