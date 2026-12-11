//! Sistema unificado de íconos "Cockpit Soft Duotone" (estilo squircle redondeado + relleno suave
//! en estado inactivo y silueta sólida con recorte negativo en estado activo).
//!
//! Todos los íconos se dibujan sobre `viewBox="0 0 24 24"` con trazos redondeados (`stroke-width`
//! `2.15`–`2.35`, `linecap/linejoin="round"`) y lavado duotone `fill-opacity="0.16"`, compartidos
//! entre Cockpit (macOS, Windows, Linux) y Cockpit Tasks.

/// Paleta semántica de acentos para íconos principales (compatible con temas claros y oscuros).
#[allow(dead_code)]
pub(crate) mod icon_palette {
    /// Verde menta / esmeralda (Calendario, Tareas, To-Do, Éxito).
    pub const EMERALD: u32 = 0x10C697;
    /// Ámbar cálido (Favoritos, Estrellas, Destacados, Habilidades).
    pub const AMBER: u32 = 0xFF9F0A;
    /// Azul vivo (Archivados, Bandeja, Mensajes, Sincronización).
    pub const BLUE: u32 = 0x0D7BFF;
    /// Coral / rosa intenso (Papelera, Eliminar, Bugs, Peligro).
    pub const CORAL: u32 = 0xFF2958;
    /// Violeta suave (Carpetas, Proyectos, Espacio de trabajo).
    pub const VIOLET: u32 = 0xA86BF5;
}

// ── 5 íconos insignia (inactivo duotone + activo sólido con recorte negativo) ─────────────────

/// Calendario / To-Do (inactivo: squircle duotone con pestañas superiores y check suave).
pub(crate) const TODO_CHECK_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="4.75" width="17" height="16" rx="5" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M8.5 2.75v2.2M15.5 2.75v2.2" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><path d="M8.5 13.1 10.9 15.5 15.75 10.4" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// Calendario / To-Do (activo: squircle sólido con check en espacio negativo).
pub(crate) const TODO_CHECK_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8.5 2.6v2.4M15.5 2.6v2.4" stroke="currentColor" stroke-width="2.35" stroke-linecap="round"/><path fill-rule="evenodd" clip-rule="evenodd" d="M8.5 4.25h7A5.25 5.25 0 0 1 20.75 9.5v6.5A5.25 5.25 0 0 1 15.5 21.25h-7A5.25 5.25 0 0 1 3.25 16V9.5A5.25 5.25 0 0 1 8.5 4.25Zm7.92 6.85a1.15 1.15 0 0 0-1.64-1.6l-3.95 4.05-1.56-1.56a1.15 1.15 0 0 0-1.63 1.63l2.4 2.4a1.15 1.15 0 0 0 1.64-.01l4.74-4.91Z" fill="currentColor"/></svg>"##;

/// Estrella (inactivo: puntas redondeadas + lavado duotone suave).
pub(crate) const STAR_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M10.72 3.74c.53-1.08 2.03-1.08 2.56 0l1.94 3.93c.21.43.62.73 1.09.8l4.33.63c1.19.17 1.66 1.63.8 2.47l-3.13 3.06c-.34.33-.5.81-.42 1.28l.74 4.31c.2 1.18-1.04 2.08-2.1 1.52l-3.87-2.04a1.44 1.44 0 0 0-1.32 0l-3.87 2.04c-1.06.56-2.3-.34-2.1-1.52l.74-4.31a1.44 1.44 0 0 0-.42-1.28L2.56 11.57c-.86-.84-.39-2.3.8-2.47l4.33-.63c.47-.07.88-.37 1.09-.8l1.94-3.93Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/></svg>"##;

/// Estrella (activo: silueta sólida con puntas suaves redondeadas).
pub(crate) const STAR_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M10.72 3.74c.53-1.08 2.03-1.08 2.56 0l1.94 3.93c.21.43.62.73 1.09.8l4.33.63c1.19.17 1.66 1.63.8 2.47l-3.13 3.06c-.34.33-.5.81-.42 1.28l.74 4.31c.2 1.18-1.04 2.08-2.1 1.52l-3.87-2.04a1.44 1.44 0 0 0-1.32 0l-3.87 2.04c-1.06.56-2.3-.34-2.1-1.52l.74-4.31a1.44 1.44 0 0 0-.42-1.28L2.56 11.57c-.86-.84-.39-2.3.8-2.47l4.33-.63c.47-.07.88-.37 1.09-.8l1.94-3.93Z" fill="currentColor" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>"##;

/// Bandeja / Archivados (inactivo: squircle con muesca curva central y bandeja inferior duotone).
pub(crate) const INBOX_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M3.5 13h3.9c.62 0 1.18.34 1.47.88l.53 1a2.92 2.92 0 0 0 5.2 0l.53-1c.29-.54.85-.88 1.47-.88h3.9v2.3a5.2 5.2 0 0 1-5.2 5.2H8.7a5.2 5.2 0 0 1-5.2-5.2V13Z" fill="currentColor" fill-opacity="0.18"/><rect x="3.5" y="3.5" width="17" height="17" rx="5.2" stroke="currentColor" stroke-width="2.15"/><path d="M3.7 13h3.7c.62 0 1.18.34 1.47.88l.53 1a2.92 2.92 0 0 0 5.2 0l.53-1c.29-.54.85-.88 1.47-.88h3.7" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// Bandeja / Archivados (activo: mitad superior limpia + bandeja inferior sólida con muesca).
pub(crate) const INBOX_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M3.5 12.6h3.9c.62 0 1.18.34 1.47.88l.53 1a2.92 2.92 0 0 0 5.2 0l.53-1c.29-.54.85-.88 1.47-.88h3.9v2.7a5.2 5.2 0 0 1-5.2 5.2H8.7a5.2 5.2 0 0 1-5.2-5.2v-2.7Z" fill="currentColor"/><rect x="3.5" y="3.5" width="17" height="17" rx="5.2" stroke="currentColor" stroke-width="2.15"/></svg>"##;

