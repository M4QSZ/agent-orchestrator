//! The collection tab is local to the view. Browsing never writes a preference.
use crate::readability::ui_px;
use super::{ThemeCategory, ThemePreset, current_palette, resolve_theme_spec};
use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};

pub(crate) fn picker<V: 'static>(
    active: ThemePreset,
    browsing: Option<ThemeCategory>,
    effects: (bool, bool),
    width: f32,
    browse: fn(&mut V, ThemeCategory),
    apply: fn(&mut V, ThemePreset, &mut Window, &mut Context<V>),
    cx: &Context<V>,
) -> Div {
    let palette = current_palette();
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let focus = cx.theme().primary;
    let group = browsing.unwrap_or(active.spec().category);
    let presets = ThemePreset::by_category(group);
    let columns = if width < 304. {
        1
    } else if width < 505. {
        2
    } else {
        3
    };
    let mut tabs = h_flex().w_full().flex_wrap().gap_1();
    for cat in ThemeCategory::ALL {
        let selected = cat == group;
        tabs = tabs.child(
            h_flex()
                .id(("theme-group", cat as usize))
                .role(Role::Button)
                .focusable()
                .tab_stop(true)
                .focus_visible(move |s| s.border_1().border_color(focus))
                .aria_label(cat.title())
                .aria_selected(selected)
                .flex_shrink_0()
                .justify_center()
                .gap_1p5()
                .h(ui_px(if cfg!(any(target_os = "ios", target_os = "android")) {
                    40.
                } else {
                    30.
                }))
                .px(ui_px(if width < 395. { 8. } else { 13. }))
                .rounded_full()
                .cursor_pointer()
                .text_size(ui_px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if selected { fg } else { muted })
                .when(selected, |r| r.bg(palette.pill_active_bg))
                .when(!selected, |r| {
                    r.hover(move |s| s.bg(palette.row_hover).text_color(fg))
                })
                .child(cat.title())
                .when(cat == active.spec().category, |r| {
                    r.child(div().size(ui_px(5.)).rounded_full().bg(focus))
                })
                .on_click(cx.listener(move |view, _, _, cx| {
                    cx.stop_propagation();
                    browse(view, cat);
                    cx.notify();
                })),
        );
    }
    let cards = presets.into_iter().map(|preset| {
        let s = resolve_theme_spec(preset.spec(), effects.0, effects.1);
        let selected = preset == active;
        let line =
            |width: f32, color: u32| div().h(ui_px(4.)).w(ui_px(width)).rounded_full().bg(rgb(color));
        let inner_r = super::radius::control_inner();
        let preview = h_flex()
            .w_full()
            .h(ui_px(62.))
            .rounded_t(inner_r)
            .bg(rgb(s.bg))
            .overflow_hidden()
            .child(
                v_flex()
                    .h_full()
                    .w(ui_px(44.))
                    .flex_shrink_0()
                    .rounded_tl(inner_r)
                    .bg(rgb(s.sidebar))
                    .border_r_1()
                    .border_color(rgb(s.sidebar_border))
                    .justify_center()
                    .p_1p5()
                    .gap_1p5()
                    .child(line(19., s.fg))
                    .child(
                        div()
                            .h(ui_px(8.))
                            .w_full()
                            .rounded(ui_px(3.))
                            .bg(rgb(s.sidebar_accent)),
                    )
                    .child(line(23., s.muted))
                    .child(line(16., s.muted)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1p5()
                    .px_2()
                    .child(
                        h_flex()
                            .gap_1()
                            .child(div().size(ui_px(7.)).rounded_full().bg(rgb(s.primary)))
                            .child(line(32., s.fg)),
                    )
                    .child(
                        v_flex()
                            .bg(rgb(s.card))
                            .rounded(ui_px(5.))
                            .border_1()
                            .border_color(rgb(s.border))
                            .p_1p5()
                            .gap_1()
                            .child(line(42., s.muted))
                            .child(line(25., s.primary)),
                    ),
            );
        v_flex()
            .id(("theme-card", preset as usize))
            .role(Role::Button)
            .focusable()
            .tab_stop(true)
            .focus_visible(move |r| r.border_color(focus))
            .aria_label(s.name)
            .aria_selected(selected)
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(super::radius::control())
            .border_1()
            .border_color(if selected {
                focus
            } else {
                rgb_to_hsla(palette.border)
            })
            .bg(if selected {
                palette.pill_active_bg
            } else {
                palette.pill_bg
            })
            .cursor_pointer()
            .hover(move |d| d.border_color(focus))
            .child(preview)
            .child(
                h_flex()
                    .w_full()
                    .h(ui_px(34.))
                    .px_2p5()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(ui_px(12.))
                            .text_color(fg)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(s.name),
                    )
                    .children([s.primary, s.ok, s.err].into_iter().map(|color| {
                        div()
                            .size(ui_px(9.))
                            .rounded_full()
                            .bg(rgb(color))
                            .border_1()
                            .border_color(palette.hairline)
                    }))
                    .when(selected, |r| {
                        r.child(div().text_size(ui_px(13.)).text_color(fg).child("✓"))
                    }),
            )
            .on_click(cx.listener(move |view, _, w, cx| {
                cx.stop_propagation();
                apply(view, preset, w, cx);
            }))
    });
    v_flex()
        .w_full()
        .gap_2()
        .flex_shrink_0()
        .child(tabs)
        .child(
            div()
                .px_1()
                .text_size(ui_px(11.))
                .text_color(muted)
                .child(group.subtitle()),
        )
        .child(
            div()
                .grid()
                .grid_cols(columns)
                .gap_2()
                .w_full()
                .children(cards),
        )
}

#[cfg(test)]
mod tests {
    use super::{ThemeCategory, ThemePreset};
    #[test]
    fn suite_text_and_action_colours_remain_readable_on_their_surfaces() {
        use super::super::transform::contrast_ratio;
        for preset in ThemePreset::by_category(ThemeCategory::Suite) {
            let spec = preset.spec();
            for surface in [spec.sidebar, spec.bg, spec.card] {
                for ink in [spec.fg, spec.muted, spec.primary] {
                    assert!(contrast_ratio(ink, surface) >= 4.5, "{}", spec.name);
                }
            }
            assert!(contrast_ratio(spec.fg, spec.secondary) >= 4.5, "{}", spec.name);
            for ink in [spec.muted, spec.primary] {
                assert!(contrast_ratio(ink, spec.secondary) >= 4.0, "{}", spec.name);
            }
            assert!(contrast_ratio(spec.primary_fg, spec.primary) >= 4.5);
        }
    }
    #[test]
    fn every_palette_is_reachable_once_under_its_saved_id() {
        let mut names = std::collections::HashSet::new();
        for group in ThemeCategory::ALL {
            let list = ThemePreset::by_category(group);
            assert!(!list.is_empty());
            for p in list {
                assert!(names.insert(p.spec().name));
                assert_eq!(ThemePreset::from_id(p.id()), p);
                assert_eq!(p.spec().is_dark, group != ThemeCategory::Light);
            }
        }
        assert_eq!(names.len(), 23);
    }
}
