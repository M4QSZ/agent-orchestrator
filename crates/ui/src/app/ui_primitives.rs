//! Paleta flotante, primitivas de menús/popovers y limpieza de texto interno de agentes.

use crate::readability::ui_px;
use super::*;

/// Standardized dimensions for all floating modals and dropdown/popover menus
/// so every overlay shares one predictable, cohesive visual frame across macOS, Linux & Windows.
pub(in crate::app) const MODAL_MAX_W: f32 = 860.0;
pub(in crate::app) const MODAL_HUB_MAX_W: f32 = 1060.0;
pub(in crate::app) const MODAL_MAX_H: f32 = 660.0;
pub(in crate::app) const POPOVER_MENU_W: f32 = 320.0;
pub(in crate::app) const POPOVER_MENU_MAX_H: f32 = 420.0;

pub(in crate::app) fn clamp_overlay_dim(preferred_px: f32, viewport_px: f32, margin_px: f32, floor_px: f32) -> f32 {
    let max_px = (viewport_px - margin_px).max(floor_px.min(viewport_px));
    preferred_px.min(max_px)
}

/// Clamps a logical popover width against the live window viewport so menus stay
/// fully inside the window at 160–200% zoom and on narrow 340px windows.
pub(in crate::app) fn clamped_popover_w(preferred_logical: f32, window: &Window) -> gpui::Pixels {
    let vp_w = window.viewport_size().width.as_f32();
    let margin = (ui_px(24.).as_f32()).min(vp_w * 0.12);
    px(clamp_overlay_dim(ui_px(preferred_logical).as_f32(), vp_w, margin, 120.0))
}

