//! Deterministic `<20ms` browser & tab reflex parser (ES + EN).

use super::{VoiceReflex, fold_latin_diacritics, strip_folded_prefix};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchEngine {
    Google,
    YouTube,
    GitHub,
    Wikipedia,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserTabAction {
    New,
    OpenUrl { url: String },
    Search { engine: SearchEngine, query: String },
    Close,
    Reopen,
    Next,
    Prev,
    SwitchNumber(u8),
    SwitchByTitle { query: String },
    FindOnPage { query: String },
    Duplicate,
    Incognito,
}

fn known_site_url(token: &str) -> Option<&'static str> {
    match token.trim() {
        "google" | "gugol" => Some("https://www.google.com"),
        "youtube" | "yutub" | "yutu" | "you tube" => Some("https://www.youtube.com"),
        "github" | "git hub" | "githab" => Some("https://github.com"),
        "gmail" | "correo" | "mail" => Some("https://mail.google.com"),
        "drive" | "google drive" => Some("https://drive.google.com"),
        "docs" | "google docs" => Some("https://docs.google.com"),
        "maps" | "google maps" | "mapas" => Some("https://maps.google.com"),
        "calendar" | "google calendar" => Some("https://calendar.google.com"),
        "chatgpt" | "chat gpt" | "openai" => Some("https://chatgpt.com"),
        "claude" => Some("https://claude.ai"),
        "gemini" => Some("https://gemini.google.com"),
        "twitter" | "x" => Some("https://x.com"),
        "reddit" => Some("https://www.reddit.com"),
        "wikipedia" | "wiki" => Some("https://es.wikipedia.org"),
        "amazon" => Some("https://www.amazon.com"),
        "netflix" => Some("https://www.netflix.com"),
        "twitch" => Some("https://www.twitch.tv"),
        "spotify" => Some("https://open.spotify.com"),
        "canva" => Some("https://www.canva.com"),
        "figma" => Some("https://www.figma.com"),
        "notion" => Some("https://www.notion.so"),
        "linkedin" => Some("https://www.linkedin.com"),
        "whatsapp" | "whatsapp web" => Some("https://web.whatsapp.com"),
        "discord" => Some("https://discord.com/app"),
        "instagram" => Some("https://www.instagram.com"),
        "facebook" => Some("https://www.facebook.com"),
        "stackoverflow" | "stack overflow" => Some("https://stackoverflow.com"),
        "localhost" => Some("http://127.0.0.1:3000"),
        _ => None,
    }
}

fn looks_like_domain(s: &str) -> bool {
    let t = s.trim();
    if t.contains(' ') || t.len() < 4 || t.starts_with('.') || t.ends_with('.') {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    [".com", ".org", ".net", ".io", ".dev", ".ai", ".app", ".es", ".mx", ".co", ".edu", ".gov", ".tv", ".gg"]
        .iter()
        .any(|tld| lower.ends_with(tld) || lower.contains(&format!("{tld}/")))
}

fn resolve_site_or_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches(|c| matches!(c, '"' | '\'' | '.'));
    if trimmed.is_empty() {
        return None;
    }
    let low = fold_latin_diacritics(trimmed);
    let cleaned = low
        .strip_prefix("la pagina de ")
        .or_else(|| low.strip_prefix("pagina de "))
        .or_else(|| low.strip_prefix("el sitio de "))
        .or_else(|| low.strip_prefix("sitio de "))
        .or_else(|| low.strip_prefix("la web de "))
        .or_else(|| low.strip_prefix("web de "))
        .or_else(|| low.strip_prefix("el "))
        .or_else(|| low.strip_prefix("la "))
        .unwrap_or(&low)
        .trim();
    if let Some(url) = known_site_url(cleaned) {
        return Some(url.to_string());
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    if looks_like_domain(trimmed) {
        return Some(format!("https://{trimmed}"));
    }
    None
}

pub(super) fn encode_url_query(q: &str) -> String {
    let mut out = String::with_capacity(q.len() * 2);
    for b in q.trim().as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push_str(&format!("%{other:02X}"));
            }
        }
    }
    out
}

pub(super) fn search_url(engine: SearchEngine, query: &str) -> String {
    let enc = encode_url_query(query);
    match engine {
        SearchEngine::Google => format!("https://www.google.com/search?q={enc}"),
        SearchEngine::YouTube => format!("https://www.youtube.com/results?search_query={enc}"),
        SearchEngine::GitHub => format!("https://github.com/search?q={enc}"),
        SearchEngine::Wikipedia => format!("https://es.wikipedia.org/w/index.php?search={enc}"),
    }
}

