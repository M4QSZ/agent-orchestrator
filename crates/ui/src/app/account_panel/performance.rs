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
        let mut metrics: Vec<(&'static str, f32, String)> = Vec::new();
        if r.sampled_at > 0 {
            let ram = format!("{:.1}/{:.0}G", r.ram_used_gb, r.ram_used_gb + r.ram_free_gb);
            metrics.push(("CPU", r.cpu_pct, String::new()));
            metrics.push(("RAM", r.ram_used_pct, ram));
            if let Some(gpu) = sample.gpu_pct {
                metrics.push(("GPU", gpu, String::new()));
            }
            if let Some(disk) = r.disk_used_pct {
                let detail = r
                    .disk_free_gb
                    .map(|gb| format!("{gb:.0}G {}", crate::i18n::t("free", "libres")))
                    .unwrap_or_default();
                metrics.push((crate::i18n::t("Disk", "Disco"), disk, detail));
            }
        }

        v_flex()
            .w_full()
            .p_2p5()
            .gap_2()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(pal.glass_panel_card_bg())
            .child(
                h_flex()
                    .items_center()
                    .gap_1p5()
                    .text_size(ui_px(11.))
                    .text_color(cx.theme().muted_foreground)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(Icon::new(LucideIconName::Monitor).size(ui_px(12.5)))
                    .child(crate::i18n::t(
                        "System performance",
                        "Rendimiento del equipo",
                    )),
            )
            .when(!metrics.is_empty(), |card| {
                card.children(metrics.chunks(2).map(|pair| {
                    h_flex()
                        .w_full()
                        .gap_3()
                        .child(
                            div().flex_1().min_w_0().child(meter(
                                pair[0].0,
                                pair[0].1,
                                pair[0].2.clone(),
                                false,
                                cx,
                            )),
                        )
                        .child(if let Some(second) = pair.get(1) {
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(meter(second.0, second.1, second.2.clone(), false, cx))
                        } else {
                            div().flex_1().min_w_0()
                        })
                }))
            })
    }
}

pub(super) fn meter(
    label: &'static str,
    pct: f32,
    detail: String,
    cache: bool,
    cx: &gpui::App,
) -> impl IntoElement {
    let pal = crate::theme::current_palette();
    let fg = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let fill = if pal.monochrome || cache {
        cx.theme().primary
    } else if pct >= 90. {
        gpui::rgb_to_hsla(pal.err)
    } else if pct >= 75. {
        gpui::rgb_to_hsla(pal.warn)
    } else {
        cx.theme().primary
    };
    v_flex()
        .w_full()
        .gap_1()
        .child(
            h_flex()
                .w_full()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(ui_px(11.))
                        .font_weight(gpui::FontWeight::NORMAL)
                        .text_color(muted)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(ui_px(10.))
                        .font_weight(gpui::FontWeight::NORMAL)
                        .text_color(gpui::Hsla { alpha: 0.78, ..muted })
                        .child(detail),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(ui_px(11.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(fg)
                        .child(format!("{pct:.0}%")),
                ),
        )
        .child(
            div()
                .w_full()
                .h(ui_px(3.))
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
