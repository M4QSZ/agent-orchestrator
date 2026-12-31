use super::shortcuts::parse_scroll_with_followup;
use super::{BrowserTabAction, SearchEngine, VoiceReflex, is_fast_cut_reflex, parse_voice_reflex};
use crate::pc_control::{MouseAction, parse_hotkey_vks};

#[test]
fn voice_reflex_covers_skydive_opensky_bilingual_actions() {
    // Polite & wake wrappers (EN + ES)
    assert!(matches!(
        parse_voice_reflex("Hey Cockpit, can you open the browser please?"),
        Some(VoiceReflex::LaunchApp { .. })
    ));
    assert!(matches!(
        parse_voice_reflex("Oye Cockpit, ¿puedes abrir el navegador por favor?"),
        Some(VoiceReflex::LaunchApp { .. })
    ));
    // Standard folders (EN + ES)
    assert!(matches!(
        parse_voice_reflex("open my downloads folder"),
        Some(VoiceReflex::LaunchApp { ref target }) if target.ends_with("Downloads")
    ));
    assert!(matches!(
        parse_voice_reflex("abre la carpeta de descargas"),
        Some(VoiceReflex::LaunchApp { ref target }) if target.ends_with("Downloads")
    ));
    // Scroll modifiers & 15s follow-up (EN + ES)
    assert_eq!(parse_voice_reflex("scroll down a little"), Some(VoiceReflex::Scroll { delta: -2 }));
    assert_eq!(parse_voice_reflex("baja un poco"), Some(VoiceReflex::Scroll { delta: -2 }));
    assert_eq!(parse_voice_reflex("sube un poquito"), Some(VoiceReflex::Scroll { delta: 2 }));
    assert_eq!(parse_voice_reflex("desplázate hacia abajo"), Some(VoiceReflex::Scroll { delta: -6 }));
    assert_eq!(parse_voice_reflex("scroll up 400"), Some(VoiceReflex::Scroll { delta: 4 }));
    assert_eq!(
        parse_scroll_with_followup("a little more", Some(-1)),
        Some(VoiceReflex::Scroll { delta: -2 })
    );
    assert_eq!(
        parse_scroll_with_followup("un poco mas", Some(1)),
        Some(VoiceReflex::Scroll { delta: 2 })
    );
    // Browser tabs, address bar, document & line jumps, formatting (EN + ES)
    assert_eq!(parse_voice_reflex("next tab"), Some(VoiceReflex::BrowserTab { action: BrowserTabAction::Next }));
    assert_eq!(parse_voice_reflex("pestaña anterior"), Some(VoiceReflex::BrowserTab { action: BrowserTabAction::Prev }));
    assert_eq!(parse_voice_reflex("switch to tab 3"), Some(VoiceReflex::BrowserTab { action: BrowserTabAction::SwitchNumber(3) }));
    assert_eq!(parse_voice_reflex("ir a la pestaña cuatro"), Some(VoiceReflex::BrowserTab { action: BrowserTabAction::SwitchNumber(4) }));
    assert!(matches!(parse_voice_reflex("address bar"), Some(VoiceReflex::Hotkey { ref label, .. }) if label == "Address Bar"));
    assert!(matches!(parse_voice_reflex("barra de direcciones"), Some(VoiceReflex::Hotkey { ref label, .. }) if label == "Address Bar"));
    assert!(matches!(parse_voice_reflex("scroll to the top"), Some(VoiceReflex::Hotkey { ref label, .. }) if label == "Top"));
    assert!(matches!(parse_voice_reflex("ir al final"), Some(VoiceReflex::Hotkey { ref label, .. }) if label == "Bottom"));
    assert!(matches!(parse_voice_reflex("bold the selection"), Some(VoiceReflex::Hotkey { ref label, .. }) if label == "Bold"));
    assert!(matches!(parse_voice_reflex("cursiva"), Some(VoiceReflex::Hotkey { ref label, .. }) if label == "Italic"));
    assert!(matches!(parse_voice_reflex("subrayar"), Some(VoiceReflex::Hotkey { ref label, .. }) if label == "Underline"));
    assert!(matches!(parse_voice_reflex("flecha izquierda"), Some(VoiceReflex::Hotkey { ref keys, .. }) if keys == "left"));
    assert!(matches!(parse_voice_reflex("subir volumen"), Some(VoiceReflex::Hotkey { ref keys, .. }) if keys == "volumeup"));
    assert!(matches!(parse_voice_reflex("press ctrl+shift+p"), Some(VoiceReflex::Hotkey { ref keys, .. }) if keys == "ctrl+shift+p"));
    // Non-chord "press <button>" still routes to ClickTarget
    assert_eq!(parse_voice_reflex("press Submit"), Some(VoiceReflex::ClickTarget { target: "Submit".into() }));
    // Direct cursor clicks, label & screenshot (EN + ES)
    assert!(matches!(
        parse_voice_reflex("double click"),
        Some(VoiceReflex::MouseAtCursor { action: MouseAction::DoubleClick, .. })
    ));
    assert!(matches!(
        parse_voice_reflex("clic derecho"),
        Some(VoiceReflex::MouseAtCursor { action: MouseAction::RightClick, .. })
    ));
    assert_eq!(
        parse_voice_reflex("etiqueta Mira aquí"),
        Some(VoiceReflex::AnnotateLabel { text: "Mira aquí".into() })
    );
    assert_eq!(parse_voice_reflex("toma una captura"), Some(VoiceReflex::Screenshot));
    // OEM & media VKs parse cleanly for Windows SendInput
    assert!(parse_hotkey_vks("ctrl+=").is_ok());
    assert!(parse_hotkey_vks("ctrl+-").is_ok());
    assert!(parse_hotkey_vks("volumeup").is_ok());
    assert!(parse_hotkey_vks("mediaplaypause").is_ok());
}