/// Parses browser & tab voice commands in ES + EN (`"busca en chrome X"`, `"abre una pestaña de github"`,
/// `"nueva pestaña"`, `"cierra pestaña"`, `"ve a la pestaña de X"`, `"busca en esta pagina X"`).
pub(super) fn parse_browser_reflex(cleaned: &str, low: &str) -> Option<VoiceReflex> {
    // 1. Exact tab management commands
    let exact = match low {
        "new tab"
        | "open a tab"
        | "open tab"
        | "open a new tab"
        | "open new tab"
        | "nueva pestana"
        | "abre pestana"
        | "abre una pestana"
        | "abre nueva pestana"
        | "abre una nueva pestana"
        | "abre pestana nueva"
        | "abrir pestana"
        | "abrir una pestana"
        | "abrir nueva pestana"
        | "abrir una nueva pestana"
        | "abrir pestana nueva"
        | "pon una pestana"
        | "pon nueva pestana" => Some(BrowserTabAction::New),
        "close tab"
        | "close this tab"
        | "close current tab"
        | "cierra pestana"
        | "cierra la pestana"
        | "cierra esta pestana"
        | "cerrar pestana"
        | "cerrar la pestana"
        | "cerrar esta pestana" => Some(BrowserTabAction::Close),
        "reopen tab"
        | "reopen closed tab"
        | "reopen the last tab"
        | "reabrir pestana"
        | "reabrir pestana cerrada"
        | "reabrir ultima pestana" => Some(BrowserTabAction::Reopen),
        "next tab"
        | "go to next tab"
        | "go to the next tab"
        | "switch to next tab"
        | "switch to the next tab"
        | "siguiente pestana"
        | "pestana siguiente"
        | "ir a la siguiente pestana"
        | "cambia a la siguiente pestana" => Some(BrowserTabAction::Next),
        "previous tab"
        | "prev tab"
        | "go to previous tab"
        | "go to the previous tab"
        | "switch to previous tab"
        | "switch to the previous tab"
        | "pestana anterior"
        | "anterior pestana"
        | "ir a la pestana anterior" => Some(BrowserTabAction::Prev),
        "duplicate tab" | "duplica pestana" | "duplicar pestana" | "duplica esta pestana" => {
            Some(BrowserTabAction::Duplicate)
        }
        "incognito"
        | "incognito window"
        | "new incognito window"
        | "ventana incognito"
        | "modo incognito"
        | "abrir incognito"
        | "abre incognito" => Some(BrowserTabAction::Incognito),
        _ => None,
    };
    if let Some(action) = exact {
        return Some(VoiceReflex::BrowserTab { action });
    }

    // 2. Find on current page ("busca en esta pagina <q>" / "find on page <q>")
    for prefix in [
        "busca en esta pagina ",
        "buscar en esta pagina ",
        "busca en la pagina ",
        "buscar en la pagina ",
        "find on this page ",
        "find on page ",
        "search this page for ",
        "search this page ",
    ] {
        if let Some(q) = strip_folded_prefix(cleaned, low, prefix)
            && !q.is_empty()
        {
            return Some(VoiceReflex::BrowserTab {
                action: BrowserTabAction::FindOnPage { query: q },
            });
        }
    }

    // 3. Direct web search ("busca en chrome <q>", "busca en google <q>", "busca en youtube <q>", ...)
    for (prefix, engine) in [
        ("busca en chrome ", SearchEngine::Google),
        ("buscar en chrome ", SearchEngine::Google),
        ("busca en crome ", SearchEngine::Google),
        ("busca en el navegador ", SearchEngine::Google),
        ("busca en navegador ", SearchEngine::Google),
        ("busca en google ", SearchEngine::Google),
        ("buscar en google ", SearchEngine::Google),
        ("busca en internet ", SearchEngine::Google),
        ("buscar en internet ", SearchEngine::Google),
        ("googlea ", SearchEngine::Google),
        ("googlear ", SearchEngine::Google),
        ("search chrome for ", SearchEngine::Google),
        ("search in chrome for ", SearchEngine::Google),
        ("search in chrome ", SearchEngine::Google),
        ("search google for ", SearchEngine::Google),
        ("search on google for ", SearchEngine::Google),
        ("search google ", SearchEngine::Google),
        ("google ", SearchEngine::Google),
        ("busca en youtube ", SearchEngine::YouTube),
        ("buscar en youtube ", SearchEngine::YouTube),
        ("pon en youtube ", SearchEngine::YouTube),
        ("search youtube for ", SearchEngine::YouTube),
        ("search on youtube for ", SearchEngine::YouTube),
        ("search youtube ", SearchEngine::YouTube),
        ("busca en github ", SearchEngine::GitHub),
        ("buscar en github ", SearchEngine::GitHub),
        ("search github for ", SearchEngine::GitHub),
        ("search github ", SearchEngine::GitHub),
        ("busca en wikipedia ", SearchEngine::Wikipedia),
        ("buscar en wikipedia ", SearchEngine::Wikipedia),
        ("search wikipedia for ", SearchEngine::Wikipedia),
    ] {
        if let Some(q) = strip_folded_prefix(cleaned, low, prefix)
            && !q.is_empty()
        {
            return Some(VoiceReflex::BrowserTab {
                action: BrowserTabAction::Search { engine, query: q },
            });
        }
    }

    // 4. Open tab with specific URL or search ("abre una pestaña de github", "abre pestaña buscando X")
    for prefix in [
        "abre una pestana buscando ",
        "abre pestana buscando ",
        "abrir una pestana buscando ",
        "abrir pestana buscando ",
        "abre una pestana con ",
        "abre pestana con ",
        "abre una pestana de ",
        "abre pestana de ",
        "abrir una pestana de ",
        "abrir pestana de ",
        "abre una pestana para ",
        "open a new tab for ",
        "open a tab for ",
        "open new tab for ",
        "open tab for ",
        "open a tab with ",
        "open tab ",
    ] {
        if let Some(rest) = strip_folded_prefix(cleaned, low, prefix)
            && !rest.is_empty()
        {
            if let Some(url) = resolve_site_or_url(&rest) {
                return Some(VoiceReflex::BrowserTab {
                    action: BrowserTabAction::OpenUrl { url },
                });
            }
            return Some(VoiceReflex::BrowserTab {
                action: BrowserTabAction::Search {
                    engine: SearchEngine::Google,
                    query: rest,
                },
            });
        }
    }

    // 5. Direct site / domain open ("abre github", "ve a youtube.com", "open reddit")
    for prefix in ["abre ", "abrir ", "ve a ", "ir a ", "open ", "go to "] {
        if let Some(rest) = strip_folded_prefix(cleaned, low, prefix) {
            let trimmed = rest
                .trim_end_matches(" en una pestana")
                .trim_end_matches(" en pestana nueva")
                .trim_end_matches(" en chrome")
                .trim_end_matches(" in a new tab")
                .trim_end_matches(" in chrome")
                .trim();
            if let Some(url) = resolve_site_or_url(trimmed) {
                return Some(VoiceReflex::BrowserTab {
                    action: BrowserTabAction::OpenUrl { url },
                });
            }
        }
    }

    // 6. Switch tab by number or by title ("ve a la pestaña de github", "switch to github tab", "pestaña 3")
    for prefix in [
        "switch to tab ",
        "go to tab ",
        "tab ",
        "cambia a la pestana de ",
        "cambia a la pestana ",
        "cambia a pestana ",
        "ir a la pestana de ",
        "ir a la pestana ",
        "ir a pestana ",
        "ve a la pestana de ",
        "ve a la pestana ",
        "pestana de ",
        "pestana ",
    ] {
        if let Some(rest) = strip_folded_prefix(cleaned, low, prefix)
            && !rest.is_empty()
        {
            if let Some(n) = parse_tab_number(&fold_latin_diacritics(&rest)) {
                return Some(VoiceReflex::BrowserTab {
                    action: BrowserTabAction::SwitchNumber(n),
                });
            }
            return Some(VoiceReflex::BrowserTab {
                action: BrowserTabAction::SwitchByTitle { query: rest },
            });
        }
    }
    None
}

fn parse_tab_number(tok: &str) -> Option<u8> {
    match tok.trim() {
        "1" | "one" | "uno" | "primera" => Some(1),
        "2" | "two" | "dos" | "segunda" => Some(2),
        "3" | "three" | "tres" | "tercera" => Some(3),
        "4" | "four" | "cuatro" | "cuarta" => Some(4),
        "5" | "five" | "cinco" | "quinta" => Some(5),
        "6" | "six" | "seis" | "sexta" => Some(6),
        "7" | "seven" | "siete" | "septima" => Some(7),
        "8" | "eight" | "ocho" | "octava" => Some(8),
        "9" | "nine" | "nueve" | "novena" => Some(9),
        _ => None,
    }
}
