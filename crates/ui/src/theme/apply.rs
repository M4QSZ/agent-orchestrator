//! Aplicación de paletas sobre `gpui-kit::Theme` y snapshot global `ActivePalette`.

use std::sync::{LazyLock, RwLock};

use gpui::{Background, Hsla, Rgba, hsla, linear_color_stop, linear_gradient, rgb, rgba};
use gpui_kit::component::{Theme, ThemeMode};

/// Opacidad mínima del modo vidrio líquido (Líquido = 20%, máxima translucidez).
pub(crate) const MIN_GLASS_OPACITY_PCT: u8 = 20;
/// Opacidad máxima del modo vidrio líquido (Esmerilado = 95%).
pub(crate) const MAX_GLASS_OPACITY_PCT: u8 = 95;
/// Opacidad por defecto (%) del modo vidrio líquido (55% = Equilibrado).
pub(crate) const DEFAULT_GLASS_OPACITY_PCT: u8 = 55;

/// Normaliza el porcentaje de opacidad de vidrio al rango `20..=95` (`0` -> defecto `55`).
pub(crate) fn clamp_glass_opacity_pct(raw: u8) -> u8 {
    if raw == 0 {
        DEFAULT_GLASS_OPACITY_PCT
    } else {
        raw.clamp(MIN_GLASS_OPACITY_PCT, MAX_GLASS_OPACITY_PCT)
    }
}

/// Convierte un porcentaje de opacidad de vidrio a un factor normalizado `0.0..=1.0`.
#[inline]
pub(crate) fn glass_opacity_t(opacity_pct: u8) -> f32 {
    let pct = clamp_glass_opacity_pct(opacity_pct);
    (f32::from(pct - MIN_GLASS_OPACITY_PCT)
        / f32::from(MAX_GLASS_OPACITY_PCT - MIN_GLASS_OPACITY_PCT))
    .clamp(0.0, 1.0)
}

/// Calcula los alphas `(fondo_chat_y_hubs, sidebar)` para modo opaco o vidrio líquido.
///
/// Jerarquía óptica de 2 profundidades en todo el rango `20%..=95%`:
/// - **Sidebar / paneles laterales**: translucidez aérea de vidrio líquido para dejar pasar
///   luz y profundidad del escritorio sin comprometer la legibilidad.
/// - **Chat y Hubs**: lienzo translúcido equilibrado (`0.34..0.90` nativo, `0.40..0.92` fallback).
pub(crate) fn glass_surface_alphas_for(
    glass: bool,
    opacity_pct: u8,
    native_glass: bool,
) -> (f32, f32) {
    if !glass {
        return (1.0, 1.0);
    }
    let t = glass_opacity_t(opacity_pct);
    if native_glass {
        let bg_a = (0.34 + 0.56 * t).clamp(0.34, 0.90);
        let sidebar_a = (0.10 + 0.36 * t).clamp(0.10, 0.46);
        (bg_a, sidebar_a)
    } else {
        let bg_a = (0.40 + 0.52 * t).clamp(0.40, 0.92);
        let sidebar_a = (0.18 + 0.38 * t).clamp(0.18, 0.56);
        (bg_a, sidebar_a)
    }
}

/// Calcula los alphas `(fondo_principal, sidebar)` usando la capacidad nativa del SO actual.
pub(crate) fn glass_surface_alphas(glass: bool, opacity_pct: u8) -> (f32, f32) {
    glass_surface_alphas_for(
        glass,
        opacity_pct,
        crate::macos_glass::has_native_glass_view(),
    )
}

use super::presets::ThemePreset;
#[cfg(test)]
use super::presets::ThemeSpec;
use super::transform::{ensure_contrast, rel_luminance, resolve_theme_spec};
#[cfg(test)]
use super::transform::{contrast_ratio, monochrome_spec};