#[test]
fn voice_reflex_matches_natural_similar_phrases_and_passes_complex_to_ai() {
    // Natural Spanish & English variants ("cosas similares")
    assert!(matches!(
        parse_voice_reflex("ábreme el navegador porfa"),
        Some(VoiceReflex::LaunchApp { .. })
    ));
    assert_eq!(parse_voice_reflex("bájame la pantalla"), Some(VoiceReflex::Scroll { delta: -6 }));
    assert_eq!(parse_voice_reflex("súbeme la pantalla"), Some(VoiceReflex::Scroll { delta: 6 }));
    assert_eq!(parse_voice_reflex("un poco para abajo"), Some(VoiceReflex::Scroll { delta: -2 }));
    assert_eq!(
        parse_voice_reflex("pon otra pestaña"),
        Some(VoiceReflex::BrowserTab { action: BrowserTabAction::New })
    );
    assert_eq!(
        parse_voice_reflex("cierra esta pestaña"),
        Some(VoiceReflex::BrowserTab { action: BrowserTabAction::Close })
    );
    assert!(matches!(
        parse_voice_reflex("súbele al volumen"),
        Some(VoiceReflex::Hotkey { ref keys, .. }) if keys == "volumeup"
    ));
    assert!(matches!(
        parse_voice_reflex("ponlo en silencio"),
        Some(VoiceReflex::Hotkey { ref keys, .. }) if keys == "volumemute"
    ));
    assert_eq!(
        parse_voice_reflex("dale clic a Guardar"),
        Some(VoiceReflex::ClickTarget { target: "Guardar".into() })
    );
    assert_eq!(parse_voice_reflex("saca un pantallazo"), Some(VoiceReflex::Screenshot));
    assert_eq!(parse_voice_reflex("pantallazo"), Some(VoiceReflex::Screenshot));
    assert_eq!(parse_voice_reflex("saca una captura"), Some(VoiceReflex::Screenshot));
    assert_eq!(parse_voice_reflex("just go down please"), Some(VoiceReflex::Scroll { delta: -6 }));
    // ASR punctuation & Spanish phonetic variants must stay local (<10ms $0, never reach AI)
    for phrase in ["abrir come", "Abrir, Chrome.", "abre el crome", "oye, abre chrome por favor"] {
        let got = parse_voice_reflex(phrase);
        assert!(
            matches!(&got, Some(VoiceReflex::LaunchApp { target }) if target.to_lowercase().contains("chrome")),
            "expected Chrome reflex for `{phrase}`, got {got:?}"
        );
    }
    assert_eq!(
        parse_voice_reflex("abre una pestaña"),
        Some(VoiceReflex::BrowserTab { action: BrowserTabAction::New })
    );
    assert!(matches!(
        parse_voice_reflex("abrir un navegador"),
        Some(VoiceReflex::LaunchApp { .. })
    ));
    assert_eq!(parse_voice_reflex("Sube, un poco."), Some(VoiceReflex::Scroll { delta: 2 }));

    // Complex/conversational requests MUST return None so they go to the AI agent as text
    assert_eq!(parse_voice_reflex("quiero que revises el error de compilación en este archivo"), None);
    assert_eq!(parse_voice_reflex("ábreme chrome y busca vuelos baratos a Madrid"), None);
    assert_eq!(parse_voice_reflex("explícame qué hace esta función"), None);
}

#[test]
fn voice_reflex_browser_search_tabs_numbers_and_fast_cut() {
    assert_eq!(
        parse_voice_reflex("busca en chrome rust async"),
        Some(VoiceReflex::BrowserTab {
            action: BrowserTabAction::Search {
                engine: SearchEngine::Google,
                query: "rust async".into(),
            }
        })
    );
    assert_eq!(
        parse_voice_reflex("busca en youtube lofi beats"),
        Some(VoiceReflex::BrowserTab {
            action: BrowserTabAction::Search {
                engine: SearchEngine::YouTube,
                query: "lofi beats".into(),
            }
        })
    );
    assert_eq!(
        parse_voice_reflex("abre una pestaña de github"),
        Some(VoiceReflex::BrowserTab {
            action: BrowserTabAction::OpenUrl { url: "https://github.com".into() }
        })
    );
    assert_eq!(
        parse_voice_reflex("ve a la pestaña de github"),
        Some(VoiceReflex::BrowserTab {
            action: BrowserTabAction::SwitchByTitle { query: "github".into() }
        })
    );
    assert_eq!(
        parse_voice_reflex("busca en esta página precio"),
        Some(VoiceReflex::BrowserTab {
            action: BrowserTabAction::FindOnPage { query: "precio".into() }
        })
    );
    assert_eq!(parse_voice_reflex("muestra números"), Some(VoiceReflex::ShowNumbers));
    assert_eq!(parse_voice_reflex("clic 4"), Some(VoiceReflex::ClickTarget { target: "#4".into() }));
    assert!(matches!(
        parse_voice_reflex("ventana izquierda"),
        Some(VoiceReflex::Hotkey { ref keys, .. }) if keys == "win+left"
    ));
    assert!(is_fast_cut_reflex("baja"));
    assert!(is_fast_cut_reflex("nueva pestaña"));
    assert!(!is_fast_cut_reflex("busca en chrome rust"));
}