/// Restaurar de archivo (bandeja squircle con flecha superior redondeada).
pub(crate) const INBOX_RESTORE_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="5.2" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M12 16V9.2M9.2 11.9 12 9.1l2.8 2.8" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// Papelera (inactivo: vaso cónico redondeado con borde oval superior + relleno duotone suave).
pub(crate) const TRASH_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.6 6.8 6 18.1a3.2 3.2 0 0 0 3.18 2.8h5.64A3.2 3.2 0 0 0 18 18.1l1.4-11.3" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" stroke-linejoin="round"/><ellipse cx="12" cy="6.6" rx="7.4" ry="2.4" fill="currentColor" fill-opacity="0.08" stroke="currentColor" stroke-width="2.15"/></svg>"##;

/// Papelera (activo: vaso cónico sólido con boca oval recortada arriba).
pub(crate) const TRASH_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.6 6.8 6 18.1a3.2 3.2 0 0 0 3.18 2.8h5.64A3.2 3.2 0 0 0 18 18.1l1.4-11.3c-1.45 1.35-4.25 2.2-7.4 2.2s-5.95-.85-7.4-2.2Z" fill="currentColor" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"/><ellipse cx="12" cy="6.5" rx="7.4" ry="2.35" stroke="currentColor" stroke-width="2.15"/></svg>"##;

/// Carpeta (inactivo: squircle redondeado con pestaña superior derecha y relleno duotone).
pub(crate) const FOLDER_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3" y="4.25" width="18" height="15.5" rx="5.1" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M10.4 4.3c1.05 0 1.75.6 2.35 1.55l.55.88c.45.72 1.24 1.15 2.09 1.15H20.8" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// Carpeta (activo / abierta: squircle sólido con recorte blanco en pestaña superior derecha).
pub(crate) const FOLDER_SOLID_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path fill-rule="evenodd" clip-rule="evenodd" d="M8.1 3.75h7.8a5.6 5.6 0 0 1 5.6 5.6v5.3a5.6 5.6 0 0 1-5.6 5.6H8.1a5.6 5.6 0 0 1-5.6-5.6v-5.3a5.6 5.6 0 0 1 5.6-5.6Zm4.25 2.05c-.36 0-.55.44-.3.71l.82.9c.45.5 1.1.79 1.78.79h4.18c.42 0 .74-.38.62-.78a3.6 3.6 0 0 0-3.45-2.57h-3.65v.95Z" fill="currentColor"/></svg>"##;

// ── Paneles, voz y utilidades custom de Cockpit ───────────────────────────────────────────────

pub(crate) const PANEL_LEFT_OPEN_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8.2 3.5h1.1v17H8.2a4.7 4.7 0 0 1-4.7-4.7V8.2a4.7 4.7 0 0 1 4.7-4.7Z" fill="currentColor" fill-opacity="0.32"/><rect x="3.5" y="3.5" width="17" height="17" rx="5" stroke="currentColor" stroke-width="2.15"/><path d="M9.3 3.8v16.4" stroke="currentColor" stroke-width="2.15"/></svg>"##;

pub(crate) const PANEL_LEFT_CLOSED_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="5" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.15"/><path d="M9.3 3.8v16.4" stroke="currentColor" stroke-width="2.15"/></svg>"##;

pub(crate) const PANEL_RIGHT_OPEN_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M14.7 3.5h1.1a4.7 4.7 0 0 1 4.7 4.7v7.6a4.7 4.7 0 0 1-4.7 4.7h-1.1v-17Z" fill="currentColor" fill-opacity="0.32"/><rect x="3.5" y="3.5" width="17" height="17" rx="5" stroke="currentColor" stroke-width="2.15"/><path d="M14.7 3.8v16.4" stroke="currentColor" stroke-width="2.15"/></svg>"##;

pub(crate) const PANEL_RIGHT_CLOSED_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="5" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.15"/><path d="M14.7 3.8v16.4" stroke="currentColor" stroke-width="2.15"/></svg>"##;

pub(crate) const LIVE_VOICE_WAVE_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4 9.5v5M8 6v12M12 3.5v17M16 6.8v10.4M20 9.8v4.4" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/></svg>"##;

pub(crate) const COMPASS_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="m15.6 8.4-1.95 4.8a1.2 1.2 0 0 1-.45.45L8.4 15.6l1.95-4.8a1.2 1.2 0 0 1 .45-.45L15.6 8.4Z" fill="currentColor" fill-opacity="0.3" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"/></svg>"##;

pub(crate) const SPEAKER_ON_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M11 5.4 6.8 8.7H4.4a1.9 1.9 0 0 0-1.9 1.9v2.8a1.9 1.9 0 0 0 1.9 1.9h2.4L11 18.6a1.1 1.1 0 0 0 1.8-.86V6.26A1.1 1.1 0 0 0 11 5.4Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><path d="M16.2 8.7a4.6 4.6 0 0 1 0 6.6M18.9 6.2a8.1 8.1 0 0 1 0 11.6" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;

pub(crate) const SPEAKER_OFF_DUOTONE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M11 5.4 6.8 8.7H4.4a1.9 1.9 0 0 0-1.9 1.9v2.8a1.9 1.9 0 0 0 1.9 1.9h2.4L11 18.6a1.1 1.1 0 0 0 1.8-.86V6.26A1.1 1.1 0 0 0 11 5.4Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><path d="m16.2 9.2 5.2 5.6M21.4 9.2l-5.2 5.6" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>"##;

