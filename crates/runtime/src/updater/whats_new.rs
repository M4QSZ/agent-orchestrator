//! Registro estructurado de novedades por versión y control `last_seen_version.txt`
//! para mostrar el popup "Qué hay de nuevo" exactamente una vez tras cada actualización.

use std::path::{Path, PathBuf};

use crate::skills::app_data_dir;

use super::CURRENT_VERSION;

#[derive(Debug, Clone, Copy)]
pub struct ReleaseHighlight {
    pub badge_es: &'static str,
    pub badge_en: &'static str,
    pub title_es: &'static str,
    pub title_en: &'static str,
    pub detail_es: &'static str,
    pub detail_en: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct ReleaseNotesEntry {
    pub version: &'static str,
    pub date: &'static str,
    pub headline_es: &'static str,
    pub headline_en: &'static str,
    pub items: &'static [ReleaseHighlight],
}

const V0_2_8_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Transparencia",
        badge_en: "Glass UI",
        title_es: "Transparencias en 4 capas reales (fondo, sidebar, cards y modales)",
        title_en: "4-layer translucent surfaces (background, sidebar, cards & modals)",
        detail_es: "Modo Glass refinado con contraste limpio en composer, tablas Markdown, popovers, vista previa y navegador interno.",
        detail_en: "Refined Glass mode with crisp contrast across composer, Markdown tables, popovers, preview panel, and built-in browser.",
    },
    ReleaseHighlight {
        badge_es: "Chat",
        badge_en: "Chat",
        title_es: "Línea del tiempo flotante en el borde derecho sin cortar el chat",
        title_en: "Floating right-edge chat timeline without clipping messages",
        detail_es: "Navega entre turnos largos desde el borde derecho sin desplazar el feed ni cortar el degradado superior/inferior.",
        detail_en: "Jump across long conversations from the right edge without shifting the message feed or clipping fade masks.",
    },
    ReleaseHighlight {
        badge_es: "Perfil",
        badge_en: "Profile",
        title_es: "Nuevo modal de Perfil moderno en 5 secciones",
        title_en: "Redesigned modern 5-section Profile modal",
        detail_es: "Rail lateral fijo con avatar/plan y vistas separadas para Perfil, Sesión y Equipos, Cuentas IA, Plan y Licencia, y Privacidad y App.",
        detail_en: "Fixed left rail with avatar/plan summary and dedicated sections for Profile, Session & Devices, AI Accounts, Plan & License, and Privacy & App.",
    },
];

const V0_2_7_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Navegador",
        badge_en: "Browser",
        title_es: "Navegador interno real en el panel derecho (Win/Mac nativo + Linux headless)",
        title_en: "Built-in right-panel browser (native Win/Mac + isolated Linux headless)",
        detail_es: "WebView2 en Windows y WKWebView en macOS (`0 MB` extra, 60 fps, pestañas, omnibox, perfil persistente y DevTools) + Chromium `--headless=new` aislado en Linux. Ábrelo en el menú superior derecho → Navegador interno, el ícono de monitor o con `/navegador`.",
        detail_en: "WebView2 on Windows and WKWebView on macOS (0 MB extra, 60 fps, tabs, omnibox, persistent profile & DevTools) plus isolated `--headless=new` Chromium on Linux. Open via top-right panel menu → Navegador interno, monitor icon, or `/navegador`.",
    },
    ReleaseHighlight {
        badge_es: "Transparencia",
        badge_en: "Glass UI",
        title_es: "Modo Glass / transparencias de ventana con opacidad ajustable (65%–95%)",
        title_en: "Glass / translucent window mode with adjustable opacity (65%–95%)",
        detail_es: "Activa el efecto translúcido en Ajustes → Apariencia / Temas con control de opacidad independiente para fondo y barra lateral; se pausa automáticamente en Modo Juego.",
        detail_en: "Enable translucent surfaces in Settings → Appearance / Themes with adjustable opacity for background and sidebar; pauses automatically in Game Mode.",
    },
    ReleaseHighlight {
        badge_es: "Puentes MCP",
        badge_en: "MCP Bridges",
        title_es: "Nuevo puente Scarlet MCP + empaquetado iOS (.ipa / TestFlight)",
        title_en: "New Scarlet MCP bridge + iOS packaging (.ipa / TestFlight)",
        detail_es: "Integración del puente Scarlet en el catálogo de Puentes MCP y pipeline de compilación `.ipa` / TestFlight para Cockpit en iPhone y iPad.",
        detail_en: "Added Scarlet bridge in MCP Bridges catalog plus automated `.ipa` / TestFlight packaging for Cockpit on iPhone and iPad.",
    },
];

