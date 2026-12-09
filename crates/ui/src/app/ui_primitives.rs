//! Paleta flotante, primitivas de menús/popovers y limpieza de texto interno de agentes.

use super::*;

#[derive(Clone, Copy)]
pub(in crate::app) struct FloatingPalette {
    pub(in crate::app) menu_bg: gpui::Rgba,
    pub(in crate::app) card_bg: gpui::Rgba,
    pub(in crate::app) border: gpui::Rgba,
    pub(in crate::app) hairline: gpui::Rgba,
    pub(in crate::app) row_hover: gpui::Rgba,
    pub(in crate::app) row_active: gpui::Rgba,
    pub(in crate::app) row_active_border: gpui::Rgba,
    pub(in crate::app) pill_bg: gpui::Rgba,
    pub(in crate::app) pill_active_bg: gpui::Rgba,
}

pub(in crate::app) fn floating_palette(_is_dark: bool) -> FloatingPalette {
    let pal = crate::theme::current_palette();
    FloatingPalette {
        menu_bg: pal.glass_surface(pal.popover, 0.93),
        card_bg: pal.card,
        border: pal.border,
        hairline: pal.hairline,
        row_hover: pal.row_hover,
        row_active: pal.row_active,
        row_active_border: pal.row_active_border,
        pill_bg: pal.pill_bg,
        pill_active_bg: pal.pill_active_bg,
    }
}

