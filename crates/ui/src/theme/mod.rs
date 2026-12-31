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
pub(crate) mod warm_filter;

#[cfg(test)]
mod tests;

/// Fuente única de toda la interfaz de Cockpit (UI, encabezados, etiquetas y código).
pub(crate) const UI_FONT: &str = "Plus Jakarta Sans";

/// Alias unificado hacia Plus Jakarta Sans para bloques técnicos, diffs y códigos OTP.
pub(crate) const MONO_FONT: &str = "Plus Jakarta Sans";

/// System font fallback for keyboard shortcut glyphs (`⌘`, `⌃`, `⇧`, `⌥`, `↵`) missing from Plus Jakarta Sans.
pub(crate) const SHORTCUT_FONT: &str = if cfg!(target_os = "macos") {
    ".AppleSystemUIFont"
} else if cfg!(target_os = "windows") {
    "Segoe UI Symbol"
} else {
    "sans-serif"
};

/// Registra los 6 pesos estáticos de Plus Jakarta Sans (Light..ExtraBold) en el sistema de texto de GPUI.
pub(crate) fn register_fonts(cx: &mut gpui::App) {
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = vec![
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../assets/fonts/PlusJakartaSans-Light.ttf"
        )),
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../assets/fonts/PlusJakartaSans-Regular.ttf"
        )),
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../assets/fonts/PlusJakartaSans-Medium.ttf"
        )),
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../assets/fonts/PlusJakartaSans-SemiBold.ttf"
        )),
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../assets/fonts/PlusJakartaSans-Bold.ttf"
        )),
        std::borrow::Cow::Borrowed(include_bytes!(
            "../../assets/fonts/PlusJakartaSans-ExtraBold.ttf"
        )),
    ];
    let _ = cx.text_system().add_fonts(fonts);
}

/// Escala tipográfica unificada en píxeles lógicos escalados por `readability::ui_px`.
#[allow(dead_code)]
pub(crate) mod type_scale {
    use gpui::Pixels;

    pub(crate) const CAPTION: f32 = 11.0;
    pub(crate) const BODY_SM: f32 = 12.5;
    pub(crate) const BODY: f32 = 13.5;
    pub(crate) const SUBTITLE: f32 = 15.0;
    pub(crate) const TITLE: f32 = 17.0;
    pub(crate) const HEADING: f32 = 20.0;
    pub(crate) const HERO: f32 = 24.0;

    #[inline]
    pub(crate) fn caption() -> Pixels {
        crate::readability::ui_px(CAPTION)
    }
    #[inline]
    pub(crate) fn body_sm() -> Pixels {
        crate::readability::ui_px(BODY_SM)
    }
    #[inline]
    pub(crate) fn body() -> Pixels {
        crate::readability::ui_px(BODY)
    }
    #[inline]
    pub(crate) fn subtitle() -> Pixels {
        crate::readability::ui_px(SUBTITLE)
    }
    #[inline]
    pub(crate) fn title() -> Pixels {
        crate::readability::ui_px(TITLE)
    }
    #[inline]
    pub(crate) fn heading() -> Pixels {
        crate::readability::ui_px(HEADING)
    }
    #[inline]
    pub(crate) fn hero() -> Pixels {
        crate::readability::ui_px(HERO)
    }
}

/// Escala concéntrica unificada de esquinas derivada del marco de 26pt de ventana.
/// Cada nivel resta el margen/padding contenedor (`26 → 20 → 16 → 12 → 10 → 8`) para lograr
/// geometría visual generosa y 100% cohesiva en paneles, modales, popovers, tarjetas y controles.
#[allow(dead_code)]
pub(crate) mod radius {
    use gpui::{Pixels, px};

    /// Marco exterior de la ventana en modo ventana (macOS / Linux CSD / Windows).
    pub(crate) const WINDOW: f32 = 26.0;
    /// Paneles flotantes principales con margen dentro de la ventana de 26pt:
    /// sidebar, panel derecho, modales flotantes, drawer de worktree y compositores.
    pub(crate) const PANEL: f32 = 20.0;
    /// Encabezado interno recortado dentro de un `PANEL` con borde de 1px (`PANEL - 1`).
    pub(crate) const PANEL_INNER: f32 = 19.0;
    /// Superficies elevadas secundarias, popovers, burbujas, hover cards y tarjetas de sección (`20 - 4`).
    pub(crate) const SURFACE: f32 = 16.0;
    /// Encabezado/pie interno recortado dentro de una `SURFACE` con borde de 1px (`SURFACE - 1`).
    pub(crate) const SURFACE_INNER: f32 = 15.0;
    /// Controles, filas de menú/sidebar, inputs, tiles anidados y tooltips simples (`20 - 8` y `16 - 4`).
    pub(crate) const CONTROL: f32 = 12.0;
    /// Encabezado/pie interno recortado dentro de un `CONTROL` con borde de 1px (`CONTROL - 1`).
    pub(crate) const CONTROL_INNER: f32 = 11.0;
    /// Bloques compactos, código inline, chips pequeños y botones densos (`12 - 2`).
    pub(crate) const COMPACT: f32 = 10.0;
    /// Insignias micro, barras y miniaturas de vista previa.
    pub(crate) const MICRO: f32 = 8.0;
    /// Cápsulas y botones completamente redondeados.
    pub(crate) const PILL: f32 = 9999.0;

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
    #[inline]
    pub(crate) fn pill() -> Pixels {
        px(PILL)
    }
}

pub(crate) use apply::{
    ActivePalette, DEFAULT_GLASS_OPACITY_PCT, MAX_GLASS_OPACITY_PCT, MIN_GLASS_OPACITY_PCT,
    apply_codex_dark_theme, apply_theme_preset_full, clamp_glass_opacity_pct, current_palette,
    glass_opacity_t, hex_hsla, rgba_with_alpha,
};
#[allow(unused_imports)]
pub(crate) use presets::{ThemeCategory, ThemePreset, signature_hues};
pub(crate) use transform::resolve_theme_spec;
