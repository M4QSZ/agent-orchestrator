use super::{Notice, State, catalog, change};
use crate::{readability::ui_px, theme};
use gpui::{prelude::FluentBuilder as _, *};
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use std::sync::Arc;

fn select<V: 'static>(index: usize, window: &mut Window, cx: &mut Context<V>) {
    cx.stop_propagation();
    cx.global_mut::<State>()
        .choose(index, |i, icons| change(i, icons, Some(window)));
    cx.notify();
}

fn columns(width: f32) -> u16 {
    if width >= 643. {
        7
    } else if width >= 384. {
        4
    } else if width >= 292. {
        3
    } else {
        2
    }
}

pub fn picker<V: 'static>(width: f32, english: bool, cx: &Context<V>) -> Div {
    let Some(state) = cx.try_global::<State>() else {
        return div();
    };
    let previews = state.previews.get_or_init(|| {
        state
            .icons
            .map(|data| Arc::new(Image::from_bytes(ImageFormat::Png, data.to_vec())))
    });
    let labels = if english { catalog::EN } else { catalog::ES };
    let tr = |en, es| if english { en } else { es };
    let title = tr("App icon", "Icono de la app");
    let message = match state.notice {
        Notice::Ready => tr(
            "Only the system icon changes.",
            "Solo cambia el icono del sistema.",
        ),
        #[cfg(target_os = "linux")]
        Notice::Relaunch => tr(
            "Reopen the app to apply on supported Wayland desktops.",
            "Vuelve a abrir la app para aplicarlo en escritorios Wayland compatibles.",
        ),
        Notice::ApplyFailed => tr(
            "Couldn’t apply this icon.",
            "No se pudo aplicar este icono.",
        ),
        Notice::SaveFailed => tr(
            "Couldn’t save this choice.",
            "No se pudo guardar la selección.",
        ),
    };
    let palette = theme::current_palette();
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let accent = cx.theme().primary;
    let on_accent = cx.theme().primary_foreground;
    let tiles = previews.iter().enumerate().map(|(index, preview)| {
        let active = state.selected == index;
        v_flex()
            .id(("app-icon", index))
            .role(Role::Button)
            .aria_label(labels[index])
            .aria_selected(active)
            .focusable()
            .tab_stop(true)
            .focus_visible(move |s| s.border_color(fg))
            .relative()
            .items_center()
            .min_w_0()
            .w_full()
            .py_2()
            .gap_1p5()
            .rounded(theme::radius::control())
            .cursor_pointer()
            .border_1()
            .border_color(if active { accent } else { transparent_black() })
            .when(active, |s| s.bg(palette.pill_active_bg))
            .hover(move |s| s.bg(palette.row_hover).border_color(accent))
            .child(img(preview.clone()).size(ui_px(54.)).flex_shrink_0())
            .child(
                div()
                    .text_size(ui_px(11.))
                    .text_color(if active { fg } else { muted })
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .child(labels[index]),
            )
            .when(active, |s| {
                s.child(
                    h_flex()
                        .absolute()
                        .top_1()
                        .right_1()
                        .justify_center()
                        .size(ui_px(16.))
                        .rounded_full()
                        .bg(accent)
                        .text_color(on_accent)
                        .text_size(ui_px(11.))
                        .font_weight(FontWeight::BOLD)
                        .child("✓"),
                )
            })
            .on_click(cx.listener(move |_, _, w, cx| select(index, w, cx)))
            .on_key_down(cx.listener(move |_, event: &KeyDownEvent, w, cx| {
                if !event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    select(index, w, cx);
                }
            }))
    });
    v_flex()
        .w_full()
        .flex_shrink_0()
        .gap_2()
        .map(theme::controls::settings_surface)
        .child(
            h_flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(fg)
                        .child(title),
                )
                .child(div().text_size(ui_px(11.)).text_color(muted).child(message)),
        )
        .child(
            div()
                .grid()
                .w_full()
                .grid_cols(columns(width))
                .gap_1()
                .children(tiles),
        )
}