/// Quiet uppercase section header inside unified menus.
pub(in crate::app) fn menu_section_header(title: impl Into<gpui::SharedString>, muted: gpui::Hsla) -> impl IntoElement {
    let hc = crate::theme::current_palette().high_contrast;
    div()
        .px_2p5()
        .pt_1()
        .pb_1()
        .text_size(px(10.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(if hc { muted } else { gpui::Hsla { alpha: 0.68, ..muted } })
        .child(title.into())
}

/// Quiet uppercase section label without horizontal padding, for cards inside floating modals.
pub(in crate::app) fn modal_section_label(title: impl Into<gpui::SharedString>, muted: gpui::Hsla) -> impl IntoElement {
    let hc = crate::theme::current_palette().high_contrast;
    div()
        .text_size(px(10.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(if hc { muted } else { gpui::Hsla { alpha: 0.70, ..muted } })
        .child(title.into())
}

/// Subtle inset section surface for cards inside floating modals (adapts to theme + HC).
pub(in crate::app) fn modal_surface_bg(is_dark: bool) -> gpui::Rgba {
    let pal = crate::theme::current_palette();
    if pal.high_contrast {
        pal.pill_bg
    } else if is_dark {
        pal.row_hover
    } else {
        pal.pill_bg
    }
}

/// Subtle inset KPI / row surface nested inside a modal section card.
pub(in crate::app) fn modal_tile_bg(is_dark: bool) -> gpui::Rgba {
    floating_palette(is_dark).pill_bg
}

/// Quiet 6px circular semantic status dot.
pub(in crate::app) fn status_dot(color: gpui::Rgba) -> impl IntoElement {
    div().size(px(6.)).rounded_full().flex_shrink_0().bg(color)
}

/// Subtle horizontal hairline divider inside unified menus.
pub(in crate::app) fn menu_divider(is_dark: bool) -> impl IntoElement {
    let pal = floating_palette(is_dark);
    div().my_1().mx_1p5().h(px(1.)).bg(pal.hairline)
}

/// Unified pill badge for menu rows (adapts to active theme, monochrome & high contrast).
pub(in crate::app) fn menu_pill_badge(
    text: impl Into<gpui::SharedString>,
    active: bool,
    green_tint: bool,
    is_dark: bool,
    fg: gpui::Hsla,
    muted: gpui::Hsla,
) -> impl IntoElement {
    let pal = floating_palette(is_dark);
    let theme_pal = crate::theme::current_palette();
    let (bg, col) = if active && green_tint && theme_pal.monochrome {
        (theme_pal.primary, gpui::rgb_to_hsla(theme_pal.primary_fg))
    } else if active && green_tint {
        let alpha = if theme_pal.high_contrast {
            if is_dark { 0.24 } else { 0.18 }
        } else if is_dark {
            0.16
        } else {
            0.14
        };
        (
            crate::theme::rgba_with_alpha(theme_pal.ok_hex, alpha),
            gpui::rgb_to_hsla(theme_pal.ok),
        )
    } else if active {
        (pal.pill_active_bg, fg)
    } else {
        (pal.pill_bg, muted)
    };
    div()
        .flex_shrink_0()
        .px_2()
        .py(px(1.5))
        .rounded_full()
        .bg(bg)
        .when(theme_pal.high_contrast, |d| {
            d.border_1().border_color(if active {
                theme_pal.primary
            } else {
                theme_pal.border
            })
        })
        .text_size(px(10.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(col)
        .child(text.into())
}

/// Unified elevated rounded-14px menu surface for all Cockpit popovers (matches web-style floating cards).
pub(in crate::app) fn style_menu_popover(popover: Popover, is_dark: bool) -> Popover {
    let pal = floating_palette(is_dark);
    popover
        .offset(px(6.))
        .p(px(6.))
        .rounded(px(14.))
        .bg(pal.menu_bg)
        .border_1()
        .border_color(pal.border)
        .shadow(floating_card_shadow(is_dark, false))
}

/// Crisp 16x16 soft-amber circular pause badge for interrupted responses (replaces hollow `Square`).
pub(in crate::app) fn render_interrupted_glyph(is_dark: bool) -> impl IntoElement {
    let pal = crate::theme::current_palette();
    let bg = crate::theme::rgba_with_alpha(pal.warn_hex, if is_dark { 0.14 } else { 0.12 });
    let border = crate::theme::rgba_with_alpha(pal.warn_hex, if is_dark { 0.28 } else { 0.24 });
    let bar = pal.warn;
    h_flex()
        .flex_shrink_0()
        .size(px(16.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .items_center()
        .justify_center()
        .gap(px(2.))
        .child(div().w(px(2.)).h(px(6.5)).rounded_full().bg(bar))
        .child(div().w(px(2.)).h(px(6.5)).rounded_full().bg(bar))
}

/// Strips internal Antigravity CLI idle notices (`> `root agent idle; waiting for ...``)
/// that leak into assistant text streams when background tasks are awaited.
pub(in crate::app) fn clean_internal_agent_noise(text: &str) -> (String, bool) {
    if !text.contains("root agent idle") {
        return (text.to_string(), false);
    }
    let mut had_noise = false;
    let mut kept: Vec<&str> = Vec::new();
    for line in text.lines() {
        let t = line.trim().trim_start_matches('>').trim().trim_matches('`').trim();
        if t.starts_with("root agent idle;") && t.contains("background task") {
            had_noise = true;
            continue;
        }
        kept.push(line);
    }
    let joined = kept.join("\n");
    let cleaned = if had_noise {
        joined.trim_start_matches('\n').to_string()
    } else {
        joined
    };
    (cleaned, had_noise)
}

/// Removes redundant project prefixes added by `/recover` (e.g. `Juego · `, `Cockpit · `, `<folder> · `).
pub(in crate::app) fn strip_recovered_project_prefix(title: &str, working_dir: &Path) -> String {
    let trimmed = title.trim();
    if let Some((prefix, rest)) = trimmed.split_once(" · ") {
        let rest = rest.trim();
        if !rest.is_empty() {
            let folder_name = working_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let p_low = prefix.trim().to_ascii_lowercase();
            let matches_folder = !folder_name.is_empty() && p_low == folder_name.to_ascii_lowercase();
            let matches_known = p_low == "cockpit" || p_low == "juego";
            if matches_folder || matches_known {
                return rest.to_string();
            }
        }
    }
    trimmed.to_string()
}

pub(in crate::app) fn parse_steer_entry(summary: &str) -> (bool, &str, Option<&str>, &str) {
    if let Some(rest) = summary.strip_prefix("seen|") {
        let mut parts = rest.splitn(3, '|');
        let hm = parts.next().unwrap_or("");
        let via = parts.next().filter(|s| !s.is_empty());
        let text = parts.next().unwrap_or("");
        (true, hm, via, text)
    } else if let Some(rest) = summary.strip_prefix("pending|") {
        let mut parts = rest.splitn(2, '|');
        let hm = parts.next().unwrap_or("");
        let text = parts.next().unwrap_or("");
        (false, hm, None, text)
    } else {
        (false, "", None, summary)
    }
}

pub(in crate::app) type ThreadId = AgentId;

