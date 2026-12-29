// cockpit-size: immutable bilingual historical release notes for v0.2.5-v0.2.110; changelog parsing and merging live in changelog.rs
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

const V0_2_14_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Actualizador",
        badge_en: "Auto-Update",
        title_es: "Botón de actualizar y reiniciar automático siempre visible tras cada update",
        title_en: "Always-visible 1-click Update & Auto-Restart button after every update",
        detail_es: "Cockpit revisa GitHub Releases cada 10 minutos, pre-descarga en segundo plano y también detecta si la app en disco fue actualizada. En cuanto hay una versión lista aparece un botón destacado «Reiniciar y actualizar» en la barra superior, el sidebar, Ajustes y Novedades para reiniciar automáticamente sin perder tu sesión.",
        detail_en: "Cockpit checks GitHub Releases every 10 minutes, pre-stages updates silently, and detects updated binaries on disk. Whenever an update is ready, a prominent “Restart to update” button appears in the top bar, sidebar footer, Settings, and What's New to relaunch automatically while preserving your session.",
    },
    ReleaseHighlight {
        badge_es: "Novedades",
        badge_en: "What's New",
        title_es: "What's New completo con historial multi-versión y notas automáticas de release",
        title_en: "Richer What's New modal with multi-version history & automated release notes",
        detail_es: "El modal de Novedades ahora muestra todos los cambios recientes agrupados por versión, incluye vista previa de notas remotas cuando hay una actualización pendiente y el pipeline de GitHub Releases genera automáticamente el changelog detallado en cada versión.",
        detail_en: "The What's New modal now lists complete multi-version release history, previews remote changelog notes when a newer release is available, and GitHub Releases auto-generates structured release notes on every version tag.",
    },
    ReleaseHighlight {
        badge_es: "Chat",
        badge_en: "Chat UX",
        title_es: "Botón flotante ↓ para bajar al final + barra de chat inteligente al hacer scroll",
        title_en: "Floating ↓ scroll-to-bottom button + smart composer darkening on scroll-up",
        detail_es: "Al subir en una conversación larga aparece un botón circular ↓ centrado sobre el compositor para volver al final en 1 clic. La barra de chat se oscurece suavemente solo cuando hay texto o imágenes pasando por detrás, manteniendo su vidrio ligero al estar abajo.",
        detail_en: "Scrolling up in long chats reveals a centered circular ↓ button above the composer for instant return to the bottom. The floating composer smoothly deepens its tint only while content scrolls behind it, keeping its airy glass look at rest.",
    },
    ReleaseHighlight {
        badge_es: "Glass UI",
        badge_en: "Glass UI",
        title_es: "Tarjetas «Modified files» y «Thinking…» transparentes sobre vidrio esmerilado",
        title_en: "Transparent “Modified files” and “Thinking…” bars over Frosted Glass",
        detail_es: "Se eliminaron los fondos opacos de las barras de archivos modificados y pensamiento en el feed para que se integren limpiamente con el vidrio translúcido.",
        detail_en: "Removed opaque background fills from the Modified files card and live Thinking… pill so they blend seamlessly over translucent Frosted Glass surfaces.",
    },
];

const V0_2_13_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Chat",
        badge_en: "Chat UX",
        title_es: "Botón flotante para bajar al final de la conversación",
        title_en: "Floating scroll-to-bottom button above the composer",
        detail_es: "Un botón circular con flecha hacia abajo aparece al subir en el chat y vuelve al último mensaje reactivando el seguimiento automático.",
        detail_en: "A circular down-arrow button appears whenever you scroll up and jumps right back to the latest message while re-engaging tail follow.",
    },
    ReleaseHighlight {
        badge_es: "Compositor",
        badge_en: "Composer",
        title_es: "Oscurecimiento condicional del compositor solo con contenido detrás",
        title_en: "Conditional composer backdrop darkening only when content is behind it",
        detail_es: "Evita que mensajes o imágenes detrás del compositor reduzcan la legibilidad al leer historial arriba, con transición spring suave.",
        detail_en: "Prevents scrolled text or images behind the floating composer from washing out readability, using a smooth spring transition.",
    },
];

const V0_2_12_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Diseño modular",
        badge_en: "Modern UI",
        title_es: "Esquinas concéntricas 26pt/18px con suavizado squircle y pills completos",
        title_en: "26pt/18px concentric corners with squircle smoothing & pill highlights",
        detail_es: "Ventana principal, paneles flotantes, barra lateral y compositor redondeado (`26px`) unificados con radios concéntricos y resaltados `rounded_full` en todas las filas del sidebar.",
        detail_en: "Unified window corners, floating glass panels, rounded composer (`26px`), and full pill row highlighters across the entire sidebar.",
    },
    ReleaseHighlight {
        badge_es: "Animaciones",
        badge_en: "Motion",
        title_es: "Transiciones físicas con resorte en sidebars, menús, modales y New Chat",
        title_en: "Physics-spring transitions for sidebars, menus, modals & New Chat send",
        detail_es: "Animaciones suaves con resorte al abrir/cerrar paneles, menú de perfil dentro del sidebar, popovers, cambio de vistas y envío desde el compositor centrado de New Chat.",
        detail_en: "Fluid spring animations across sidebar slides, in-sidebar profile menu overlay, modals, popovers, view switches, and New Chat centered composer dock transitions.",
    },
    ReleaseHighlight {
        badge_es: "Vidrio",
        badge_en: "Frosted Glass",
        title_es: "Slider de opacidad de vidrio esmerilado, Recientes plegable y botón Skills",
        title_en: "Frosted Glass opacity slider, collapsible Recents & Skills popover",
        detail_es: "Nuevo control de opacidad de vidrio en Apariencia, sección Recientes desplegable en el sidebar, hover limpio sin ruido visual, autocompletado contextual y botón Skills junto a Edit.",
        detail_en: "New Frosted Glass opacity slider in Appearance, collapsible Recent chats section, cleaner hover states without badge clutter, contextual inline autocomplete, and user Skills popover next to Edit.",
    },
];

