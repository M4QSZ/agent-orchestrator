// cockpit-size: GFM table parser, proportional column sizing, selectable cell renderer, and unit tests.
use crate::readability::ui_px;
use std::ops::Range;

use gpui::{
    AnyElement, App, FontStyle, FontWeight, HighlightStyle, Hsla, InteractiveElement as _,
    IntoElement as _, MouseButton, ParentElement as _, Styled as _, UnderlineStyle,
    Window, div, hsla, prelude::FluentBuilder as _, px, rems, rgb,
};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, h_flex,
    text::{MarkdownNode, MarkdownParseContext, markdown_ast},
    v_flex,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpanKind {
    Bold,
    Code,
    Italic,
    Link,
}

#[derive(Clone, Debug)]
struct RichCell {
    text: String,
    spans: Vec<(Range<usize>, SpanKind)>,
    links: Vec<(Range<usize>, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug)]
struct CockpitTableData {
    aligns: Vec<CellAlign>,
    headers: Vec<RichCell>,
    rows: Vec<Vec<RichCell>>,
    col_hdr_chars: Vec<usize>,
    col_max_chars: Vec<usize>,
    raw_markdown: String,
}

fn collect_inline_cell(node: &markdown_ast::Node, out: &mut RichCell, inherited: Option<SpanKind>) {
    match node {
        markdown_ast::Node::Text(t) => {
            let start = out.text.len();
            out.text.push_str(&t.value);
            let end = out.text.len();
            if let Some(kind) = inherited
                && end > start
            {
                out.spans.push((start..end, kind));
            }
        }
        markdown_ast::Node::InlineCode(c) => {
            let start = out.text.len();
            out.text.push_str(&c.value);
            let end = out.text.len();
            if end > start {
                out.spans.push((start..end, SpanKind::Code));
            }
        }
        markdown_ast::Node::Strong(s) => {
            for ch in &s.children {
                collect_inline_cell(ch, out, Some(SpanKind::Bold));
            }
        }
        markdown_ast::Node::Emphasis(e) => {
            for ch in &e.children {
                collect_inline_cell(ch, out, Some(SpanKind::Italic));
            }
        }
        markdown_ast::Node::Link(l) => {
            let start = out.text.len();
            for ch in &l.children {
                collect_inline_cell(ch, out, Some(SpanKind::Link));
            }
            out.links.push((start..out.text.len(), l.url.clone()));
        }
        markdown_ast::Node::Delete(d) => {
            for ch in &d.children {
                collect_inline_cell(ch, out, inherited);
            }
        }
        markdown_ast::Node::Break(_) => {
            out.text.push(' ');
        }
        other => {
            if let Some(children) = other.children() {
                for ch in children {
                    collect_inline_cell(ch, out, inherited);
                }
            }
        }
    }
}

fn parse_cell(node: &markdown_ast::Node) -> RichCell {
    let mut cell = RichCell {
        text: String::new(),
        spans: Vec::new(),
        links: Vec::new(),
    };
    collect_inline_cell(node, &mut cell, None);
    let leading = cell.text.len() - cell.text.trim_start().len();
    let trimmed = cell.text.trim().to_string();
    let ranges = cell
        .spans
        .iter_mut()
        .map(|(range, _)| range)
        .chain(cell.links.iter_mut().map(|(range, _)| range));
    for range in ranges {
        range.start = range.start.saturating_sub(leading).min(trimmed.len());
        range.end = range.end.saturating_sub(leading).min(trimmed.len());
    }
    cell.spans.retain(|(r, _)| r.end > r.start);
    cell.links
        .retain(|(range, url)| !range.is_empty() && !url.is_empty());
    cell.text = trimmed;
    cell
}

fn normalize_non_overlapping_highlights(
    spans: &[(Range<usize>, SpanKind)],
    is_dark: bool,
    is_header: bool,
    link_color: gpui::Hsla,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut sorted = spans.to_vec();
    sorted.sort_by_key(|(r, _)| (r.start, r.end));
    let mut out: Vec<(Range<usize>, HighlightStyle)> = Vec::with_capacity(sorted.len());
    let mut cursor = 0usize;
    let code_bg: Hsla = if is_dark {
        hsla(0.0, 0.0, 1.0, 0.09)
    } else {
        hsla(0.0, 0.0, 0.0, 0.06)
    };
    let code_fg: Hsla = if is_dark {
        hsla(0.60, 0.30, 0.90, 1.0)
    } else {
        hsla(0.60, 0.32, 0.18, 1.0)
    };

    for (range, kind) in sorted {
        let start = range.start.max(cursor);
        let end = range.end;
        if end <= start {
            continue;
        }
        cursor = end;
        let style = match kind {
            SpanKind::Bold => HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            },
            SpanKind::Italic => HighlightStyle {
                font_style: Some(FontStyle::Italic),
                ..Default::default()
            },
            SpanKind::Code => HighlightStyle {
                color: Some(code_fg),
                background_color: Some(code_bg),
                font_weight: is_header.then_some(FontWeight::SEMIBOLD),
                ..Default::default()
            },
            SpanKind::Link => HighlightStyle {
                color: Some(link_color),
                underline: Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(link_color),
                    wavy: false,
                }),
                ..Default::default()
            },
        };
        out.push((start..end, style));
    }
    out
}

