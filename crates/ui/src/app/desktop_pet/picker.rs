//! Shared simple pet editor. Only the draft changes until Save.
use crate::readability::ui_px;
use super::{
    clip,
    simple::{COLORS, EYES, SHAPES, Simple},
};
use gpui::*;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};

pub(crate) fn picker<V: 'static>(
    selected: Option<&str>,
    accent: u32,
    english: bool,
    apply: fn(&mut V, Option<Simple>, u32, &mut Context<V>),
    cx: &Context<V>,
) -> AnyElement {
    let current = selected.and_then(Simple::parse);
    let base = current.unwrap_or(Simple {
        shape: 0,
        eyes: 0,
        color: accent,
    });
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let label = |pair: (&'static str, &'static str)| if english { pair.0 } else { pair.1 };
    let tile = |group: &'static str, i: usize, name: &'static str, design: Simple, on: bool| {
        let swatch = group == "pet-color";
        let size = if swatch && !cfg!(any(target_os = "ios", target_os = "android")) { 32. } else { 44. };
        let sample = if swatch {
            div()
                .size(ui_px(22.))
                .rounded_full()
                .bg(rgb(design.color))
                .into_any_element()
        } else if group == "pet-eyes" {
            // Keep the whole contour and enough space for the selection ring.
            let sample = Simple { shape: 3, ..design };
            let pic = clip(&sample.id(), "paused", false, false).unwrap();
            img(pic).size(ui_px(40.)).into_any_element()
        } else {
            let pic = clip(&design.id(), "paused", false, false).unwrap();
            img(pic).size(ui_px(38.)).into_any_element()
        };
        div()
            .id((group, i))
            .role(Role::Button)
            .aria_label(name)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .focusable().tab_stop(true)
            .size(ui_px(size))
            .flex_shrink_0()
            .rounded(ui_px(if swatch { size / 2. } else { 12. }))
            .border_2()
            .border_color(if on { fg } else { transparent_black() })
            .bg(muted.opacity(0.09))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .hover(move |s| s.bg(muted.opacity(0.19)))
            .focus_visible(move |s| s.border_color(fg).bg(muted.opacity(0.22)))
            .on_click(cx.listener(move |view, _, _, cx| {
                let update = (!swatch || current.is_some()).then_some(design);
                apply(view, update, design.color, cx);
                cx.notify();
            }))
            // Animate only the drawing. Wrapping the button in an animation
            // when selected replaces its GPUI focus handle during keyboard use.
            .child(if on {
                crate::theme::motion::selection(div().child(sample), ("pet-preview", i)).into_any_element()
            } else {
                sample
            })
    };
    let section = |title: &'static str| {
        v_flex().w_full().min_w_0().gap_1p5().child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(muted)
                .child(title),
        )
    };
    let choices = || h_flex().w_full().min_w_0().flex_wrap().justify_start();
    let colors = [
        ("Pearl", "Perla"),
        ("Pink", "Rosa"),
        ("Orchid", "Orquídea"),
        ("Violet", "Violeta"),
        ("Blue", "Azul"),
        ("Sky", "Cielo"),
        ("Mint", "Menta"),
        ("Lime", "Lima"),
        ("Yellow", "Amarillo"),
        ("Coral", "Coral"),
    ];
    let controls =
        v_flex()
            .w_full()
            .gap_3()
            .child(section("Color").child(choices().gap_1p5().children(
                COLORS.iter().enumerate().map(|(i, &color)| {
                    tile(
                        "pet-color",
                        i,
                        label(colors[i]),
                        Simple { color, ..base },
                        base.color == color,
                    )
                }),
            )))
            .child(
                section(label(("Shapes", "Figuras"))).child(choices().gap_1p5().children(
                    SHAPES.iter().enumerate().map(|(i, &name)| {
                        tile(
                            "pet-shape",
                            i,
                            label(name),
                            Simple { shape: i, ..base },
                            current.is_some_and(|p| p.shape == i),
                        )
                    }),
                )),
            );
    controls.child(
        section(label(("Eyes", "Ojos"))).child(choices().gap_1p5().children(
            EYES.iter().enumerate().map(|(i, &name)| {
                tile(
                    "pet-eyes",
                    i,
                    label(name),
                    Simple { eyes: i, ..base },
                    current.is_some_and(|p| p.eyes == i),
                )
            }),
        )),
    ).into_any_element()
}
