use crate::readability::ui_px;
use gpui::{
    FontStyle, FontWeight, HighlightStyle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement as _, Styled, StyledText, div, px, rgb,
    rgb_to_hsla,
};
use gpui_kit::component::{h_flex, v_flex};
use orchestrator_core::{AnsiColor, AnsiStyle, StyledSegment};

/// Renders raw PTY lines with preserved ANSI SGR styling inside a bounded, scrollable,
/// wrapped terminal viewport so long console streams remain fast and usable.
pub fn render_ansi_lines(turn_id: usize, lines: &[Vec<StyledSegment>], copy: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static) -> impl IntoElement {
    let default_fg = rgb_to_hsla(rgb(0xe2e8f0));
    let font_family: SharedString = crate::theme::MONO_FONT.into();
    let total_lines = lines.len();
    v_flex()
        .w_full()
        .min_w_0()
        .rounded(crate::theme::radius::control())
        .border_1()
        .border_color(rgb(0x27272e))
        .bg(rgb(0x0c0c0f))
        .overflow_hidden()
        .child(
            h_flex()
                .w_full()
                .px_3()
                .py_1p5()
                .rounded_tl(crate::theme::radius::control_inner())
                .rounded_tr(crate::theme::radius::control_inner())
                .items_center()
                .justify_between()
                .bg(rgb(0x141418))
                .border_b_1()
                .border_color(rgb(0x27272e))
                .child(
                    div()
                        .text_size(ui_px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(0xa1a1aa))
                        .child(format!("Terminal · {total_lines} {}", crate::i18n::t("lines", "líneas"))),
                )
                .child(
                    div().id(("copy-terminal", turn_id)).cursor_pointer()
                        .text_size(ui_px(11.)).text_color(rgb(0xcbd5e1))
                        .child(crate::i18n::t("Copy buffer", "Copiar registro"))
                        .on_click(copy),
                ),
        )
        .child(
            v_flex()
                .id(("ansi-console-scroll", turn_id))
                .w_full()
                .min_w_0()
                .max_h(ui_px(360.))
                .overflow_y_scroll()
                .overflow_x_hidden()
                .p_2()
                .gap_0p5()
                .text_color(rgb(0xe2e8f0))
                .font_family(font_family)
                .text_size(ui_px(11.5))
                .children(lines.iter().enumerate().map(|(ix, segments)| {
                    const MAX_LINE_BYTES: usize = 4096;
                    let mut full_text = String::new();
                    let mut runs: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
                    let mut truncated = false;

                    for seg in segments {
                        if full_text.len() >= MAX_LINE_BYTES {
                            truncated = true;
                            break;
                        }
                        let remaining = MAX_LINE_BYTES - full_text.len();
                        let slice = if seg.text.len() <= remaining {
                            seg.text.as_str()
                        } else {
                            truncated = true;
                            let cut = seg.text.floor_char_boundary(remaining);
                            &seg.text[..cut]
                        };
                        let start = full_text.len();
                        full_text.push_str(slice);
                        let end = full_text.len();
                        if end > start {
                            runs.push((start..end, ansi_to_highlight_style(&seg.style, default_fg)));
                        }
                    }

                    if truncated {
                        full_text.push('…');
                    }
                    if full_text.is_empty() {
                        full_text.push(' ');
                    }

                    h_flex()
                        .id(("ansi-line", ix))
                        .w_full()
                        .min_w_0()
                        .overflow_x_hidden()
                        .items_start()
                        .gap_2()
                        .px_1p5()
                        .py_0p5()
                        .child(
                            div()
                                .w(ui_px(32.))
                                .flex_shrink_0()
                                .text_size(ui_px(10.5))
                                .text_color(rgb(0x52525b))
                                .child(format!("{:>3}", ix + 1)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .child(StyledText::new(full_text).with_highlights(runs)),
                        )
                })),
        )
}

/// Builds a GPUI `StyledText` for a single ANSI-styled terminal line (preserving SGR colors).
pub fn render_styled_ansi_line(segments: &[StyledSegment], default_fg: Hsla) -> StyledText {
    const MAX_LINE_BYTES: usize = 800;
    let mut full_text = String::new();
    let mut runs: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    let mut truncated = false;

    for seg in segments {
        if full_text.len() >= MAX_LINE_BYTES {
            truncated = true;
            break;
        }
        let remaining = MAX_LINE_BYTES - full_text.len();
        let slice = if seg.text.len() <= remaining {
            seg.text.as_str()
        } else {
            truncated = true;
            let cut = seg.text.floor_char_boundary(remaining);
            &seg.text[..cut]
        };
        let start = full_text.len();
        full_text.push_str(slice);
        let end = full_text.len();
        if end > start {
            runs.push((start..end, ansi_to_highlight_style(&seg.style, default_fg)));
        }
    }

    if truncated {
        full_text.push('…');
    }
    if full_text.is_empty() {
        full_text.push(' ');
    }
    StyledText::new(full_text).with_highlights(runs)
}

fn ansi_to_highlight_style(style: &AnsiStyle, default_fg: Hsla) -> HighlightStyle {
    let mut color = style.fg.map(map_ansi_color).unwrap_or(default_fg);
    if style.dim {
        color.alpha *= 0.65;
    }

    HighlightStyle {
        color: Some(color),
        background_color: style.bg.map(map_ansi_color),
        font_weight: style.bold.then_some(FontWeight::BOLD),
        font_style: style.italic.then_some(FontStyle::Italic),
        underline: style.underline.then(|| gpui::UnderlineStyle {
            thickness: px(1.),
            color: Some(color),
            wavy: false,
        }),
        ..Default::default()
    }
}

fn map_ansi_color(color: AnsiColor) -> Hsla {
    let rgba = match color {
        AnsiColor::Default | AnsiColor::White => rgb(0xe2e8f0),
        AnsiColor::Black => rgb(0x1e293b),
        AnsiColor::Red => rgb(0xf87171),
        AnsiColor::Green => rgb(0x4ade80),
        AnsiColor::Yellow => rgb(0xfacc15),
        AnsiColor::Blue => rgb(0x60a5fa),
        AnsiColor::Magenta => rgb(0xc084fc),
        AnsiColor::Cyan => rgb(0x22d3ee),
        AnsiColor::BrightBlack => rgb(0x64748b),
        AnsiColor::BrightRed => rgb(0xfca5a5),
        AnsiColor::BrightGreen => rgb(0x86efac),
        AnsiColor::BrightYellow => rgb(0xfde047),
        AnsiColor::BrightBlue => rgb(0x93c5fd),
        AnsiColor::BrightMagenta => rgb(0xd8b4fe),
        AnsiColor::BrightCyan => rgb(0x67e8f9),
        AnsiColor::BrightWhite => rgb(0xf8fafc),
        AnsiColor::Rgb(r, g, b) => {
            let packed = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            rgb(packed)
        }
    };
    rgb_to_hsla(rgba)
}
