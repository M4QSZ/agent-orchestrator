//! Sistema unificado de íconos "Cockpit Soft Duotone" (squircle redondeado con lavado suave
//! `fill-opacity="0.15"` en estado inactivo y silueta sólida con recorte negativo en estado activo).
//!
//! Todos los SVGs usan `currentColor` sobre `viewBox="0 0 24 24"` para heredar y adaptarse
//! dinámicamente a los 23 temas de Cockpit, modo Claro/Oscuro, Vidrio esmerilado, Monocromo y Alto Contraste
//! en macOS, Windows, Linux, Android, iOS y Cockpit Tasks.
// cockpit-size: single static SVG registry table keeps asset lookup zero-allocation and cohesive.

use gpui::{Hsla, rgb_to_hsla};

use crate::theme::ActivePalette;

/// Rol semántico de ícono para resolver colores 100% reactivos al tema activo (`ActivePalette`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum IconRole {
    /// Neutro de interfaz (se integra al texto/tinta del tema).
    Neutral,
    /// Carpetas y proyectos (inactivo: tinta suave; expandido: tinta activa; actual: acento del tema).
    Folder,
    /// Tareas / To-Do (inactivo: tinta suave; con pendientes o activo: tono `ok` del tema).
    Todo,
    /// Favoritos / Estrellas (inactivo: tinta suave; destacado/activo: tono `warn` del tema).
    Star,
    /// Bandeja / Archivados (inactivo: tinta suave; abierto/activo: tono `sel` del tema).
    Inbox,
    /// Papelera / Eliminar (inactivo: tinta suave; abierto/alerta: tono `err` del tema).
    Trash,
}

/// Neutral glyphs are white on dark translucent chrome and keep theme ink on light glass.
pub(crate) fn glass_icon(pal: &ActivePalette, fallback: Hsla) -> Hsla {
    if pal.glass && !pal.high_contrast && pal.is_dark {
        gpui::hsla(0., 0., 1., 1.)
    } else {
        fallback
    }
}

/// Resuelve el color de un ícono desde la paleta del tema activo (`ActivePalette`), garantizando
/// armonía en los 18 presets, modo Claro/Oscuro, Monocromo y Alto Contraste (WCAG AAA).
pub(crate) fn theme_icon_color(
    pal: &ActivePalette,
    role: IconRole,
    active: bool,
    fg: Hsla,
    muted: Hsla,
) -> Hsla {
    if pal.glass && !pal.high_contrast && (!active || role == IconRole::Neutral || pal.monochrome) {
        return glass_icon(pal, fg);
    }
    if !active {
        return Hsla {
            alpha: if pal.high_contrast { 0.92 } else { 0.80 },
            ..muted
        };
    }
    if pal.monochrome {
        return Hsla {
            alpha: if pal.high_contrast { 1.0 } else { 0.94 },
            ..fg
        };
    }
    match role {
        IconRole::Neutral => Hsla {
            alpha: 0.94,
            ..fg
        },
        IconRole::Folder => rgb_to_hsla(pal.primary),
        IconRole::Todo => rgb_to_hsla(pal.ok),
        IconRole::Star => rgb_to_hsla(pal.warn),
        IconRole::Inbox => rgb_to_hsla(pal.sel),
        IconRole::Trash => rgb_to_hsla(pal.err),
    }
}

// ── 5 íconos insignia (inactivo duotone + activo sólido con recorte negativo) ─────────────────

/// Calendario / To-Do (inactivo: squircle duotone con pestañas superiores y check limpio).
pub(crate) const TODO_CHECK_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="4.75" width="17" height="16" rx="4.8" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M8.5 2.8v2.2M15.5 2.8v2.2" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/><path d="M8.6 13.1 10.95 15.45 15.65 10.45" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// Calendario / To-Do (activo: squircle sólido con check en espacio negativo).
pub(crate) const TODO_CHECK_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8.5 2.65v2.35M15.5 2.65v2.35" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><path fill-rule="evenodd" clip-rule="evenodd" d="M8.3 4.25h7.4A5.05 5.05 0 0 1 20.75 9.3v6.65A5.05 5.05 0 0 1 15.7 21h-7.4a5.05 5.05 0 0 1-5.05-5.05V9.3A5.05 5.05 0 0 1 8.3 4.25Zm8.02 6.8a1.1 1.1 0 0 0-1.58-1.53l-3.85 3.96-1.52-1.52a1.1 1.1 0 1 0-1.56 1.56l2.32 2.32a1.1 1.1 0 0 0 1.57-.01l4.62-4.78Z" fill="currentColor"/></svg>"##;

/// Estrella (inactivo: puntas redondeadas + lavado duotone suave).
pub(crate) const STAR_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M10.72 3.74c.53-1.08 2.03-1.08 2.56 0l1.94 3.93c.21.43.62.73 1.09.8l4.33.63c1.19.17 1.66 1.63.8 2.47l-3.13 3.06c-.34.33-.5.81-.42 1.28l.74 4.31c.2 1.18-1.04 2.08-2.1 1.52l-3.87-2.04a1.44 1.44 0 0 0-1.32 0l-3.87 2.04c-1.06.56-2.3-.34-2.1-1.52l.74-4.31a1.44 1.44 0 0 0-.42-1.28L2.56 11.57c-.86-.84-.39-2.3.8-2.47l4.33-.63c.47-.07.88-.37 1.09-.8l1.94-3.93Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;

/// Estrella (activo: silueta sólida con puntas suaves redondeadas).
pub(crate) const STAR_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M10.72 3.74c.53-1.08 2.03-1.08 2.56 0l1.94 3.93c.21.43.62.73 1.09.8l4.33.63c1.19.17 1.66 1.63.8 2.47l-3.13 3.06c-.34.33-.5.81-.42 1.28l.74 4.31c.2 1.18-1.04 2.08-2.1 1.52l-3.87-2.04a1.44 1.44 0 0 0-1.32 0l-3.87 2.04c-1.06.56-2.3-.34-2.1-1.52l.74-4.31a1.44 1.44 0 0 0-.42-1.28L2.56 11.57c-.86-.84-.39-2.3.8-2.47l4.33-.63c.47-.07.88-.37 1.09-.8l1.94-3.93Z" fill="currentColor" stroke="currentColor" stroke-width="1.15" stroke-linejoin="round"/></svg>"##;

/// Bandeja / Archivados (inactivo: squircle con muesca curva central y bandeja inferior duotone).
pub(crate) const INBOX_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M3.5 13h3.9c.62 0 1.18.34 1.47.88l.53 1a2.92 2.92 0 0 0 5.2 0l.53-1c.29-.54.85-.88 1.47-.88h3.9v2.4a5 5 0 0 1-5 5H8.5a5 5 0 0 1-5-5V13Z" fill="currentColor" fill-opacity="0.16"/><rect x="3.5" y="3.5" width="17" height="17" rx="5" stroke="currentColor" stroke-width="1.95"/><path d="M3.7 13h3.7c.62 0 1.18.34 1.47.88l.53 1a2.92 2.92 0 0 0 5.2 0l.53-1c.29-.54.85-.88 1.47-.88h3.7" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// Bandeja / Archivados (activo: mitad superior limpia + bandeja inferior sólida con muesca).
pub(crate) const INBOX_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M3.5 12.6h3.9c.62 0 1.18.34 1.47.88l.53 1a2.92 2.92 0 0 0 5.2 0l.53-1c.29-.54.85-.88 1.47-.88h3.9v2.8a5 5 0 0 1-5 5H8.5a5 5 0 0 1-5-5v-2.8Z" fill="currentColor"/><rect x="3.5" y="3.5" width="17" height="17" rx="5" stroke="currentColor" stroke-width="1.95"/></svg>"##;

/// Restaurar de archivo (bandeja squircle con flecha superior redondeada).
pub(crate) const INBOX_RESTORE_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="5" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M12 15.8V9.2M9.2 11.9 12 9.1l2.8 2.8" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// Papelera (inactivo: tapa redondeada + vaso cónico squircle duotone con ranuras limpias).
pub(crate) const TRASH_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.2 6.8h15.6M9.2 6.8V5.1a1.9 1.9 0 0 1 1.9-1.9h1.8a1.9 1.9 0 0 1 1.9 1.9v1.7" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/><path d="M5.7 6.8 6.8 17.7a3.2 3.2 0 0 0 3.18 2.85h4.04a3.2 3.2 0 0 0 3.18-2.85L18.3 6.8H5.7Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M10.1 11.1v5.1M13.9 11.1v5.1" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/></svg>"##;

