use super::*;
use gpui::{App, IntoElement, Render, RenderOnce, Window};

#[derive(IntoElement)]
pub(super) struct LiveCard;

impl RenderOnce for LiveCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.use_keyed_state("session-performance", cx, |_, cx| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            })
            .detach();
            Monitor
        })
    }
}

struct Monitor;

impl Render for Monitor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sample = orchestrator_runtime::resource_guard::performance_snapshot();
        let r = sample.resources;
        let pal = crate::theme::current_palette();
        v_flex()
            .w_full()
            .p_3p5()
            .gap_3()
            .rounded(crate::theme::radius::surface())
            .bg(pal.glass_panel_card_bg())
            .border_1()
            .border_color(pal.glass_border())
            .child(
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(Icon::new(LucideIconName::Monitor).size(ui_px(14.)))
                    .child(crate::i18n::t(
                        "System performance",
                        "Rendimiento del equipo",
                    )),
            )
            .when(r.sampled_at > 0, |card| {
                let ram = format!(
                    "{:.1} / {:.1} GiB",
                    r.ram_used_gb,
                    r.ram_used_gb + r.ram_free_gb
                );
                card.child(meter("CPU", r.cpu_pct, String::new(), false))
                    .child(meter("RAM", r.ram_used_pct, ram, false))
                    .when_some(sample.gpu_pct, |card, gpu| {
                        card.child(meter("GPU", gpu, String::new(), false))
                    })
                    .when_some(r.disk_used_pct, |card, disk| {
                        let detail = r
                            .disk_free_gb
                            .map(|gb| format!("{gb:.1} GiB {}", crate::i18n::t("free", "libres")))
                            .unwrap_or_default();
                        card.child(meter(crate::i18n::t("Disk", "Disco"), disk, detail, false))
                    })
            })
    }
}

pub(super) fn meter(
    label: &'static str,
    pct: f32,
    detail: String,
    cache: bool,
) -> impl IntoElement {
    let pal = crate::theme::current_palette();
    let fill = if pal.monochrome {
        pal.primary
    } else if cache {
        pal.ok
    } else if pct >= 90. {
        pal.err
    } else if pct >= 75. {
        pal.warn
    } else {
        pal.primary
    };
    v_flex()
        .w_full()
        .gap_1()
        .child(
            h_flex()
                .w_full()
                .items_center()
                .gap_2()
                .text_xs()
                .child(label)
                .child(div().flex_1().min_w_0().truncate().child(detail))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(format!("{pct:.0}%")),
                ),
        )
        .child(
            div()
                .w_full()
                .h(ui_px(5.))
                .rounded_full()
                .bg(pal.row_hover)
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(fill)
                        .w(gpui::relative((pct / 100.).clamp(0., 1.))),
                ),
        )
}