/// Clamps a logical popover max-height against the live window viewport so tall
/// dropdowns always remain scrollable inside the visible window.
pub(in crate::app) fn clamped_popover_max_h(preferred_logical: f32, window: &Window) -> gpui::Pixels {
    let vp_h = window.viewport_size().height.as_f32();
    let reserve = (ui_px(84.).as_f32()).min(vp_h * 0.24);
    px(clamp_overlay_dim(ui_px(preferred_logical).as_f32(), vp_h, reserve, 140.0))
}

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
        menu_bg: pal.menu_surface(),
        card_bg: pal.card,
        border: pal.glass_border(),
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
        .text_size(ui_px(10.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(if hc { muted } else { gpui::Hsla { alpha: 0.68, ..muted } })
        .child(title.into())
}

/// Quiet uppercase section label without horizontal padding, for cards inside floating modals.
pub(in crate::app) fn modal_section_label(title: impl Into<gpui::SharedString>, muted: gpui::Hsla) -> impl IntoElement {
    let hc = crate::theme::current_palette().high_contrast;
    div()
        .text_size(ui_px(10.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(if hc { muted } else { gpui::Hsla { alpha: 0.70, ..muted } })
        .child(title.into())
}

/// Settings use spacing between groups. Retain the full outline in contrast mode.
pub(in crate::app) fn settings_section<T: gpui::Styled>(
    group: T,
    surface: gpui::Rgba,
    edge: gpui::Rgba,
) -> T {
    if crate::theme::current_palette().high_contrast {
        group.bg(surface).border_1().border_color(edge)
    } else {
        group
    }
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
    div().size(ui_px(6.)).rounded_full().flex_shrink_0().bg(color)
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
    let text: gpui::SharedString = text.into();
    let uses_shortcut_glyph = text.contains('⌘') || text.contains('⌃') || text.contains('⇧') || text.contains('⌥') || text.contains('↵');
    div()
        .flex_shrink_0()
        .px_2()
        .min_h(ui_px(crate::theme::controls::ACTION_SIZE))
        .line_height(ui_px(14.))
        .flex().items_center().justify_center()
        .rounded_full()
        .bg(bg)
        .when(theme_pal.high_contrast, |d| {
            d.border_1().border_color(if active {
                theme_pal.primary
            } else {
                theme_pal.border
            })
        })
        .when(uses_shortcut_glyph, |d| d.font_family(crate::theme::SHORTCUT_FONT))
        .text_size(ui_px(crate::theme::controls::CAPTION))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(col)
        .child(text)
}

/// Unified elevated rounded-14px menu surface for all Cockpit popovers (concentric with 18px panels).
pub(in crate::app) fn style_menu_popover(popover: Popover, is_dark: bool) -> Popover {
    let pal = floating_palette(is_dark);
    popover
        .offset(ui_px(6.))
        .p(ui_px(6.))
        .font_family(crate::theme::UI_FONT)
        .font_weight(gpui::FontWeight::LIGHT)
        .rounded(crate::theme::radius::surface())
        .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
        .overflow_hidden()
        .bg(pal.menu_bg)
        .border_1()
        .border_color(pal.border)
        .shadow(floating_card_shadow(is_dark, false))
}

/// Smooth critically-damped macOS-style spring for sliding sidebars & panels .
#[inline]
pub(in crate::app) fn panel_slide_spring() -> gpui::SpringConfig {
    crate::theme::motion::panel_spring()
}

/// Refined ease-out spring for overlays, menus, view swaps & popovers (critically damped).
#[inline]
pub(in crate::app) fn snappy_ui_spring() -> gpui::SpringConfig {
    crate::theme::motion::quick_spring()
}

/// Match the first reply and the composer without displacing the scroll anchor.
#[inline]
pub(in crate::app) fn dock_settle_spring() -> gpui::SpringConfig {
    crate::theme::motion::panel_spring()
}

/// Crisp 16x16 soft-amber circular pause badge for interrupted responses (replaces hollow `Square`).
pub(in crate::app) fn render_interrupted_glyph(is_dark: bool) -> impl IntoElement {
    let pal = crate::theme::current_palette();
    let bg = crate::theme::rgba_with_alpha(pal.warn_hex, if is_dark { 0.14 } else { 0.12 });
    let border = crate::theme::rgba_with_alpha(pal.warn_hex, if is_dark { 0.28 } else { 0.24 });
    let bar = pal.warn;
    h_flex()
        .flex_shrink_0()
        .size(ui_px(16.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .items_center()
        .justify_center()
        .gap(ui_px(2.))
        .child(div().w(ui_px(2.)).h(ui_px(6.5)).rounded_full().bg(bar))
        .child(div().w(ui_px(2.)).h(ui_px(6.5)).rounded_full().bg(bar))
}

fn is_cli_stderr_tracing_noise(trimmed_unquoted: &str) -> bool {
    if trimmed_unquoted.starts_with("root agent idle;")
        && trimmed_unquoted.contains("background task")
    {
        return true;
    }
    // Matches ISO-8601 tracing lines emitted on stderr by Codex / Rust CLIs, e.g.:
    // `2026-12-10T02:06:38.681973Z ERROR rmcp::transport::worker: ...`
    // `2026-12-10T02:06:38.682022Z  WARN codex_mcp_startup: ...`
    let b = trimmed_unquoted.as_bytes();
    let looks_iso_ts = b.len() > 24
        && b[0..4].iter().all(|c| c.is_ascii_digit())
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && (trimmed_unquoted.contains(" ERROR ")
            || trimmed_unquoted.contains(" WARN ")
            || trimmed_unquoted.contains(" INFO ")
            || trimmed_unquoted.contains(" DEBUG ")
            || trimmed_unquoted.contains(" TRACE "));
    looks_iso_ts
        || trimmed_unquoted.contains("codex_mcp_startup:")
        || trimmed_unquoted.contains("rmcp::transport::worker:")
}

/// Strips internal CLI idle notices (`> `root agent idle; waiting for ...``) and
/// legacy stderr tracing lines (`> `2026-... ERROR/WARN ...``) that leaked into
/// assistant text streams.
pub(in crate::app) fn clean_internal_agent_noise(text: &str) -> (String, bool) {
    let may_have_noise = text.contains("root agent idle")
        || text.contains("codex_mcp_startup")
        || text.contains("rmcp::transport::worker")
        || (text.contains("> `")
            && (text.contains(" ERROR ") || text.contains(" WARN ")));
    if !may_have_noise {
        return (text.to_string(), false);
    }
    let mut had_noise = false;
    let mut kept: Vec<&str> = Vec::new();
    for line in text.lines() {
        let stripped_quote = line.trim().trim_start_matches('>').trim();
        // Check `` `noise` trailing reply `` first so a reply appended on the same line is preserved.
        if let Some(after_open) = stripped_quote.strip_prefix('`')
            && let Some((inside, rest)) = after_open.split_once('`')
            && is_cli_stderr_tracing_noise(inside.trim())
        {
            had_noise = true;
            let tail = rest.trim();
            if !tail.is_empty() {
                kept.push(tail);
            }
            continue;
        }
        let unquoted = stripped_quote.trim_matches('`').trim();
        if is_cli_stderr_tracing_noise(unquoted) {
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

#[cfg(test)]
mod tests {
    use super::{POPOVER_MENU_W, clamp_overlay_dim, clean_internal_agent_noise};

    #[test]
    fn clean_internal_agent_noise_strips_codex_stderr_lines_and_keeps_reply() {
        let input = "\n> `2026-12-10T02:06:38.681973Z ERROR rmcp::transport::worker: worker quit`\n> `2026-12-10T02:06:38.682022Z  WARN codex_mcp_startup: MCP server unavailable` Voy a abrir el diseño.\n";
        let (cleaned, had_noise) = clean_internal_agent_noise(input);
        assert!(had_noise);
        assert_eq!(cleaned, "Voy a abrir el diseño.");
    }

    #[test]
    fn popover_clamping_fits_340px_and_20_to_200_zoom() {
        for zoom in [0.2_f32, 0.6, 1.0, 1.6, 2.0] {
            for vp in [340.0_f32, 600.0, 1280.0] {
                let margin = (24.0 * zoom).min(vp * 0.12);
                let w = clamp_overlay_dim(POPOVER_MENU_W * zoom, vp, margin, 120.0);
                assert!(w <= vp, "zoom={zoom} vp={vp} w={w}");
                assert!(w > 0.0, "zoom={zoom} vp={vp} w={w}");
            }
        }
    }
}

