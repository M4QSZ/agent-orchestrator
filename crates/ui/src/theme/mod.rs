//! Sistema modular de paletas y tokens visuales de Cockpit (18 presets en 4 categorías).
//!
//! Estructura del módulo (archivos cohesivos <= 300 líneas):
//! - [`presets`]: catálogo de 18 paletas (`ThemePreset`, `ThemeCategory`, `ThemeSpec`).
//! - [`apply`]: motor de aplicación sobre `gpui-kit::Theme`, acento monocromo y snapshot global
//!   [`ActivePalette`] consumido por popovers, diffs, anillos de cuota y tarjetas flotantes.
//! - [`tests`]: verificación de las 18 paletas, redondeos de ID y contraste WCAG >= 4.5:1.

mod apply;
mod presets;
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

pub(crate) use apply::{
    ActivePalette, DEFAULT_GLASS_OPACITY_PCT, apply_codex_dark_theme, apply_theme_preset_full,
    clamp_glass_opacity_pct, current_palette, hex_hsla, hex_rgba, rgba_with_alpha,
};
pub(crate) use presets::{ThemeCategory, ThemePreset, ThemeSpec};
pub(crate) use transform::resolve_theme_spec;