// ── Reemplazo completo de íconos `icons/*.svg` (gpui_kit / Lucide) ────────────────────────────

const ICON_ARROW_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 5v13.5M6.5 13.5 12 19l5.5-5.5" stroke="currentColor" stroke-width="2.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_ARROW_UP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 19V5.5M6.5 10.5 12 5l5.5 5.5" stroke="currentColor" stroke-width="2.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_ARROW_UP_RIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M7.5 16.5 16.5 7.5M8.5 7.5h8v8" stroke="currentColor" stroke-width="2.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_BELL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M6.2 10.4a5.8 5.8 0 0 1 11.6 0c0 3.7 1.35 5.1 1.85 5.85.36.55-.04 1.25-.7 1.25H5.05c-.66 0-1.06-.7-.7-1.25.5-.75 1.85-2.15 1.85-5.85Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><path d="M9.6 20.1a2.7 2.7 0 0 0 4.8 0" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>"##;
const ICON_BOT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.5v3.2" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><rect x="3.5" y="6.8" width="17" height="13.2" rx="5.2" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><circle cx="9.2" cy="13.2" r="1.45" fill="currentColor"/><circle cx="14.8" cy="13.2" r="1.45" fill="currentColor"/></svg>"##;
const ICON_BUG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="6.5" y="7.2" width="11" height="13.2" rx="5.5" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M9 7.2V6a3 3 0 0 1 6 0v1.2M6.5 11.5h11M3.2 12.8h3.3M17.5 12.8h3.3M4 8.5l2.7 1.5M20 8.5l-2.7 1.5M4.2 17.5l2.6-1.4M19.8 17.5l-2.6-1.4" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CALENDAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="4.75" width="17" height="16" rx="5" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M8.5 2.75v2.2M15.5 2.75v2.2M3.8 10h16.4" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/><circle cx="9" cy="14.6" r="1.3" fill="currentColor"/><circle cx="15" cy="14.6" r="1.3" fill="currentColor"/></svg>"##;
const ICON_CHECK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m5 12.6 4.7 4.7L19 7.5" stroke="currentColor" stroke-width="2.45" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CHEVRON_DOWN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m6.5 9.2 5.5 5.6 5.5-5.6" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CHEVRON_LEFT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m14.8 6.5-5.6 5.5 5.6 5.5" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CHEVRON_RIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m9.2 6.5 5.6 5.5-5.6 5.5" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CHEVRON_UP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m6.5 14.8 5.5-5.6 5.5 5.6" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CIRCLE_DOLLAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M12 7.2v9.6M14.6 9.6c0-1.15-1.16-2-2.6-2s-2.6.85-2.6 2c0 1.2 1.1 1.7 2.6 2.1 1.5.4 2.6.95 2.6 2.2 0 1.2-1.16 2.1-2.6 2.1s-2.6-.9-2.6-2.1" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;
const ICON_CLOCK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="8.75" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M12 7.5v4.7l3.2 2" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_CLOSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m6.5 6.5 11 11M17.5 6.5l-11 11" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/></svg>"##;
const ICON_COPY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="8.2" y="8.2" width="12.3" height="12.3" rx="3.8" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M5.4 15.6H5.2A2.7 2.7 0 0 1 2.5 12.9V6.2a3.7 3.7 0 0 1 3.7-3.7h6.7a2.7 2.7 0 0 1 2.7 2.7v.2" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_CPU: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="5.5" y="5.5" width="13" height="13" rx="4" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><rect x="9.5" y="9.5" width="5" height="5" rx="1.6" fill="currentColor" fill-opacity="0.3" stroke="currentColor" stroke-width="1.9"/><path d="M9.5 2.5v3M14.5 2.5v3M9.5 18.5v3M14.5 18.5v3M2.5 9.5h3M2.5 14.5h3M18.5 9.5h3M18.5 14.5h3" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_DATABASE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.5 6.8v10.4c0 1.85 3.36 3.3 7.5 3.3s7.5-1.45 7.5-3.3V6.8" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/><ellipse cx="12" cy="6.8" rx="7.5" ry="3.2" fill="currentColor" fill-opacity="0.12" stroke="currentColor" stroke-width="2.15"/><path d="M4.5 12c0 1.8 3.36 3.2 7.5 3.2s7.5-1.4 7.5-3.2" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_DOWNLOAD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4 15.2v1.6a3.7 3.7 0 0 0 3.7 3.7h8.6a3.7 3.7 0 0 0 3.7-3.7v-1.6" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/><path d="M12 4v11.2M7.8 11.4 12 15.6l4.2-4.2" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_EXTERNAL_LINK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M14.5 4h4.5a1 1 0 0 1 1 1v4.5M11 13l8.6-8.6" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/><path d="M18.5 13.5v2.7a4.3 4.3 0 0 1-4.3 4.3H8.3A4.3 4.3 0 0 1 4 16.2V10.3A4.3 4.3 0 0 1 8.3 6H11" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_EYE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M2.6 12c1.8-4.1 5.2-6.5 9.4-6.5s7.6 2.4 9.4 6.5c-1.8 4.1-5.2 6.5-9.4 6.5s-7.6-2.4-9.4-6.5Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><circle cx="12" cy="12" r="2.8" fill="currentColor" fill-opacity="0.3" stroke="currentColor" stroke-width="2.1"/></svg>"##;
const ICON_FILE_TEXT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="4.5" y="3" width="15" height="18" rx="4.6" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M8.5 9h7M8.5 13h7M8.5 16.8h4.2" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_FLAME: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12.3 3.2c.3 3.2-2.2 4.8-2.2 7.2 0 1.15.85 2 1.9 2 1.3 0 2.15-1.15 2.4-2.5 2.4 1.65 4.1 4.15 4.1 6.7a6.5 6.5 0 0 1-13 0c0-3.9 2.75-7.6 6.8-13.4Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/></svg>"##;
const ICON_FOLDER_PLUS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3" y="4.25" width="18" height="15.5" rx="5.1" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M10.4 4.3c1.05 0 1.75.6 2.35 1.55l.55.88c.45.72 1.24 1.15 2.09 1.15H20.8M12 10.6v5.2M9.4 13.2h5.2" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_GIT_COMPARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="6.5" cy="6.5" r="2.8" fill="currentColor" fill-opacity="0.2" stroke="currentColor" stroke-width="2.15"/><circle cx="17.5" cy="17.5" r="2.8" fill="currentColor" fill-opacity="0.2" stroke="currentColor" stroke-width="2.15"/><path d="M12.5 6.5h2.2a2.8 2.8 0 0 1 2.8 2.8v5.4M11.5 17.5H9.3a2.8 2.8 0 0 1-2.8-2.8V9.3" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_HEADPHONES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4 13.5V12a8 8 0 0 1 16 0v1.5" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><rect x="3.2" y="12.5" width="4.5" height="7" rx="2.2" fill="currentColor" fill-opacity="0.2" stroke="currentColor" stroke-width="2.1"/><rect x="16.3" y="12.5" width="4.5" height="7" rx="2.2" fill="currentColor" fill-opacity="0.2" stroke="currentColor" stroke-width="2.1"/></svg>"##;
const ICON_IMAGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="5" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><circle cx="9.2" cy="9.2" r="1.7" fill="currentColor"/><path d="m4.8 18.2 4.8-4.9a1.8 1.8 0 0 1 2.55 0l1.9 1.9 1.6-1.6a1.7 1.7 0 0 1 2.4 0l2.15 2.2" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_LAYOUT_DASHBOARD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="7.2" height="9" rx="2.8" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1"/><rect x="13.3" y="3.5" width="7.2" height="5.5" rx="2.5" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1"/><rect x="13.3" y="11.5" width="7.2" height="9" rx="2.8" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1"/><rect x="3.5" y="15" width="7.2" height="5.5" rx="2.5" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1"/></svg>"##;
const ICON_LIST: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="5" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.15"/><path d="M9.5 8.8h6.7M9.5 12h6.7M9.5 15.2h6.7" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/><circle cx="7" cy="8.8" r="1" fill="currentColor"/><circle cx="7" cy="12" r="1" fill="currentColor"/><circle cx="7" cy="15.2" r="1" fill="currentColor"/></svg>"##;
const ICON_LOCK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8 10.5V7.8a4 4 0 0 1 8 0v2.7" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><rect x="4.5" y="10.2" width="15" height="10.8" rx="4.4" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><circle cx="12" cy="15.5" r="1.45" fill="currentColor"/></svg>"##;
const ICON_LOG_IN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M13 4.2h3.2A4.3 4.3 0 0 1 20.5 8.5v7a4.3 4.3 0 0 1-4.3 4.3H13" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/><path d="M3.5 12h11M10.8 8.2 14.6 12l-3.8 3.8" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_LOG_OUT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M11 4.2H7.8A4.3 4.3 0 0 0 3.5 8.5v7a4.3 4.3 0 0 0 4.3 4.3H11" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/><path d="M9.5 12h11M16.8 8.2 20.6 12l-3.8 3.8" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_MAXIMIZE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="4" y="4" width="16" height="16" rx="4.8" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/></svg>"##;
const ICON_MESSAGE_SQUARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8.5 3.75h7A5.25 5.25 0 0 1 20.75 9v4.5a5.25 5.25 0 0 1-5.25 5.25h-5.3L5.4 21.1a.95.95 0 0 1-1.35-.86v-2.1A5.2 5.2 0 0 1 3.25 13.5V9A5.25 5.25 0 0 1 8.5 3.75Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/></svg>"##;
const ICON_MESSAGE_SQUARE_PLUS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M8.5 3.75h7A5.25 5.25 0 0 1 20.75 9v4.5a5.25 5.25 0 0 1-5.25 5.25h-5.3L5.4 21.1a.95.95 0 0 1-1.35-.86v-2.1A5.2 5.2 0 0 1 3.25 13.5V9A5.25 5.25 0 0 1 8.5 3.75Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><path d="M12 8.7v5.2M9.4 11.3h5.2" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_MIC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="8.2" y="3" width="7.6" height="11.5" rx="3.8" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.15"/><path d="M5.5 11.8a6.5 6.5 0 0 0 13 0M12 18.3V21M8.8 21h6.4" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_MIC_OFF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="8.2" y="3" width="7.6" height="11.5" rx="3.8" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M5.5 11.8a6.5 6.5 0 0 0 10.6 5M12 18.3V21M3.8 3.8l16.4 16.4" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_MINIMIZE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M5.5 12h13" stroke="currentColor" stroke-width="2.45" stroke-linecap="round"/></svg>"##;
const ICON_MINIMIZE2: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4.5 14.5h5v5M19.5 9.5h-5v-5M14.5 9.5l5.5-5.5M9.5 14.5 4 20" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_MONITOR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3" y="4" width="18" height="12.8" rx="4.4" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M8.5 20.5h7M12 16.8v3.7" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>"##;
const ICON_MOON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M19.8 14.5A8.2 8.2 0 0 1 9.5 4.2a8.2 8.2 0 1 0 10.3 10.3Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/></svg>"##;
const ICON_PALETTE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2a8.8 8.8 0 1 0 0 17.6c1.3 0 2.15-.85 2.15-1.95 0-.55-.22-1.05-.55-1.45-.32-.4-.5-.88-.5-1.4 0-1.1.9-2 2-2h2.25A3.45 3.45 0 0 0 20.8 10.55C20.8 6.45 16.85 3.2 12 3.2Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><circle cx="7.8" cy="11.4" r="1.25" fill="currentColor"/><circle cx="10.2" cy="7.6" r="1.25" fill="currentColor"/><circle cx="14.7" cy="7.8" r="1.25" fill="currentColor"/></svg>"##;
const ICON_PAPERCLIP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m19.2 11.4-7.6 7.6a5.1 5.1 0 0 1-7.2-7.2l8.2-8.2a3.4 3.4 0 0 1 4.8 4.8l-7.9 7.9a1.7 1.7 0 0 1-2.4-2.4l7-7" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_PENCIL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m14.8 5.2 4 4L9.2 18.8a3.2 3.2 0 0 1-1.5.85l-3.4.85.85-3.4c.14-.56.43-1.08.85-1.5l8.8-10.4Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><path d="M16.5 3.5a2.4 2.4 0 0 1 3.4 3.4l-1.1 1.1-4-4 1.7-0.5Z" fill="currentColor" fill-opacity="0.22"/></svg>"##;
const ICON_PIN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m14.2 4.3 5.5 5.5a1.5 1.5 0 0 1-.4 2.4l-2.6 1.2-1.8 3.2a1.4 1.4 0 0 1-2.2.3L7.1 11.3a1.4 1.4 0 0 1 .3-2.2l3.2-1.8 1.2-2.6a1.5 1.5 0 0 1 2.4-.4Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1" stroke-linejoin="round"/><path d="M9.6 14.4 4.2 19.8" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>"##;
const ICON_PLAY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M7.2 5.4c0-1.35 1.48-2.18 2.63-1.48l10.2 6.2a1.73 1.73 0 0 1 0 2.96l-10.2 6.2c-1.15.7-2.63-.13-2.63-1.48V5.4Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/></svg>"##;
const ICON_PLUG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M9 3.5v4.5M15 3.5v4.5M6.2 8h11.6v3.2a5.8 5.8 0 0 1-11.6 0V8Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" stroke-linejoin="round"/><path d="M12 17v3.8" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>"##;
const ICON_PLUS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 5.5v13M5.5 12h13" stroke="currentColor" stroke-width="2.45" stroke-linecap="round"/></svg>"##;
const ICON_QR_CODE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="6.8" height="6.8" rx="2.4" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1"/><rect x="13.7" y="3.5" width="6.8" height="6.8" rx="2.4" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1"/><rect x="3.5" y="13.7" width="6.8" height="6.8" rx="2.4" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1"/><rect x="13.7" y="13.7" width="3" height="3" rx="1" fill="currentColor"/><rect x="17.5" y="17.5" width="3" height="3" rx="1" fill="currentColor"/><circle cx="19" cy="15.2" r="1.2" fill="currentColor"/><circle cx="15.2" cy="19" r="1.2" fill="currentColor"/></svg>"##;
const ICON_REFRESH_CW: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M20 12a8 8 0 1 1-2.35-5.65L20 8.7M20 4.2v4.5h-4.5" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_SEARCH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="10.8" cy="10.8" r="7" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.2"/><path d="m16.1 16.1 4.2 4.2" stroke="currentColor" stroke-width="2.35" stroke-linecap="round"/></svg>"##;
const ICON_SEND: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M20.2 4.2 14.3 19.6a1.1 1.1 0 0 1-2.06-.06l-1.9-5.2-5.2-1.9a1.1 1.1 0 0 1-.06-2.06L20.2 4.2Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1" stroke-linejoin="round"/><path d="M10.4 13.6 19.8 4.2" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"/></svg>"##;
const ICON_SETTINGS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M10.3 3.4a1.9 1.9 0 0 1 3.4 0l.65 1.3a1.9 1.9 0 0 0 2.15 1l1.42-.35a1.9 1.9 0 0 1 2.2 2.2l-.35 1.42a1.9 1.9 0 0 0 1 2.15l1.3.65a1.9 1.9 0 0 1 0 3.4l-1.3.65a1.9 1.9 0 0 0-1 2.15l.35 1.42a1.9 1.9 0 0 1-2.2 2.2l-1.42-.35a1.9 1.9 0 0 0-2.15 1l-.65 1.3a1.9 1.9 0 0 1-3.4 0l-.65-1.3a1.9 1.9 0 0 0-2.15-1l-1.42.35a1.9 1.9 0 0 1-2.2-2.2l.35-1.42a1.9 1.9 0 0 0-1-2.15l-1.3-.65a1.9 1.9 0 0 1 0-3.4l1.3-.65a1.9 1.9 0 0 0 1-2.15l-.35-1.42a1.9 1.9 0 0 1 2.2-2.2l1.42.35a1.9 1.9 0 0 0 2.15-1l.65-1.3Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.05" stroke-linejoin="round"/><circle cx="12" cy="12" r="2.8" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-width="2.1"/></svg>"##;
const ICON_SHIELD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2 5.4 5.8a2.2 2.2 0 0 0-1.4 2.05v4.35c0 4.65 3.1 7.6 7.15 9.15a2.4 2.4 0 0 0 1.7 0c4.05-1.55 7.15-4.5 7.15-9.15V7.85A2.2 2.2 0 0 0 18.6 5.8L12 3.2Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/></svg>"##;
const ICON_SHIELD_ALERT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2 5.4 5.8a2.2 2.2 0 0 0-1.4 2.05v4.35c0 4.65 3.1 7.6 7.15 9.15a2.4 2.4 0 0 0 1.7 0c4.05-1.55 7.15-4.5 7.15-9.15V7.85A2.2 2.2 0 0 0 18.6 5.8L12 3.2Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><path d="M12 8.4v4.1" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><circle cx="12" cy="15.7" r="1.2" fill="currentColor"/></svg>"##;
const ICON_SHIELD_CHECK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2 5.4 5.8a2.2 2.2 0 0 0-1.4 2.05v4.35c0 4.65 3.1 7.6 7.15 9.15a2.4 2.4 0 0 0 1.7 0c4.05-1.55 7.15-4.5 7.15-9.15V7.85A2.2 2.2 0 0 0 18.6 5.8L12 3.2Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><path d="m8.8 12.3 2.2 2.2 4.3-4.4" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_SHIELD_OFF: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M12 3.2 5.4 5.8a2.2 2.2 0 0 0-1.4 2.05v4.35c0 4.65 3.1 7.6 7.15 9.15a2.4 2.4 0 0 0 1.7 0c4.05-1.55 7.15-4.5 7.15-9.15V7.85A2.2 2.2 0 0 0 18.6 5.8L12 3.2Z" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><path d="m4 4 16 16" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>"##;
const ICON_SLIDERS_HORIZONTAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M4 7.5h5M14.5 7.5H20M4 16.5h9M18.5 16.5H20" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><circle cx="11.75" cy="7.5" r="2.75" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-width="2.15"/><circle cx="15.75" cy="16.5" r="2.75" fill="currentColor" fill-opacity="0.22" stroke="currentColor" stroke-width="2.15"/></svg>"##;
const ICON_SPARKLES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M11.2 3.5c.3-.95 1.3-.95 1.6 0l1.45 4.4c.16.5.55.9 1.05 1.05l4.4 1.45c.95.3.95 1.3 0 1.6l-4.4 1.45c-.5.16-.9.55-1.05 1.05l-1.45 4.4c-.3.95-1.3.95-1.6 0l-1.45-4.4a1.65 1.65 0 0 0-1.05-1.05L4.3 12c-.95-.3-.95-1.3 0-1.6l4.4-1.45c.5-.16.9-.55 1.05-1.05l1.45-4.4Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1" stroke-linejoin="round"/><circle cx="19" cy="5.2" r="1.35" fill="currentColor"/><circle cx="5.2" cy="18.8" r="1.2" fill="currentColor"/></svg>"##;
const ICON_SQUARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="5" y="5" width="14" height="14" rx="4.2" fill="currentColor" fill-opacity="0.24" stroke="currentColor" stroke-width="2.15"/></svg>"##;
const ICON_SQUARE_TERMINAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="3.5" width="17" height="17" rx="5" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="m8 9.2 3.1 2.8L8 14.8M12.8 14.8h3.4" stroke="currentColor" stroke-width="2.15" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_SUN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="12" r="4.6" fill="currentColor" fill-opacity="0.2" stroke="currentColor" stroke-width="2.15"/><path d="M12 2.8v2M12 19.2v2M4.8 4.8l1.4 1.4M17.8 17.8l1.4 1.4M2.8 12h2M19.2 12h2M4.8 19.2l1.4-1.4M17.8 6.2l1.4-1.4" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/></svg>"##;
const ICON_TABLE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><rect x="3.5" y="4" width="17" height="16" rx="4.6" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15"/><path d="M3.8 9.5h16.4M3.8 14.8h16.4M9.8 9.5V20" stroke="currentColor" stroke-width="2.05"/></svg>"##;
const ICON_TERMINAL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="m5.5 7.5 5 4.5-5 4.5M12.5 16.5h6" stroke="currentColor" stroke-width="2.35" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
const ICON_TRIANGLE_ALERT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M9.75 4.9c1-1.75 3.5-1.75 4.5 0l6.4 11.2c.98 1.72-.26 3.9-2.25 3.9H5.6c-1.99 0-3.23-2.18-2.25-3.9l6.4-11.2Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/><path d="M12 9.4v3.8" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/><circle cx="12" cy="16.2" r="1.2" fill="currentColor"/></svg>"##;
const ICON_USER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="12" cy="8" r="4" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.15"/><path d="M5 19.8c.75-3.4 3.45-5.3 7-5.3s6.25 1.9 7 5.3" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.15" stroke-linecap="round"/></svg>"##;
const ICON_USERS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><circle cx="9.2" cy="8.2" r="3.4" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1"/><path d="M3.6 19.6c.65-3 2.85-4.7 5.6-4.7s4.95 1.7 5.6 4.7" fill="currentColor" fill-opacity="0.14" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"/><circle cx="16.6" cy="9.2" r="2.6" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.05"/><path d="M16.8 14.8c2 .35 3.5 1.75 4 4.2" stroke="currentColor" stroke-width="2.05" stroke-linecap="round"/></svg>"##;
const ICON_WRENCH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M14.7 6.3a4.9 4.9 0 0 1 5.6 5.6 4.9 4.9 0 0 1-6.25 1.55l-5.7 5.7a2.4 2.4 0 0 1-3.4-3.4l5.7-5.7A4.9 4.9 0 0 1 12.2 3.8l2.5 2.5Z" fill="currentColor" fill-opacity="0.16" stroke="currentColor" stroke-width="2.15" stroke-linejoin="round"/></svg>"##;
const ICON_ZAP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"><path d="M13.2 3.4 5.5 12.6a1.1 1.1 0 0 0 .85 1.8h4.85l-.8 6.2a1 1 0 0 0 1.75.78l6.9-9.18a1.1 1.1 0 0 0-.88-1.76h-4.6l.95-6.15a1 1 0 0 0-1.32-.89Z" fill="currentColor" fill-opacity="0.18" stroke="currentColor" stroke-width="2.1" stroke-linejoin="round"/></svg>"##;

