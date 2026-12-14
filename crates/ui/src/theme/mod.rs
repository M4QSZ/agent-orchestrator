//! Sistema modular de paletas y tokens visuales de Cockpit (18 presets en 5 categorías).
//!
//! Estructura del módulo (archivos cohesivos <= 300 líneas):
//! - [`presets`]: catálogo de 23 paletas (`ThemePreset`, `ThemeCategory`, `ThemeSpec`).
//! - [`apply`]: motor de aplicación sobre `gpui-kit::Theme`, acento monocromo y snapshot global
//!   [`ActivePalette`] consumido por popovers, diffs, anillos de cuota y tarjetas flotantes.
//! - [`tests`]: verificación de las 23 paletas, redondeos de ID y contraste WCAG >= 4.5:1.

mod apply;
pub(crate) mod controls;
pub(crate) mod motion;
mod presets;
mod suite_presets;
pub(crate) mod selector;
mod presets_catalog;
mod presets_catalog_warm;
mod transform;

#[cfg(test)]
mod tests;

/// Fuente monoespaciada nativa del sistema operativo para código, diffs y códigos OTP.
#[cfg(target_os = "windows")]
pub(crate) const MONO_FONT: &str = "Consolas";
#[cfg(target_os = "macos")]
pub(crate) const MONO_FONT: &str = "Menlo";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) const MONO_FONT: &str = "DejaVu Sans Mono";

/// Escala concéntrica unificada de esquinas derivada del marco de 26pt de ventana.
/// Cada nivel resta el margen/padding contenedor (`26 → 18 → 14 → 10 → 6`) para lograr
/// geometría visual 100% cohesiva en paneles, modales, popovers, tarjetas y controles.
#[allow(dead_code)]
pub(crate) mod radius {
    use gpui::{Pixels, px};

    /// Marco exterior de la ventana en modo ventana (macOS / Linux CSD / Windows).
    pub(crate) const WINDOW: f32 = 26.0;
    /// Paneles flotantes principales con margen de 8px dentro de la ventana de 26pt:
    /// sidebar, panel derecho, modales flotantes, drawer de worktree y compositores.
    pub(crate) const PANEL: f32 = 18.0;
    /// Encabezado interno recortado dentro de un `PANEL` con borde de 1px (`PANEL - 1`).
    pub(crate) const PANEL_INNER: f32 = 17.0;
    /// Superficies elevadas secundarias, popovers, burbujas, hover cards y tarjetas de sección (`18 - 4`).
    pub(crate) const SURFACE: f32 = 14.0;
    /// Encabezado/pie interno recortado dentro de una `SURFACE` con borde de 1px (`SURFACE - 1`).
    pub(crate) const SURFACE_INNER: f32 = 13.0;
    /// Controles, filas de menú/sidebar, inputs, tiles anidados y tooltips simples (`18 - 8` y `14 - 4`).
    pub(crate) const CONTROL: f32 = 10.0;
    /// Encabezado/pie interno recortado dentro de un `CONTROL` con borde de 1px (`CONTROL - 1`).
    pub(crate) const CONTROL_INNER: f32 = 9.0;
    /// Bloques compactos, código inline, chips pequeños y botones densos (`10 - 4`).
    pub(crate) const COMPACT: f32 = 6.0;
    /// Insignias micro, barras y miniaturas de vista previa.
    pub(crate) const MICRO: f32 = 4.0;

    #[inline]
    pub(crate) fn window() -> Pixels {
        px(WINDOW)
    }
    #[inline]
    pub(crate) fn panel() -> Pixels {
        crate::readability::ui_px(PANEL)
    }
    #[inline]
    pub(crate) fn panel_inner() -> Pixels {
        crate::readability::ui_px(PANEL_INNER)
    }
    #[inline]
    pub(crate) fn surface() -> Pixels {
        crate::readability::ui_px(SURFACE)
    }
    #[inline]
    pub(crate) fn surface_inner() -> Pixels {
        crate::readability::ui_px(SURFACE_INNER)
    }
    #[inline]
    pub(crate) fn control() -> Pixels {
        crate::readability::ui_px(CONTROL)
    }
    #[inline]
    pub(crate) fn control_inner() -> Pixels {
        crate::readability::ui_px(CONTROL_INNER)
    }
    #[inline]
    pub(crate) fn compact() -> Pixels {
        crate::readability::ui_px(COMPACT)
    }
    #[inline]
    pub(crate) fn micro() -> Pixels {
        crate::readability::ui_px(MICRO)
    }
}

pub(crate) use apply::{
    ActivePalette, DEFAULT_GLASS_OPACITY_PCT, MAX_GLASS_OPACITY_PCT, MIN_GLASS_OPACITY_PCT,
    apply_codex_dark_theme, apply_theme_preset_full, clamp_glass_opacity_pct, current_palette,
    glass_opacity_t, hex_hsla, rgba_with_alpha,
};
pub(crate) use presets::{ThemeCategory, ThemePreset};
pub(crate) use transform::resolve_theme_spec;
