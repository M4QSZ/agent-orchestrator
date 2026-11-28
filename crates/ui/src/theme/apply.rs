//! Aplicación de paletas sobre `gpui-kit::Theme` y snapshot global `ActivePalette`.

use std::sync::{LazyLock, RwLock};

use gpui::{Hsla, Rgba, hsla, px, rgb, rgba};
use gpui_kit::component::{Theme, ThemeMode};

use super::presets::{ThemePreset, ThemeSpec};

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
    pub(crate) ok: Rgba,
    pub(crate) warn: Rgba,
    pub(crate) err: Rgba,
    pub(crate) sel: Rgba,
    pub(crate) ok_hex: u32,
    pub(crate) warn_hex: u32,
}

impl ActivePalette {
    pub(crate) fn from_preset(preset: ThemePreset, _monochrome_accent: bool) -> Self {
        let s = preset.spec();
        if preset == ThemePreset::CockpitGraphite {
            return Self {
                preset,
                is_dark: true,
                card: rgb(0x141418),
                popover: rgb(0x16181c),
                border: rgba(0xffffff1c),
                hairline: rgba(0xffffff12),
                row_hover: rgba(0xffffff0e),
                row_active: rgba(0xffffff12),
                row_active_border: rgba(0xffffff1e),
                pill_bg: rgba(0xffffff0d),
                pill_active_bg: rgba(0xffffff1c),
                fg: rgb(s.fg),
                ok: rgb(s.ok),
                warn: rgb(s.warn),
                err: rgb(s.err),
                sel: rgb(s.sel),
                ok_hex: s.ok,
                warn_hex: s.warn,
            };
        }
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
        let (b_a, h_a, rh_a, ra_a, rab_a, p_a, pa_a) = if s.is_dark {
            (0.14, s.hairline_alpha.max(0.08), 0.06, 0.09, 0.15, 0.06, 0.12)
        } else {
            (0.15, s.hairline_alpha.max(0.10), 0.05, 0.08, 0.16, 0.06, 0.11)
        };
        Self {
            preset,
            is_dark: s.is_dark,
            card: rgb(floating_card_hex),
            popover: rgb(popover_hex),
            border: rgba_with_alpha(ink, b_a),
            hairline: rgba_with_alpha(s.hairline_rgb, h_a),
            row_hover: rgba_with_alpha(ink, rh_a),
            row_active: rgba_with_alpha(ink, ra_a),
            row_active_border: rgba_with_alpha(ink, rab_a),
            pill_bg: rgba_with_alpha(ink, p_a),
            pill_active_bg: rgba_with_alpha(ink, pa_a),
            fg: rgb(s.fg),
            ok: rgb(s.ok),
            warn: rgb(s.warn),
            err: rgb(s.err),
            sel: rgb(s.sel),
            ok_hex: s.ok,
            warn_hex: s.warn,
        }
    }
}

pub(crate) fn resolved_primary(s: &ThemeSpec, monochrome_accent: bool) -> (u32, u32) {
    if !monochrome_accent {
        return (s.primary, s.primary_fg);
    }
    if s.is_dark {
        (s.fg, s.sidebar)
    } else {
        (s.fg, if s.bg == 0xffffff { 0xffffff } else { s.card })
    }
}