/// Papelera (activo: tapa limpia + vaso cónico sólido con ranuras en espacio negativo).
pub(crate) const TRASH_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.2 6.5h15.6M9.2 6.5V4.95a1.85 1.85 0 0 1 1.85-1.85h1.9a1.85 1.85 0 0 1 1.85 1.85V6.5" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/><path fill-rule="evenodd" clip-rule="evenodd" d="M5.55 7.4h12.9l-1.08 10.45a3.35 3.35 0 0 1-3.33 3H9.96a3.35 3.35 0 0 1-3.33-3L5.55 7.4Zm4.55 3.2a.95.95 0 0 0-.95.95v4.85a.95.95 0 1 0 1.9 0v-4.85a.95.95 0 0 0-.95-.95Zm3.8 0a.95.95 0 0 0-.95.95v4.85a.95.95 0 1 0 1.9 0v-4.85a.95.95 0 0 0-.95-.95Z" fill="currentColor"/></svg>"##;

/// Carpeta (inactivo: silueta squircle de carpeta real con pestaña superior izquierda + lavado duotone).
pub(crate) const FOLDER_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M3 7.5a3.5 3.5 0 0 1 3.5-3.5h2.9c.92 0 1.77.46 2.27 1.24l.66 1.02c.27.43.75.69 1.26.69H17.5A3.5 3.5 0 0 1 21 10.45v6.05A3.5 3.5 0 0 1 17.5 20h-11A3.5 3.5 0 0 1 3 16.5v-9Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;

/// Carpeta (activo / abierta: carpeta squircle sólida con línea de solapa en espacio negativo).
pub(crate) const FOLDER_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path fill-rule="evenodd" clip-rule="evenodd" d="M6.5 3.6h2.95c1.1 0 2.1.55 2.7 1.46l.56.88c.18.28.5.46.84.46h3.95A3.9 3.9 0 0 1 21.4 10.3v6.2a3.9 3.9 0 0 1-3.9 3.9h-11a3.9 3.9 0 0 1-3.9-3.9v-9A3.9 3.9 0 0 1 6.5 3.6Zm-.7 6.05a.95.95 0 0 0 0 1.9h12.4a.95.95 0 1 0 0-1.9H5.8Z" fill="currentColor"/></svg>"##;

// ── Paneles, voz y utilidades custom de Cockpit ───────────────────────────────────────────────

pub(crate) const PANEL_LEFT_OPEN_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8.1 3.5h1.2v17H8.1a4.6 4.6 0 0 1-4.6-4.6V8.1a4.6 4.6 0 0 1 4.6-4.6Z" fill="currentColor" fill-opacity="0.34"/><rect x="3.5" y="3.5" width="17" height="17" rx="4.8" stroke="currentColor" stroke-width="1.95"/><path d="M9.3 3.8v16.4" stroke="currentColor" stroke-width="1.95"/></svg>"##;

pub(crate) const PANEL_LEFT_CLOSED_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="4.8" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95"/><path d="M9.3 3.8v16.4" stroke="currentColor" stroke-width="1.95"/></svg>"##;

pub(crate) const PANEL_RIGHT_OPEN_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M14.7 3.5h1.2a4.6 4.6 0 0 1 4.6 4.6v7.8a4.6 4.6 0 0 1-4.6 4.6h-1.2v-17Z" fill="currentColor" fill-opacity="0.34"/><rect x="3.5" y="3.5" width="17" height="17" rx="4.8" stroke="currentColor" stroke-width="1.95"/><path d="M14.7 3.8v16.4" stroke="currentColor" stroke-width="1.95"/></svg>"##;

pub(crate) const PANEL_RIGHT_CLOSED_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="4.8" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95"/><path d="M14.7 3.8v16.4" stroke="currentColor" stroke-width="1.95"/></svg>"##;

pub(crate) const PANEL_BOTTOM_OPEN_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M3.5 14.7h17v1.2a4.6 4.6 0 0 1-4.6 4.6H8.1a4.6 4.6 0 0 1-4.6-4.6v-1.2Z" fill="currentColor" fill-opacity="0.34"/><rect x="3.5" y="3.5" width="17" height="17" rx="4.8" stroke="currentColor" stroke-width="1.95"/><path d="M3.8 14.7h16.4" stroke="currentColor" stroke-width="1.95"/></svg>"##;

pub(crate) const PANEL_BOTTOM_CLOSED_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="4.8" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95"/><path d="M3.8 14.7h16.4" stroke="currentColor" stroke-width="1.95"/></svg>"##;

pub(crate) const LIVE_VOICE_WAVE_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4 9.5v5M8 6v12M12 3.5v17M16 6.8v10.4M20 9.8v4.4" stroke="currentColor" stroke-width="2.25" stroke-linecap="round"/></svg>"##;

pub(crate) const COMPASS_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="m15.6 8.4-1.95 4.8a1.2 1.2 0 0 1-.45.45L8.4 15.6l1.95-4.8a1.2 1.2 0 0 1 .45-.45L15.6 8.4Z" fill="currentColor" fill-opacity="0.28" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/></svg>"##;

pub(crate) const SPEAKER_ON_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M11 5.4 6.8 8.7H4.4a1.9 1.9 0 0 0-1.9 1.9v2.8a1.9 1.9 0 0 0 1.9 1.9h2.4L11 18.6a1.1 1.1 0 0 0 1.8-.86V6.26A1.1 1.1 0 0 0 11 5.4Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M16.2 8.7a4.6 4.6 0 0 1 0 6.6M18.9 6.2a8.1 8.1 0 0 1 0 11.6" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;

pub(crate) const SPEAKER_OFF_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M11 5.4 6.8 8.7H4.4a1.9 1.9 0 0 0-1.9 1.9v2.8a1.9 1.9 0 0 0 1.9 1.9h2.4L11 18.6a1.1 1.1 0 0 0 1.8-.86V6.26A1.1 1.1 0 0 0 11 5.4Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="m16.2 9.2 5.2 5.6M21.4 9.2l-5.2 5.6" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;

// ── Íconos Soft Duotone dedicados para Espacios (General, Trabajo, Estudio, Código, etc.) ────

pub(crate) const SPACE_GENERAL_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="7.2" height="7.2" rx="2.4" fill="currentColor" fill-opacity="0.24" stroke="currentColor" stroke-width="1.9"/><rect x="13.3" y="3.5" width="7.2" height="7.2" rx="2.4" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.9"/><rect x="3.5" y="13.3" width="7.2" height="7.2" rx="2.4" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.9"/><rect x="13.3" y="13.3" width="7.2" height="7.2" rx="2.4" fill="currentColor" fill-opacity="0.24" stroke="currentColor" stroke-width="1.9"/></svg>"##;

pub(crate) const SPACE_WORK_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.2" y="7.4" width="17.6" height="12.6" rx="3.8" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><path d="M8.6 7.4V5.6a2.1 2.1 0 0 1 2.1-2.1h2.6a2.1 2.1 0 0 1 2.1 2.1v1.8M3.6 12.6h16.8" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/><path d="M10.8 12.6h2.4" stroke="currentColor" stroke-width="2.6" stroke-linecap="round"/></svg>"##;

pub(crate) const SPACE_STUDY_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 4.5 2.8 9.2 12 13.9l9.2-4.7L12 4.5Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"/><path d="M6.4 11.4v4.6c0 1.4 2.5 2.8 5.6 2.8s5.6-1.4 5.6-2.8v-4.6" fill="currentColor" fill-opacity="0.12" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/><path d="M21 9.6v5.2" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/></svg>"##;

pub(crate) const SPACE_CODE_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.2" y="4.2" width="17.6" height="15.6" rx="4.2" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="m9.4 9.5-2.6 2.5 2.6 2.5M14.6 9.5l2.6 2.5-2.6 2.5M12.8 8.8l-1.6 6.4" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

pub(crate) const SPACE_PERSONAL_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.2 10.6 12 4.2l7.8 6.4v7.6a2.3 2.3 0 0 1-2.3 2.3H6.5a2.3 2.3 0 0 1-2.3-2.3v-7.6Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M9.6 20.5v-5.2a1.8 1.8 0 0 1 1.8-1.8h1.2a1.8 1.8 0 0 1 1.8 1.8v5.2" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/></svg>"##;

pub(crate) const SPACE_CREATIVE_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.4a8.6 8.6 0 0 0-8.6 8.6c0 4.8 3.8 8.6 8.6 8.6 1.5 0 2.5-.95 2.5-2.1 0-.55-.2-1.05-.55-1.45-.32-.36-.5-.8-.5-1.3 0-1.05.85-1.9 1.9-1.9h1.65a3.6 3.6 0 0 0 3.6-3.6C20.6 6.3 16.7 3.4 12 3.4Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"/><circle cx="8" cy="11.2" r="1.25" fill="currentColor"/><circle cx="10.8" cy="7.9" r="1.25" fill="currentColor"/><circle cx="15.2" cy="8.4" r="1.25" fill="currentColor"/></svg>"##;

