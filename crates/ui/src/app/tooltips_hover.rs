//! Lectura de tareas JSONL y tarjetas flotantes ricas al pasar el cursor por modelos.

use super::*;

pub(in crate::app) fn read_tasks_jsonl_for_thread(
    working_dir: &Path,
    tid: ThreadId,
    allow_untagged: bool,
) -> Option<orchestrator_core::TaskPlan> {
    let raw = std::fs::read_to_string(working_dir.join(".cockpit").join("tasks.jsonl")).ok()?;
    let target_tid = tid.to_string();
    let mut fallback: Option<orchestrator_core::TaskPlan> = None;
    for line in raw.lines().rev() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(t) else {
            continue;
        };
        let Some(plan_val) = v.get("plan") else {
            continue;
        };
        let Ok(mut plan) = serde_json::from_value::<orchestrator_core::TaskPlan>(plan_val.clone()) else {
            continue;
        };
        if plan.is_empty() {
            continue;
        }
        plan.normalize_and_enforce_order();
        let rec_tid = v.get("thread_id").and_then(|s| s.as_str()).unwrap_or("").trim();
        if rec_tid == target_tid {
            return Some(plan);
        }
        if allow_untagged && rec_tid.is_empty() && fallback.is_none() {
            fallback = Some(plan);
        }
    }
    fallback
}