fn has_reference_link(node: &markdown_ast::Node) -> bool {
    matches!(node, markdown_ast::Node::LinkReference(_))
        || node
            .children()
            .is_some_and(|children| children.iter().any(has_reference_link))
}

/// Custom `TextView` block parser that intercepts GFM Markdown tables (`Node::Table`) so Cockpit
/// renders responsive, wrap-safe tables that never clip headers or right-hand prose.
pub fn parse_cockpit_table(
    node: &markdown_ast::Node,
    ctx: &MarkdownParseContext<'_>,
) -> Option<MarkdownNode> {
    let markdown_ast::Node::Table(table) = node else {
        return None;
    };
    // TextView has access to the document's reference definitions.
    if table.children.is_empty() || has_reference_link(node) {
        return None;
    }

    let aligns: Vec<CellAlign> = table
        .align
        .iter()
        .map(|a| match a {
            markdown_ast::AlignKind::Center => CellAlign::Center,
            markdown_ast::AlignKind::Right => CellAlign::Right,
            _ => CellAlign::Left,
        })
        .collect();

    let mut parsed_rows: Vec<Vec<RichCell>> = Vec::with_capacity(table.children.len());
    for row in &table.children {
        if let markdown_ast::Node::TableRow(tr) = row {
            let cells: Vec<RichCell> = tr.children.iter().map(parse_cell).collect();
            parsed_rows.push(cells);
        }
    }
    if parsed_rows.is_empty() {
        return None;
    }

    let headers = parsed_rows.remove(0);
    let col_count = headers
        .len()
        .max(parsed_rows.iter().map(Vec::len).max().unwrap_or(0));
    if col_count == 0 {
        return None;
    }

    let mut col_hdr_chars = vec![1usize; col_count];
    let mut col_max_chars = vec![1usize; col_count];
    for (ix, h) in headers.iter().enumerate() {
        let n = h.text.chars().count().max(1);
        col_hdr_chars[ix] = n;
        col_max_chars[ix] = col_max_chars[ix].max(n);
    }
    for row in &parsed_rows {
        for (ix, cell) in row.iter().enumerate() {
            if ix < col_count {
                let n = cell.text.chars().count();
                col_max_chars[ix] = col_max_chars[ix].max(n);
            }
        }
    }

    let raw_markdown = table
        .position
        .as_ref()
        .and_then(|pos| ctx.source().get(pos.start.offset..pos.end.offset))
        .map(str::to_string)
        .unwrap_or_else(|| {
            let mut lines = Vec::new();
            let h = headers
                .iter()
                .map(|c| c.text.replace('|', "\\|"))
                .collect::<Vec<_>>()
                .join(" | ");
            lines.push(format!("| {h} |"));
            let sep = (0..col_count).map(|_| "---").collect::<Vec<_>>().join(" | ");
            lines.push(format!("| {sep} |"));
            for r in &parsed_rows {
                let line = r
                    .iter()
                    .map(|c| c.text.replace('|', "\\|"))
                    .collect::<Vec<_>>()
                    .join(" | ");
                lines.push(format!("| {line} |"));
            }
            lines.join("\n")
        });

    let plain_text = std::iter::once(&headers)
        .chain(parsed_rows.iter())
        .map(|r| {
            r.iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join("\t")
        })
        .collect::<Vec<_>>()
        .join("\n");

    let data = CockpitTableData {
        aligns,
        headers,
        rows: parsed_rows,
        col_hdr_chars,
        col_max_chars,
        raw_markdown: raw_markdown.clone(),
    };

    Some(
        MarkdownNode::new("cockpit-table", data)
            .text(plain_text)
            .markdown(raw_markdown),
    )
}

#[derive(Clone, Copy)]
enum ColTrack {
    Fixed(f32),
    Flex { grow: f32, min_px: f32 },
}