const V0_2_6_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Rendimiento",
        badge_en: "Performance",
        title_es: "Chats largos con miles de imágenes al instante + ★ Favoritas + 48h",
        title_en: "Instant long chats with thousands of images + ★ Favorites + 48h cleanup",
        detail_es: "Las imágenes ahora se indexan en segundo plano y se muestran paginadas (24 en 24) sin congelar la app al abrir. Las capturas temporales se limpian solas a las 48h; pulsa ★ en cualquier imagen para protegerla para siempre.",
        detail_en: "Images now index off the UI thread and load in pages of 24 so huge chats never freeze on open. Temporary images auto-clean after 48h; star ★ any image to protect it permanently.",
    },
    ReleaseHighlight {
        badge_es: "Roblox + Blender",
        badge_en: "Roblox + Blender",
        title_es: "Puente Blender → Studio + validación UGC y MCP oficial de Roblox",
        title_en: "Blender → Studio QA loop + UGC validation & official Roblox MCP",
        detail_es: "Nuevas auditorías `$0` `import_verify` (escala vs R15, PBR SurfaceAppearance, Anchored, grounding y cero backdoors) y `ugc_audit` (Accesorios, Layered Clothing y Avatar R15), además de integración directa con `generate_mesh`, `generate_material`, `auto_setup_avatar` y `search_asset`/`insert_asset`.",
        detail_en: "New $0 `import_verify` (R15 scale, PBR SurfaceAppearance, Anchored, grounding, backdoor scan) and `ugc_audit` (Accessories, Layered Clothing, R15 Avatar), plus direct routing for Studio's `generate_mesh`, `generate_material`, `auto_setup_avatar`, and `search_asset`/`insert_asset`.",
    },
    ReleaseHighlight {
        badge_es: "Playtest Video",
        badge_en: "Video Playtest",
        title_es: "Verificación de movimiento en `/verify-play` con video y keyframes",
        title_en: "Motion verification in `/verify-play` with video & keyframes",
        detail_es: "Ahora `/verify-play` combina `character_navigation` + `user_keyboard_input` + `video_capture` y analiza el clip con `cockpit_video_keyframes` para atrapar atascos de colisión, física o animaciones invisibles en fotos fijas.",
        detail_en: "`/verify-play` now combines `character_navigation` + `user_keyboard_input` + `video_capture` and analyzes clips via `cockpit_video_keyframes` to catch physics, collision, and animation bugs missed by static screenshots.",
    },
    ReleaseHighlight {
        badge_es: "Actualizaciones",
        badge_en: "Updates",
        title_es: "Popup de novedades + actualización automática OTA en 1 clic",
        title_en: "What's New popup + 1-click OTA auto-updates",
        detail_es: "Cada nueva versión muestra este resumen una sola vez al abrir y puedes volver a verlo desde Ajustes → Versión → Novedades. Las próximas versiones se descargan en segundo plano sin tener que bajar instaladores manualmente.",
        detail_en: "Every new release shows this summary once on launch (reopen anytime in Settings → Version → What's new). Future versions pre-stage silently in the background with 1-click restart.",
    },
];

const V0_2_5_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Proyectos",
        badge_en: "Projects",
        title_es: "Configuración por proyecto (`.cockpit/project.json`) y reglas persistentes",
        title_en: "Per-project settings (`.cockpit/project.json`) & persistent rules",
        detail_es: "Modal dedicado de Proyectos en el menú inferior para reglas, modelo por defecto, puentes MCP y comando de verificación por repositorio.",
        detail_en: "Dedicated Projects modal in the bottom menu for per-repo rules, default model, MCP bridges, and Stop-Gate verify command.",
    },
    ReleaseHighlight {
        badge_es: "Contexto",
        badge_en: "Context",
        title_es: "Compactación Nivel A + B en segundo plano y autocompletado por frecuencia",
        title_en: "Level A + background Level B compaction & frecency autocomplete",
        detail_es: "Preserva decisiones, tareas abiertas y dead-ends sin frenar el envío; `/comandos` y `@archivos` aprenden los que más usas.",
        detail_en: "Preserves decisions, open tasks, and dead-ends off-thread; `/commands` and `@files` rank by real usage frequency and recency.",
    },
];