pub(crate) const SPACE_RESEARCH_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M9.4 4h5.2M10 4v4.8L5.3 16.9A2.6 2.6 0 0 0 7.5 20.6h9a2.6 2.6 0 0 0 2.2-3.7L14 8.8V4" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/><path d="M7.6 14.4h8.8" stroke="currentColor" stroke-width="1.85" stroke-linecap="round"/></svg>"##;

pub(crate) const SPACE_FINANCE_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.4" y="6.2" width="17.2" height="12.8" rx="3.8" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><path d="M15.4 12.6h5.2M6.8 6.2l8.2-2.2a1.7 1.7 0 0 1 2.1 1.65v.55" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/><circle cx="15.4" cy="12.6" r="1.35" fill="currentColor"/></svg>"##;

pub(crate) const SPACE_GAMES_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M6.8 7.5h10.4a4.4 4.4 0 0 1 4.3 3.7l.6 4.1a2.8 2.8 0 0 1-4.6 2.5l-2.3-1.9H8.8l-2.3 1.9a2.8 2.8 0 0 1-4.6-2.5l.6-4.1a4.4 4.4 0 0 1 4.3-3.7Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"/><path d="M7.4 11.7h3.2M9 10.1v3.2" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/><circle cx="15.2" cy="11.2" r="1.1" fill="currentColor"/><circle cx="17.3" cy="12.9" r="1.1" fill="currentColor"/></svg>"##;

pub(crate) const SPACE_MUSIC_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M9.6 17.6V6.4l9.6-2v11.2" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/><path d="M9.6 10.2l9.6-2" stroke="currentColor" stroke-width="1.85" stroke-linecap="round"/><circle cx="7.2" cy="17.6" r="2.6" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-width="1.9"/><circle cx="16.8" cy="15.6" r="2.6" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-width="1.9"/></svg>"##;

pub(crate) const SPACE_NOTES_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 6.8A4.2 4.2 0 0 0 7.8 4H4.4A1.4 1.4 0 0 0 3 5.4v11.8a1.4 1.4 0 0 0 1.4 1.4h4a3.6 3.6 0 0 1 3.6 2.2 3.6 3.6 0 0 1 3.6-2.2h4a1.4 1.4 0 0 0 1.4-1.4V5.4A1.4 1.4 0 0 0 19.6 4h-3.4A4.2 4.2 0 0 0 12 6.8Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M12 6.8v14" stroke="currentColor" stroke-width="1.9"/></svg>"##;

pub(crate) const SPACE_ROCKET_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M14.6 9.4 9.4 14.6m9.8-10c-.4 4.8-2.6 8.4-6.2 11.4l-2.4.8-2.6-2.6.8-2.4c3-3.6 6.6-5.8 11.4-6.2Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/><path d="M8.4 13.8 5.2 14.4l-1.4 2.4 3.4-.2M10.2 15.6l-.6 3.2-2.4 1.4.2-3.4" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/><circle cx="14.7" cy="9.3" r="1.35" fill="currentColor"/></svg>"##;

// ── Catálogo completo `icons/*.svg` (gpui_kit + Cockpit) en estilo Cockpit Soft Duotone ───────