fn compute_column_tracks(hdr_chars: &[usize], max_chars: &[usize]) -> Vec<ColTrack> {
    let n = hdr_chars.len().max(max_chars.len());
    // Cap per-column minimum so multi-column tables still fit narrow laptop screens cleanly.
    let max_col_min = (440.0 / (n.max(1) as f32)).clamp(52.0, 148.0);
    (0..n)
        .map(|ix| {
            let hdr = hdr_chars.get(ix).copied().unwrap_or(4);
            let mx = max_chars.get(ix).copied().unwrap_or(hdr).clamp(1, 180);
            if hdr <= 4 && mx <= 5 {
                // Ultra-compact index/ID column (e.g. "#", "1a", "6")
                ColTrack::Fixed(40.0)
            } else if mx <= 26 {
                // Short status / verdict / tag column: never clip on narrow viewports
                let min_px = ((hdr.max(6) as f32) * 8.2 + 20.0).clamp(52.0, max_col_min);
                let grow = (mx.max(hdr) as f32).powf(0.75).max(4.0);
                ColTrack::Flex { grow, min_px }
            } else {
                // Prose column: wraps cleanly inside whatever width remains, zero right-edge clip!
                let grow = (mx as f32).powf(0.88).max(12.0);
                ColTrack::Flex { grow, min_px: 0.0 }
            }
        })
        .collect()
}

