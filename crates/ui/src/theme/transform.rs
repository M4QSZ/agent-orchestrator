//! Transformaciones cromáticas adaptadas por tema para Alto Contraste (WCAG AAA) y Monocromático.
//!
//! En lugar de colapsar todos los temas a negro/blanco genéricos o dejar colores arcoíris en
//! monocromático, todas las transformaciones preservan el matiz (`hue`) y temperatura de cada una
//! de las 18 paletas garantizando relaciones de contraste WCAG 2.1 exactas.

use super::presets::ThemeSpec;

/// Convierte un color `0xRRGGBB` a `(h, s, l)` con cada componente en `0.0..=1.0`.
pub(crate) fn rgb_to_hsl(hex: u32) -> (f32, f32, f32) {
    let r = ((hex >> 16) & 0xff) as f32 / 255.0;
    let g = ((hex >> 8) & 0xff) as f32 / 255.0;
    let b = (hex & 0xff) as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d <= 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - r).abs() <= 1e-6 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() <= 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h /= 6.0;
    (h.rem_euclid(1.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

/// Convierte `(h, s, l)` en `0.0..=1.0` a hexadecimal `0xRRGGBB`.
pub(crate) fn hsl_to_rgb(h: f32, s: f32, l: f32) -> u32 {
    let h = h.rem_euclid(1.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let (r, g, b) = if s <= 1e-6 {
        (l, l, l)
    } else {
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        let hue2rgb = |mut t: f32| -> f32 {
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };
        (hue2rgb(h + 1.0 / 3.0), hue2rgb(h), hue2rgb(h - 1.0 / 3.0))
    };
    let to_u8 = |v: f32| -> u32 { (v * 255.0).round().clamp(0.0, 255.0) as u32 };
    (to_u8(r) << 16) | (to_u8(g) << 8) | to_u8(b)
}

/// Luminancia relativa sRGB según WCAG 2.1 (`0.0..=1.0`).
pub(crate) fn rel_luminance(hex: u32) -> f64 {
    let ch = |shift: u32| -> f64 {
        let v = ((hex >> shift) & 0xff) as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}

/// Relación de contraste WCAG 2.1 entre dos colores `0xRRGGBB` (`1.0..=21.0`).
pub(crate) fn contrast_ratio(a: u32, b: u32) -> f64 {
    let l1 = rel_luminance(a);
    let l2 = rel_luminance(b);
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

/// Ajusta únicamente la luminosidad de `color` (preservando su matiz y saturación) hasta cumplir
/// `contrast_ratio(res, against) >= min_ratio` en la dirección elegida.
pub(crate) fn ensure_contrast(
    color: u32,
    against: u32,
    min_ratio: f64,
    prefer_lighter: bool,
) -> u32 {
    if contrast_ratio(color, against) >= min_ratio {
        return color;
    }
    let (h, s, l0) = rgb_to_hsl(color);
    let extreme = if prefer_lighter { 0xffffff } else { 0x000000 };
    if contrast_ratio(extreme, against) < min_ratio {
        return extreme;
    }

    let (mut lo, mut hi) = if prefer_lighter {
        (l0, 1.0_f32)
    } else {
        (0.0_f32, l0)
    };
    let mut best = extreme;
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        let cand = hsl_to_rgb(h, s, mid);
        if contrast_ratio(cand, against) >= min_ratio {
            best = cand;
            if prefer_lighter {
                hi = mid;
            } else {
                lo = mid;
            }
        } else if prefer_lighter {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    best
}

fn deepen_dark_surface(
    hex: u32,
    l_scale: f32,
    l_min: f32,
    l_max: f32,
    sat_boost: f32,
    sat_cap: f32,
) -> u32 {
    if hex == 0x000000 {
        return 0x000000;
    }
    let (h, s, l) = rgb_to_hsl(hex);
    let ns = if s < 0.03 {
        s
    } else {
        (s * sat_boost).min(sat_cap)
    };
    let nl = (l * l_scale).clamp(l_min, l_max);
    hsl_to_rgb(h, ns, nl)
}

fn lift_light_surface(hex: u32, target_l: f32, sat_boost: f32, sat_cap: f32) -> u32 {
    let (h, s, _) = rgb_to_hsl(hex);
    let ns = if s < 0.03 {
        s
    } else {
        (s * sat_boost).min(sat_cap)
    };
    hsl_to_rgb(h, ns, target_l.clamp(0.0, 1.0))
}

fn preserve_hue_sat(hex: u32, sat_scale: f32, sat_cap: f32, l_floor: f32, l_ceil: f32) -> u32 {
    let (h, s, l) = rgb_to_hsl(hex);
    let ns = if s < 0.03 {
        s
    } else {
        (s * sat_scale).min(sat_cap)
    };
    hsl_to_rgb(h, ns, l.clamp(l_floor, l_ceil))
}

/// Ajusta cualquier [`ThemeSpec`] para cumplir alto contraste WCAG AAA **adaptado al matiz propio
/// de cada tema** (tanto los 15 oscuros como los 3 claros).
pub(crate) fn high_contrast_spec(s: &ThemeSpec) -> ThemeSpec {
    let mut hc = *s;
    if s.is_dark {
        hc.sidebar = deepen_dark_surface(s.sidebar, 0.48, 0.0, 0.058, 1.38, 0.62);
        hc.bg = deepen_dark_surface(s.bg, 0.56, 0.032, 0.082, 1.38, 0.62);
        hc.card = deepen_dark_surface(s.card, 0.68, 0.075, 0.125, 1.28, 0.56);
        hc.secondary = deepen_dark_surface(s.secondary, 0.78, 0.115, 0.165, 1.22, 0.52);
        hc.sidebar_accent = deepen_dark_surface(s.sidebar_accent, 0.82, 0.125, 0.185, 1.22, 0.52);

        // Tinta principal luminosa en el matiz del tema (>= 13.5:1 en bg y >= 11.5:1 en card).
        let (fg_h, fg_s, _) = rgb_to_hsl(s.fg);
        let fg_seed = hsl_to_rgb(fg_h, (fg_s * 0.55).min(0.45), 0.94);
        let fg_on_bg = ensure_contrast(fg_seed, hc.bg, 13.5, true);
        hc.fg = ensure_contrast(fg_on_bg, hc.card, 11.5, true);

        // Texto secundario AAA incluso dentro de tarjetas (>= 7.2:1 en card, >= 8.2:1 en bg).
        let muted_seed = preserve_hue_sat(s.muted, 0.92, 0.45, 0.68, 0.86);
        let muted_card = ensure_contrast(muted_seed, hc.card, 7.2, true);
        hc.muted = ensure_contrast(muted_card, hc.bg, 8.2, true);

        // Bordes nítidos WCAG 1.4.11 en el matiz del tema (>= 3.8:1 sobre card).
        let bdr_seed = preserve_hue_sat(s.border, 1.15, 0.55, 0.48, 0.76);
        hc.border = ensure_contrast(bdr_seed, hc.card, 3.8, true);
        let sb_bdr_seed = preserve_hue_sat(s.sidebar_border, 1.15, 0.55, 0.42, 0.72);
        hc.sidebar_border = ensure_contrast(sb_bdr_seed, hc.sidebar, 3.5, true);
        hc.hairline_rgb = hc.fg;
        hc.hairline_alpha = 0.30;

        // Primario y semánticos AAA sobre `card` y `bg`.
        let prim_seed = preserve_hue_sat(s.primary, 1.08, 0.95, 0.62, 0.95);
        hc.primary = ensure_contrast(prim_seed, hc.card, 7.5, true);
        let (sb_h, sb_s, _) = rgb_to_hsl(s.sidebar);
        let pfg_seed = hsl_to_rgb(sb_h, sb_s.min(0.35), 0.04);
        hc.primary_fg = ensure_contrast(pfg_seed, hc.primary, 8.0, false);

        for (slot, orig) in [
            (&mut hc.ok, s.ok),
            (&mut hc.warn, s.warn),
            (&mut hc.err, s.err),
            (&mut hc.sel, s.sel),
        ] {
            let seed = preserve_hue_sat(orig, 1.08, 0.95, 0.58, 0.92);
            *slot = ensure_contrast(seed, hc.card, 7.0, true);
        }
    } else {
        // Claros: conserva la identidad cromática de Paper Light, Tokyo Day y Catppuccin Latte.
        if s.bg == 0xffffff {
            hc.bg = 0xffffff;
            hc.sidebar = lift_light_surface(s.sidebar, 0.915, 1.0, 0.12);
            hc.card = lift_light_surface(s.card, 0.96, 1.0, 0.12);
            hc.secondary = lift_light_surface(s.secondary, 0.885, 1.0, 0.14);
            hc.sidebar_accent = lift_light_surface(s.sidebar_accent, 0.835, 1.0, 0.16);
        } else {
            let (_, _, bg_l) = rgb_to_hsl(s.bg);
            let (_, _, sb_l) = rgb_to_hsl(s.sidebar);
            let (_, _, card_l) = rgb_to_hsl(s.card);
            let (_, _, sec_l) = rgb_to_hsl(s.secondary);
            let (_, _, sa_l) = rgb_to_hsl(s.sidebar_accent);
            hc.bg = lift_light_surface(s.bg, (bg_l * 0.45 + 0.54).clamp(0.935, 0.975), 1.45, 0.34);
            hc.sidebar = lift_light_surface(s.sidebar, (sb_l * 0.52 + 0.44).clamp(0.875, 0.935), 1.40, 0.34);
            hc.card = lift_light_surface(s.card, (card_l * 0.40 + 0.595).clamp(0.975, 0.994), 1.25, 0.24);
            hc.secondary = lift_light_surface(s.secondary, (sec_l * 0.52 + 0.43).clamp(0.86, 0.925), 1.35, 0.34);
            hc.sidebar_accent = lift_light_surface(s.sidebar_accent, (sa_l * 0.55 + 0.37).clamp(0.81, 0.885), 1.35, 0.36);
        }

        // Tinta oscura profunda en el matiz del tema (>= 13:1 en bg, >= 11:1 en sidebar).
        let (fg_h, fg_s, _) = rgb_to_hsl(s.fg);
        let fg_seed = hsl_to_rgb(fg_h, fg_s.min(0.65), 0.08);
        let fg_on_bg = ensure_contrast(fg_seed, hc.bg, 13.0, false);
        hc.fg = ensure_contrast(fg_on_bg, hc.sidebar, 11.0, false);

        // Texto secundario AAA sobre sidebar y bg (>= 7.2:1).
        let muted_seed = preserve_hue_sat(s.muted, 0.95, 0.50, 0.16, 0.34);
        let muted_sb = ensure_contrast(muted_seed, hc.sidebar, 7.2, false);
        hc.muted = ensure_contrast(muted_sb, hc.bg, 7.5, false);

        // Bordes definidos en el matiz del tema (>= 4.0:1).
        let bdr_seed = preserve_hue_sat(s.border, 1.15, 0.55, 0.24, 0.46);
        let bdr_bg = ensure_contrast(bdr_seed, hc.bg, 4.0, false);
        hc.border = ensure_contrast(bdr_bg, hc.card, 4.0, false);
        let sb_bdr_seed = preserve_hue_sat(s.sidebar_border, 1.15, 0.55, 0.22, 0.44);
        hc.sidebar_border = ensure_contrast(sb_bdr_seed, hc.sidebar, 3.8, false);
        hc.hairline_rgb = hc.fg;
        hc.hairline_alpha = 0.30;

        // Primario y semánticos AAA sobre `bg` y `card`.
        let prim_seed = preserve_hue_sat(s.primary, 1.08, 0.95, 0.12, 0.42);
        let prim_bg = ensure_contrast(prim_seed, hc.bg, 7.2, false);
        hc.primary = ensure_contrast(prim_bg, hc.card, 7.2, false);
        hc.primary_fg = ensure_contrast(hc.card, hc.primary, 7.5, true);

        for (slot, orig) in [
            (&mut hc.ok, s.ok),
            (&mut hc.warn, s.warn),
            (&mut hc.err, s.err),
            (&mut hc.sel, s.sel),
        ] {
            let seed = preserve_hue_sat(orig, 1.08, 0.95, 0.12, 0.40);
            let c_bg = ensure_contrast(seed, hc.bg, 7.0, false);
            *slot = ensure_contrast(c_bg, hc.card, 7.0, false);
        }
    }
    hc
}

/// Convierte acentos, selección y semánticos a una escala monocromática tonal **en el matiz propio
/// del tema** (azul noche en Tokyo, sepia en Gruvbox, salvia en Everforest, ciruela en Rosé Pine,
/// lavanda en Latte, neutro puro en Graphite/Obsidian/Paper).
pub(crate) fn monochrome_spec(s: &ThemeSpec, high_contrast: bool) -> ThemeSpec {
    let mut m = *s;
    let (fg_h, fg_s, _) = rgb_to_hsl(s.fg);
    let (bg_h, bg_s, _) = rgb_to_hsl(s.bg);
    let (anchor_h, anchor_s) = if fg_s >= 0.04 {
        (fg_h, fg_s)
    } else if bg_s >= 0.04 {
        (bg_h, bg_s)
    } else {
        (0.0, 0.0)
    };
    let mono_s = (anchor_s * 0.55).min(0.18);
    let min_c = if high_contrast { 7.0 } else { 4.8 };
    let cta_c = if high_contrast { 7.5 } else { 5.5 };

    if s.is_dark {
        let p_seed = hsl_to_rgb(anchor_h, mono_s, if high_contrast { 0.95 } else { 0.90 });
        m.primary = ensure_contrast(p_seed, s.card, cta_c, true);
        m.primary_fg = ensure_contrast(s.sidebar, m.primary, cta_c, false);

        // Escala tonal monocroma distinguible en la temperatura del tema.
        let sel_seed = hsl_to_rgb(anchor_h, mono_s, if high_contrast { 0.84 } else { 0.76 });
        m.sel = ensure_contrast(sel_seed, s.card, min_c, true);

        let ok_seed = hsl_to_rgb(anchor_h, mono_s, if high_contrast { 0.88 } else { 0.84 });
        m.ok = ensure_contrast(ok_seed, s.card, min_c.max(6.0), true);

        let warn_seed = hsl_to_rgb(anchor_h, (mono_s * 0.85).min(0.16), if high_contrast { 0.76 } else { 0.69 });
        m.warn = ensure_contrast(warn_seed, s.card, min_c, true);

        let err_seed = hsl_to_rgb(anchor_h, (mono_s * 0.45).min(0.10), 0.97);
        m.err = ensure_contrast(err_seed, s.card, if high_contrast { 10.5 } else { 8.5 }, true);
    } else {
        let p_seed = hsl_to_rgb(anchor_h, mono_s, if high_contrast { 0.08 } else { 0.16 });
        let p_bg = ensure_contrast(p_seed, s.bg, cta_c, false);
        m.primary = ensure_contrast(p_bg, s.card, cta_c, false);
        let pfg_base = if s.bg == 0xffffff { 0xffffff } else { s.card };
        m.primary_fg = ensure_contrast(pfg_base, m.primary, cta_c, true);

        let sel_seed = hsl_to_rgb(anchor_h, mono_s, if high_contrast { 0.22 } else { 0.30 });
        let sel_bg = ensure_contrast(sel_seed, s.bg, min_c, false);
        m.sel = ensure_contrast(sel_bg, s.card, min_c, false);

        let ok_seed = hsl_to_rgb(anchor_h, mono_s, if high_contrast { 0.18 } else { 0.24 });
        let ok_bg = ensure_contrast(ok_seed, s.bg, min_c.max(6.0), false);
        m.ok = ensure_contrast(ok_bg, s.card, min_c.max(6.0), false);

        let warn_seed = hsl_to_rgb(anchor_h, (mono_s * 0.85).min(0.16), if high_contrast { 0.28 } else { 0.36 });
        let warn_bg = ensure_contrast(warn_seed, s.bg, min_c, false);
        m.warn = ensure_contrast(warn_bg, s.card, min_c, false);

        let err_seed = hsl_to_rgb(anchor_h, (mono_s * 0.45).min(0.10), 0.07);
        let err_bg = ensure_contrast(err_seed, s.bg, if high_contrast { 11.0 } else { 9.0 }, false);
        m.err = ensure_contrast(err_bg, s.card, if high_contrast { 11.0 } else { 9.0 }, false);
    }
    m
}

/// Resuelve la especificación final de un tema combinando Alto Contraste y Monocromático.
pub(crate) fn resolve_theme_spec(
    base: &ThemeSpec,
    monochrome: bool,
    high_contrast: bool,
) -> ThemeSpec {
    let stepped = if high_contrast {
        high_contrast_spec(base)
    } else {
        *base
    };
    if monochrome {
        monochrome_spec(&stepped, high_contrast)
    } else {
        stepped
    }
}