const ICON_ARROW_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 5v13.5M6.5 13.5 12 19l5.5-5.5" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_ARROW_LEFT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M19 12H5.5M10.5 6.5 5 12l5.5 5.5" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_ARROW_RIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M5 12h13.5M13.5 6.5 19 12l-5.5 5.5" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_ARROW_UP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 19V5.5M6.5 10.5 12 5l5.5 5.5" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_ARROW_UP_RIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M7.5 16.5 16.5 7.5M8.5 7.5h8v8" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_BAN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="1.95"/><path d="m6 6 12 12" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;
const ICON_BELL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M6.2 10.4a5.8 5.8 0 0 1 11.6 0c0 3.7 1.35 5.1 1.85 5.85.36.55-.04 1.25-.7 1.25H5.05c-.66 0-1.06-.7-.7-1.25.5-.75 1.85-2.15 1.85-5.85Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M9.6 20.1a2.7 2.7 0 0 0 4.8 0" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;
const ICON_BOOK_OPEN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 6.8A4.2 4.2 0 0 0 7.8 4H4.4A1.4 1.4 0 0 0 3 5.4v11.8a1.4 1.4 0 0 0 1.4 1.4h4a3.6 3.6 0 0 1 3.6 2.2 3.6 3.6 0 0 1 3.6-2.2h4a1.4 1.4 0 0 0 1.4-1.4V5.4A1.4 1.4 0 0 0 19.6 4h-3.4A4.2 4.2 0 0 0 12 6.8Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M12 6.8v14" stroke="currentColor" stroke-width="1.9"/></svg>"##;
const ICON_BOT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.5v3.2" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/><rect x="3.5" y="6.8" width="17" height="13.2" rx="5" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><circle cx="9.2" cy="13.2" r="1.4" fill="currentColor"/><circle cx="14.8" cy="13.2" r="1.4" fill="currentColor"/></svg>"##;
const ICON_BUG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="6.5" y="7.2" width="11" height="13.2" rx="5.5" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M9 7.2V6a3 3 0 0 1 6 0v1.2M6.5 11.5h11M3.2 12.8h3.3M17.5 12.8h3.3M4 8.5l2.7 1.5M20 8.5l-2.7 1.5M4.2 17.5l2.6-1.4M19.8 17.5l-2.6-1.4" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CALENDAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="4.75" width="17" height="16" rx="4.8" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M8.5 2.8v2.2M15.5 2.8v2.2M3.8 10h16.4" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/><circle cx="9" cy="14.6" r="1.25" fill="currentColor"/><circle cx="15" cy="14.6" r="1.25" fill="currentColor"/></svg>"##;
const ICON_CHECK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m5 12.6 4.7 4.7L19 7.5" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CHEVRON_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m6.5 9.2 5.5 5.6 5.5-5.6" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CHEVRON_LEFT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m14.8 6.5-5.6 5.5 5.6 5.5" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CHEVRON_RIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m9.2 6.5 5.6 5.5-5.6 5.5" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CHEVRON_UP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m6.5 14.8 5.5-5.6 5.5 5.6" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CHEVRONS_UP_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m8 9 4-4 4 4M8 15l4 4 4-4" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CIRCLE_ALERT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M12 8v4.3" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/><circle cx="12" cy="15.8" r="1.15" fill="currentColor"/></svg>"##;
const ICON_CIRCLE_CHECK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="m8.6 12.3 2.3 2.3 4.6-4.7" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CIRCLE_DOLLAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M12 7.2v9.6M14.6 9.6c0-1.15-1.16-2-2.6-2s-2.6.85-2.6 2c0 1.2 1.1 1.7 2.6 2.1 1.5.4 2.6.95 2.6 2.2 0 1.2-1.16 2.1-2.6 2.1s-2.6-.9-2.6-2.1" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/></svg>"##;
const ICON_CIRCLE_USER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="1.95"/><circle cx="12" cy="9.7" r="2.6" fill="currentColor" fill-opacity="0.2" stroke="currentColor" stroke-width="1.85"/><path d="M7.2 18.4c.85-2.1 2.65-3.2 4.8-3.2s3.95 1.1 4.8 3.2" stroke="currentColor" stroke-width="1.85" stroke-linecap="round"/></svg>"##;
const ICON_CIRCLE_X: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="m9.2 9.2 5.6 5.6M14.8 9.2l-5.6 5.6" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;
const ICON_CLOCK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M12 7.5v4.7l3.2 2" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CLOSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m6.5 6.5 11 11M17.5 6.5l-11 11" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>"##;
const ICON_COPY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="8.2" y="8.2" width="12.3" height="12.3" rx="3.6" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M5.4 15.6H5.2A2.7 2.7 0 0 1 2.5 12.9V6.2a3.7 3.7 0 0 1 3.7-3.7h6.7a2.7 2.7 0 0 1 2.7 2.7v.2" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_CPU: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="5.5" y="5.5" width="13" height="13" rx="3.8" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><rect x="9.5" y="9.5" width="5" height="5" rx="1.5" fill="currentColor" fill-opacity="0.28" stroke="currentColor" stroke-width="1.8"/><path d="M9.5 2.5v3M14.5 2.5v3M9.5 18.5v3M14.5 18.5v3M2.5 9.5h3M2.5 14.5h3M18.5 9.5h3M18.5 14.5h3" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_DATABASE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.5 6.8v10.4c0 1.85 3.36 3.3 7.5 3.3s7.5-1.45 7.5-3.3V6.8" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/><ellipse cx="12" cy="6.8" rx="7.5" ry="3.2" fill="currentColor" fill-opacity="0.12" stroke="currentColor" stroke-width="1.95"/><path d="M4.5 12c0 1.8 3.36 3.2 7.5 3.2s7.5-1.4 7.5-3.2" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_DOWNLOAD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4 15.2v1.6a3.7 3.7 0 0 0 3.7 3.7h8.6a3.7 3.7 0 0 0 3.7-3.7v-1.6" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/><path d="M12 4v11.2M7.8 11.4 12 15.6l4.2-4.2" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_ELLIPSIS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="5.5" cy="12" r="1.65" fill="currentColor"/><circle cx="12" cy="12" r="1.65" fill="currentColor"/><circle cx="18.5" cy="12" r="1.65" fill="currentColor"/></svg>"##;
const ICON_ELLIPSIS_VERTICAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="5.5" r="1.65" fill="currentColor"/><circle cx="12" cy="12" r="1.65" fill="currentColor"/><circle cx="12" cy="18.5" r="1.65" fill="currentColor"/></svg>"##;
const ICON_EXTERNAL_LINK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M14.5 4h4.5a1 1 0 0 1 1 1v4.5M11 13l8.6-8.6" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/><path d="M18.5 13.5v2.7a4.3 4.3 0 0 1-4.3 4.3H8.3A4.3 4.3 0 0 1 4 16.2V10.3A4.3 4.3 0 0 1 8.3 6H11" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_EYE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M2.6 12c1.8-4.1 5.2-6.5 9.4-6.5s7.6 2.4 9.4 6.5c-1.8 4.1-5.2 6.5-9.4 6.5s-7.6-2.4-9.4-6.5Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><circle cx="12" cy="12" r="2.8" fill="currentColor" fill-opacity="0.28" stroke="currentColor" stroke-width="1.95"/></svg>"##;
const ICON_EYE_OFF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M9.9 5.8A9.8 9.8 0 0 1 12 5.5c4.2 0 7.6 2.4 9.4 6.5a11.3 11.3 0 0 1-2.8 3.9M6.2 7.4A11.3 11.3 0 0 0 2.6 12c1.8 4.1 5.2 6.5 9.4 6.5 1.55 0 3-.35 4.3-1M3.8 3.8l16.4 16.4" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_FILE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M13.5 3.2H8.4A3.9 3.9 0 0 0 4.5 7.1v9.8a3.9 3.9 0 0 0 3.9 3.9h7.2a3.9 3.9 0 0 0 3.9-3.9V9.2l-6-6Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M13.5 3.5v4.3a1.5 1.5 0 0 0 1.5 1.5h4.3" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_FILE_TEXT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="4.5" y="3" width="15" height="18" rx="4.4" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M8.5 9h7M8.5 13h7M8.5 16.8h4.2" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_FLAME: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12.3 3.2c.3 3.2-2.2 4.8-2.2 7.2 0 1.15.85 2 1.9 2 1.3 0 2.15-1.15 2.4-2.5 2.4 1.65 4.1 4.15 4.1 6.7a6.5 6.5 0 0 1-13 0c0-3.9 2.75-7.6 6.8-13.4Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;
const ICON_FOLDER_PLUS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M3 7.5a3.5 3.5 0 0 1 3.5-3.5h2.9c.92 0 1.77.46 2.27 1.24l.66 1.02c.27.43.75.69 1.26.69H17.5A3.5 3.5 0 0 1 21 10.45v6.05A3.5 3.5 0 0 1 17.5 20h-11A3.5 3.5 0 0 1 3 16.5v-9Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M12 10.8v5M9.5 13.3h5" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>"##;
const ICON_GIT_COMPARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="6.5" cy="6.5" r="2.8" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.95"/><circle cx="17.5" cy="17.5" r="2.8" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.95"/><path d="M12.5 6.5h2.2a2.8 2.8 0 0 1 2.8 2.8v5.4M11.5 17.5H9.3a2.8 2.8 0 0 1-2.8-2.8V9.3" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_GLOBE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><ellipse cx="12" cy="12" rx="4" ry="8.75" stroke="currentColor" stroke-width="1.8"/><path d="M3.6 12h16.8" stroke="currentColor" stroke-width="1.8"/></svg>"##;
const ICON_HARD_DRIVE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="12.5" width="17" height="7.5" rx="3.2" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M4.2 13.8 6.4 6.2A2.6 2.6 0 0 1 8.9 4.3h6.2a2.6 2.6 0 0 1 2.5 1.9l2.2 7.6" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><circle cx="16.5" cy="16.25" r="1.1" fill="currentColor"/></svg>"##;
const ICON_HASH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.5 9h15M4.5 15h15M10 3.5 8 20.5M16 3.5l-2 17" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_HEADPHONES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4 13.5V12a8 8 0 0 1 16 0v1.5" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/><rect x="3.2" y="12.5" width="4.5" height="7" rx="2.2" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.95"/><rect x="16.3" y="12.5" width="4.5" height="7" rx="2.2" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.95"/></svg>"##;
const ICON_HEART: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 20.2s-7.8-4.7-8.6-9.8A5.1 5.1 0 0 1 12 6.8a5.1 5.1 0 0 1 8.6 3.6c-.8 5.1-8.6 9.8-8.6 9.8Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;
const ICON_HEART_OFF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 20.2s-7.8-4.7-8.6-9.8a5.1 5.1 0 0 1 1.7-4.1M12 6.8a5.1 5.1 0 0 1 8.6 3.6c-.45 2.75-2.6 5.25-4.7 7M3.8 3.8l16.4 16.4" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_IMAGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="4.8" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><circle cx="9.2" cy="9.2" r="1.6" fill="currentColor"/><path d="m4.8 18.2 4.8-4.9a1.8 1.8 0 0 1 2.55 0l1.9 1.9 1.6-1.6a1.7 1.7 0 0 1 2.4 0l2.15 2.2" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_INFO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M12 11.4v4.8" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/><circle cx="12" cy="8.2" r="1.15" fill="currentColor"/></svg>"##;
const ICON_LAYOUT_DASHBOARD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="7.2" height="9" rx="2.6" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><rect x="13.3" y="3.5" width="7.2" height="5.5" rx="2.3" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><rect x="13.3" y="11.5" width="7.2" height="9" rx="2.6" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><rect x="3.5" y="15" width="7.2" height="5.5" rx="2.3" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/></svg>"##;
const ICON_LIST: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="4.8" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95"/><path d="M9.5 8.8h6.7M9.5 12h6.7M9.5 15.2h6.7" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/><circle cx="7" cy="8.8" r="1" fill="currentColor"/><circle cx="7" cy="12" r="1" fill="currentColor"/><circle cx="7" cy="15.2" r="1" fill="currentColor"/></svg>"##;
const ICON_LOADER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.5A8.5 8.5 0 1 1 4.2 15.4" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_LOCK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8 10.5V7.8a4 4 0 0 1 8 0v2.7" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/><rect x="4.5" y="10.2" width="15" height="10.8" rx="4.2" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><circle cx="12" cy="15.5" r="1.4" fill="currentColor"/></svg>"##;
const ICON_LOG_IN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M13 4.2h3.2A4.3 4.3 0 0 1 20.5 8.5v7a4.3 4.3 0 0 1-4.3 4.3H13" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/><path d="M3.5 12h11M10.8 8.2 14.6 12l-3.8 3.8" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_LOG_OUT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M11 4.2H7.8A4.3 4.3 0 0 0 3.5 8.5v7a4.3 4.3 0 0 0 4.3 4.3H11" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/><path d="M9.5 12h11M16.8 8.2 20.6 12l-3.8 3.8" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_MAP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M3.5 6.2 9 4.2l6 2 5.5-2v13.6L15 19.8l-6-2-5.5 2V6.2Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M9 4.5v13.1M15 6.4v13.1" stroke="currentColor" stroke-width="1.85"/></svg>"##;
const ICON_MAXIMIZE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="4.5" y="4.5" width="15" height="15" rx="4.4" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2"/></svg>"##;
const ICON_MAXIMIZE2: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M14.5 4.5h5v5M9.5 19.5h-5v-5M19.5 4.5 14 10M4.5 19.5 10 14" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_GAMEPAD2: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M6.8 6.5h10.4a4.2 4.2 0 0 1 4.1 3.3l.7 3.4a3.2 3.2 0 0 1-5.4 2.9l-1.5-1.5a2 2 0 0 0-1.4-.6h-3.4a2 2 0 0 0-1.4.6l-1.5 1.5a3.2 3.2 0 0 1-5.4-2.9l.7-3.4a4.2 4.2 0 0 1 4.1-3.3Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M7.5 10.5v3M6 12h3" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/><circle cx="15.3" cy="11.2" r="1" fill="currentColor"/><circle cx="17.5" cy="13" r="1" fill="currentColor"/></svg>"##;
const ICON_MENU: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.5 7.2h15M4.5 12h15M4.5 16.8h15" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_MESSAGE_SQUARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8.5 3.75h7A5.25 5.25 0 0 1 20.75 9v4.5a5.25 5.25 0 0 1-5.25 5.25h-5.3L5.4 21.1a.95.95 0 0 1-1.35-.86v-2.1A5.2 5.2 0 0 1 3.25 13.5V9A5.25 5.25 0 0 1 8.5 3.75Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;
const ICON_MESSAGE_SQUARE_PLUS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8.5 3.75h7A5.25 5.25 0 0 1 20.75 9v4.5a5.25 5.25 0 0 1-5.25 5.25h-5.3L5.4 21.1a.95.95 0 0 1-1.35-.86v-2.1A5.2 5.2 0 0 1 3.25 13.5V9A5.25 5.25 0 0 1 8.5 3.75Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M12 8.7v5.2M9.4 11.3h5.2" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_MIC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="8.2" y="3" width="7.6" height="11.5" rx="3.8" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><path d="M5.5 11.8a6.5 6.5 0 0 0 13 0M12 18.3V21M8.8 21h6.4" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_MIC_OFF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="8.2" y="3" width="7.6" height="11.5" rx="3.8" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M5.5 11.8a6.5 6.5 0 0 0 10.6 5M12 18.3V21M3.8 3.8l16.4 16.4" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_MINIMIZE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M5.5 12h13" stroke="currentColor" stroke-width="2.25" stroke-linecap="round"/></svg>"##;
const ICON_MINIMIZE2: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.5 14.5h5v5M19.5 9.5h-5v-5M14.5 9.5l5.5-5.5M9.5 14.5 4 20" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_MONITOR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3" y="4" width="18" height="12.8" rx="4.2" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M8.5 20.5h7M12 16.8v3.7" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;
const ICON_MOON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M19.8 14.5A8.2 8.2 0 0 1 9.5 4.2a8.2 8.2 0 1 0 10.3 10.3Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;
const ICON_NETWORK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="9" y="3" width="6" height="5.5" rx="2" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.9"/><rect x="3" y="15.5" width="6" height="5.5" rx="2" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.9"/><rect x="15" y="15.5" width="6" height="5.5" rx="2" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.9"/><path d="M12 8.5v3.5M6 15.5V12h12v3.5" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_PALETTE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2a8.8 8.8 0 1 0 0 17.6c1.3 0 2.15-.85 2.15-1.95 0-.55-.22-1.05-.55-1.45-.32-.4-.5-.88-.5-1.4 0-1.1.9-2 2-2h2.25A3.45 3.45 0 0 0 20.8 10.55C20.8 6.45 16.85 3.2 12 3.2Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><circle cx="7.8" cy="11.4" r="1.2" fill="currentColor"/><circle cx="10.2" cy="7.6" r="1.2" fill="currentColor"/><circle cx="14.7" cy="7.8" r="1.2" fill="currentColor"/></svg>"##;
const ICON_PAPERCLIP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m19.2 11.4-7.6 7.6a5.1 5.1 0 0 1-7.2-7.2l8.2-8.2a3.4 3.4 0 0 1 4.8 4.8l-7.9 7.9a1.7 1.7 0 0 1-2.4-2.4l7-7" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_PAUSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="5.5" y="4.5" width="4.6" height="15" rx="2.1" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.95"/><rect x="13.9" y="4.5" width="4.6" height="15" rx="2.1" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.95"/></svg>"##;
const ICON_PENCIL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m14.8 5.2 4 4L9.2 18.8a3.2 3.2 0 0 1-1.5.85l-3.4.85.85-3.4c.14-.56.43-1.08.85-1.5l8.8-10.4Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M16.5 3.5a2.4 2.4 0 0 1 3.4 3.4l-1.1 1.1-4-4 1.7-.5Z" fill="currentColor" fill-opacity="0.22"/></svg>"##;
const ICON_PIN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m14.2 4.3 5.5 5.5a1.5 1.5 0 0 1-.4 2.4l-2.6 1.2-1.8 3.2a1.4 1.4 0 0 1-2.2.3L7.1 11.3a1.4 1.4 0 0 1 .3-2.2l3.2-1.8 1.2-2.6a1.5 1.5 0 0 1 2.4-.4Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M9.6 14.4 4.2 19.8" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;
const ICON_PLAY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M7.2 5.4c0-1.35 1.48-2.18 2.63-1.48l10.2 6.2a1.73 1.73 0 0 1 0 2.96l-10.2 6.2c-1.15.7-2.63-.13-2.63-1.48V5.4Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;
const ICON_PLUG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M9 3.5v4.5M15 3.5v4.5M6.2 8h11.6v3.2a5.8 5.8 0 0 1-11.6 0V8Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/><path d="M12 17v3.8" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;
const ICON_PLUS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 5.5v13M5.5 12h13" stroke="currentColor" stroke-width="2.25" stroke-linecap="round"/></svg>"##;
const ICON_QR_CODE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="6.8" height="6.8" rx="2.3" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><rect x="13.7" y="3.5" width="6.8" height="6.8" rx="2.3" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><rect x="3.5" y="13.7" width="6.8" height="6.8" rx="2.3" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><rect x="13.7" y="13.7" width="3" height="3" rx="1" fill="currentColor"/><rect x="17.5" y="17.5" width="3" height="3" rx="1" fill="currentColor"/><circle cx="19" cy="15.2" r="1.2" fill="currentColor"/><circle cx="15.2" cy="19" r="1.2" fill="currentColor"/></svg>"##;
const ICON_REDO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M20 9.5H9.5a5.25 5.25 0 0 0 0 10.5H13M16.2 5.8 20 9.5l-3.8 3.7" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_REFRESH_CW: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M20 12a8 8 0 1 1-2.35-5.65L20 8.7M20 4.2v4.5h-4.5" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_SEARCH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="10.8" cy="10.8" r="7" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="2"/><path d="m16.1 16.1 4.2 4.2" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>"##;
const ICON_SEND: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M20.2 4.2 14.3 19.6a1.1 1.1 0 0 1-2.06-.06l-1.9-5.2-5.2-1.9a1.1 1.1 0 0 1-.06-2.06L20.2 4.2Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M10.4 13.6 19.8 4.2" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_SETTINGS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2ZM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6Z" fill="currentColor" fill-opacity="0.14" fill-rule="evenodd"/><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2Z" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round"/><circle cx="12" cy="12" r="3" stroke="currentColor" stroke-width="1.85"/></svg>"##;
const ICON_SHIELD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2 5.4 5.8a2.2 2.2 0 0 0-1.4 2.05v4.35c0 4.65 3.1 7.6 7.15 9.15a2.4 2.4 0 0 0 1.7 0c4.05-1.55 7.15-4.5 7.15-9.15V7.85A2.2 2.2 0 0 0 18.6 5.8L12 3.2Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;
const ICON_SHIELD_ALERT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2 5.4 5.8a2.2 2.2 0 0 0-1.4 2.05v4.35c0 4.65 3.1 7.6 7.15 9.15a2.4 2.4 0 0 0 1.7 0c4.05-1.55 7.15-4.5 7.15-9.15V7.85A2.2 2.2 0 0 0 18.6 5.8L12 3.2Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M12 8.4v4.1" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/><circle cx="12" cy="15.7" r="1.15" fill="currentColor"/></svg>"##;
const ICON_SHIELD_CHECK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2 5.4 5.8a2.2 2.2 0 0 0-1.4 2.05v4.35c0 4.65 3.1 7.6 7.15 9.15a2.4 2.4 0 0 0 1.7 0c4.05-1.55 7.15-4.5 7.15-9.15V7.85A2.2 2.2 0 0 0 18.6 5.8L12 3.2Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="m8.8 12.3 2.2 2.2 4.3-4.4" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_SHIELD_OFF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2 5.4 5.8a2.2 2.2 0 0 0-1.4 2.05v4.35c0 4.65 3.1 7.6 7.15 9.15a2.4 2.4 0 0 0 1.7 0c4.05-1.55 7.15-4.5 7.15-9.15V7.85A2.2 2.2 0 0 0 18.6 5.8L12 3.2Z" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="m4 4 16 16" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;
const ICON_SLIDERS_HORIZONTAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4 7.5h5M14.5 7.5H20M4 16.5h9M18.5 16.5H20" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/><circle cx="11.75" cy="7.5" r="2.75" fill="currentColor" fill-opacity="0.2" stroke="currentColor" stroke-width="1.95"/><circle cx="15.75" cy="16.5" r="2.75" fill="currentColor" fill-opacity="0.2" stroke="currentColor" stroke-width="1.95"/></svg>"##;
const ICON_SORT_ASC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M5 17h6M5 12h9M5 7h12M17 19V9M14.2 11.8 17 9l2.8 2.8" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_SORT_DESC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M5 7h12M5 12h9M5 17h6M17 9v10M14.2 16.2 17 19l2.8-2.8" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_SPARKLES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M11.2 3.5c.3-.95 1.3-.95 1.6 0l1.45 4.4c.16.5.55.9 1.05 1.05l4.4 1.45c.95.3.95 1.3 0 1.6l-4.4 1.45c-.5.16-.9.55-1.05 1.05l-1.45 4.4c-.3.95-1.3.95-1.6 0l-1.45-4.4a1.65 1.65 0 0 0-1.05-1.05L4.3 12c-.95-.3-.95-1.3 0-1.6l4.4-1.45c.5-.16.9-.55 1.05-1.05l1.45-4.4Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><circle cx="19" cy="5.2" r="1.3" fill="currentColor"/><circle cx="5.2" cy="18.8" r="1.15" fill="currentColor"/></svg>"##;
const ICON_SQUARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="5" y="5" width="14" height="14" rx="4" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-width="1.95"/></svg>"##;
const ICON_SQUARE_TERMINAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="4.8" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="m8 9.2 3.1 2.8L8 14.8M12.8 14.8h3.4" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_STAR_OFF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M9.6 6.1 10.72 3.74c.53-1.08 2.03-1.08 2.56 0l1.94 3.93c.21.43.62.73 1.09.8l4.33.63c1.19.17 1.66 1.63.8 2.47l-2.3 2.25M17.9 17.9l.54 2.22c.2 1.18-1.04 2.08-2.1 1.52l-3.87-2.04a1.44 1.44 0 0 0-1.32 0l-3.87 2.04c-1.06.56-2.3-.34-2.1-1.52l.74-4.31a1.44 1.44 0 0 0-.42-1.28L2.56 11.57c-.86-.84-.39-2.3.8-2.47l2.54-.37M3.8 3.8l16.4 16.4" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_SUN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="4.6" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="1.95"/><path d="M12 2.8v2M12 19.2v2M4.8 4.8l1.4 1.4M17.8 17.8l1.4 1.4M2.8 12h2M19.2 12h2M4.8 19.2l1.4-1.4M17.8 6.2l1.4-1.4" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>"##;
const ICON_TABLE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="4" width="17" height="16" rx="4.4" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95"/><path d="M3.8 9.5h16.4M3.8 14.8h16.4M9.8 9.5V20" stroke="currentColor" stroke-width="1.9"/></svg>"##;
const ICON_TERMINAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m5.5 7.5 5 4.5-5 4.5M12.5 16.5h6" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_THUMBS_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M17 4.2h2.2A1.8 1.8 0 0 1 21 6v6.5a1.8 1.8 0 0 1-1.8 1.8H17m0-10.1H8.4a2.4 2.4 0 0 0-2.34 1.87l-1.35 6A2.4 2.4 0 0 0 7.05 15h3.8l-.72 3.3a1.75 1.75 0 0 0 3.16 1.38L17 14.3V4.2Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;
const ICON_THUMBS_UP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M7 19.8H4.8A1.8 1.8 0 0 1 3 18v-6.5a1.8 1.8 0 0 1 1.8-1.8H7m0 10.1h8.6a2.4 2.4 0 0 0 2.34-1.87l1.35-6A2.4 2.4 0 0 0 16.95 9h-3.8l.72-3.3a1.75 1.75 0 0 0-3.16-1.38L7 9.7v10.1Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;
const ICON_TRIANGLE_ALERT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M9.75 4.9c1-1.75 3.5-1.75 4.5 0l6.4 11.2c.98 1.72-.26 3.9-2.25 3.9H5.6c-1.99 0-3.23-2.18-2.25-3.9l6.4-11.2Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/><path d="M12 9.4v3.8" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/><circle cx="12" cy="16.2" r="1.15" fill="currentColor"/></svg>"##;
const ICON_UNDO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4 9.5h10.5a5.25 5.25 0 0 1 0 10.5H11M7.8 5.8 4 9.5l3.8 3.7" stroke="currentColor" stroke-width="2.05" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_USER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="8" r="4" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><path d="M5 19.8c.75-3.4 3.45-5.3 7-5.3s6.25 1.9 7 5.3" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_USERS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="9.2" cy="8.2" r="3.4" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95"/><path d="M3.6 19.6c.65-3 2.85-4.7 5.6-4.7s4.95 1.7 5.6 4.7" fill="currentColor" fill-opacity="0.13" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/><circle cx="16.6" cy="9.2" r="2.6" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.9"/><path d="M16.8 14.8c2 .35 3.5 1.75 4 4.2" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/></svg>"##;
const ICON_WINDOW_RESTORE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="4.5" y="7.5" width="12" height="12" rx="3.4" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="1.95"/><path d="M8.5 7.5v-.4A2.6 2.6 0 0 1 11.1 4.5h5.8a2.6 2.6 0 0 1 2.6 2.6v5.8a2.6 2.6 0 0 1-2.6 2.6h-.4" stroke="currentColor" stroke-width="1.95" stroke-linecap="round"/></svg>"##;
const ICON_WRENCH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M14.7 6.3a4.9 4.9 0 0 1 5.6 5.6 4.9 4.9 0 0 1-6.25 1.55l-5.7 5.7a2.4 2.4 0 0 1-3.4-3.4l5.7-5.7A4.9 4.9 0 0 1 12.2 3.8l2.5 2.5Z" fill="currentColor" fill-opacity="0.15" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;
const ICON_ZAP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M13.2 3.4 5.5 12.6a1.1 1.1 0 0 0 .85 1.8h4.85l-.8 6.2a1 1 0 0 0 1.75.78l6.9-9.18a1.1 1.1 0 0 0-.88-1.76h-4.6l.95-6.15a1 1 0 0 0-1.32-.89Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="1.95" stroke-linejoin="round"/></svg>"##;