fn render_cell_div(
    cell: Option<&RichCell>,
    cell_index: usize,
    track: ColTrack,
    align: CellAlign,
    is_header: bool,
    is_last_col: bool,
    is_dark: bool,
    border_col: gpui::Hsla,
    text_col: gpui::Hsla,
    link_col: gpui::Hsla,
    open_link: &(impl Fn(&str, &mut Window, &mut App) + Clone + 'static),
) -> gpui::Div {
    let empty = RichCell {
        text: String::new(),
        spans: Vec::new(),
        links: Vec::new(),
    };
    let cell = cell.unwrap_or(&empty);
    let highlights =
        normalize_non_overlapping_highlights(&cell.spans, is_dark, is_header, link_col);

    let mut d = div()
        .px(ui_px(12.))
        .py(ui_px(if is_header { 9. } else { 8. }))
        .text_color(text_col)
        .text_size(ui_px(if is_header { 12. } else { 13. }))
        .line_height(rems(1.42))
        .whitespace_normal()
        .overflow_hidden()
        .when(is_header, |s| s.font_weight(FontWeight::SEMIBOLD))
        .when(align == CellAlign::Center, |s| s.text_center())
        .when(align == CellAlign::Right, |s| s.text_right())
        .when(!is_last_col, |s| s.border_r_1().border_color(border_col));

    d = match track {
        ColTrack::Fixed(w) => d.w(ui_px(w)).flex_shrink_0(),
        ColTrack::Flex { grow, min_px } => {
            let d = d.flex_basis(px(0.)).flex_grow(grow).flex_shrink(1.);
            if min_px > 0.0 {
                d.min_w(ui_px(min_px))
            } else {
                d.min_w_0()
            }
        }
    };

    if cell.links.is_empty() && crate::flat_emoji::contains_emoji(&cell.text) {
        d.child(crate::flat_emoji::render_selectable_text_with_flat_emojis(
            ("table-cell-emoji", cell_index),
            &cell.text,
            if is_header { 12. } else { 13. },
            text_col,
        ))
    } else {
        let on_open: Option<crate::selectable_rich::LinkOpenFn> = (!cell.links.is_empty()).then(|| {
            let open_link = open_link.clone();
            std::rc::Rc::new(move |url: &str, w: &mut Window, cx: &mut App| open_link(url, w, cx))
                as crate::selectable_rich::LinkOpenFn
        });
        d.child(crate::selectable_rich::SelectableStyledText::new(
            ("table-cell-sel", cell_index),
            cell.text.clone(),
            highlights,
            cell.links.clone(),
            on_open,
        ))
    }
}

/// Renders a parsed `cockpit-table` node as a crisp, rounded, full-width GPUI table with
/// proportional wrap-safe columns, alternating zebra rows, and a 1-click Copy Markdown button.
pub fn render_cockpit_table(
    node: &MarkdownNode,
    cx: &mut App,
    open_link: impl Fn(&str, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let Some(data) = node.data::<CockpitTableData>() else {
        return div().into_any_element();
    };
    let is_dark = cx.theme().is_dark();
    let card_bg = if is_dark { rgb(0x16171d) } else { rgb(0xffffff) };
    let head_bg = if is_dark { rgb(0x21232e) } else { rgb(0xf1f5f9) };
    let zebra_bg = if is_dark { rgb(0x1a1c24) } else { rgb(0xf8fafc) };
    let head_fg: Hsla = if is_dark {
        hsla(0.63, 0.20, 0.96, 1.0)
    } else {
        hsla(0.61, 0.45, 0.11, 1.0)
    };
    let body_fg = cx.theme().foreground;
    let link_fg = cx.theme().link;
    let outer_border: Hsla = if is_dark {
        hsla(0.0, 0.0, 1.0, 0.11)
    } else {
        hsla(0.0, 0.0, 0.0, 0.10)
    };
    let inner_border: Hsla = if is_dark {
        hsla(0.0, 0.0, 1.0, 0.07)
    } else {
        hsla(0.0, 0.0, 0.0, 0.07)
    };

    let tracks = compute_column_tracks(&data.col_hdr_chars, &data.col_max_chars);
    let col_count = tracks.len();

    let row_count = data.rows.len();
    let header_row = h_flex()
        .w_full()
        .min_w_0()
        .items_stretch()
        .rounded_tl(crate::theme::radius::control_inner())
        .rounded_tr(crate::theme::radius::control_inner())
        .when(row_count == 0, |r| {
            r.rounded_bl(crate::theme::radius::control_inner())
                .rounded_br(crate::theme::radius::control_inner())
        })
        .bg(head_bg)
        .border_b_1()
        .border_color(outer_border)
        .children((0..col_count).map(|ix| {
            let align = data.aligns.get(ix).copied().unwrap_or(CellAlign::Left);
            render_cell_div(
                data.headers.get(ix),
                ix,
                tracks[ix],
                align,
                true,
                ix + 1 == col_count,
                is_dark,
                inner_border,
                head_fg,
                link_fg,
                &open_link,
            )
        }));

    let body_rows = data.rows.iter().enumerate().map(|(r_ix, row)| {
        let is_odd = r_ix % 2 == 1;
        let is_last = r_ix + 1 == row_count;
        h_flex()
            .w_full()
            .min_w_0()
            .items_stretch()
            .when(is_last, |r| {
                r.rounded_bl(crate::theme::radius::control_inner())
                    .rounded_br(crate::theme::radius::control_inner())
            })
            .when(is_odd, |r| r.bg(zebra_bg))
            .when(!is_last, |r| r.border_b_1().border_color(inner_border))
            .children((0..col_count).map(|ix| {
                let align = data.aligns.get(ix).copied().unwrap_or(CellAlign::Left);
                render_cell_div(
                    row.get(ix),
                    (r_ix + 1) * col_count + ix,
                    tracks[ix],
                    align,
                    false,
                    ix + 1 == col_count,
                    is_dark,
                    inner_border,
                    body_fg,
                    link_fg,
                    &open_link,
                )
            }))
    });

    let md_copy = data.raw_markdown.clone();
    let copy_key = crate::app::table_copy_key(&md_copy);

    v_flex()
        .w_full()
        .min_w_0()
        .my_2()
        .gap_1()
        .child(
            v_flex()
                .id(copy_key.clone())
                .w_full()
                .min_w_0()
                .rounded(crate::theme::radius::control())
                .bg(card_bg)
                .border_1()
                .border_color(outer_border)
                .overflow_hidden()
                .child(header_row)
                .children(body_rows),
        )
        .child(
            h_flex()
                .w_full()
                .justify_end()
                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                    crate::chat_clipboard::suppress_text_selection(cx);
                })
                .child(
                    div()
                        .rounded(crate::theme::radius::compact())
                        .bg(cx.theme().popover)
                        .border_1()
                        .border_color(cx.theme().border)
                        .child(
                            crate::app::CockpitClipboard::new(copy_key)
                                .xsmall()
                                .tooltip(crate::i18n::t("Copy table (Markdown)", "Copiar tabla (Markdown)"))
                                .value(md_copy),
                        ),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use markdown_ast::{Link, Node, TableCell, Text};

    #[test]
    fn table_links_keep_their_targets_and_byte_ranges_after_trimming() {
        let text = |value: &str| {
            Node::Text(Text {
                value: value.into(),
                position: None,
            })
        };
        let node = Node::TableCell(TableCell {
            children: vec![
                text("  "),
                Node::Link(Link {
                    children: vec![text("Aquí")],
                    url: "https://example.com/?a=1&b=2".into(),
                    title: None,
                    position: None,
                }),
                text("  "),
            ],
            position: None,
        });

        let cell = parse_cell(&node);
        assert_eq!(cell.text, "Aquí");
        assert_eq!(
            cell.links,
            vec![(0..cell.text.len(), "https://example.com/?a=1&b=2".into())]
        );
    }
}
