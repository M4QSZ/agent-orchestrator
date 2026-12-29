//! Overlay compartido de texto predictivo inline a la derecha del cursor + pill `Tab`.
//!
//! Se reutiliza en el compositor principal (`TextareaState`), Project Hub (`InputState`)
//! y compositor de equipos remotos (`PeerHub.prompt_input`), manteniendo alineación exacta,
//! recorte seguro con `…` y badge `Tab` visible incluso cerca del borde derecho.

use super::*;
use crate::readability::ui_px;

pub(in crate::app) struct GhostInputGeometry {
    pub focused: bool,
    pub sel_empty: bool,
    pub at_eof: bool,
    pub at_line_end: bool,
    pub cursor_layout: Option<(gpui::Bounds<gpui::Pixels>, gpui::Pixels)>,
    pub input_bounds: gpui::Bounds<gpui::Pixels>,
    pub text_bounds: Option<gpui::Bounds<gpui::Pixels>>,
    pub scroll_offset: gpui::Point<gpui::Pixels>,
}

fn line_end_flags(val: &str, cursor: usize) -> (bool, bool) {
    let mut cur = cursor.min(val.len());
    while cur > 0 && !val.is_char_boundary(cur) {
        cur -= 1;
    }
    let tail = &val[cur..];
    let eof = tail.is_empty();
    (eof, eof || tail.starts_with('\n'))
}

pub(in crate::app) fn textarea_ghost_geometry(
    input: &Entity<TextareaState>,
    window: &gpui::Window,
    cx: &gpui::App,
) -> GhostInputGeometry {
    let st = input.read(cx);
    let val = st.value();
    let (at_eof, at_line_end) = line_end_flags(&val, st.cursor());
    GhostInputGeometry {
        focused: st.presentation().focus_handle().is_focused(window),
        sel_empty: st.selected_range().is_empty(),
        at_eof,
        at_line_end,
        cursor_layout: st.cursor_layout(),
        input_bounds: st.input_bounds(),
        text_bounds: st.text_bounds(),
        scroll_offset: st.scroll_offset(),
    }
}

pub(in crate::app) fn input_ghost_geometry(
    input: &Entity<InputState>,
    window: &gpui::Window,
    cx: &gpui::App,
) -> GhostInputGeometry {
    let st = input.read(cx);
    let val = st.value();
    let (at_eof, at_line_end) = line_end_flags(&val, st.cursor());
    GhostInputGeometry {
        focused: st.presentation().focus_handle().is_focused(window),
        sel_empty: st.selected_range().is_empty(),
        at_eof,
        at_line_end,
        cursor_layout: st.cursor_layout(),
        input_bounds: st.input_bounds(),
        text_bounds: st.text_bounds(),
        scroll_offset: st.scroll_offset(),
    }
}