static CURRENT_PALETTE: LazyLock<RwLock<ActivePalette>> = LazyLock::new(|| {
    RwLock::new(ActivePalette::from_preset(ThemePreset::CockpitGraphite, false))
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

/// Aplica cualquier [`ThemePreset`] (con opción de acento monocromo) sobre `gpui-kit::Theme`.
pub(crate) fn apply_theme_preset(
    preset: ThemePreset,
    monochrome_accent: bool,
    window: Option<&mut gpui::Window>,
    cx: &mut gpui::App,
) {
    let s = preset.spec();
    let mode = if s.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, window, cx);
    let pal = ActivePalette::from_preset(preset, monochrome_accent);
    store_current_palette(pal);

    if preset == ThemePreset::CockpitGraphite && !monochrome_accent {
        apply_codex_dark_theme_exact(cx);
        return;
    }

    let (eff_primary, eff_primary_fg) = resolved_primary(s, monochrome_accent);
    let lift_target = if s.is_dark { 0xffffff } else { 0x000000 };
    let sec_hover = blend_hex(s.secondary, lift_target, if s.is_dark { 0.06 } else { 0.05 });
    let sec_active = blend_hex(s.secondary, lift_target, if s.is_dark { 0.11 } else { 0.10 });
    let accent_hex = blend_hex(s.card, lift_target, if s.is_dark { 0.07 } else { 0.06 });
    let popover_hex = if s.is_dark {
        blend_hex(s.sidebar, s.bg, 0.55)
    } else {
        blend_hex(s.card, 0xffffff, 0.45)
    };
    let prim_hover = blend_hex(eff_primary, s.bg, 0.12);
    let prim_active = blend_hex(eff_primary, s.bg, 0.22);
    let table_bg = blend_hex(s.sidebar, s.bg, 0.45);
    let table_head = s.secondary;
    let table_even = blend_hex(s.bg, s.card, 0.55);
    let table_hover = sec_hover;

    Theme::update(cx, |theme| {
        let hex = |v: u32| -> Hsla { hex_hsla(v, 1.0) };
        theme.radius = px(10.);
        theme.colors.background = hex(s.bg);
        theme.colors.foreground = hex(s.fg);
        theme.colors.title_bar = hex(s.bg);
        theme.colors.title_bar_border = hex(s.bg);
        theme.colors.sidebar = hex(s.sidebar);
        theme.colors.sidebar_foreground = hex(blend_hex(s.fg, s.muted, 0.16));
        theme.colors.sidebar_border = hex(s.sidebar_border);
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
        theme.colors.list = hex(s.bg);
        theme.colors.list_hover = hex(s.sidebar_accent);
        theme.colors.list_active = hex(sec_hover);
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
        theme.colors.table = hex(table_bg);
        theme.colors.table_head = hex(table_head);
        theme.colors.table_head_foreground = hex(s.fg);
        theme.colors.table_even = hex(table_even);
        theme.colors.table_hover = hex(table_hover);
        theme.colors.table_row_border = hex(s.border);
        theme.colors.selection = hex_hsla(s.sel, if s.is_dark { 0.24 } else { 0.22 });
    });
}

/// Preserva bit a bit la paleta original **Cockpit Graphite (Base)**.
pub(crate) fn apply_codex_dark_theme(cx: &mut gpui::App) {
    store_current_palette(ActivePalette::from_preset(ThemePreset::CockpitGraphite, false));
    apply_codex_dark_theme_exact(cx);
}

fn apply_codex_dark_theme_exact(cx: &mut gpui::App) {
    Theme::update(cx, |theme| {
        let hex = |v: u32| -> Hsla { hex_hsla(v, 1.0) };
        theme.radius = px(10.);
        theme.colors.background = hex(0x18181c);
        theme.colors.foreground = hex(0xececf1);
        theme.colors.title_bar = hex(0x18181c);
        theme.colors.title_bar_border = hex(0x18181c);
        theme.colors.sidebar = hex(0x121215);
        theme.colors.sidebar_foreground = hex(0xdcdce4);
        theme.colors.sidebar_border = hex(0x25252d);
        theme.colors.sidebar_accent = hex(0x222229);
        theme.colors.sidebar_accent_foreground = hex(0xf4f4f6);
        theme.colors.muted = hex(0x1e1e23);
        theme.colors.muted_foreground = hex(0x9898a3);
        theme.colors.secondary = hex(0x202026);
        theme.colors.secondary_hover = hex(0x2a2a32);
        theme.colors.secondary_active = hex(0x32323c);
        theme.colors.secondary_foreground = hex(0xececf1);
        theme.colors.accent = hex(0x26262d);
        theme.colors.accent_foreground = hex(0xf4f4f6);
        theme.colors.popover = hex(0x16181c);
        theme.colors.popover_foreground = hex(0xececf1);
        theme.tokens.popover = hex(0x16181c).into();
        theme.colors.border = hex(0x2b2b34);
        theme.colors.input = hex(0x2b2b33);
        theme.colors.list = hex(0x18181b);
        theme.colors.list_hover = hex(0x222228);
        theme.colors.list_active = hex(0x282830);
        theme.colors.button = hex(0x202026);
        theme.colors.button_hover = hex(0x2a2a32);
        theme.colors.button_active = hex(0x32323c);
        theme.colors.button_foreground = hex(0xececf1);
        theme.colors.primary = hex(0xe8e8ed);
        theme.colors.primary_hover = hex(0xd8d8e0);
        theme.colors.primary_active = hex(0xc8c8d2);
        theme.colors.primary_foreground = hex(0x111113);
        theme.colors.button_primary = hex(0xe8e8ed);
        theme.colors.button_primary_hover = hex(0xd8d8e0);
        theme.colors.button_primary_active = hex(0xc8c8d2);
        theme.colors.button_primary_foreground = hex(0x111113);
        theme.colors.table = hex(0x16171d);
        theme.colors.table_head = hex(0x21232d);
        theme.colors.table_head_foreground = hex(0xf3f4f8);
        theme.colors.table_even = hex(0x1b1c24);
        theme.colors.table_hover = hex(0x242632);
        theme.colors.table_row_border = hex(0x2a2c37);
        theme.colors.selection = hex_hsla(0x528bff, 0.24);
    });
}