/// Intercepta todos los `icons/*.svg` de `gpui_kit` y Cockpit para renderizarlos con el estilo
/// unificado "Cockpit Soft Duotone" y tinte reactivo al tema en macOS, Windows y Linux.
pub(crate) fn load_duotone_icon(path: &str) -> Option<&'static [u8]> {
    match path {
        "icons/arrow-down.svg" => Some(ICON_ARROW_DOWN),
        "icons/arrow-left.svg" => Some(ICON_ARROW_LEFT),
        "icons/arrow-right.svg" => Some(ICON_ARROW_RIGHT),
        "icons/arrow-up.svg" => Some(ICON_ARROW_UP),
        "icons/arrow-up-right.svg" => Some(ICON_ARROW_UP_RIGHT),
        "icons/ban.svg" => Some(ICON_BAN),
        "icons/bell.svg" => Some(ICON_BELL),
        "icons/book-open.svg" => Some(ICON_BOOK_OPEN),
        "icons/bot.svg" => Some(ICON_BOT),
        "icons/bug.svg" => Some(ICON_BUG),
        "icons/calendar.svg" => Some(ICON_CALENDAR),
        "icons/check.svg" => Some(ICON_CHECK),
        "icons/chevron-down.svg" => Some(ICON_CHEVRON_DOWN),
        "icons/chevron-left.svg" => Some(ICON_CHEVRON_LEFT),
        "icons/chevron-right.svg" => Some(ICON_CHEVRON_RIGHT),
        "icons/chevron-up.svg" => Some(ICON_CHEVRON_UP),
        "icons/chevrons-up-down.svg" => Some(ICON_CHEVRONS_UP_DOWN),
        "icons/circle-alert.svg" => Some(ICON_CIRCLE_ALERT),
        "icons/circle-check.svg" => Some(ICON_CIRCLE_CHECK),
        "icons/circle-dollar-sign.svg" => Some(ICON_CIRCLE_DOLLAR),
        "icons/circle-user.svg" => Some(ICON_CIRCLE_USER),
        "icons/circle-x.svg" => Some(ICON_CIRCLE_X),
        "icons/clock.svg" => Some(ICON_CLOCK),
        "icons/close.svg" | "icons/x.svg" | "icons/window-close.svg" => Some(ICON_CLOSE),
        "icons/copy.svg" => Some(ICON_COPY),
        "icons/cpu.svg" => Some(ICON_CPU),
        "icons/dash.svg" | "icons/minus.svg" | "icons/minimize.svg" | "icons/window-minimize.svg" => {
            Some(ICON_MINIMIZE)
        }
        "icons/database.svg" => Some(ICON_DATABASE),
        "icons/delete.svg" | "icons/trash.svg" | "icons/trash-2.svg" => Some(TRASH_DUOTONE_SVG),
        "icons/download.svg" => Some(ICON_DOWNLOAD),
        "icons/ellipsis.svg" => Some(ICON_ELLIPSIS),
        "icons/ellipsis-vertical.svg" => Some(ICON_ELLIPSIS_VERTICAL),
        "icons/external-link.svg" => Some(ICON_EXTERNAL_LINK),
        "icons/eye.svg" => Some(ICON_EYE),
        "icons/eye-off.svg" => Some(ICON_EYE_OFF),
        "icons/file.svg" => Some(ICON_FILE),
        "icons/file-text.svg" => Some(ICON_FILE_TEXT),
        "icons/flame.svg" => Some(ICON_FLAME),
        "icons/folder.svg" | "icons/folder-closed.svg" => Some(FOLDER_DUOTONE_SVG),
        "icons/folder-open.svg" => Some(FOLDER_SOLID_SVG),
        "icons/folder-plus.svg" => Some(ICON_FOLDER_PLUS),
        "icons/gamepad-2.svg" => Some(ICON_GAMEPAD2),
        "icons/git-compare.svg" => Some(ICON_GIT_COMPARE),
        "icons/globe.svg" => Some(ICON_GLOBE),
        "icons/hard-drive.svg" => Some(ICON_HARD_DRIVE),
        "icons/hash.svg" => Some(ICON_HASH),
        "icons/headphones.svg" => Some(ICON_HEADPHONES),
        "icons/heart.svg" => Some(ICON_HEART),
        "icons/heart-off.svg" => Some(ICON_HEART_OFF),
        "icons/image.svg" => Some(ICON_IMAGE),
        "icons/inbox.svg" => Some(INBOX_DUOTONE_SVG),
        "icons/info.svg" => Some(ICON_INFO),
        "icons/layout-dashboard.svg" => Some(ICON_LAYOUT_DASHBOARD),
        "icons/list.svg" => Some(ICON_LIST),
        "icons/loader.svg" | "icons/loader-circle.svg" => Some(ICON_LOADER),
        "icons/lock.svg" => Some(ICON_LOCK),
        "icons/log-in.svg" => Some(ICON_LOG_IN),
        "icons/log-out.svg" => Some(ICON_LOG_OUT),
        "icons/map.svg" => Some(ICON_MAP),
        "icons/maximize.svg" | "icons/window-maximize.svg" => Some(ICON_MAXIMIZE),
        "icons/maximize-2.svg" => Some(ICON_MAXIMIZE2),
        "icons/menu.svg" => Some(ICON_MENU),
        "icons/message-square.svg" => Some(ICON_MESSAGE_SQUARE),
        "icons/message-square-plus.svg" => Some(ICON_MESSAGE_SQUARE_PLUS),
        "icons/mic.svg" => Some(ICON_MIC),
        "icons/mic-off.svg" => Some(ICON_MIC_OFF),
        "icons/minimize-2.svg" => Some(ICON_MINIMIZE2),
        "icons/monitor.svg" => Some(ICON_MONITOR),
        "icons/moon.svg" => Some(ICON_MOON),
        "icons/network.svg" => Some(ICON_NETWORK),
        "icons/palette.svg" => Some(ICON_PALETTE),
        "icons/panel-bottom.svg" => Some(PANEL_BOTTOM_CLOSED_DUOTONE_SVG),
        "icons/panel-bottom-open.svg" => Some(PANEL_BOTTOM_OPEN_DUOTONE_SVG),
        "icons/panel-left.svg" | "icons/panel-left-close.svg" => Some(PANEL_LEFT_CLOSED_DUOTONE_SVG),
        "icons/panel-left-open.svg" => Some(PANEL_LEFT_OPEN_DUOTONE_SVG),
        "icons/panel-right.svg" | "icons/panel-right-close.svg" => Some(PANEL_RIGHT_CLOSED_DUOTONE_SVG),
        "icons/panel-right-open.svg" => Some(PANEL_RIGHT_OPEN_DUOTONE_SVG),
        "icons/paperclip.svg" => Some(ICON_PAPERCLIP),
        "icons/pause.svg" => Some(ICON_PAUSE),
        "icons/pencil.svg" => Some(ICON_PENCIL),
        "icons/pin.svg" => Some(ICON_PIN),
        "icons/play.svg" => Some(ICON_PLAY),
        "icons/plug.svg" => Some(ICON_PLUG),
        "icons/plus.svg" => Some(ICON_PLUS),
        "icons/qr-code.svg" => Some(ICON_QR_CODE),
        "icons/redo.svg" | "icons/redo-2.svg" => Some(ICON_REDO),
        "icons/refresh-cw.svg" | "icons/rotate-cw.svg" => Some(ICON_REFRESH_CW),
        "icons/search.svg" => Some(ICON_SEARCH),
        "icons/send.svg" => Some(ICON_SEND),
        "icons/settings.svg" | "icons/settings-2.svg" => Some(ICON_SETTINGS),
        "icons/shield.svg" => Some(ICON_SHIELD),
        "icons/shield-alert.svg" => Some(ICON_SHIELD_ALERT),
        "icons/shield-check.svg" => Some(ICON_SHIELD_CHECK),
        "icons/shield-off.svg" => Some(ICON_SHIELD_OFF),
        "icons/sliders-horizontal.svg" => Some(ICON_SLIDERS_HORIZONTAL),
        "icons/sort-ascending.svg" => Some(ICON_SORT_ASC),
        "icons/sort-descending.svg" => Some(ICON_SORT_DESC),
        "icons/sparkles.svg" => Some(ICON_SPARKLES),
        "icons/square.svg" => Some(ICON_SQUARE),
        "icons/square-terminal.svg" => Some(ICON_SQUARE_TERMINAL),
        "icons/star.svg" => Some(STAR_DUOTONE_SVG),
        "icons/star-fill.svg" => Some(STAR_SOLID_SVG),
        "icons/star-off.svg" => Some(ICON_STAR_OFF),
        "icons/sun.svg" => Some(ICON_SUN),
        "icons/table.svg" => Some(ICON_TABLE),
        "icons/terminal.svg" => Some(ICON_TERMINAL),
        "icons/thumbs-down.svg" => Some(ICON_THUMBS_DOWN),
        "icons/thumbs-up.svg" => Some(ICON_THUMBS_UP),
        "icons/triangle-alert.svg" => Some(ICON_TRIANGLE_ALERT),
        "icons/undo.svg" | "icons/undo-2.svg" => Some(ICON_UNDO),
        "icons/user.svg" => Some(ICON_USER),
        "icons/users.svg" => Some(ICON_USERS),
        "icons/window-restore.svg" => Some(ICON_WINDOW_RESTORE),
        "icons/wrench.svg" => Some(ICON_WRENCH),
        "icons/zap.svg" => Some(ICON_ZAP),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn duotone_icons_parse_and_rasterize_cleanly_in_gpui() {
        let renderer = gpui::SvgRenderer::new(Arc::new(gpui::AssetRegistry::default()));
        let target = gpui::Size::new(gpui::DevicePixels(32), gpui::DevicePixels(32));

        let all_icon_paths = [
            "icons/arrow-down.svg",
            "icons/arrow-left.svg",
            "icons/arrow-right.svg",
            "icons/arrow-up.svg",
            "icons/arrow-up-right.svg",
            "icons/ban.svg",
            "icons/bell.svg",
            "icons/book-open.svg",
            "icons/bot.svg",
            "icons/bug.svg",
            "icons/calendar.svg",
            "icons/check.svg",
            "icons/chevron-down.svg",
            "icons/chevron-left.svg",
            "icons/chevron-right.svg",
            "icons/chevron-up.svg",
            "icons/chevrons-up-down.svg",
            "icons/circle-alert.svg",
            "icons/circle-check.svg",
            "icons/circle-dollar-sign.svg",
            "icons/circle-user.svg",
            "icons/circle-x.svg",
            "icons/clock.svg",
            "icons/close.svg",
            "icons/copy.svg",
            "icons/cpu.svg",
            "icons/dash.svg",
            "icons/database.svg",
            "icons/delete.svg",
            "icons/download.svg",
            "icons/ellipsis.svg",
            "icons/ellipsis-vertical.svg",
            "icons/external-link.svg",
            "icons/eye.svg",
            "icons/eye-off.svg",
            "icons/file.svg",
            "icons/file-text.svg",
            "icons/flame.svg",
            "icons/folder.svg",
            "icons/folder-closed.svg",
            "icons/folder-open.svg",
            "icons/folder-plus.svg",
            "icons/gamepad-2.svg",
            "icons/git-compare.svg",
            "icons/globe.svg",
            "icons/hard-drive.svg",
            "icons/headphones.svg",
            "icons/heart.svg",
            "icons/heart-off.svg",
            "icons/image.svg",
            "icons/inbox.svg",
            "icons/info.svg",
            "icons/layout-dashboard.svg",
            "icons/list.svg",
            "icons/loader.svg",
            "icons/loader-circle.svg",
            "icons/lock.svg",
            "icons/log-in.svg",
            "icons/log-out.svg",
            "icons/map.svg",
            "icons/maximize.svg",
            "icons/maximize-2.svg",
            "icons/menu.svg",
            "icons/message-square.svg",
            "icons/message-square-plus.svg",
            "icons/mic.svg",
            "icons/mic-off.svg",
            "icons/minimize.svg",
            "icons/minimize-2.svg",
            "icons/minus.svg",
            "icons/monitor.svg",
            "icons/moon.svg",
            "icons/network.svg",
            "icons/palette.svg",
            "icons/panel-bottom.svg",
            "icons/panel-bottom-open.svg",
            "icons/panel-left.svg",
            "icons/panel-left-close.svg",
            "icons/panel-left-open.svg",
            "icons/panel-right.svg",
            "icons/panel-right-close.svg",
            "icons/panel-right-open.svg",
            "icons/paperclip.svg",
            "icons/pause.svg",
            "icons/pencil.svg",
            "icons/pin.svg",
            "icons/play.svg",
            "icons/plug.svg",
            "icons/plus.svg",
            "icons/qr-code.svg",
            "icons/redo.svg",
            "icons/redo-2.svg",
            "icons/refresh-cw.svg",
            "icons/rotate-cw.svg",
            "icons/search.svg",
            "icons/send.svg",
            "icons/settings.svg",
            "icons/settings-2.svg",
            "icons/shield.svg",
            "icons/shield-alert.svg",
            "icons/shield-check.svg",
            "icons/shield-off.svg",
            "icons/sliders-horizontal.svg",
            "icons/sort-ascending.svg",
            "icons/sort-descending.svg",
            "icons/sparkles.svg",
            "icons/square.svg",
            "icons/square-terminal.svg",
            "icons/star.svg",
            "icons/star-fill.svg",
            "icons/star-off.svg",
            "icons/sun.svg",
            "icons/table.svg",
            "icons/terminal.svg",
            "icons/thumbs-down.svg",
            "icons/thumbs-up.svg",
            "icons/triangle-alert.svg",
            "icons/undo.svg",
            "icons/undo-2.svg",
            "icons/user.svg",
            "icons/users.svg",
            "icons/window-close.svg",
            "icons/window-maximize.svg",
            "icons/window-minimize.svg",
            "icons/window-restore.svg",
            "icons/wrench.svg",
            "icons/x.svg",
            "icons/zap.svg",
        ];

        for path in all_icon_paths {
            let bytes = load_duotone_icon(path).unwrap_or_else(|| panic!("missing icon: {path}"));
            let parsed = renderer
                .parse_svg(bytes)
                .unwrap_or_else(|e| panic!("failed to parse SVG {path}: {e}"));
            let img = renderer
                .render_parsed(&parsed, gpui::SvgSize::ExactSize(target))
                .unwrap_or_else(|e| panic!("failed to rasterize SVG {path}: {e}"));
            let rgba = img.as_bytes(0).expect("frame 0 bytes");
            let visible = rgba.chunks_exact(4).filter(|px| px[3] > 20).count();
            assert!(
                visible > 15,
                "icon {path} rasterized nearly empty ({visible} px)"
            );
        }

        let extra_svgs: &[(&str, &[u8])] = &[
            ("todo-duotone", TODO_CHECK_DUOTONE_SVG),
            ("todo-solid", TODO_CHECK_SOLID_SVG),
            ("star-duotone", STAR_DUOTONE_SVG),
            ("star-solid", STAR_SOLID_SVG),
            ("inbox-duotone", INBOX_DUOTONE_SVG),
            ("inbox-solid", INBOX_SOLID_SVG),
            ("inbox-restore", INBOX_RESTORE_DUOTONE_SVG),
            ("trash-duotone", TRASH_DUOTONE_SVG),
            ("trash-solid", TRASH_SOLID_SVG),
            ("folder-duotone", FOLDER_DUOTONE_SVG),
            ("folder-solid", FOLDER_SOLID_SVG),
            ("panel-left-open", PANEL_LEFT_OPEN_DUOTONE_SVG),
            ("panel-left-closed", PANEL_LEFT_CLOSED_DUOTONE_SVG),
            ("panel-right-open", PANEL_RIGHT_OPEN_DUOTONE_SVG),
            ("panel-right-closed", PANEL_RIGHT_CLOSED_DUOTONE_SVG),
            ("panel-bottom-open", PANEL_BOTTOM_OPEN_DUOTONE_SVG),
            ("panel-bottom-closed", PANEL_BOTTOM_CLOSED_DUOTONE_SVG),
            ("live-voice-wave", LIVE_VOICE_WAVE_DUOTONE_SVG),
            ("compass", COMPASS_DUOTONE_SVG),
            ("speaker-on", SPEAKER_ON_DUOTONE_SVG),
            ("speaker-off", SPEAKER_OFF_DUOTONE_SVG),
            ("space-general", SPACE_GENERAL_DUOTONE_SVG),
            ("space-work", SPACE_WORK_DUOTONE_SVG),
            ("space-study", SPACE_STUDY_DUOTONE_SVG),
            ("space-code", SPACE_CODE_DUOTONE_SVG),
            ("space-personal", SPACE_PERSONAL_DUOTONE_SVG),
            ("space-creative", SPACE_CREATIVE_DUOTONE_SVG),
            ("space-research", SPACE_RESEARCH_DUOTONE_SVG),
            ("space-finance", SPACE_FINANCE_DUOTONE_SVG),
            ("space-games", SPACE_GAMES_DUOTONE_SVG),
            ("space-music", SPACE_MUSIC_DUOTONE_SVG),
            ("space-notes", SPACE_NOTES_DUOTONE_SVG),
            ("space-rocket", SPACE_ROCKET_DUOTONE_SVG),
        ];

        for &(name, bytes) in extra_svgs {
            let parsed = renderer
                .parse_svg(bytes)
                .unwrap_or_else(|e| panic!("failed to parse custom SVG {name}: {e}"));
            let img = renderer
                .render_parsed(&parsed, gpui::SvgSize::ExactSize(target))
                .unwrap_or_else(|e| panic!("failed to rasterize custom SVG {name}: {e}"));
            let rgba = img.as_bytes(0).expect("frame 0 bytes");
            let visible = rgba.chunks_exact(4).filter(|px| px[3] > 20).count();
            assert!(
                visible > 15,
                "custom svg {name} rasterized nearly empty ({visible} px)"
            );
        }
    }

    #[test]
    fn theme_icon_colors_adapt_across_presets_and_monochrome() {
        use crate::theme::{ActivePalette, ThemePreset};

        let mut tokyo = ActivePalette::from_preset(ThemePreset::TokyoNight, false);
        let dark = gpui::hsla(0., 0., 0., 1.);
        tokyo.glass = true;
        assert_eq!(theme_icon_color(&tokyo, IconRole::Neutral, true, dark, dark).lightness, 1.);
        assert_eq!(theme_icon_color(&tokyo, IconRole::Folder, false, dark, dark).lightness, 1.);
        tokyo.high_contrast = true;
        assert_eq!(glass_icon(&tokyo, dark), dark);
        let mut light_glass = ActivePalette::from_preset(ThemePreset::PaperLight, false);
        light_glass.glass = true;
        assert_eq!(glass_icon(&light_glass, dark), dark, "light glass must keep dark ink");
        tokyo.high_contrast = false;
        tokyo.glass = false;
        let everforest = ActivePalette::from_preset(ThemePreset::EverforestDark, false);
        let mono = ActivePalette::from_preset(ThemePreset::TokyoNight, true);

        let fg = rgb_to_hsla(tokyo.fg);
        let muted = gpui::hsla(0.0, 0.0, 0.55, 1.0);

        let tokyo_folder = theme_icon_color(&tokyo, IconRole::Folder, true, fg, muted);
        let everforest_folder = theme_icon_color(&everforest, IconRole::Folder, true, fg, muted);
        let mono_folder = theme_icon_color(&mono, IconRole::Folder, true, fg, muted);
        let inactive_folder = theme_icon_color(&tokyo, IconRole::Folder, false, fg, muted);

        assert_ne!(tokyo_folder, everforest_folder, "active folder color must change with theme");
        assert_ne!(tokyo_folder, mono_folder, "monochrome mode must neutralize accent");
        assert_eq!(
            inactive_folder.lightness, muted.lightness,
            "inactive icons must stay calm in theme muted ink"
        );
    }
}