const V0_2_11_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Proyectos",
        badge_en: "Project Hub",
        title_es: "Project Hub estilo Claude al hacer doble clic en cualquier proyecto",
        title_en: "Claude-style Project Hub on double-clicking any sidebar project",
        detail_es: "Vista dedicada por proyecto con descripción, instrucciones personalizadas, memoria persistente, historial de chats y contexto local/cloud.",
        detail_en: "Dedicated per-project workspace hub with description, custom instructions, persistent memory, project chats, and local/cloud context.",
    },
    ReleaseHighlight {
        badge_es: "Idioma",
        badge_en: "i18n",
        title_es: "Traducción completa Español / Inglés en toda la interfaz",
        title_en: "Complete English / Spanish translation across the entire desktop UI",
        detail_es: "Todos los menús, placeholders, botones, tooltips, banners y vistas principales se adaptan al idioma elegido en Ajustes.",
        detail_en: "All menus, placeholders, labels, tooltips, banners, and main views adapt cleanly to the selected UI language.",
    },
    ReleaseHighlight {
        badge_es: "Feed limpio",
        badge_en: "Calm Feed",
        title_es: "Archivos modificados plegables y estado «Pensando…» sin ruido técnico",
        title_en: "Collapsible Modified files dropdown & quiet Thinking… status",
        detail_es: "Los logs técnicos y stderr de los motores quedan ocultos en un desplegable opcional y los diffs de archivos se colapsan ordenadamente.",
        detail_en: "CLI stderr/process logs tuck cleanly inside an optional collapsible dropdown while modified file diffs stay neatly collapsible.",
    },
];

const V0_2_10_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Asistente",
        badge_en: "Assistant",
        title_es: "Chat único persistente para tu Asistente Personal con memoria continua",
        title_en: "Single persistent Personal Assistant chat with continuous memory",
        detail_es: "Tu asistente personal mantiene una conversación continua con memoria dedicada sin crear hilos duplicados.",
        detail_en: "Your customizable personal assistant keeps one continuous conversation with dedicated memory instead of spawning duplicate threads.",
    },
    ReleaseHighlight {
        badge_es: "Organización",
        badge_en: "Workspace",
        title_es: "Reordenamiento drag-and-drop de proyectos dentro y fuera de secciones",
        title_en: "Drag-and-drop project reordering inside and outside sections",
        detail_es: "Arrastra proyectos para reordenarlos o moverlos entre secciones y mejora en la detección de raíz Cargo/tsconfig al verificar cambios.",
        detail_en: "Drag projects freely to reorder or move them across sections, plus smarter Cargo/tsconfig workspace root resolution during verification.",
    },
];