/// Convierte un color hexadecimal `0xRRGGBB` y una opacidad `a` (`0.0..=1.0`) a [`Hsla`].
pub(crate) fn hex_hsla(v: u32, a: f32) -> Hsla {
    let r = ((v >> 16) & 0xff) as f32 / 255.0;
    let g = ((v >> 8) & 0xff) as f32 / 255.0;
    let b = (v & 0xff) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d == 0.0 {
        return hsla(0.0, 0.0, l, a);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h /= 6.0;
    hsla(h, s, l, a)
}

/// Convierte un color hexadecimal `0xRRGGBB` a [`Rgba`] opaco.
#[allow(dead_code)]
pub(crate) fn hex_rgba(v: u32) -> Rgba {
    rgb(v)
}

/// Convierte `0xRRGGBB` + `alpha` (`0.0..=1.0`) a [`Rgba`].
pub(crate) fn rgba_with_alpha(v: u32, alpha: f32) -> Rgba {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    rgba((v << 8) | a)
}

/// Mezcla linealmente dos colores `0xRRGGBB` (`t = 0.0` -> `a`, `t = 1.0` -> `b`).
pub(crate) fn blend_hex(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xff) as f32;
        let cb = ((b >> shift) & 0xff) as f32;
        (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Colores efectivos resueltos del tema activo (disponibles en cualquier vista o helper sin `&App`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct ActivePalette {
    pub(crate) preset: ThemePreset,
    pub(crate) is_dark: bool,
    pub(crate) monochrome: bool,
    pub(crate) high_contrast: bool,
    pub(crate) glass: bool,
    pub(crate) glass_opacity_pct: u8,
    pub(crate) card: Rgba,
    pub(crate) popover: Rgba,
    pub(crate) border: Rgba,
    pub(crate) hairline: Rgba,
    pub(crate) row_hover: Rgba,
    pub(crate) row_active: Rgba,
    pub(crate) row_active_border: Rgba,
    pub(crate) pill_bg: Rgba,
    pub(crate) pill_active_bg: Rgba,
    pub(crate) fg: Rgba,
    pub(crate) primary: Rgba,
    pub(crate) primary_fg: Rgba,
    #[allow(dead_code)]
    pub(crate) primary_hex: u32,
    #[allow(dead_code)]
    pub(crate) accent_tint: Rgba,
    #[allow(dead_code)]
    pub(crate) accent_border: Rgba,
    #[allow(dead_code)]
    pub(crate) surface_tint: Rgba,
    pub(crate) ok: Rgba,
    pub(crate) warn: Rgba,
    pub(crate) err: Rgba,
    pub(crate) sel: Rgba,
    pub(crate) ok_hex: u32,
    pub(crate) warn_hex: u32,
    pub(crate) err_hex: u32,
    pub(crate) sel_hex: u32,
}

impl ActivePalette {
    #[inline]
    fn glass_t(&self) -> f32 {
        glass_opacity_t(self.glass_opacity_pct)
    }

    #[inline]
    fn lift_rgba(color: Rgba, _is_dark: bool, amount: f32) -> Rgba {
        let k = amount.clamp(0.0, 1.0);
        Rgba::new(
            color.red + (1.0 - color.red) * k,
            color.green + (1.0 - color.green) * k,
            color.blue + (1.0 - color.blue) * k,
            color.alpha,
        )
    }

    #[inline]
    fn blend_rgba(a: Rgba, b: Rgba, t: f32) -> Rgba {
        let k = t.clamp(0.0, 1.0);
        Rgba::new(
            a.red + (b.red - a.red) * k,
            a.green + (b.green - a.green) * k,
            a.blue + (b.blue - a.blue) * k,
            a.alpha,
        )
    }

    #[inline]
    fn rgba_chroma(c: Rgba) -> f32 {
        c.red.max(c.green).max(c.blue) - c.red.min(c.green).min(c.blue)
    }

    pub(crate) fn menu_surface(&self) -> Rgba {
        let base = if self.glass && !self.high_contrast {
            Self::blend_rgba(self.popover, self.panel_tint_base(), 0.42)
        } else {
            self.popover
        };
        self.glass_surface(base, 0.90)
    }

    /// Theme-harmonized base color for floating Liquid Glass side panels (sidebar & right panel).
    /// Anchors on `surface_tint` + chroma-weighted `primary` hue so dark and light presets visibly
    /// tint their frosted panels to match the active theme while neutral/monochrome themes stay clean.
    #[inline]
    fn panel_tint_base(&self) -> Rgba {
        if self.monochrome {
            self.card
        } else if self.is_dark {
            let base = Self::blend_rgba(self.card, self.surface_tint, 0.65);
            let extra = (Self::rgba_chroma(self.primary) * 0.12).clamp(0.0, 0.08);
            Self::blend_rgba(base, self.primary, extra)
        } else {
            let extra = (Self::rgba_chroma(self.primary) * 0.08).clamp(0.0, 0.05);
            Self::blend_rgba(self.surface_tint, self.primary, extra)
        }
    }

    /// Borde especular nítido de vidrio líquido para tarjetas, popovers, hubs y cápsulas.
    pub(crate) fn glass_border(&self) -> Rgba {
        if self.glass && !self.high_contrast {
            if self.is_dark {
                rgba(0xffffff2c)
            } else {
                rgba(0x00000028)
            }
        } else {
            self.border
        }
    }

    /// Borde especular sutil para el compositor y controles flotantes: refleja el color del tema.
    pub(crate) fn glass_composer_border(&self) -> Rgba {
        if self.glass && !self.high_contrast {
            let p = self.primary;
            if self.is_dark {
                if self.monochrome {
                    Rgba::new(0.84, 0.85, 0.89, 0.22)
                } else {
                    Rgba::new(
                        (0.45 + p.red * 0.55).min(1.0),
                        (0.45 + p.green * 0.55).min(1.0),
                        (0.45 + p.blue * 0.55).min(1.0),
                        0.28,
                    )
                }
            } else if self.monochrome {
                Rgba::new(self.fg.red, self.fg.green, self.fg.blue, 0.18)
            } else {
                Rgba::new(
                    (self.fg.red * 0.45 + p.red * 0.55).min(1.0),
                    (self.fg.green * 0.45 + p.green * 0.55).min(1.0),
                    (self.fg.blue * 0.45 + p.blue * 0.55).min(1.0),
                    0.26,
                )
            }
        } else {
            self.border
        }
    }

    /// Marco fino para paneles flotantes principales (sidebar, panel derecho).
    /// Cuando la vista nativa del SO provee su propio bisel óptico evita bordes duplicados;
    /// en Windows, Linux y macOS clásico pinta un bisel nítido armonizado con el tema activo.
    pub(crate) fn glass_panel_border(&self) -> Rgba {
        if self.glass && !self.high_contrast {
            if crate::macos_glass::has_native_glass_view() {
                return rgba(0x00000000);
            }
            if self.monochrome {
                if self.is_dark { rgba(0xffffff28) } else { rgba(0x0000002c) }
            } else if self.is_dark {
                let rim = Self::blend_rgba(Rgba::new(1.0, 1.0, 1.0, 1.0), self.primary, 0.28);
                Rgba { alpha: 0.18, ..rim }
            } else {
                let rim = Self::blend_rgba(self.fg, self.primary, 0.32);
                Rgba { alpha: 0.18, ..rim }
            }
        } else {
            self.border
        }
    }

    /// Shared Liquid Glass lens for floating side panels on Windows & Linux (rendered inside
    /// rounded cutouts punched out of the deeper center backdrop, matching macOS's `CAShapeLayer`
    /// + `NSGlassEffectView` 2-depth hierarchy): noticeably more translucent than the center so
    /// the sidebar and right panel pick up the blurred wallpaper hue while staying theme-tinted.
    pub(super) fn simulated_lens_stops(&self, t: f32) -> (Rgba, Rgba) {
        let u = if cfg!(target_os = "windows") {
            t * t * (3.0 - 2.0 * t)
        } else {
            t
        };
        let tint = self.panel_tint_base();
        if self.is_dark {
            // Match macOS dark Liquid Glass smoked tint: deep theme-tinted glass over the blurred
            // desktop/wallpaper (never washed gray) while clearly carrying each theme's hue.
            let top_a = (0.56 + 0.16 * u).clamp(0.56, 0.72);
            let bot_a = (0.50 + 0.16 * u).clamp(0.50, 0.66);
            (
                Rgba { alpha: top_a, ..Self::lift_rgba(tint, true, 0.03) },
                Rgba { alpha: bot_a, ..tint },
            )
        } else {
            let top_a = (0.48 + 0.20 * u).clamp(0.48, 0.68);
            let bot_a = (0.42 + 0.20 * u).clamp(0.42, 0.62);
            (
                Rgba { alpha: top_a, ..Self::lift_rgba(tint, false, 0.32) },
                Rgba { alpha: bot_a, ..Self::lift_rgba(tint, false, 0.14) },
            )
        }
    }

    /// Material de vidrio líquido para la barra lateral izquierda flotante:
    /// combina el desenfoque nativo del SO con un brillo especular superior sutil en todo `20%..=95%`.
    pub(crate) fn glass_sidebar_bg(&self) -> Background {
        if self.glass && !self.high_contrast {
            let t = self.glass_t();
            let native = crate::macos_glass::has_native_glass_view();
            let (top, bot) = if native {
                let tint = self.panel_tint_base();
                if self.is_dark {
                    let top_a = (0.08 + 0.20 * t).clamp(0.08, 0.28);
                    let bot_a = (0.04 + 0.16 * t).clamp(0.04, 0.20);
                    (
                        Rgba { alpha: top_a, ..Self::lift_rgba(tint, true, 0.16) },
                        Rgba { alpha: bot_a, ..tint },
                    )
                } else {
                    let top_a = (0.12 + 0.22 * t).clamp(0.12, 0.34);
                    let bot_a = (0.07 + 0.18 * t).clamp(0.07, 0.25);
                    (
                        Rgba { alpha: top_a, ..Self::lift_rgba(tint, false, 0.36) },
                        Rgba { alpha: bot_a, ..Self::lift_rgba(tint, false, 0.14) },
                    )
                }
            } else {
                self.simulated_lens_stops(t)
            };
            linear_gradient(
                165.,
                linear_color_stop(top, 0.0),
                linear_color_stop(bot, 1.0),
            )
        } else {
            self.card.into()
        }
    }

    /// Material de vidrio líquido para el panel lateral derecho flotante:
    /// gradiente luminoso armonizado (`+0.03` alpha sobre el sidebar) para lectura nítida de código/diff.
    pub(crate) fn glass_panel_bg(&self) -> Background {
        if self.glass && !self.high_contrast {
            let t = self.glass_t();
            let native = crate::macos_glass::has_native_glass_view();
            let (top, bot) = if native {
                let tint = self.panel_tint_base();
                if self.is_dark {
                    let top_a = (0.11 + 0.20 * t).clamp(0.11, 0.31);
                    let bot_a = (0.07 + 0.16 * t).clamp(0.07, 0.23);
                    (
                        Rgba { alpha: top_a, ..Self::lift_rgba(tint, true, 0.16) },
                        Rgba { alpha: bot_a, ..tint },
                    )
                } else {
                    let top_a = (0.15 + 0.22 * t).clamp(0.15, 0.37);
                    let bot_a = (0.10 + 0.18 * t).clamp(0.10, 0.28);
                    (
                        Rgba { alpha: top_a, ..Self::lift_rgba(tint, false, 0.36) },
                        Rgba { alpha: bot_a, ..Self::lift_rgba(tint, false, 0.14) },
                    )
                }
            } else {
                self.simulated_lens_stops(t)
            };
            linear_gradient(
                165.,
                linear_color_stop(top, 0.0),
                linear_color_stop(bot, 1.0),
            )
        } else {
            self.card.into()
        }
    }

    /// Capa 3: Popovers y menús flotantes sobre texto (vidrio líquido luminoso y legible).
    pub(crate) fn glass_surface(&self, color: Rgba, min_alpha: f32) -> Rgba {
        if self.glass && !self.high_contrast {
            let t = self.glass_t();
            let floor_a = (min_alpha + 0.01).clamp(0.86, 0.94);
            let ceil_a = (min_alpha + 0.08).clamp(0.95, 0.98);
            let lifted = Self::lift_rgba(color, self.is_dark, if self.is_dark { 0.05 } else { 0.16 });
            Rgba {
                alpha: (floor_a + (ceil_a - floor_a).max(0.0) * t).clamp(0.0, 1.0),
                ..lifted
            }
        } else {
            color
        }
    }

    /// Cards inside an already tinted side panel need less fill than chat cards.
    pub(crate) fn glass_panel_card_bg(&self) -> Rgba {
        let mut color = self.glass_card_bg();
        if self.glass && !self.high_contrast {
            color.alpha *= if self.is_dark { 0.34 } else { 0.42 };
        }
        color
    }

    /// Capa 1: Tarjetas integradas en el feed (Lista de tareas, pasos, timeline).
    pub(crate) fn glass_card_bg(&self) -> Rgba {
        if self.glass && !self.high_contrast {
            let t = self.glass_t();
            let lifted = Self::lift_rgba(self.card, self.is_dark, if self.is_dark { 0.07 } else { 0.22 });
            let alpha = if self.is_dark {
                (0.30 + 0.38 * t).clamp(0.30, 0.68)
            } else {
                (0.40 + 0.36 * t).clamp(0.40, 0.76)
            };
            Rgba { alpha, ..lifted }
        } else {
            self.card
        }
    }

    /// Tarjetas de Project Hub y vistas de hub: vidrio líquido traslúcido y legible.
    pub(crate) fn glass_hub_card_bg(&self) -> Rgba {
        if self.glass && !self.high_contrast {
            let t = self.glass_t();
            let lifted = Self::lift_rgba(self.card, self.is_dark, if self.is_dark { 0.05 } else { 0.18 });
            let alpha = if self.is_dark {
                (0.42 + 0.36 * t).clamp(0.42, 0.78)
            } else {
                (0.50 + 0.32 * t).clamp(0.50, 0.82)
            };
            Rgba { alpha, ..lifted }
        } else {
            self.card
        }
    }

    /// Superficie principal de modales/hubs flotantes (Apariencia, Proyectos, Bridges, etc.):
    /// profundidad luminosa de vidrio líquido sobre el chat.
    pub(crate) fn glass_hub_modal_bg(&self) -> Rgba {
        if self.glass && !self.high_contrast {
            let t = self.glass_t();
            let alpha = if self.is_dark {
                (0.64 + 0.26 * t).clamp(0.64, 0.90)
            } else {
                (0.72 + 0.22 * t).clamp(0.72, 0.94)
            };
            Rgba { alpha, ..Self::blend_rgba(self.card, self.panel_tint_base(), 0.32) }
        } else {
            self.card
        }
    }

    #[inline]
    fn darken_rgba(color: Rgba, amount: f32) -> Rgba {
        let k = 1.0 - amount.clamp(0.0, 1.0);
        Rgba::new(color.red * k, color.green * k, color.blue * k, color.alpha)
    }

    /// Capa 2: Composer flotante en reposo adaptado al tono `surface_tint` del tema activo.
    pub(crate) fn glass_composer_bg(&self) -> Rgba {
        if self.glass && !self.high_contrast {
            let t = self.glass_t();
            let base = self.surface_tint;
            let tinted = if self.is_dark {
                Self::lift_rgba(base, true, 0.02)
            } else {
                Self::lift_rgba(base, false, 0.08)
            };
            let alpha = if self.is_dark {
                (0.68 + 0.18 * t).clamp(0.68, 0.86)
            } else {
                (0.76 + 0.14 * t).clamp(0.76, 0.90)
            };
            Rgba { alpha, ..tinted }
        } else if self.high_contrast {
            self.card
        } else {
            self.surface_tint
        }
    }

    /// Capa 2b: Composer, flecha de bajar y cápsulas flotantes cuando hay contenido detrás.
    /// Conserva el matiz del tema activo mientras sube la densidad para lectura nítida.
    pub(crate) fn glass_composer_scrolled_bg(&self) -> Rgba {
        if self.glass && !self.high_contrast {
            let base = self.surface_tint;
            let darkened = if self.is_dark {
                Self::darken_rgba(base, 0.10)
            } else {
                Self::darken_rgba(base, 0.04)
            };
            let alpha = if self.is_dark {
                (0.84 + 0.10 * self.glass_t()).clamp(0.84, 0.94)
            } else {
                (0.88 + 0.07 * self.glass_t()).clamp(0.88, 0.95)
            };
            Rgba { alpha, ..darkened }
        } else if self.high_contrast {
            self.card
        } else {
            Self::darken_rgba(self.surface_tint, if self.is_dark { 0.10 } else { 0.04 })
        }
    }

    /// Capa 1b: Burbuja de mensaje del usuario en modo vidrio líquido.
    pub(crate) fn glass_user_bubble(&self, opaque: gpui::Hsla, is_steer: bool) -> gpui::Hsla {
        if self.glass && !self.high_contrast {
            let base_a = if is_steer { 0.44 } else { 0.36 };
            let alpha = (base_a + 0.34 * self.glass_t()).clamp(0.36, 0.78);
            gpui::Hsla { alpha, ..opaque }
        } else {
            opaque
        }
    }

    pub(crate) fn from_preset(preset: ThemePreset, monochrome_accent: bool) -> Self {
        Self::from_preset_opts(preset, monochrome_accent, false)
    }

    pub(crate) fn from_preset_opts(
        preset: ThemePreset,
        monochrome_accent: bool,
        high_contrast: bool,
    ) -> Self {
        Self::from_preset_full(preset, monochrome_accent, high_contrast, false, DEFAULT_GLASS_OPACITY_PCT)
    }

    pub(crate) fn from_preset_full(
        preset: ThemePreset,
        monochrome_accent: bool,
        high_contrast: bool,
        glass: bool,
        glass_opacity_pct: u8,
    ) -> Self {
        let glass_opacity_pct = clamp_glass_opacity_pct(glass_opacity_pct);
        let base = preset.spec();
        if preset == ThemePreset::CockpitGraphite && !monochrome_accent && !high_contrast {
            return Self {
                preset,
                is_dark: true,
                monochrome: false,
                high_contrast: false,
                glass,
                glass_opacity_pct,
                card: rgb(0x141418),
                popover: rgb(0x16181c),
                border: rgba(0xffffff1c),
                hairline: rgba(0xffffff12),
                row_hover: rgba(0xffffff0e),
                row_active: rgba(0xffffff12),
                row_active_border: rgba(0xffffff1e),
                pill_bg: rgba(0xffffff0d),
                pill_active_bg: rgba(0xffffff1c),
                fg: rgb(base.fg),
                primary: rgb(base.primary),
                primary_fg: rgb(readable_ink(base.primary_fg, base.primary, 4.5)),
                primary_hex: base.primary,
                accent_tint: rgba_with_alpha(base.primary, 0.16),
                accent_border: rgba_with_alpha(base.primary, 0.34),
                surface_tint: rgb(blend_hex(0x141418, base.primary, 0.06)),
                ok: rgb(base.ok),
                warn: rgb(base.warn),
                err: rgb(base.err),
                sel: rgb(base.sel),
                ok_hex: base.ok,
                warn_hex: base.warn,
                err_hex: base.err,
                sel_hex: base.sel,
            };
        }
        let s = resolve_theme_spec(base, monochrome_accent, high_contrast);
        let popover_hex = if s.is_dark {
            blend_hex(s.sidebar, s.bg, 0.55)
        } else {
            blend_hex(s.card, 0xffffff, 0.45)
        };
        let floating_card_hex = if s.is_dark {
            blend_hex(s.sidebar, s.bg, 0.35)
        } else {
            blend_hex(s.card, 0xffffff, 0.55)
        };
        let ink = s.fg;
        let (b_a, h_a, rh_a, ra_a, rab_a, p_a, pa_a) = if high_contrast {
            if s.is_dark {
                (0.46, 0.30, 0.14, 0.22, 0.52, 0.14, 0.26)
            } else {
                (0.50, 0.32, 0.10, 0.17, 0.54, 0.11, 0.22)
            }
        } else if s.is_dark {
            (0.14, s.hairline_alpha.max(0.08), 0.06, 0.09, 0.15, 0.06, 0.12)
        } else {
            (0.15, s.hairline_alpha.max(0.10), 0.05, 0.08, 0.16, 0.06, 0.11)
        };
        let border = if high_contrast {
            rgb(s.border)
        } else {
            rgba_with_alpha(ink, b_a)
        };
        let accent_tint = rgba_with_alpha(s.primary, if s.is_dark { 0.16 } else { 0.12 });
        let accent_border = rgba_with_alpha(
            s.primary,
            if high_contrast {
                0.85
            } else if s.is_dark {
                0.34
            } else {
                0.28
            },
        );
        let surface_tint = rgb(blend_hex(
            s.card,
            s.primary,
            if monochrome_accent {
                0.03
            } else if s.is_dark {
                0.08
            } else {
                0.06
            },
        ));
        let row_active = if monochrome_accent {
            rgba_with_alpha(ink, ra_a)
        } else {
            rgba_with_alpha(blend_hex(ink, s.primary, 0.55), ra_a)
        };
        let row_active_border = if monochrome_accent {
            if high_contrast {
                rgb(s.primary)
            } else {
                rgba_with_alpha(ink, rab_a)
            }
        } else {
            rgba_with_alpha(
                s.primary,
                if high_contrast {
                    1.0
                } else if s.is_dark {
                    0.36
                } else {
                    0.30
                },
            )
        };
        let pill_active_bg = if monochrome_accent {
            rgba_with_alpha(ink, pa_a)
        } else {
            rgba_with_alpha(blend_hex(ink, s.primary, 0.50), pa_a)
        };
        Self {
            preset,
            is_dark: s.is_dark,
            monochrome: monochrome_accent,
            high_contrast,
            glass,
            glass_opacity_pct,
            card: rgb(floating_card_hex),
            popover: rgb(popover_hex),
            border,
            hairline: rgba_with_alpha(s.hairline_rgb, h_a),
            row_hover: rgba_with_alpha(ink, rh_a),
            row_active,
            row_active_border,
            pill_bg: rgba_with_alpha(ink, p_a),
            pill_active_bg,
            fg: rgb(s.fg),
            primary: rgb(s.primary),
            primary_fg: rgb(readable_ink(s.primary_fg, s.primary, 4.5)),
            primary_hex: s.primary,
            accent_tint,
            accent_border,
            surface_tint,
            ok: rgb(s.ok),
            warn: rgb(s.warn),
            err: rgb(s.err),
            sel: rgb(s.sel),
            ok_hex: s.ok,
            warn_hex: s.warn,
            err_hex: s.err,
            sel_hex: s.sel,
        }
    }
}

#[cfg(test)]
pub(crate) fn resolved_primary(s: &ThemeSpec, monochrome_accent: bool) -> (u32, u32) {
    if !monochrome_accent {
        return (s.primary, s.primary_fg);
    }
    let is_hc = contrast_ratio(s.fg, s.bg) >= 12.5 && contrast_ratio(s.muted, s.bg) >= 7.0;
    let m = monochrome_spec(s, is_hc);
    (m.primary, m.primary_fg)
}

fn readable_ink(seed: u32, background: u32, minimum: f64) -> u32 {
    use super::transform::contrast_ratio;
    let light = contrast_ratio(0xffffff, background) > contrast_ratio(0, background);
    ensure_contrast(seed, background, minimum, light)
}

// A single button label must remain legible at rest, on hover and on press.
// If fading into the background loses contrast, move both states away from
// the ink instead. This also keeps hover and press visually distinct.
fn action_states(fill: u32, ink: u32, surface: u32) -> (u32, u32) {
    use super::transform::contrast_ratio;
    let away = if rel_luminance(fill) > rel_luminance(ink) { 0xffffff } else { 0 };
    let target = if [0.12, 0.22].into_iter().all(|t| {
        contrast_ratio(blend_hex(fill, surface, t), ink) >= 4.5
    }) { surface } else { away };
    (blend_hex(fill, target, 0.12), blend_hex(fill, target, 0.22))
}

fn contrasting_fg_for(bg_hex: u32, theme_bg: u32) -> u32 {
    let want_light = super::transform::contrast_ratio(bg_hex, 0xffffff)
        > super::transform::contrast_ratio(bg_hex, 0);
    let seed = if want_light {
        if rel_luminance(theme_bg) > 0.7 { theme_bg } else { 0xffffff }
    } else if rel_luminance(theme_bg) < 0.15 {
        theme_bg
    } else {
        0x09090b
    };
    ensure_contrast(seed, bg_hex, 7.0, want_light)
}

#[test]
fn interactive_fills_keep_the_label_readable_across_themes() {
    for preset in super::presets::ALL_PRESETS {
        for (mono, high) in [(false, false), (false, true), (true, false), (true, true)] {
            let spec = resolve_theme_spec(preset.spec(), mono, high);
            for (fill, ink) in [
                (spec.primary, readable_ink(spec.primary_fg, spec.primary, 4.5)),
                (spec.err, contrasting_fg_for(spec.err, spec.bg)),
                (spec.ok, contrasting_fg_for(spec.ok, spec.bg)),
                (spec.warn, contrasting_fg_for(spec.warn, spec.bg)),
            ] {
                let (hover, pressed) = action_states(fill, ink, spec.bg);
                for bg in [fill, hover, pressed] {
                    assert!(contrast_ratio(ink, bg) >= 4.5, "{} {ink:x}/{bg:x}", spec.name);
                }
            }
        }
    }
}

static CURRENT_PALETTE: LazyLock<RwLock<ActivePalette>> = LazyLock::new(|| {
    RwLock::new(ActivePalette::from_preset(ThemePreset::SuiteCockpit, false))
});

/// Devuelve una copia instantánea de la paleta activa actual.
pub(crate) fn current_palette() -> ActivePalette {
    CURRENT_PALETTE
        .read()
        .map(|g| *g)
        .unwrap_or_else(|e| *e.into_inner())
}

fn store_current_palette(pal: ActivePalette) {
    if let Ok(mut g) = CURRENT_PALETTE.write() {
        *g = pal;
    }
}

/// Aplica cualquier [`ThemePreset`] (con acento monocromo y modo alto contraste) sobre `gpui-kit::Theme`.
#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn apply_theme_preset(
    preset: ThemePreset,
    monochrome_accent: bool,
    high_contrast: bool,
    window: Option<&mut gpui::Window>,
    cx: &mut gpui::App,
) {
    apply_theme_preset_full(
        preset,
        monochrome_accent,
        high_contrast,
        false,
        DEFAULT_GLASS_OPACITY_PCT,
        window,
        cx,
    );
}

/// Aplica cualquier [`ThemePreset`] con opciones completas: monocromo, alto contraste y vidrio/blur nativo.
pub(crate) fn apply_theme_preset_full(
    preset: ThemePreset,
    monochrome_accent: bool,
    high_contrast: bool,
    glass: bool,
    glass_opacity_pct: u8,
    mut window: Option<&mut gpui::Window>,
    cx: &mut gpui::App,
) {
    let glass_opacity_pct = clamp_glass_opacity_pct(glass_opacity_pct);
    let (bg_alpha, sidebar_alpha) = glass_surface_alphas(glass, glass_opacity_pct);
    let base = preset.spec();
    let mode = if base.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    let resolved_bg_hex = if preset == ThemePreset::CockpitGraphite
        && !monochrome_accent
        && !high_contrast
    {
        0x18181c
    } else {
        resolve_theme_spec(base, monochrome_accent, high_contrast).bg
    };
    if let Some(w) = window.as_deref_mut() {
        crate::macos_glass::apply_window_glass(
            w,
            glass,
            glass_opacity_pct,
            base.is_dark,
            resolved_bg_hex,
        );
    }
    Theme::change(mode, window, cx);
    let pal = ActivePalette::from_preset_full(
        preset,
        monochrome_accent,
        high_contrast,
        glass,
        glass_opacity_pct,
    );
    store_current_palette(pal);
    orchestrator_runtime::pc_overlay::set_theme_colors(pal.primary_hex, pal.is_dark);

    if preset == ThemePreset::CockpitGraphite && !monochrome_accent && !high_contrast {
        apply_codex_dark_theme_exact(cx, bg_alpha, sidebar_alpha);
        return;
    }

    let resolved = resolve_theme_spec(base, monochrome_accent, high_contrast);
    let s = &resolved;
    let eff_primary = s.primary;
    let eff_primary_fg = readable_ink(s.primary_fg, eff_primary, 4.5);
    let lift_target = if s.is_dark { 0xffffff } else { 0x000000 };
    let sec_hover = blend_hex(
        s.secondary,
        lift_target,
        if high_contrast {
            if s.is_dark { 0.10 } else { 0.08 }
        } else if s.is_dark {
            0.06
        } else {
            0.05
        },
    );
    let sec_active = blend_hex(
        s.secondary,
        lift_target,
        if high_contrast {
            if s.is_dark { 0.16 } else { 0.14 }
        } else if s.is_dark {
            0.11
        } else {
            0.10
        },
    );
    let accent_hex = blend_hex(s.card, lift_target, if s.is_dark { 0.07 } else { 0.06 });
    let popover_hex = if s.is_dark {
        blend_hex(s.sidebar, s.bg, 0.55)
    } else {
        blend_hex(s.card, 0xffffff, 0.45)
    };
    let (prim_hover, prim_active) = action_states(eff_primary, eff_primary_fg, s.bg);
    let danger_fg = contrasting_fg_for(s.err, s.bg);
    let (danger_hover, danger_active) = action_states(s.err, danger_fg, s.bg);
    let ok_fg = contrasting_fg_for(s.ok, s.bg);
    let (ok_hover, ok_active) = action_states(s.ok, ok_fg, s.bg);
    let warn_fg = contrasting_fg_for(s.warn, s.bg);
    let (warn_hover, warn_active) = action_states(s.warn, warn_fg, s.bg);
    let table_bg = blend_hex(s.sidebar, s.bg, 0.45);
    let table_head = s.secondary;
    let table_even = blend_hex(s.bg, s.card, 0.55);
    let table_hover = sec_hover;
    let sidebar_fg = if high_contrast {
        s.fg
    } else {
        blend_hex(s.fg, s.muted, 0.16)
    };
    let sel_alpha = if high_contrast {
        if s.is_dark { 0.34 } else { 0.28 }
    } else if s.is_dark {
        0.24
    } else {
        0.22
    };

    Theme::update(cx, |theme| {
        let hex = |v: u32| -> Hsla { hex_hsla(v, 1.0) };
        theme.font_family = crate::theme::UI_FONT.into();
        theme.mono_font_family = crate::theme::UI_FONT.into();
        theme.radius = crate::theme::radius::control();
        theme.radius_lg = crate::theme::radius::surface();
        theme.colors.background = hex_hsla(s.bg, bg_alpha);
        theme.colors.foreground = hex(s.fg);
        theme.colors.title_bar = hex_hsla(s.bg, bg_alpha);
        theme.colors.title_bar_border = if high_contrast {
            hex_hsla(s.border, bg_alpha)
        } else {
            hex_hsla(s.bg, 0.0)
        };
        theme.colors.sidebar = hex_hsla(s.sidebar, sidebar_alpha);
        theme.colors.sidebar_foreground = hex(sidebar_fg);
        theme.colors.sidebar_border = if high_contrast {
            hex(s.sidebar_border)
        } else {
            hex_hsla(s.sidebar, 0.0)
        };
        theme.colors.sidebar_accent = hex(s.sidebar_accent);
        theme.colors.sidebar_accent_foreground = hex(s.fg);
        theme.colors.muted = hex(s.card);
        theme.colors.muted_foreground = hex(s.muted);
        theme.colors.secondary = hex(s.secondary);
        theme.colors.secondary_hover = hex(sec_hover);
        theme.colors.secondary_active = hex(sec_active);
        theme.colors.secondary_foreground = hex(s.fg);
        theme.colors.accent = hex(accent_hex);
        theme.colors.accent_foreground = hex(s.fg);
        theme.colors.popover = hex(popover_hex);
        theme.colors.popover_foreground = hex(s.fg);
        theme.tokens.popover = hex(popover_hex).into();
        theme.colors.border = hex(s.border);
        theme.colors.input = hex(s.border);
        theme.colors.list = hex_hsla(s.bg, bg_alpha);
        theme.colors.list_hover = hex(s.sidebar_accent);
        theme.colors.list_active = hex(sec_hover);
        theme.colors.list_active_border = hex(if high_contrast { eff_primary } else { s.border });
        theme.colors.button = hex(s.secondary);
        theme.colors.button_hover = hex(sec_hover);
        theme.colors.button_active = hex(sec_active);
        theme.colors.button_foreground = hex(s.fg);
        theme.colors.primary = hex(eff_primary);
        theme.colors.primary_hover = hex(prim_hover);
        theme.colors.primary_active = hex(prim_active);
        theme.colors.primary_foreground = hex(eff_primary_fg);
        theme.colors.button_primary = hex(eff_primary);
        theme.colors.button_primary_hover = hex(prim_hover);
        theme.colors.button_primary_active = hex(prim_active);
        theme.colors.button_primary_foreground = hex(eff_primary_fg);
        theme.colors.danger = hex(s.err);
        theme.colors.danger_hover = hex(danger_hover);
        theme.colors.danger_active = hex(danger_active);
        theme.colors.danger_foreground = hex(danger_fg);
        theme.colors.success = hex(s.ok);
        theme.colors.success_hover = hex(ok_hover);
        theme.colors.success_active = hex(ok_active);
        theme.colors.success_foreground = hex(ok_fg);
        theme.colors.warning = hex(s.warn);
        theme.colors.warning_hover = hex(warn_hover);
        theme.colors.warning_active = hex(warn_active);
        theme.colors.warning_foreground = hex(warn_fg);
        theme.colors.info = hex(eff_primary);
        theme.colors.info_hover = hex(prim_hover);
        theme.colors.info_active = hex(prim_active);
        theme.colors.info_foreground = hex(eff_primary_fg);
        theme.colors.link = hex(eff_primary);
        theme.colors.link_hover = hex(prim_hover);
        theme.colors.link_active = hex(prim_active);
        theme.colors.scrollbar_thumb = hex_hsla(s.fg, if high_contrast { 0.48 } else { 0.22 });
        theme.colors.scrollbar_thumb_hover = hex_hsla(s.fg, if high_contrast { 0.68 } else { 0.36 });
        theme.colors.table = hex(table_bg);
        theme.colors.table_head = hex(table_head);
        theme.colors.table_head_foreground = hex(s.fg);
        theme.colors.table_even = hex(table_even);
        theme.colors.table_hover = hex(table_hover);
        theme.colors.table_row_border = if high_contrast {
            hex(s.border)
        } else {
            hex_hsla(s.border, 0.0)
        };
        theme.colors.selection = hex_hsla(s.sel, sel_alpha);
        sync_control_colors(theme);
    });
}

/// Preserva bit a bit la paleta original **Cockpit Graphite (Base)**.
pub(crate) fn apply_codex_dark_theme(cx: &mut gpui::App) {
    store_current_palette(ActivePalette::from_preset(ThemePreset::CockpitGraphite, false));
    apply_codex_dark_theme_exact(cx, 1.0, 1.0);
}

// GPUI buttons read their own variant tokens, independently of the status colors.
fn sync_control_colors(theme: &mut Theme) {
    let c = &mut theme.colors;
    c.sidebar_primary = c.primary;
    c.sidebar_primary_foreground = c.primary_foreground;
    c.ring = c.primary;
    c.caret = c.primary;
    c.drag_border = c.primary;
    c.progress_bar = c.primary;
    c.button_secondary = c.secondary;
    c.button_secondary_foreground = c.secondary_foreground;
    c.button_secondary_hover = c.secondary_hover;
    c.button_secondary_active = c.secondary_active;
    c.button_danger = c.danger;
    c.button_danger_foreground = c.danger_foreground;
    c.button_danger_hover = c.danger_hover;
    c.button_danger_active = c.danger_active;
    c.button_warning = c.warning;
    c.button_warning_foreground = c.warning_foreground;
    c.button_warning_hover = c.warning_hover;
    c.button_warning_active = c.warning_active;
    c.button_success = c.success;
    c.button_success_foreground = c.success_foreground;
    c.button_success_hover = c.success_hover;
    c.button_success_active = c.success_active;
    c.button_info = c.info;
    c.button_info_foreground = c.info_foreground;
    c.button_info_hover = c.info_hover;
    c.button_info_active = c.info_active;
}

fn apply_codex_dark_theme_exact(cx: &mut gpui::App, bg_alpha: f32, sidebar_alpha: f32) {
    Theme::update(cx, |theme| {
        let hex = |v: u32| -> Hsla { hex_hsla(v, 1.0) };
        let base = ThemePreset::CockpitGraphite.spec();
        theme.font_family = crate::theme::UI_FONT.into();
        theme.mono_font_family = crate::theme::UI_FONT.into();
        theme.radius = crate::theme::radius::control();
        theme.radius_lg = crate::theme::radius::surface();
        theme.colors.background = hex_hsla(0x18181c, bg_alpha);
        theme.colors.foreground = hex(0xccced6);
        theme.colors.title_bar = hex_hsla(0x18181c, bg_alpha);
        theme.colors.title_bar_border = hex_hsla(0x18181c, 0.0);
        theme.colors.sidebar = hex_hsla(0x121215, sidebar_alpha);
        theme.colors.sidebar_foreground = hex(0xc0c2cc);
        theme.colors.sidebar_border = hex_hsla(0x121215, 0.0);
        theme.colors.sidebar_accent = hex(0x222229);
        theme.colors.sidebar_accent_foreground = hex(0xd6d8e0);
        theme.colors.muted = hex(0x1e1e23);
        theme.colors.muted_foreground = hex(0x8a8b98);
        theme.colors.secondary = hex(0x202026);
        theme.colors.secondary_hover = hex(0x2a2a32);
        theme.colors.secondary_active = hex(0x32323c);
        theme.colors.secondary_foreground = hex(0xccced6);
        theme.colors.accent = hex(0x26262d);
        theme.colors.accent_foreground = hex(0xd6d8e0);
        theme.colors.popover = hex(0x16181c);
        theme.colors.popover_foreground = hex(0xccced6);
        theme.tokens.popover = hex(0x16181c).into();
        theme.colors.border = hex(0x2b2b34);
        theme.colors.input = hex(0x2b2b33);
        theme.colors.list = hex_hsla(0x18181b, bg_alpha);
        theme.colors.list_hover = hex(0x222228);
        theme.colors.list_active = hex(0x282830);
        theme.colors.button = hex(0x202026);
        theme.colors.button_hover = hex(0x2a2a32);
        theme.colors.button_active = hex(0x32323c);
        theme.colors.button_foreground = hex(0xccced6);
        theme.colors.primary = hex(0xe8e8ed);
        theme.colors.primary_hover = hex(0xd8d8e0);
        theme.colors.primary_active = hex(0xc8c8d2);
        theme.colors.primary_foreground = hex(0x16161a);
        theme.colors.button_primary = hex(0xe8e8ed);
        theme.colors.button_primary_hover = hex(0xd8d8e0);
        theme.colors.button_primary_active = hex(0xc8c8d2);
        theme.colors.button_primary_foreground = hex(0x16161a);
        theme.colors.table = hex(0x16171d);
        theme.colors.table_head = hex(0x21232d);
        theme.colors.table_head_foreground = hex(0xd4d6de);
        theme.colors.table_even = hex(0x1b1c24);
        theme.colors.table_hover = hex(0x242632);
        theme.colors.table_row_border = hex_hsla(0x2a2c37, 0.0);
        theme.colors.selection = hex_hsla(base.sel, 0.24);
        let states = |fill| {
            let ink = contrasting_fg_for(fill, base.bg);
            let (hover, active) = action_states(fill, ink, base.bg);
            (hex(fill), hex(ink), hex(hover), hex(active))
        };
        let c = &mut theme.colors;
        (c.danger, c.danger_foreground, c.danger_hover, c.danger_active) = states(base.err);
        (c.warning, c.warning_foreground, c.warning_hover, c.warning_active) = states(base.warn);
        (c.success, c.success_foreground, c.success_hover, c.success_active) = states(base.ok);
        theme.colors.info = theme.colors.primary;
        theme.colors.info_foreground = theme.colors.primary_foreground;
        theme.colors.info_hover = theme.colors.primary_hover;
        theme.colors.info_active = theme.colors.primary_active;
        sync_control_colors(theme);
    });
}