/// Intercepta todos los `icons/*.svg` de `gpui_kit` para renderizarlos con el estilo
/// unificado "Cockpit Soft Duotone" en toda la app (macOS, Windows, Linux).
pub(crate) fn load_duotone_icon(path: &str) -> Option<&'static [u8]> {
    match path {
        "icons/arrow-down.svg" => Some(ICON_ARROW_DOWN),
        "icons/arrow-up.svg" => Some(ICON_ARROW_UP),
        "icons/arrow-up-right.svg" => Some(ICON_ARROW_UP_RIGHT),
        "icons/bell.svg" => Some(ICON_BELL),
        "icons/bot.svg" => Some(ICON_BOT),
        "icons/bug.svg" => Some(ICON_BUG),
        "icons/calendar.svg" => Some(ICON_CALENDAR),
        "icons/check.svg" => Some(ICON_CHECK),
        "icons/chevron-down.svg" => Some(ICON_CHEVRON_DOWN),
        "icons/chevron-left.svg" => Some(ICON_CHEVRON_LEFT),
        "icons/chevron-right.svg" => Some(ICON_CHEVRON_RIGHT),
        "icons/chevron-up.svg" => Some(ICON_CHEVRON_UP),
        "icons/circle-dollar-sign.svg" => Some(ICON_CIRCLE_DOLLAR),
        "icons/clock.svg" => Some(ICON_CLOCK),
        "icons/close.svg" => Some(ICON_CLOSE),
        "icons/copy.svg" => Some(ICON_COPY),
        "icons/cpu.svg" => Some(ICON_CPU),
        "icons/database.svg" => Some(ICON_DATABASE),
        "icons/delete.svg" | "icons/trash.svg" | "icons/trash-2.svg" => Some(TRASH_DUOTONE_SVG),
        "icons/download.svg" => Some(ICON_DOWNLOAD),
        "icons/external-link.svg" => Some(ICON_EXTERNAL_LINK),
        "icons/eye.svg" => Some(ICON_EYE),
        "icons/file-text.svg" => Some(ICON_FILE_TEXT),
        "icons/flame.svg" => Some(ICON_FLAME),
        "icons/folder.svg" => Some(FOLDER_DUOTONE_SVG),
        "icons/folder-open.svg" => Some(FOLDER_SOLID_SVG),
        "icons/folder-plus.svg" => Some(ICON_FOLDER_PLUS),
        "icons/git-compare.svg" => Some(ICON_GIT_COMPARE),
        "icons/headphones.svg" => Some(ICON_HEADPHONES),
        "icons/image.svg" => Some(ICON_IMAGE),
        "icons/inbox.svg" => Some(INBOX_DUOTONE_SVG),
        "icons/layout-dashboard.svg" => Some(ICON_LAYOUT_DASHBOARD),
        "icons/list.svg" => Some(ICON_LIST),
        "icons/lock.svg" => Some(ICON_LOCK),
        "icons/log-in.svg" => Some(ICON_LOG_IN),
        "icons/log-out.svg" => Some(ICON_LOG_OUT),
        "icons/maximize.svg" => Some(ICON_MAXIMIZE),
        "icons/message-square.svg" => Some(ICON_MESSAGE_SQUARE),
        "icons/message-square-plus.svg" => Some(ICON_MESSAGE_SQUARE_PLUS),
        "icons/mic.svg" => Some(ICON_MIC),
        "icons/mic-off.svg" => Some(ICON_MIC_OFF),
        "icons/minimize.svg" => Some(ICON_MINIMIZE),
        "icons/minimize-2.svg" => Some(ICON_MINIMIZE2),
        "icons/monitor.svg" => Some(ICON_MONITOR),
        "icons/moon.svg" => Some(ICON_MOON),
        "icons/palette.svg" => Some(ICON_PALETTE),
        "icons/panel-right-open.svg" => Some(PANEL_RIGHT_OPEN_DUOTONE_SVG),
        "icons/paperclip.svg" => Some(ICON_PAPERCLIP),
        "icons/pencil.svg" => Some(ICON_PENCIL),
        "icons/pin.svg" => Some(ICON_PIN),
        "icons/play.svg" => Some(ICON_PLAY),
        "icons/plug.svg" => Some(ICON_PLUG),
        "icons/plus.svg" => Some(ICON_PLUS),
        "icons/qr-code.svg" => Some(ICON_QR_CODE),
        "icons/refresh-cw.svg" => Some(ICON_REFRESH_CW),
        "icons/search.svg" => Some(ICON_SEARCH),
        "icons/send.svg" => Some(ICON_SEND),
        "icons/settings.svg" => Some(ICON_SETTINGS),
        "icons/shield.svg" => Some(ICON_SHIELD),
        "icons/shield-alert.svg" => Some(ICON_SHIELD_ALERT),
        "icons/shield-check.svg" => Some(ICON_SHIELD_CHECK),
        "icons/shield-off.svg" => Some(ICON_SHIELD_OFF),
        "icons/sliders-horizontal.svg" => Some(ICON_SLIDERS_HORIZONTAL),
        "icons/sparkles.svg" => Some(ICON_SPARKLES),
        "icons/square.svg" => Some(ICON_SQUARE),
        "icons/square-terminal.svg" => Some(ICON_SQUARE_TERMINAL),
        "icons/star.svg" => Some(STAR_DUOTONE_SVG),
        "icons/sun.svg" => Some(ICON_SUN),
        "icons/table.svg" => Some(ICON_TABLE),
        "icons/terminal.svg" => Some(ICON_TERMINAL),
        "icons/triangle-alert.svg" => Some(ICON_TRIANGLE_ALERT),
        "icons/user.svg" => Some(ICON_USER),
        "icons/users.svg" => Some(ICON_USERS),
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
            "icons/arrow-up.svg",
            "icons/arrow-up-right.svg",
            "icons/bell.svg",
            "icons/bot.svg",
            "icons/bug.svg",
            "icons/calendar.svg",
            "icons/check.svg",
            "icons/chevron-down.svg",
            "icons/chevron-left.svg",
            "icons/chevron-right.svg",
            "icons/chevron-up.svg",
            "icons/circle-dollar-sign.svg",
            "icons/clock.svg",
            "icons/close.svg",
            "icons/copy.svg",
            "icons/cpu.svg",
            "icons/database.svg",
            "icons/delete.svg",
            "icons/download.svg",
            "icons/external-link.svg",
            "icons/eye.svg",
            "icons/file-text.svg",
            "icons/flame.svg",
            "icons/folder.svg",
            "icons/folder-open.svg",
            "icons/folder-plus.svg",
            "icons/git-compare.svg",
            "icons/headphones.svg",
            "icons/image.svg",
            "icons/inbox.svg",
            "icons/layout-dashboard.svg",
            "icons/list.svg",
            "icons/lock.svg",
            "icons/log-in.svg",
            "icons/log-out.svg",
            "icons/maximize.svg",
            "icons/message-square.svg",
            "icons/message-square-plus.svg",
            "icons/mic.svg",
            "icons/mic-off.svg",
            "icons/minimize.svg",
            "icons/minimize-2.svg",
            "icons/monitor.svg",
            "icons/moon.svg",
            "icons/palette.svg",
            "icons/panel-right-open.svg",
            "icons/paperclip.svg",
            "icons/pencil.svg",
            "icons/pin.svg",
            "icons/play.svg",
            "icons/plug.svg",
            "icons/plus.svg",
            "icons/qr-code.svg",
            "icons/refresh-cw.svg",
            "icons/search.svg",
            "icons/send.svg",
            "icons/settings.svg",
            "icons/shield.svg",
            "icons/shield-alert.svg",
            "icons/shield-check.svg",
            "icons/shield-off.svg",
            "icons/sliders-horizontal.svg",
            "icons/sparkles.svg",
            "icons/square.svg",
            "icons/square-terminal.svg",
            "icons/star.svg",
            "icons/sun.svg",
            "icons/table.svg",
            "icons/terminal.svg",
            "icons/triangle-alert.svg",
            "icons/user.svg",
            "icons/users.svg",
            "icons/wrench.svg",
            "icons/zap.svg",
        ];

        for path in all_icon_paths {
            let bytes = load_duotone_icon(path)
                .unwrap_or_else(|| panic!("missing duotone icon for {path}"));
            let parsed = renderer
                .parse_svg(bytes)
                .unwrap_or_else(|e| panic!("failed to parse SVG {path}: {e}"));
            let img = renderer
                .render_parsed(&parsed, gpui::SvgSize::ExactSize(target))
                .unwrap_or_else(|e| panic!("failed to rasterize SVG {path}: {e}"));
            let rgba = img.as_bytes(0).expect("frame 0 bytes");
            let visible = rgba.chunks_exact(4).filter(|px| px[3] > 20).count();
            assert!(visible > 15, "icon {path} rasterized nearly empty ({visible} px)");
        }

        for (label, bytes) in [
            ("todo_duotone", TODO_CHECK_DUOTONE_SVG),
            ("todo_solid", TODO_CHECK_SOLID_SVG),
            ("star_duotone", STAR_DUOTONE_SVG),
            ("star_solid", STAR_SOLID_SVG),
            ("inbox_duotone", INBOX_DUOTONE_SVG),
            ("inbox_solid", INBOX_SOLID_SVG),
            ("inbox_restore", INBOX_RESTORE_DUOTONE_SVG),
            ("trash_duotone", TRASH_DUOTONE_SVG),
            ("trash_solid", TRASH_SOLID_SVG),
            ("folder_duotone", FOLDER_DUOTONE_SVG),
            ("folder_solid", FOLDER_SOLID_SVG),
            ("panel_left_open", PANEL_LEFT_OPEN_DUOTONE_SVG),
            ("panel_left_closed", PANEL_LEFT_CLOSED_DUOTONE_SVG),
            ("panel_right_open", PANEL_RIGHT_OPEN_DUOTONE_SVG),
            ("panel_right_closed", PANEL_RIGHT_CLOSED_DUOTONE_SVG),
            ("live_voice_wave", LIVE_VOICE_WAVE_DUOTONE_SVG),
            ("compass", COMPASS_DUOTONE_SVG),
            ("speaker_on", SPEAKER_ON_DUOTONE_SVG),
            ("speaker_off", SPEAKER_OFF_DUOTONE_SVG),
        ] {
            let parsed = renderer
                .parse_svg(bytes)
                .unwrap_or_else(|e| panic!("failed to parse custom SVG {label}: {e}"));
            let img = renderer
                .render_parsed(&parsed, gpui::SvgSize::ExactSize(target))
                .unwrap_or_else(|e| panic!("failed to rasterize custom SVG {label}: {e}"));
            let rgba = img.as_bytes(0).expect("frame 0 bytes");
            let visible = rgba.chunks_exact(4).filter(|px| px[3] > 20).count();
            assert!(visible > 15, "custom icon {label} rasterized nearly empty ({visible} px)");
        }
    }
}