pub const RELEASE_NOTES: &[ReleaseNotesEntry] = &[
    ReleaseNotesEntry {
        version: "0.2.8",
        date: "2026-12-09",
        headline_es: "Transparencias 4 capas, línea del tiempo en borde derecho y Perfil moderno en 5 secciones",
        headline_en: "4-layer Glass UI, right-edge chat timeline & 5-section Profile modal",
        items: V0_2_8_ITEMS,
    },
    ReleaseNotesEntry {
        version: "0.2.7",
        date: "2026-12-09",
        headline_es: "Navegador interno nativo, Modo Glass (transparencias), puente Scarlet e iOS .ipa",
        headline_en: "Native built-in browser, Glass translucent UI, Scarlet MCP bridge & iOS .ipa",
        items: V0_2_7_ITEMS,
    },
    ReleaseNotesEntry {
        version: "0.2.6",
        date: "2026-12-09",
        headline_es: "Imágenes sin lag (★ Favoritas + 48h), puente Blender → Roblox Studio y popup de novedades",
        headline_en: "Lag-free chat images (★ Favorites + 48h), Blender → Roblox Studio QA & What's New",
        items: V0_2_6_ITEMS,
    },
    ReleaseNotesEntry {
        version: "0.2.5",
        date: "2026-12-08",
        headline_es: "Ajustes por proyecto, compactación inteligente y animaciones suaves en GPU",
        headline_en: "Per-project settings, smart compaction & GPU-isolated spinners",
        items: V0_2_5_ITEMS,
    },
];

pub fn current_release_notes() -> &'static ReleaseNotesEntry {
    RELEASE_NOTES
        .iter()
        .find(|entry| entry.version == CURRENT_VERSION)
        .unwrap_or(&RELEASE_NOTES[0])
}

pub fn last_seen_version_path_in(app_dir: &Path) -> PathBuf {
    app_dir.join("last_seen_version.txt")
}

pub fn load_last_seen_version_in(app_dir: &Path) -> Option<String> {
    std::fs::read_to_string(last_seen_version_path_in(app_dir))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn load_last_seen_version() -> Option<String> {
    load_last_seen_version_in(&app_data_dir())
}

pub fn mark_version_seen_in(app_dir: &Path, version: &str) -> Result<(), String> {
    std::fs::create_dir_all(app_dir).map_err(|e| e.to_string())?;
    let target = last_seen_version_path_in(app_dir);
    let tmp = app_dir.join(format!(".tmp-last-seen-{}.txt", std::process::id()));
    std::fs::write(&tmp, version.trim().as_bytes()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &target).or_else(|_| {
        let _ = std::fs::remove_file(&target);
        std::fs::rename(&tmp, &target)
    })
    .map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

pub fn mark_current_version_seen() {
    let _ = mark_version_seen_in(&app_data_dir(), CURRENT_VERSION);
}

pub fn should_show_whats_new_in(app_dir: &Path, current_version: &str) -> bool {
    load_last_seen_version_in(app_dir).as_deref() != Some(current_version.trim())
}

pub fn should_show_whats_new() -> bool {
    should_show_whats_new_in(&app_data_dir(), CURRENT_VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whats_new_shows_once_per_version() {
        let dir = tempfile::tempdir().unwrap();
        assert!(should_show_whats_new_in(dir.path(), "0.2.6"));
        mark_version_seen_in(dir.path(), "0.2.6").unwrap();
        assert!(!should_show_whats_new_in(dir.path(), "0.2.6"));
        assert!(should_show_whats_new_in(dir.path(), "0.2.7"));
        assert_eq!(load_last_seen_version_in(dir.path()).as_deref(), Some("0.2.6"));
    }
}