pub(in crate::app) fn render_inline_ghost_overlay(
    ghost: String,
    is_dark: bool,
    muted: gpui::Hsla,
    read_geom: impl Fn(&gpui::Window, &gpui::App) -> GhostInputGeometry + 'static,
) -> impl IntoElement {
    let ghost_color: gpui::Hsla = if is_dark {
        gpui::Hsla { alpha: 0.56, ..muted }
    } else {
        gpui::Hsla { alpha: 0.60, ..muted }
    };
    let tab_bg: gpui::Hsla = if is_dark {
        gpui::Hsla { alpha: 0.14, ..muted }
    } else {
        gpui::Hsla { alpha: 0.12, ..muted }
    };
    let tab_fg: gpui::Hsla = if is_dark {
        gpui::Hsla { alpha: 0.74, ..muted }
    } else {
        gpui::Hsla { alpha: 0.78, ..muted }
    };

    div()
        .absolute()
        .inset_0()
        .text_sm()
        .line_height(gpui::rems(1.25))
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |canvas_bounds, _, window, cx| {
                    let first_line = ghost.lines().next().unwrap_or("");
                    if first_line.is_empty() {
                        return;
                    }
                    let geom = read_geom(window, cx);
                    if !geom.focused || !geom.sel_empty || !geom.at_line_end {
                        return;
                    }
                    let Some((cursor_bounds, line_height)) = geom.cursor_layout else {
                        return;
                    };
                    let viewport = if geom.input_bounds.size.width > px(0.)
                        && geom.input_bounds.size.height > px(0.)
                    {
                        geom.input_bounds
                    } else if let Some(tb) = geom.text_bounds
                        && tb.size.width > px(0.)
                        && tb.size.height > px(0.)
                    {
                        gpui::Bounds::new(canvas_bounds.origin, tb.size)
                    } else {
                        canvas_bounds
                    };
                    let inner_left = viewport.left().max(canvas_bounds.left());
                    let inner_right =
                        viewport.right().min(canvas_bounds.right()) - ui_px(4.);
                    let inner_top = viewport.top().max(canvas_bounds.top());
                    let inner_bottom = viewport.bottom().min(canvas_bounds.bottom());
                    if inner_right <= inner_left || inner_bottom <= inner_top {
                        return;
                    }
                    let cursor_height = if cursor_bounds.size.height > px(0.) {
                        cursor_bounds.size.height
                    } else {
                        line_height * 0.85
                    };
                    // `cursor_bounds.origin.x` already includes horizontal scroll;
                    // `cursor_bounds.origin.y` is in content coordinates and needs `scroll_offset.y`.
                    let line_y = cursor_bounds.origin.y + geom.scroll_offset.y
                        - (line_height - cursor_height) * 0.5;
                    let ghost_x = cursor_bounds.origin.x + cursor_bounds.size.width;
                    if line_y + line_height <= inner_top
                        || line_y >= inner_bottom
                        || ghost_x < inner_left - ui_px(2.)
                    {
                        return;
                    }
                    let mut paint_x = ghost_x.max(inner_left);
                    let mut paint_y = line_y;
                    let mut available_w = (inner_right - paint_x).max(px(0.));
                    let mut display_text = first_line;
                    // Drop to the next visual line near the right edge when vertical room exists.
                    let wrap_bottom = inner_bottom.max(canvas_bounds.bottom());
                    if available_w < ui_px(28.)
                        && geom.at_eof
                        && line_y + line_height * 1.65 <= wrap_bottom
                    {
                        paint_x = inner_left;
                        paint_y = line_y + line_height;
                        available_w = (inner_right - inner_left).max(px(0.));
                        display_text = first_line.trim_start_matches([' ', '\t']);
                        if display_text.is_empty() {
                            return;
                        }
                    }
                    if available_w <= ui_px(10.) {
                        return;
                    }
                    let text_style = window.text_style();
                    let font = text_style.font();
                    let font_size = text_style.font_size.to_pixels(window.rem_size());
                    let shape_ghost = |s: &str, window: &mut gpui::Window| {
                        let run = gpui::TextRun {
                            len: s.len(),
                            font: font.clone(),
                            color: ghost_color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                            letter_spacing: None,
                        };
                        window.text_system().shape_line(
                            gpui::SharedString::from(s.to_string()),
                            font_size,
                            &[run],
                        )
                    };
                    let mut shaped = shape_ghost(display_text, window);
                    let badge_w = ui_px(26.);
                    let badge_gap = ui_px(6.);
                    let tab_reserve = if available_w > ui_px(48.) {
                        badge_w + badge_gap
                    } else {
                        px(0.)
                    };
                    let max_text_w = (available_w - tab_reserve).max(ui_px(10.));
                    if shaped.width > max_text_w {
                        let char_ends: Vec<usize> = display_text
                            .char_indices()
                            .map(|(i, c)| i + c.len_utf8())
                            .collect();
                        let mut lo = 0usize;
                        let mut hi = char_ends.len();
                        let mut best: Option<gpui::ShapedLine> = None;
                        while lo < hi {
                            let mid = (lo + hi + 1) / 2;
                            let cand = format!("{}…", &display_text[..char_ends[mid - 1]]);
                            let line = shape_ghost(&cand, window);
                            if line.width <= max_text_w {
                                best = Some(line);
                                lo = mid;
                            } else {
                                hi = mid - 1;
                            }
                        }
                        if let Some(fit) = best {
                            shaped = fit;
                        } else if let Some(&first_end) = char_ends.first() {
                            let single = shape_ghost(&display_text[..first_end], window);
                            if single.width <= available_w {
                                shaped = single;
                            } else {
                                return;
                            }
                        } else {
                            return;
                        }
                    }
                    let clip = gpui::Bounds::new(
                        gpui::point(paint_x, inner_top),
                        gpui::size(
                            available_w.max(px(0.)),
                            (wrap_bottom - inner_top).max(px(0.)),
                        ),
                    );
                    window.with_content_mask(
                        Some(gpui::ContentMask {
                            bounds: clip,
                            fade_out: gpui::Edges::default(),
                        }),
                        |window| {
                            let _ = shaped.paint(
                                gpui::point(paint_x, paint_y),
                                line_height,
                                gpui::TextAlign::Left,
                                None,
                                window,
                                cx,
                            );
                            let badge_x = paint_x + shaped.width + badge_gap;
                            if badge_x + badge_w <= inner_right {
                                let badge_h = (line_height * 0.74).max(ui_px(14.));
                                let badge_y = paint_y + (line_height - badge_h) * 0.5;
                                let badge_rect = gpui::Bounds::new(
                                    gpui::point(badge_x, badge_y),
                                    gpui::size(badge_w, badge_h),
                                );
                                window.paint_quad(
                                    gpui::PaintQuad::new(badge_rect)
                                        .background(tab_bg)
                                        .corner_radii(ui_px(4.)),
                                );
                                let tab_font_size = font_size * 0.74;
                                let tab_run = gpui::TextRun {
                                    len: 3,
                                    font: font.clone(),
                                    color: tab_fg,
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                    letter_spacing: None,
                                };
                                let tab_line = window.text_system().shape_line(
                                    gpui::SharedString::from("Tab"),
                                    tab_font_size,
                                    &[tab_run],
                                );
                                let tab_tx =
                                    badge_x + ((badge_w - tab_line.width).max(px(0.)) * 0.5);
                                let _ = tab_line.paint(
                                    gpui::point(tab_tx, badge_y),
                                    badge_h,
                                    gpui::TextAlign::Left,
                                    None,
                                    window,
                                    cx,
                                );
                            }
                        },
                    );
                },
            )
            .size_full(),
        )
}