pub(in crate::app) fn make_wrapped_tooltip(
    tip: String,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> gpui::AnyView {
    let is_dark = cx.theme().is_dark();
    let pal = floating_palette(is_dark);
    let lines: Vec<String> = tip.lines().map(|l| l.to_string()).collect();
    gpui_kit::component::tooltip::Tooltip::element(move |_, cx| {
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let has_multiple = lines.iter().filter(|l| !l.trim().is_empty()).count() > 1;
        v_flex()
            .max_w(px(360.))
            .gap(px(3.))
            .py(px(1.))
            .children(lines.iter().enumerate().map(|(ix, ln)| {
                let is_header = has_multiple && (ix == 0 || ln.starts_with("—"));
                if ln.trim().is_empty() {
                    div().h(px(3.)).into_any_element()
                } else {
                    div()
                        .text_size(if is_header { px(11.5) } else { px(11.) })
                        .whitespace_normal()
                        .when(is_header, |d| {
                            d.font_weight(gpui::FontWeight::MEDIUM).text_color(fg)
                        })
                        .when(!is_header, |d| {
                            d.text_color(if has_multiple {
                                gpui::Hsla { alpha: 0.85, ..muted }
                            } else {
                                gpui::Hsla { alpha: 0.92, ..fg }
                            })
                        })
                        .child(ln.clone())
                        .into_any_element()
                }
            }))
    })
    .rounded(crate::theme::radius::control())
    .rounded_smoothing_ios()
    .px_3()
    .py_2()
    .bg(pal.menu_bg)
    .border_1()
    .border_color(pal.border)
    .shadow(floating_card_shadow(is_dark, false))
    .build(window, cx)
}

/// Rich, minimalist floating hover card shown when hovering a model in the picker.
pub(in crate::app) fn make_model_hover_card(
    model: ActiveModel,
    tel: accounts::AccountTelemetry,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> gpui::AnyView {
    let is_dark_shell = cx.theme().is_dark();
    let pal_shell = floating_palette(is_dark_shell);
    gpui_kit::component::tooltip::Tooltip::element(move |_, cx| {
        let is_dark = cx.theme().is_dark();
        let pal = floating_palette(is_dark);
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let border = pal.hairline;
        let chip_bg = pal.pill_bg;
        let track_bg = if is_dark { rgba(0xffffff14) } else { rgba(0x00000012) };

        let spec = model_hover_spec(model.kind, &model.id);
        let (tier_txt, specialty_tags, _) =
            model_specialty_profile(model.kind, &model.id, &model.label, model.is_free_hint);
        let (plan_txt, _plan_fg, _plan_bg) =
            model_tier_badge(model.kind, &model.id, model.is_free_hint, is_dark);
        let brand_hint = format!("{} {}", model.id, model.label);
        let brand_color = crate::usage_ring::brand_accent_for_model(model.kind, &brand_hint, is_dark);

        let tag_items: Vec<String> = specialty_tags
            .split(" · ")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(4)
            .map(str::to_string)
            .collect();
        let accepts_img = spec.img_in.eq_ignore_ascii_case("sí") || spec.img_in.eq_ignore_ascii_case("si");
        let generates_img = spec.img_out.eq_ignore_ascii_case("sí") || spec.img_out.eq_ignore_ascii_case("si");

        let windows: Vec<_> = match model.kind {
            AgentKind::ClaudeCode => accounts::claude_quota_windows_for_model(&tel.windows, &model.id)
                .cloned()
                .collect(),
            AgentKind::Antigravity => accounts::agy_quota_windows_for_model(&tel.windows, &model.id)
                .cloned()
                .collect(),
            AgentKind::OpenCode if !model.id.starts_with("github-copilot/") => Vec::new(),
            _ => tel.windows.clone(),
        };

        let acct_label = match (&tel.plan_label, &tel.email) {
            (Some(p), Some(e)) => format!("{p} · {e}"),
            (Some(p), None) => p.clone(),
            (None, Some(e)) => e.clone(),
            (None, None) => {
                if tel.account_label.is_empty() {
                    kind_short(model.kind).to_string()
                } else {
                    tel.account_label.clone()
                }
            }
        };

        let id_low = model.id.trim().to_ascii_lowercase();
        let lbl_base = model
            .label
            .split(" (")
            .next()
            .unwrap_or(&model.label)
            .trim()
            .to_ascii_lowercase();
        let disk_stat = tel.models_usage.iter().find(|m| {
            let m_low = m.model.trim().to_ascii_lowercase();
            (!id_low.is_empty() && m_low == id_low)
                || m_low == model.label.trim().to_ascii_lowercase()
                || (!lbl_base.is_empty() && m_low == lbl_base)
        });
        let usage_footer = disk_stat.and_then(|d| {
            let tot = d.input_tokens + d.output_tokens + d.cache_tokens;
            if tot == 0 && d.turns == 0 {
                return None;
            }
            let cost = d
                .cost_usd
                .filter(|&c| c > 0.0)
                .map(|c| format!(" · ${c:.2}"))
                .unwrap_or_default();
            Some(format!(
                "Historial: {} in · {} out · {} caché ({}t{cost})",
                fmt_tokens(d.input_tokens),
                fmt_tokens(d.output_tokens),
                fmt_tokens(d.cache_tokens),
                d.turns
            ))
        });

        v_flex()
            .w(px(332.))
            .max_w(gpui::relative(1.))
            .p_2()
            .gap_2()
            // 1. Header: Brand mark + Model name + monochrome pill badges
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .child(crate::usage_ring::provider_mark_for_model(
                                model.kind,
                                &brand_hint,
                                brand_color,
                                15.,
                            ))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .truncate()
                                            .child(model.label.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .text_color(muted)
                                            .truncate()
                                            .child(spec.tier),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(menu_pill_badge(tier_txt, true, false, is_dark, fg, muted))
                            .child(menu_pill_badge(plan_txt, false, false, is_dark, fg, muted)),
                    ),
            )
            // 2. Calm monochrome pill chips (specialty + context + vision)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_1()
                    .children(tag_items.into_iter().map(|tag| {
                        div()
                            .px_2()
                            .py(px(1.5))
                            .rounded_full()
                            .bg(chip_bg)
                            .text_size(px(10.))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(gpui::Hsla { alpha: 0.88, ..fg })
                            .child(tag)
                    }))
                    .child(
                        div()
                            .px_2()
                            .py(px(1.5))
                            .rounded_full()
                            .bg(chip_bg)
                            .text_size(px(10.))
                            .text_color(muted)
                            .child(spec.tokens),
                    )
                    .when(accepts_img, |row| {
                        row.child(
                            div()
                                .px_2()
                                .py(px(1.5))
                                .rounded_full()
                                .bg(chip_bg)
                                .text_size(px(10.))
                                .text_color(muted)
                                .child(if generates_img { "Visión + Img" } else { "Visión" }),
                        )
                    }),
            )
            // 3. Concise specialty description
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(gpui::Hsla { alpha: 0.82, ..muted })
                    .whitespace_normal()
                    .child(spec.specialty),
            )
            // 4. Visual Quota Bars + Usage
            .child(
                v_flex()
                    .w_full()
                    .pt_2()
                    .border_t_1()
                    .border_color(border)
                    .gap_1p5()
                    .child(
                        h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child("CUOTA Y USO"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(muted)
                                    .truncate()
                                    .child(acct_label),
                            ),
                    )
                    .when(windows.is_empty(), |col| {
                        let note = match model.kind {
                            AgentKind::OpenCode if model.id.starts_with("opencode-go/") => "Requiere plan OpenCode Go",
                            AgentKind::OpenCode if model.id.starts_with("github-copilot/") => "Copilot Free: 200 chat + 2000 comp./mes",
                            AgentKind::OpenCode => "Ruta gratuita / API según proveedor",
                            _ => "Sin ventana de cuota reciente",
                        };
                        col.child(div().text_size(px(10.5)).text_color(muted).child(note))
                    })
                    .children(windows.into_iter().map(|w| {
                        let rem = (100.0_f32 - w.used_percent).clamp(0.0, 100.0);
                        let bar_col = crate::usage_ring::remaining_color(rem);
                        v_flex()
                            .w_full()
                            .gap(px(3.))
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_between()
                                    .gap_1p5()
                                    .text_size(px(10.5))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_color(fg)
                                            .truncate()
                                            .child(crate::usage_ring::quota_label(&w.label)),
                                    )
                                    .when_some(w.reset_label, |row, reset| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(px(9.5))
                                                .text_color(muted)
                                                .child(reset),
                                        )
                                    })
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(bar_col)
                                            .child(format!("{rem:.0}% libre")),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(px(3.5))
                                    .rounded_full()
                                    .bg(track_bg)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(rem / 100.0))
                                            .rounded_full()
                                            .bg(bar_col),
                                    ),
                            )
                    }))
                    .when_some(usage_footer, |col, stat| {
                        col.child(
                            div()
                                .pt_0p5()
                                .text_size(px(10.))
                                .text_color(muted)
                                .truncate()
                                .child(stat),
                        )
                    }),
            )
    })
    .rounded(crate::theme::radius::surface())
    .rounded_smoothing_ios()
    .p(px(4.))
    .bg(pal_shell.menu_bg)
    .border_1()
    .border_color(pal_shell.border)
    .shadow(floating_card_shadow(is_dark_shell, false))
    .build(window, cx)
}