const V0_2_9_ITEMS: &[ReleaseHighlight] = &[
    ReleaseHighlight {
        badge_es: "Organización",
        badge_en: "Sections",
        title_es: "Secciones de proyectos y arrastrar/soltar chats entre proyectos",
        title_en: "Project sections & drag-and-drop chats across projects",
        detail_es: "Agrupa tus proyectos por categorías plegables y arrastra cualquier conversación directamente al proyecto correspondiente.",
        detail_en: "Group projects into collapsible sections and drag any conversation directly onto the project it belongs to.",
    },
    ReleaseHighlight {
        badge_es: "Asistente",
        badge_en: "Personal Bot",
        title_es: "Asistente personal editable (nombre y personaje) estilo DOT",
        title_en: "Editable personal assistant (custom name & persona) DOT-style",
        detail_es: "Personaliza nombre, personalidad y estilo de respuesta de tu compañero permanente directamente desde el sidebar.",
        detail_en: "Customize the name, persona, and communication style of your always-on companion right from the sidebar.",
    },
];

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
        version: "0.2.110",
        date: "2026-12-14",
        headline_es: "Rediseño total Cockpit Suite, 23 temas (+10 nuevos), emojis flat 2D, pets renovados y 5 workers paralelos",
        headline_en: "Full Cockpit Suite redesign, 23 themes (+10 hues), custom 2D flat emojis, overhauled pets & 5 parallel workers",
        items: &[
            ReleaseHighlight {
                badge_es: "Diseño", badge_en: "Design",
                title_es: "Plus Jakarta Sans, 23 temas, controles frosted glass y emojis flat 2D propios",
                title_en: "Plus Jakarta Sans, 23 themes, frosted-glass controls & custom 2D flat emojis",
                detail_es: "Tipografía Plus Jakarta Sans embebida, 10 nuevos temas con colores vivos, sliders frosted glass, catálogo propio de emojis flat 2D, alineación macOS/Windows y sincronización 1:1 en toda la Cockpit Suite.",
                detail_en: "Embedded Plus Jakarta Sans typography, 10 new rich color themes, frosted-glass sliders, custom 2D flat emoji catalog, crisp macOS/Windows alignment, and 1:1 sync across the entire Cockpit Suite.",
            },
            ReleaseHighlight {
                badge_es: "Mascotas & UI", badge_en: "Pets & UI",
                title_es: "Pets sin pixel art (3 presets), chat asistente con auras, pins bajo CURRENT y adjuntos inline",
                title_en: "Non-pixel pets (3 presets), aura assistant chat, pins under CURRENT & inline attachments",
                detail_es: "Mascotas vectoriales suaves con 3 presets alternables, memoria y tarjeta de última respuesta; chat del asistente con auras animadas; pins ordenados bajo CURRENT, To-Do list y popover de tokens.",
                detail_en: "Smooth vector pets with 3 toggleable presets, memory and last-reply card; assistant chat with animated auras; pins organized under CURRENT, To-Do list, and token breakdown popover.",
            },
            ReleaseHighlight {
                badge_es: "Motor & IA", badge_en: "Engine & AI",
                title_es: "Hasta 5 workers paralelos, LoopGuard reforzado, cancelar Modo Guía, Browser y Colab",
                title_en: "Up to 5 parallel workers, hardened LoopGuard, cancelable Guide Mode, Browser & Colab",
                detail_es: "El coordinador ahora soporta hasta 5 workers en paralelo con menor consumo de RAM/tokens, LoopGuard más preciso, botón de cancelar en Modo Guía y mejoras en navegador integrado y Colab.",
                detail_en: "Coordinator now supports up to 5 parallel workers with lower RAM/token overhead, sharper LoopGuard detection, cancelable Guide Mode, and improved built-in browser & Colab execution.",
            },
        ],
    },
    ReleaseNotesEntry {
        version: "0.2.109",
        date: "2026-12-14",
        headline_es: "Estabilidad OpenCode, Playwright/Chrome sin bloqueos, MCPs tolerantes y ajustes siempre visibles",
        headline_en: "OpenCode session recovery, crash-free Playwright/Chrome, resilient MCPs & always-visible settings",
        items: &[
            ReleaseHighlight {
                badge_es: "OpenCode", badge_en: "OpenCode",
                title_es: "Auto-recuperación en «Failed to drain Session»",
                title_en: "Automatic recovery on “Failed to drain Session”",
                detail_es: "Si OpenCode falla al drenar una sesión previa, Cockpit limpia automáticamente el ID de sesión obsoleto y reintenta una vez en sesión limpia con diagnóstico claro.",
                detail_en: "When OpenCode fails to drain a stale session, Cockpit automatically clears the old session ID and retries once cleanly on a fresh session with clear diagnostics.",
            },
            ReleaseHighlight {
                badge_es: "Navegador", badge_en: "Browser",
                title_es: "Playwright y Chrome DevTools sin bloqueos CDP ni falsos errores de auth",
                title_en: "Playwright & Chrome DevTools without stale CDP hangs or false auth tags",
                detail_es: "Playwright ya solo usa `--cdp-endpoint` cuando `/json/version` responde en vivo y cae a su perfil persistente aislado sin colgar `initializeServer`; los avisos de rutas, `file://`, elementos, puertos locales, fuentes y GitHub 403/404 dan recuperación accionable.",
                detail_en: "Playwright now attaches via `--cdp-endpoint` only when HTTP `/json/version` is actually live and falls back cleanly to its persistent profile instead of crashing on `initializeServer`; path, `file://`, stale element, local server, font timeout and GitHub 403/404 errors now surface actionable recovery.",
            },
            ReleaseHighlight {
                badge_es: "Herramientas", badge_en: "Tools & UI",
                title_es: "MCPs más claros, Stop-Gate sin bloques vacíos y ajustes rápidos visibles",
                title_en: "Clearer MCP errors, empty Stop-Gate guard & always-visible quick toggles",
                detail_es: "`fs_patch` indica el formato exacto ante `edits: [null]`, `cockpit_web_read` admite `query` como búsqueda web, `cockpit_delegate_agent` normaliza rutas Windows (`\\\\?\\`, mayúsculas y barras), Stop-Gate omite auto-reparación si la salida está vacía y todos los ajustes rápidos abren visibles por defecto.",
                detail_en: "`fs_patch` returns the exact required hunk shape on `edits: [null]`, `cockpit_web_read` supports `query` fallback web search, `cockpit_delegate_agent` normalizes Windows paths (`\\\\?\\`, casing & slashes), Stop-Gate skips empty error output, and all quick settings open visible by default.",
            },
        ],
    },
    ReleaseNotesEntry {
        version: "0.2.107",
        date: "2026-12-13",
        headline_es: "Zoom 20%–200%, 4 IAs favoritas, Grok/CLIs libres y optimización RAM/tokens",
        headline_en: "20%–200% zoom, 4 pinned favorite AIs, Grok/free CLIs & RAM/token optimization",
        items: &[
            ReleaseHighlight {
                badge_es: "IA & CLIs", badge_en: "AI & CLIs",
                title_es: "Fija hasta 4 IAs favoritas + Grok CLI y 10 CLIs libres/OSS",
                title_en: "Pin up to 4 favorite AIs + Grok CLI & 10 free/OSS CLIs",
                detail_es: "Fija tus 4 modelos favoritos con 1 clic desde el selector (Simple y Avanzado) y cámbialos al instante en el compositor. Se añaden Grok CLI, Ollama, Crush, Kilo Code, Plandex, Continue CLI, Open Interpreter, Cody, ForgeCode, Charm Mods y Droid junto a los 4 CLIs pineados.",
                detail_en: "Pin your top 4 favorite models in 1 click from Simple and Advanced pickers with instant 1-click pills in the composer. Adds Grok CLI, Ollama, Crush, Kilo Code, Plandex, Continue CLI, Open Interpreter, Cody, ForgeCode, Charm Mods, and Droid alongside 4 pinned CLIs.",
            },
            ReleaseHighlight {
                badge_es: "Accesibilidad", badge_en: "Accessibility",
                title_es: "Zoom completo 20%–200%, botón EN/ES rápido y Project Hub limpio",
                title_en: "Full 20%–200% zoom, quick EN/ES pill & clean Project Hub",
                detail_es: "El zoom escala textos, menús, popovers, botones y espacios en pasos de 20% respetando áreas seguras del SO. Se separan Memoria e Instrucciones/Reglas en Project Hub, se añade alerta compacta centrada de borrado y acceso rápido EN/ES incluso con la barra colapsada.",
                detail_en: "Zoom scales text, menus, popovers, buttons and spacing in 20% steps while protecting OS window controls. Separates Memory from Project Instructions/Rules, adds compact centered delete confirmations, and keeps 1-click EN/ES accessible even when the sidebar is collapsed.",
            },
            ReleaseHighlight {
                badge_es: "Rendimiento", badge_en: "Performance",
                title_es: "Menor RAM, menos tokens, batch paralelo y broadcast multi-sesión",
                title_en: "Lower RAM, lower token spend, parallel batch & multi-session broadcast",
                detail_es: "Cachés acotadas de lectura, blast-radius, cuotas y mascotas; sondeo adaptativo en reposo; pasos de lectura paralelos en cockpit_batch; broadcast entre sesiones activas; historial local de 3 versiones, ramas Git, Nano Banana 3 y Veo 3.1/Leonardo BYOK.",
                detail_en: "Bounded read-dedup, blast-radius, quota and pet atlas caches; adaptive idle polling; parallel read-only cockpit_batch waves; multi-session peer broadcast; 3-version local history, Git branches, Nano Banana 3, and Veo 3.1/Leonardo BYOK.",
            },
        ],
    },
    ReleaseNotesEntry {
        version: "0.2.106",
        date: "2026-12-13",
        headline_es: "Una terminal para cada chat",
        headline_en: "A terminal for each chat",
        items: &[ReleaseHighlight {
            badge_es: "Procesos", badge_en: "Processes",
            title_es: "Cambia de chat sin mezclar comandos", title_en: "Keep commands separate when switching chats",
            detail_es: "Cada chat conserva su terminal, borrador y cola de /run aunque comparta carpeta. Solo puedes ver y cancelar los trabajos y temporizadores del chat actual.",
            detail_en: "Each chat keeps its terminal, draft and /run queue even in a shared folder. View and cancel jobs and timers in the current chat only.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.105",
        date: "2026-12-13",
        headline_es: "Lectura y procesos en paralelo",
        headline_en: "Readability and parallel processes",
        items: &[ReleaseHighlight {
            badge_es: "Accesibilidad", badge_en: "Accessibility",
            title_es: "Vista previa en Apariencia", title_en: "Live preview in Appearance",
            detail_es: "Ajusta tamaño de texto, enlaces, densidad, mensajes, espacio y zoom en el escritorio.",
            detail_en: "Adjust desktop text size, links, density, messages, spacing and zoom.",
        }, ReleaseHighlight {
            badge_es: "Rendimiento", badge_en: "Performance",
            title_es: "Procesos de dos chats", title_en: "Processes from two chats",
            detail_es: "En Uso, abre Rendimiento para ejecutar dos comandos en paralelo cuando haya recursos. Se respeta el orden de cada chat.",
            detail_en: "Under Usage, open Performance to run two queued commands at once when resources allow. Each chat keeps its order.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.104",
        date: "2026-12-13",
        headline_es: "Google Colab en Cockpit",
        headline_en: "Google Colab in Cockpit",
        items: &[ReleaseHighlight {
            badge_es: "Colab", badge_en: "Colab",
            title_es: "Procesa archivos desde el chat", title_en: "Process files from chat",
            detail_es: "Escribe /colab para ampliar fotos, quitar fondos, transcribir o procesar video. Los trabajos conservan el original y cierran su propia sesión. Se corrigen los scripts de audio y 3D y la conexión del modelo de código.",
            detail_en: "Type /colab to resize photos, remove backgrounds, transcribe or process video. Jobs keep the original and close their own session. This update fixes the audio and 3D scripts and the code model connection.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.103",
        date: "2026-12-13",
        headline_es: "Recuperación de Computer Use",
        headline_en: "Computer Use recovery",
        items: &[ReleaseHighlight {
            badge_es: "Conexión", badge_en: "Connection",
            title_es: "Sesiones interrumpidas", title_en: "Interrupted sessions",
            detail_es: "Si se corta la conexión, Cockpit indica cómo recuperar la sesión y comprobar la última acción. No repite clics ni escrituras.",
            detail_en: "If the connection drops, Cockpit explains how to reconnect and check the last action. It never repeats clicks or typing.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.102",
        date: "2026-12-13",
        headline_es: "Avisos de los chats",
        headline_en: "Chat alerts",
        items: &[ReleaseHighlight {
            badge_es: "Accesibilidad", badge_en: "Accessibility",
            title_es: "Descartar un aviso con el teclado", title_en: "Dismiss an alert from the keyboard",
            detail_es: "Usa Tab para llegar a Descartar aviso. El lector anuncia el título del chat. Los avisos de finalización se muestran en el idioma elegido.",
            detail_en: "Use Tab to reach Dismiss alert. Screen readers announce the chat title. Completion notices follow your selected language.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.101",
        date: "2026-12-13",
        headline_es: "Tus CLI y conexiones",
        headline_en: "Your CLIs and connections",
        items: &[ReleaseHighlight {
            badge_es: "Terminal", badge_en: "Terminal",
            title_es: "Fija hasta cuatro CLI", title_en: "Pin up to four CLIs",
            detail_es: "Abre /cli para ver los programas instalados y alternar entre sesiones del proyecto sin cerrar la consola.",
            detail_en: "Use /cli to see installed programs and switch between project sessions while keeping your shell open.",
        }, ReleaseHighlight {
            badge_es: "MCP", badge_en: "MCP",
            title_es: "Permisos y estado de las conexiones", title_en: "Permissions and connection status",
            detail_es: "Revisa los accesos de Google y ElevenLabs. Media Studio admite voz y efectos con tu propia clave. Se conservan los permisos al guardar conexiones.",
            detail_en: "Check Google and ElevenLabs access. Media Studio supports speech and sound effects with your own key. Cockpit preserves permissions when saving connections.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.100",
        date: "2026-12-13",
        headline_es: "Protege tus borradores y retoma el trabajo",
        headline_en: "Keep your drafts and resume work",
        items: &[ReleaseHighlight {
            badge_es: "Chat", badge_en: "Chat",
            title_es: "Borradores y adjuntos por proyecto", title_en: "Drafts and attachments stay with each project",
            detail_es: "Si una carpeta se desconecta, sus chats y adjuntos se conservan. Puedes revisar el borrado con el teclado y volver al intercambio al cancelar.",
            detail_en: "When a folder goes offline, its chats and attachments stay put. Review deletions from the keyboard and return to the exchange on cancel.",
        }, ReleaseHighlight {
            badge_es: "Asistentes", badge_en: "Assistants",
            title_es: "Actividad visible y recuperación de tareas", title_en: "Visible activity and job recovery",
            detail_es: "Puedes ver la actividad de la mascota con el globo cerrado. Cockpit recupera trabajos interrumpidos al reiniciar el puente MCP.",
            detail_en: "See companion activity with the bubble closed. Cockpit recovers interrupted jobs when the MCP bridge restarts.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.99",
        date: "2026-12-12",
        headline_es: "Cómo retomar una tarea tras un error",
        headline_en: "Resume work after a tool error",
        items: &[ReleaseHighlight {
            badge_es: "Conexiones", badge_en: "Connections",
            title_es: "Indicaciones para recuperar la sesión", title_en: "Session recovery tips",
            detail_es: "Si falla Computer Use, GitHub o Roblox Studio, Cockpit indica a la IA cómo comprobar el estado antes de continuar.",
            detail_en: "When Computer Use, GitHub or Roblox Studio fails, Cockpit tells the agent how to check the current state before continuing.",
        }, ReleaseHighlight {
            badge_es: "Tareas", badge_en: "Tasks",
            title_es: "Listas independientes al delegar", title_en: "Separate checklists for delegated work",
            detail_es: "Cada agente delegado usa una lista temporal y conserva intacto el plan del chat.",
            detail_en: "Each delegated agent uses a temporary checklist and leaves the chat plan intact.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.98",
        date: "2026-12-12",
        headline_es: "El Coordinador y tus tareas en el mismo proyecto",
        headline_en: "Keep the Coordinator and your tasks in the same project",
        items: &[ReleaseHighlight {
            badge_es: "Coordinador", badge_en: "Coordinator",
            title_es: "Recupera la carpeta de este chat", title_en: "Recover this chat's folder",
            detail_es: "Si desaparece la carpeta original, Cockpit comprueba la ruta actual del mismo chat antes de delegar.",
            detail_en: "When the original folder disappears, Cockpit checks the current folder for the same chat before delegating.",
        }, ReleaseHighlight {
            badge_es: "Tareas", badge_en: "Tasks",
            title_es: "Cada conversación conserva su plan", title_en: "Each conversation keeps its plan",
            detail_es: "Cockpit guarda el plan en el proyecto y te avisa si no puede escribir el archivo.",
            detail_en: "Cockpit stores the plan in the project and tells you if it cannot write the file.",
        }, ReleaseHighlight {
            badge_es: "Progreso", badge_en: "Progress",
            title_es: "Tareas sin control de la PC", title_en: "Tasks without desktop control",
            detail_es: "Cada IA muestra su progreso en una lista con desplazamiento propio. En solo lectura el plan vive en la sesión.",
            detail_en: "Every AI shows progress in a list that scrolls independently. Read-only plans stay in the session.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.97",
        date: "2026-12-12",
        headline_es: "Mascotas de escritorio y diagnóstico de errores",
        headline_en: "Desktop pets and error reports",
        items: &[ReleaseHighlight {
            badge_es: "Mascotas", badge_en: "Pets",
            title_es: "Varias mascotas a la vez", title_en: "Multiple pets at once",
            detail_es: "Las mascotas comparten posiciones sin interrumpir otras ventanas y ajustan la animación al tamaño del grupo.",
            detail_en: "Pets share positions without interrupting other windows and adapt their animation rate to the size of the group.",
        }, ReleaseHighlight {
            badge_es: "Errores", badge_en: "Errors",
            title_es: "Bandeja privada de Cockpit", title_en: "Private Cockpit inbox",
            detail_es: "Los reportes opcionales se agrupan por app, plataforma y versión. Los moderadores acceden con GitHub desde el visor de errores.",
            detail_en: "Optional reports are grouped by app, platform and version. Moderators sign in with GitHub from the error viewer.",
        }, ReleaseHighlight {
            badge_es: "Conexiones", badge_en: "Connections",
            title_es: "GitHub y Windows", title_en: "GitHub and Windows",
            detail_es: "Consulta versiones con GitHub CLI e identifica cuándo falta el canal nativo o el identificador de una ventana.",
            detail_en: "Check releases with GitHub CLI and tell a missing native connection apart from a missing window ID.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.96",
        date: "2026-12-12",
        headline_es: "Mascotas en todas tus pantallas",
        headline_en: "Pets on all your displays",
        items: &[ReleaseHighlight {
            badge_es: "Mascotas", badge_en: "Pets",
            title_es: "De una pantalla a otra", title_en: "From screen to screen",
            detail_es: "Tus mascotas recorren los monitores conectados y vuelven a una pantalla visible si desconectas una.",
            detail_en: "Pets explore connected displays and return to a visible screen when you unplug a monitor.",
        }, ReleaseHighlight {
            badge_es: "Interfaz", badge_en: "Interface",
            title_es: "Controles sobre cristal", title_en: "Controls on glass",
            detail_es: "Los iconos neutros de las barras transparentes usan blanco y respetan el modo de alto contraste.",
            detail_en: "Neutral icons on transparent toolbars use white and respect high contrast mode.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.95",
        date: "2026-12-12",
        headline_es: "Pit y tus asistentes",
        headline_en: "Pit and your assistants",
        items: &[ReleaseHighlight {
            badge_es: "Asistentes", badge_en: "Assistants",
            title_es: "Elige quién te ayuda", title_en: "Choose who helps you",
            detail_es: "Personaliza a Pit, despliega las mascotas pixel y ancla varias juntas. Vincula asistentes a proyectos, chats o tareas y quítalos sin perder su historial.",
            detail_en: "Customize Pit, browse pixel pets and pin companions side by side. Link assistants to projects, chats or tasks and remove them without losing their history.",
        }, ReleaseHighlight {
            badge_es: "Esfuerzo", badge_en: "Effort",
            title_es: "Controla los subagentes", title_en: "Control subagents",
            detail_es: "Desactiva Coordinador para usar solo el modelo elegido en ese chat.",
            detail_en: "Turn Coordinator off to use only the model you chose for the chat.",
        }, ReleaseHighlight {
            badge_es: "Historial", badge_en: "History",
            title_es: "Elige qué borrar", title_en: "Choose what to clear",
            detail_es: "En modo desarrollador puedes seleccionar varios intercambios en la línea de tiempo. En modo simple usa Vaciar chat junto a la barra lateral. Se conservan memoria, destacados y borradores.",
            detail_en: "Select multiple exchanges on the developer timeline. In simple mode, use Clear chat beside the sidebar. Memory, stars and drafts are kept.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.94",
        date: "2026-12-12",
        headline_es: "Reglas por chat",
        headline_en: "Chat rules",
        items: &[ReleaseHighlight {
            badge_es: "Barra lateral", badge_en: "Sidebar",
            title_es: "Accesos alineados",
            title_en: "Aligned shortcuts",
            detail_es: "El botón del asistente comparte forma y resaltado con Chat nuevo y Borradores. Las animaciones respetan la opción de reducir movimiento.",
            detail_en: "The assistant uses the same shape and hover as New chat and Drafts. Animations respect reduced motion.",
        }, ReleaseHighlight {
            badge_es: "Chat", badge_en: "Chat",
            title_es: "Fija reglas para una conversación",
            title_en: "Pin rules to a conversation",
            detail_es: "Usa la chincheta junto al editor. Las reglas se guardan con el borrador y siguen activas al volver al chat.",
            detail_en: "Use the pin beside the message box. Rules stay with your draft and remain active when you return to the chat.",
        }, ReleaseHighlight {
            badge_es: "Proyecto", badge_en: "Project",
            title_es: "Instrucciones compartidas",
            title_en: "Shared instructions",
            detail_es: "Las instrucciones y reglas del proyecto se aplican a todos sus chats, incluso al retomar una conversación.",
            detail_en: "Project instructions and rules apply to every chat in the project, including conversations you resume.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.93",
        date: "2026-12-12",
        headline_es: "Barra lateral, mascotas y temas",
        headline_en: "Sidebar, pets and themes",
        items: &[ReleaseHighlight {
            badge_es: "Navegación", badge_en: "Navigation",
            title_es: "Tus accesos en dos filas",
            title_en: "Your shortcuts in two rows",
            detail_es: "Borradores está junto a Chat nuevo. Pulsa el nombre del asistente para abrir su chat o la flecha para personalizarlo.",
            detail_en: "Drafts sits beside New chat. Click your assistant’s name to chat or the arrow to customize it.",
        }, ReleaseHighlight {
            badge_es: "Mascotas", badge_en: "Pets",
            title_es: "Paseos por tus conversaciones",
            title_en: "A walk through your chats",
            detail_es: "Suelta a tu mascota sobre mensajes o sobre el editor. Los diseños personalizados tienen gestos propios para cada acción.",
            detail_en: "Drop your pet onto a message or the composer. Custom designs have distinct gestures for every action.",
        }, ReleaseHighlight {
            badge_es: "Apariencia", badge_en: "Appearance",
            title_es: "18 temas con nombres espaciales",
            title_en: "18 space themes",
            detail_es: "Explora Eclipse, Órbita, Solsticio y Alba. Conservas tus colores y tu selección actual.",
            detail_en: "Explore Eclipse, Orbit, Solstice and Dawn. Your selection and colors stay the same.",
        }, ReleaseHighlight {
            badge_es: "Windows", badge_en: "Windows",
            title_es: "Controles de ventana",
            title_en: "Window controls",
            detail_es: "Los botones de minimizar, maximizar, restaurar y cerrar tienen su propia zona de clic. Usa F11 para entrar y salir de pantalla completa.",
            detail_en: "Minimize, maximize, restore and close have their own click targets. Use F11 to enter and exit full screen.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.92",
        date: "2026-12-12",
        headline_es: "Actualizaciones y navegador",
        headline_en: "Updates and browser",
        items: &[ReleaseHighlight {
            badge_es: "Actualizaciones", badge_en: "Updates",
            title_es: "Comprueba tu versión",
            title_en: "Check your version",
            detail_es: "Novedades y Ajustes muestran el resultado de la búsqueda. El botón de reinicio sigue visible cuando hay una versión lista.",
            detail_en: "What’s New and Settings show the result of your check. The restart button stays visible when an update is ready.",
        }, ReleaseHighlight {
            badge_es: "Navegador", badge_en: "Browser",
            title_es: "Continúa en Canva",
            title_en: "Continue in Canva",
            detail_es: "Si se repite la verificación, abre Canva en tu navegador habitual. Tu pestaña de Cockpit queda abierta.",
            detail_en: "If verification repeats, open Canva in your usual browser. Your Cockpit tab stays open.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.91",
        date: "2026-12-12",
        headline_es: "Tus borradores en un solo lugar",
        headline_en: "Your drafts in one place",
        items: &[ReleaseHighlight {
            badge_es: "Chats", badge_en: "Chats",
            title_es: "Borradores con contador",
            title_en: "Drafts with a live count",
            detail_es: "Abre Borradores en la barra lateral para ver el texto sin enviar y volver al chat correspondiente.",
            detail_en: "Open Drafts in the sidebar to preview unsent messages and continue in the right conversation.",
        }, ReleaseHighlight {
            badge_es: "Proyectos", badge_en: "Projects",
            title_es: "Un borrador por proyecto",
            title_en: "A draft for each project",
            detail_es: "Al empezar un chat, cada proyecto conserva su propio texto aunque cambies de carpeta o reinicies Cockpit.",
            detail_en: "When you start a new chat, each project keeps its own text as you change folders or restart Cockpit.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.90",
        date: "2026-12-12",
        headline_es: "Más control sobre tus conversaciones",
        headline_en: "More control over your conversations",
        items: &[ReleaseHighlight {
            badge_es: "Mascotas", badge_en: "Pets",
            title_es: "Cuatro expresiones",
            title_en: "Four expressions",
            detail_es: "Elige Vuelo, Alas, Estrella u Órbita. Las gafas siguen en su sitio al mirar y parpadear. Se mantienen tu figura y tu color.",
            detail_en: "Choose Flight, Wings, North star or Orbit. The goggles stay in place as your pet looks around and blinks. Your shape and color stay the same.",
        }, ReleaseHighlight {
            badge_es: "Chat", badge_en: "Chat",
            title_es: "Línea de tiempo",
            title_en: "Timeline",
            detail_es: "Pasa el cursor sobre una marca para borrar un intercambio o vaciar la conversación. Se conservan los destacados, la memoria y los borradores.",
            detail_en: "Hover over a marker to remove one exchange or clear the conversation. Starred exchanges, memory and drafts are kept.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.89",
        date: "2026-12-12",
        headline_es: "La misma barra para tus asistentes en el móvil",
        headline_en: "One assistant row on your phone",
        items: &[ReleaseHighlight {
            badge_es: "Mascotas", badge_en: "Pets",
            title_es: "Editar y añadir desde la misma píldora",
            title_en: "Edit and add from the same pill",
            detail_es: "En iOS y Android, el lápiz y el botón para añadir quedan dentro de la fila del asistente, incluso con varios perfiles. En escritorio, el botón de cierre se resalta al navegar con el teclado.",
            detail_en: "On iOS and Android, the edit and add buttons sit inside the assistant pill, even with multiple profiles. The desktop close button highlights when you reach it by keyboard.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.88",
        date: "2026-12-12",
        headline_es: "Tu asistente en el centro de la ventana",
        headline_en: "Your assistant at the center of the window",
        items: &[ReleaseHighlight {
            badge_es: "Mascotas", badge_en: "Pets",
            title_es: "Personaliza tu asistente",
            title_en: "Customize your assistant",
            detail_es: "Elige un color, una figura o un personaje desde la izquierda. Guardar queda a la vista mientras recorres las opciones.",
            detail_en: "Pick a color, shape or character from the left. Save stays in view as you scroll through the options.",
        }, ReleaseHighlight {
            badge_es: "Interfaz", badge_en: "Interface",
            title_es: "Accesos y animaciones",
            title_en: "Shortcuts and motion",
            detail_es: "La barra lateral reúne los controles en una sola píldora. Los menús se abren con una transición más corta y la mascota elegida reacciona al seleccionarla.",
            detail_en: "The assistant controls share one pill in the sidebar. Menus open faster and the character you choose gives a little hop.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.87",
        date: "2026-12-11",
        headline_es: "Tus tareas de Cluster en Cockpit",
        headline_en: "Manage Cluster tasks in Cockpit",
        items: &[ReleaseHighlight {
            badge_es: "Cluster MCP", badge_en: "Cluster MCP",
            title_es: "Busca y actualiza tareas desde el chat",
            title_en: "Find and update tasks from chat",
            detail_es: "Activa Conectar Cockpit en Perfil > Mensajes de Cluster. Puedes buscar proyectos, cambiar entregas y recuperar tareas de la papelera desde tu conversación.",
            detail_en: "Choose Connect Cockpit in Cluster under Profile > Messages. Search projects, change due dates and restore tasks from trash in the conversation.",
        }, ReleaseHighlight {
            badge_es: "Mascotas", badge_en: "Pets",
            title_es: "Nuevas figuras y miradas",
            title_en: "New shapes and expressions",
            detail_es: "Personaliza cada asistente y observa cómo reacciona al caminar o al agitarlo.",
            detail_en: "Customize each assistant and watch it react to walking and shaking.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.86",
        date: "2026-12-11",
        headline_es: "Crea asistentes desde tu teléfono",
        headline_en: "Create assistants from your phone",
        items: &[ReleaseHighlight {
            badge_es: "Móvil",
            badge_en: "Mobile",
            title_es: "Un perfil para cada conversación",
            title_en: "A profile for each conversation",
            detail_es: "Desde un teléfono de confianza, usa + para añadir un asistente. Elige su nombre, figura y color sin cambiar el historial de los demás.",
            detail_en: "Use + on a trusted phone to add an assistant. Pick a name, character and color while keeping other conversations intact.",
        }, ReleaseHighlight {
            badge_es: "Mascotas",
            badge_en: "Pets",
            title_es: "Movimiento al cambiar de ventana",
            title_en: "Motion across windows",
            detail_es: "Las mascotas reutilizan los tiempos de cada paso. En Mac y Windows recuperan su posición sobre las ventanas normales sin interrumpir la escritura.",
            detail_en: "Pets reuse frame timings. On Mac and Windows they recover their position above regular windows without taking focus.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.85",
        date: "2026-12-11",
        headline_es: "Varios asistentes y controles más claros",
        headline_en: "Multiple assistants and clearer controls",
        items: &[ReleaseHighlight {
            badge_es: "Asistente",
            badge_en: "Assistant",
            title_es: "Perfiles",
            title_en: "Profiles",
            detail_es: "Elige un asistente o añade otro desde la barra lateral. Cada uno tiene su propio aspecto y conversación.",
            detail_en: "Choose an assistant or add another from the sidebar. Each has its own look and conversation.",
        }, ReleaseHighlight {
            badge_es: "Tareas",
            badge_en: "Tasks",
            title_es: "Deshacer",
            title_en: "Undo",
            detail_es: "Tienes 20 segundos para deshacer el último cambio de una tarea o recuperar la que acabas de eliminar.",
            detail_en: "You have 20 seconds to undo your latest task change or bring back a task you just deleted.",
        }, ReleaseHighlight {
            badge_es: "Modelo",
            badge_en: "Model",
            title_es: "Tu selección se conserva",
            title_en: "Your selection stays in place",
            detail_es: "Los chats conservan el modelo elegido aunque cambie el catálogo. Si falta, puedes elegir otro.",
            detail_en: "Chats keep your chosen model through catalog changes. If it is unavailable, you can choose a replacement.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.84",
        date: "2026-12-11",
        headline_es: "Tu mascota en el chat",
        headline_en: "Your pet in chat",
        items: &[ReleaseHighlight {
            badge_es: "Asistente",
            badge_en: "Assistant",
            title_es: "Mascotas",
            title_en: "Pets",
            detail_es: "Personaliza su aspecto y abre el navegador del asistente desde la cabecera.",
            detail_en: "Customize your companion and open the assistant browser from the chat header.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.83",
        date: "2026-12-11",
        headline_es: "Mascotas en las ventanas",
        headline_en: "Pets on windows",
        items: &[ReleaseHighlight {
            badge_es: "Asistente",
            badge_en: "Assistant",
            title_es: "Mascotas",
            title_en: "Pets",
            detail_es: "Las mascotas pueden caminar por los bordes de las ventanas compatibles.",
            detail_en: "Pets can walk along the edges of supported windows.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.82",
        date: "2026-12-11",
        headline_es: "Movimiento y controles",
        headline_en: "Motion and controls",
        items: &[ReleaseHighlight {
            badge_es: "Asistente",
            badge_en: "Assistant",
            title_es: "Mascotas",
            title_en: "Pets",
            detail_es: "Ajustamos la posición de las mascotas al cambiar de animación.",
            detail_en: "Pets stay aligned when switching animations.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.81",
        date: "2026-12-11",
        headline_es: "Gravedad y paredes",
        headline_en: "Gravity and walls",
        items: &[ReleaseHighlight {
            badge_es: "Asistente",
            badge_en: "Assistant",
            title_es: "Mascotas",
            title_en: "Pets",
            detail_es: "Las mascotas reaccionan a las paredes y al suelo.",
            detail_en: "Pets respond to walls and the floor.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.80",
        date: "2026-12-11",
        headline_es: "Mascotas de escritorio",
        headline_en: "Desktop pets",
        items: &[ReleaseHighlight {
            badge_es: "Asistente",
            badge_en: "Assistant",
            title_es: "Mascotas",
            title_en: "Pets",
            detail_es: "Puedes sacar a tu mascota del chat en el escritorio.",
            detail_en: "Let your pet out of the chat on desktop.",
        }],
    },
    ReleaseNotesEntry {
        version: "0.2.14",
        date: "2026-12-09",
        headline_es: "Botón de actualización y reinicio automático garantizado, What's New completo y UX de scroll inteligente",
        headline_en: "Always-visible Auto-Restart update button, full multi-version What's New & smart scroll UX",
        items: V0_2_14_ITEMS,
    },
    ReleaseNotesEntry {
        version: "0.2.13",
        date: "2026-12-09",
        headline_es: "Botón flotante ↓ para bajar al final del chat y compositor inteligente al subir",
        headline_en: "Floating ↓ scroll-to-bottom button & smart composer backdrop darkening on scroll-up",
        items: V0_2_13_ITEMS,
    },
    ReleaseNotesEntry {
        version: "0.2.12",
        date: "2026-12-09",
        headline_es: "Rediseño 26pt/18px, pills redondeados, animaciones spring y slider de vidrio esmerilado",
        headline_en: "26pt/18px redesign, pill highlighters, spring animations & Frosted Glass slider",
        items: V0_2_12_ITEMS,
    },
    ReleaseNotesEntry {
        version: "0.2.11",
        date: "2026-12-09",
        headline_es: "Project Hub estilo Claude, traducción completa EN/ES y feed limpio sin ruido técnico",
        headline_en: "Claude-style Project Hub, full EN/ES UI localization & calm noise-free chat feed",
        items: V0_2_11_ITEMS,
    },
    ReleaseNotesEntry {
        version: "0.2.10",
        date: "2026-12-09",
        headline_es: "Reordenamiento drag-and-drop de proyectos y chat único persistente del Asistente Personal",
        headline_en: "Drag-and-drop project reordering & single persistent Personal Assistant chat",
        items: V0_2_10_ITEMS,
    },
    ReleaseNotesEntry {
        version: "0.2.9",
        date: "2026-12-09",
        headline_es: "Secciones de proyectos, drag-and-drop de chats y Asistente Personal editable estilo DOT",
        headline_en: "Project sections, chat drag-and-drop & customizable DOT-style Personal Assistant",
        items: V0_2_9_ITEMS,
    },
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


// The embedded time covers offline launches. A successful update check can
// supply the actual publication time, including a release across midnight.
static PUBLISHED: std::sync::OnceLock<chrono::DateTime<chrono::Utc>> = std::sync::OnceLock::new();
static LIVE_CURRENT_HIGHLIGHTS: std::sync::OnceLock<Vec<super::changelog::RemoteReleaseHighlight>> =
    std::sync::OnceLock::new();

pub(super) fn record_publication(version: &str, raw: Option<&str>, body: Option<&str>) {
    if version.trim_start_matches('v') == CURRENT_VERSION {
        if let Some(date) = raw.and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()) {
            let _ = PUBLISHED.set(date.to_utc());
        }
        if let Some(notes) = body {
            let parsed = super::changelog::parse_remote_release_highlights(notes);
            if !parsed.is_empty() {
                let _ = LIVE_CURRENT_HIGHLIGHTS.set(parsed);
            }
        }
    }
}

pub fn live_current_release_highlights() -> &'static [super::changelog::RemoteReleaseHighlight] {
    LIVE_CURRENT_HIGHLIGHTS.get().map_or(&[], Vec::as_slice)
}

impl ReleaseNotesEntry {
    pub fn local_date(&self) -> String {
        if self.version == CURRENT_VERSION && let Some(utc) = PUBLISHED.get() {
            return utc.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string();
        }
        self.date.to_owned()
    }
}

// Merge embedded CHANGELOG.md with curated bilingual entries and local release dates.
fn release_history() -> &'static [ReleaseNotesEntry] {
    static NOTES: std::sync::LazyLock<Vec<ReleaseNotesEntry>> = std::sync::LazyLock::new(|| {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../package.json")
        )).unwrap_or_default();
        super::changelog::merge_release_history(RELEASE_NOTES, &manifest)
    });
    &NOTES
}

pub fn current_release_notes() -> &'static ReleaseNotesEntry {
    release_history().iter().find(|n| n.version == CURRENT_VERSION).unwrap()
}

pub fn recent_release_notes(limit: usize) -> Vec<&'static ReleaseNotesEntry> {
    release_history()
        .iter()
        .filter(|entry| super::is_newer_semver(entry.version, CURRENT_VERSION))
        .take(limit)
        .collect()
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

    #[test]
    fn release_notes_are_descending_and_recent_history_excludes_current() {
        for pair in RELEASE_NOTES.windows(2) {
            assert!(
                super::super::is_newer_semver(pair[1].version, pair[0].version),
                "expected {} > {}",
                pair[0].version,
                pair[1].version
            );
        }
        let cur = current_release_notes();
        let history = recent_release_notes(4);
        assert_eq!(history.len(), 4);
        assert_eq!(cur.version, CURRENT_VERSION);
        assert!(!cur.items.is_empty(), "current release {CURRENT_VERSION} must have release notes");
        assert!(history.iter().all(|entry| !entry.items.is_empty()));
        for pair in history.windows(2) {
            assert!(super::super::is_newer_semver(pair[1].version, pair[0].version));
        }
        assert!(history.iter().all(|entry| super::super::is_newer_semver(entry.version, cur.version)));
        let previous = release_history().iter().find(|n| n.version == "0.2.84").unwrap();
        assert_eq!(previous.date, "2026-12-11");
    }
}
