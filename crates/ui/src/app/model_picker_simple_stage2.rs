//! Etapa 2 del selector de IA en Modo Simple: listado agrupado de motores conectados.

use crate::readability::ui_px;
use super::*;

pub(in crate::app) fn render_simple_picker_stage2<V: 'static>(
    view: Entity<AgentCockpitApp>,
    view_back: Entity<AgentCockpitApp>,
    search_input: Entity<InputState>,
    connected_models: Vec<(usize, ActiveModel)>,
    selected_ix: Option<usize>,
    telemetry_snap: &[Option<accounts::AccountTelemetry>; 4],
    auto_mode: bool,
    is_dark: bool,
    muted: gpui::Hsla,
    fg: gpui::Hsla,
    hairline: gpui::Rgba,
    hairline_strong: gpui::Rgba,
    surface_subtle: gpui::Rgba,
    surface_elevated: gpui::Rgba,
    hover_bg: gpui::Rgba,
    free_col: gpui::Rgba,
    pop_w: gpui::Pixels,
    pop_max_h: gpui::Pixels,
    dismiss: fn(&mut V, &mut Window, &mut Context<V>),
    pop_cx: &mut Context<V>,
) -> gpui::AnyElement {
    let tint = |c: gpui::Rgba, a: f32| gpui::Rgba { alpha: a, ..c };
    let friendly_provider = |m: &ActiveModel| -> &'static str {
        match m.kind {
            AgentKind::ClaudeCode => "Claude",
            AgentKind::CodexCli => "ChatGPT / Codex",
            AgentKind::Antigravity => "Google Gemini",
            AgentKind::OpenCode => {
                if m.id.starts_with("github-copilot/") { "GitHub Copilot" }
                else if m.id.starts_with("openrouter/") { crate::i18n::t("OpenRouter (free)", "OpenRouter (gratis)") }
                else { crate::i18n::t("Free AI", "IA gratis") }
            }
        }
    };
            let (coordinating, pinned_ais_all, pinned_keys, model_notice) = {
                let app = view.read(pop_cx);
                (
                    app.coordinating(),
                    app.pinned_models_resolved(),
                    app.pinned_ai_keys.clone(),
                    app.model_notice.clone(),
                )
            };
            let pinned_total = pinned_keys.len();
            let total_connected = connected_models.len();
            let show_search = total_connected > 8;
            let search_q = if show_search {
                search_input.read(pop_cx).value().trim().to_ascii_lowercase()
            } else {
                String::new()
            };
            let matches_q = |m: &ActiveModel| -> bool {
                if search_q.is_empty() {
                    return true;
                }
                let hay = format!("{} {} {}", m.label, m.id, friendly_provider(m)).to_ascii_lowercase();
                search_q.split_whitespace().all(|tok| hay.contains(tok))
            };

            let pinned_ais: Vec<(usize, ActiveModel)> = pinned_ais_all
                .into_iter()
                .filter(|(_, m)| matches_q(m))
                .collect();

            let claude_list: Vec<(usize, ActiveModel)> = connected_models
                .iter()
                .filter(|(_, m)| m.kind == AgentKind::ClaudeCode && matches_q(m))
                .cloned()
                .collect();
            let codex_list: Vec<(usize, ActiveModel)> = connected_models
                .iter()
                .filter(|(_, m)| m.kind == AgentKind::CodexCli && matches_q(m))
                .cloned()
                .collect();
            let agy_list: Vec<(usize, ActiveModel)> = connected_models
                .iter()
                .filter(|(_, m)| m.kind == AgentKind::Antigravity && matches_q(m))
                .cloned()
                .collect();
            let free_list: Vec<(usize, ActiveModel)> = connected_models
                .iter()
                .filter(|(_, m)| m.kind == AgentKind::OpenCode && matches_q(m))
                .cloned()
                .collect();

            let pal = crate::theme::current_palette();
            let primary = pop_cx.theme().primary;
            let sel_bg = gpui::Hsla {
                alpha: if pal.high_contrast { 0.22 } else if is_dark { 0.13 } else { 0.10 },
                ..primary
            };
            let sel_border = gpui::Hsla {
                alpha: if pal.high_contrast { 0.85 } else { 0.0 },
                ..primary
            };
            let transparent = gpui::Hsla { alpha: 0.0, ..primary };
            let _ = (hairline_strong, surface_elevated, surface_subtle);
            let render_simple_row = |ix: usize, m: ActiveModel| {
                let is_sel = !auto_mode && Some(ix) == selected_ix;
                let v = view.clone();
                let v_pin = view.clone();
                let m_for_pin = m.clone();
                let pin_key = orchestrator_runtime::pinned_ais::format_key(m.kind, &m.id);
                let is_pinned = pinned_keys
                    .iter()
                    .any(|k| k.eq_ignore_ascii_case(&pin_key));
                let is_free = router::classify_cost_tier(m.kind, &m.id, m.is_free_hint)
                    == router::CostTier::Free;
                let (_, specialty_line, _) =
                    model_specialty_profile(m.kind, &m.id, &m.label, m.is_free_hint);
                let brand_hint = format!("{} {}", m.id, m.label);
                let brand_color =
                    crate::usage_ring::brand_accent_for_model(m.kind, &brand_hint, is_dark);
                let rem_pct = AgentCockpitApp::model_remaining_pct(&telemetry_snap, m.kind, &m.id);
                let low_rem = rem_pct.filter(|r| *r < 35.0);

                h_flex()
                    .id(("simple-pick-model", ix))
                    .w_full()
                    .px_2()
                    .py(ui_px(5.5))
                    .rounded(crate::theme::radius::control())
                    .border_1()
                    .border_color(if is_sel { sel_border } else { transparent })
                    .bg(if is_sel { sel_bg } else { transparent })
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .when(!is_sel, |d| d.hover(move |s| s.bg(hover_bg)))
                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                        v.update(cx, |this, cx| {
                            let eff = this.available_models().get(ix).and_then(|model| {
                                this.current_effort().filter(|e| model.efforts.iter().any(|s| s.as_str() == *e))
                                    .or_else(|| AgentCockpitApp::map_simple_pace_effort(model, this.simple_pace_index()))
                            });
                            this.model_picker_browse = false;
                            this.set_model_selection(Some(ix), false, eff);
                            cx.notify();
                        });
                        dismiss(pop, window, cx);
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .when(is_sel, |row| {
                                row.child(
                                    div()
                                        .flex_shrink_0()
                                        .w(ui_px(3.))
                                        .h(ui_px(16.))
                                        .rounded_full()
                                        .bg(primary),
                                )
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(ui_px(18.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(crate::usage_ring::provider_mark_for_model(
                                        m.kind,
                                        &brand_hint,
                                        brand_color,
                                        16.,
                                    )),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(ui_px(1.))
                                    .child(
                                        div()
                                            .text_size(ui_px(12.))
                                            .line_height(ui_px(16.))
                                            .font_weight(if is_sel {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::MEDIUM
                                            })
                                            .text_color(fg)
                                            .truncate()
                                            .child(m.label),
                                    )
                                    .child(
                                        div()
                                            .text_size(ui_px(10.))
                                            .line_height(ui_px(13.5))
                                            .text_color(if pal.high_contrast {
                                                muted
                                            } else {
                                                gpui::Hsla { alpha: 0.78, ..muted }
                                            })
                                            .truncate()
                                            .child(specialty_line),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .when(is_free, |row| {
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py(ui_px(1.))
                                        .rounded_full()
                                        .bg(tint(free_col, 0.13))
                                        .text_size(ui_px(9.))
                                        .line_height(ui_px(12.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(free_col)
                                        .child(crate::i18n::t("Free", "Gratis")),
                                )
                            })
                            .when_some(low_rem, |row, rem| {
                                row.child(
                                    div()
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(9.5))
                                        .line_height(ui_px(13.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(crate::usage_ring::remaining_color(rem))
                                        .child(format!("{rem:.0}%")),
                                )
                            })
                            .when(is_sel, |row| {
                                row.child(Icon::new(LucideIconName::Check).size(ui_px(13.)).text_color(primary))
                            })
                            .child(render_pin_toggle_button(
                                v_pin,
                                "simple-pin-model",
                                ix,
                                m_for_pin,
                                is_pinned,
                                pinned_total,
                                is_dark,
                                muted,
                                fg,
                                hover_bg,
                                pop_cx,
                            )),
                    )
            };

            let render_group = |title: &'static str,
                                icon_slug: &'static str,
                                icon_color: gpui::Rgba,
                                items: Vec<(usize, ActiveModel)>| {
                let icon_el = if icon_slug == "free" {
                    Icon::new(LucideIconName::Sparkles)
                        .size(ui_px(11.5))
                        .text_color(gpui::rgb_to_hsla(icon_color))
                        .into_any_element()
                } else {
                    crate::usage_ring::provider_mark_by_slug(icon_slug, icon_color, 11.5)
                };
                v_flex()
                    .w_full()
                    .gap(ui_px(1.))
                    .child(
                        h_flex()
                            .px_2()
                            .pt_2()
                            .pb_0p5()
                            .items_center()
                            .gap_1p5()
                            .child(icon_el)
                            .child(
                                div()
                                    .text_size(ui_px(9.5))
                                    .line_height(ui_px(13.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(muted)
                                    .child(title.to_uppercase()),
                            ),
                    )
                    .children(items.into_iter().map(|(ix, m)| render_simple_row(ix, m)))
            };

            let v_auto = view.clone();
            let v_acc = view.clone();
            let search_ui = search_input.clone();
            let search_clr = search_input.clone();
            let has_search = !search_q.is_empty();

            v_flex()
                .w(pop_w)
                .max_h(pop_max_h)
                .gap_1p5()
                .child(
                    h_flex()
                        .w_full()
                        .h(ui_px(34.))
                        .px_1()
                        .border_b_1()
                        .border_color(hairline)
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .id("simple-stage2-back")
                                .flex_shrink_0()
                                .size(ui_px(24.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_color(muted)
                                .hover(move |s| s.bg(hover_bg).text_color(fg))
                                .on_click(pop_cx.listener(move |_, _, _, cx| {
                                    view_back.update(cx, |this, cx| {
                                        this.model_picker_browse = false;
                                        cx.notify();
                                    });
                                }))
                                .child(Icon::new(LucideIconName::ChevronLeft).size(ui_px(14.))),
                        )
                        .when(show_search, |bar| {
                            bar.child(Icon::new(LucideIconName::Search).size(ui_px(12.5)).text_color(muted))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(Input::new(&search_ui).xsmall().appearance(false)),
                                )
                                .when(has_search, |b| {
                                    b.child(
                                        div()
                                            .id("simple-clear-model-search")
                                            .flex_shrink_0()
                                            .size(ui_px(24.))
                                            .rounded_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .text_color(muted)
                                            .hover(move |s| s.bg(hover_bg).text_color(fg))
                                            .on_click(pop_cx.listener(move |_, _, window, cx| {
                                                search_clr.update(cx, |i, cx| i.set_value("", window, cx));
                                            }))
                                            .child(Icon::new(LucideIconName::Close).size(ui_px(11.))),
                                    )
                                })
                        })
                        .when(!show_search, |bar| {
                            bar.child(
                                div()
                                    .flex_1()
                                    .text_size(ui_px(12.5))
                                    .line_height(ui_px(16.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(crate::i18n::t("Your available AIs", "Tus IAs disponibles")),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(10.))
                                    .line_height(ui_px(14.))
                                    .text_color(muted)
                                    .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                        format!("{total_connected} active")
                                    } else {
                                        format!("{total_connected} activas")
                                    }),
                            )
                        }),
                )
                .when_some(model_notice, |col, notice| {
                    col.child(render_model_notice_pill(notice, is_dark, hairline, fg))
                })
                .child(
                    div()
                        .id("simple-model-pop-scroll")
                        .w_full()
                        .max_h(ui_px(356.))
                        .overflow_y_scroll()
                        .pr_1()
                        .py(ui_px(2.))
                        .child(
                            v_flex()
                                .w_full()
                                .gap_1()
                                .when(!pinned_ais.is_empty(), |col| {
                                    col.child(render_pinned_ais_section(
                                        view.clone(),
                                        pinned_ais,
                                        pinned_total,
                                        selected_ix,
                                        auto_mode,
                                        "simple-stage2-pinned-ai",
                                        "simple-stage2-unpin-ai",
                                        is_dark,
                                        muted,
                                        fg,
                                        hairline,
                                        hover_bg,
                                        dismiss,
                                        pop_cx,
                                    ))
                                })
                                .when(coordinating, |col| col.child(
                                    // Pinned Automático option at top
                                    h_flex()
                                        .id("simple-pick-auto")
                                        .w_full()
                                        .px_2()
                                        .py(ui_px(6.))
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(if auto_mode { sel_border } else { transparent })
                                        .bg(if auto_mode { sel_bg } else { transparent })
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .cursor_pointer()
                                        .when(!auto_mode, |d| d.hover(move |s| s.bg(hover_bg)))
                                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                            v_auto.update(cx, |this, cx| {
                                                let eff = this.current_effort();
                                                this.model_picker_browse = false;
                                                this.set_model_selection(None, true, eff);
                                                cx.notify();
                                            });
                                            dismiss(pop, window, cx);
                                        }))
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .when(auto_mode, |row| {
                                                    row.child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .w(ui_px(3.))
                                                            .h(ui_px(16.))
                                                            .rounded_full()
                                                            .bg(primary),
                                                    )
                                                })
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .size(ui_px(18.))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            Icon::new(LucideIconName::Sparkles)
                                                                .size(ui_px(14.))
                                                                .text_color(if auto_mode { primary } else { gpui::rgb_to_hsla(free_col) }),
                                                        ),
                                                )
                                                .child(
                                                    v_flex()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .gap(ui_px(1.))
                                                        .child(
                                                            div()
                                                                .text_size(ui_px(12.))
                                                                .line_height(ui_px(16.))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(fg)
                                                                .child(crate::i18n::t("Automatic", "Automático")),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(ui_px(10.))
                                                                .line_height(ui_px(13.5))
                                                                .text_color(muted)
                                                                .truncate()
                                                                .child(crate::i18n::t(
                                                                    "Picks your best AI and subagents for the task",
                                                                    "Elige tu mejor IA y subagentes según la tarea",
                                                                )),
                                                        ),
                                                ),
                                        )
                                        .when(auto_mode, |row| {
                                            row.child(
                                                Icon::new(LucideIconName::Check)
                                                    .size(ui_px(13.))
                                                    .text_color(primary),
                                            )
                                        }),
                                ))
                                .when(!agy_list.is_empty(), |col| {
                                    col.child(render_group("Gemini", "gemini", kind_accent(AgentKind::Antigravity, is_dark), agy_list))
                                })
                                .when(!claude_list.is_empty(), |col| {
                                    col.child(render_group("Claude", "claude", kind_accent(AgentKind::ClaudeCode, is_dark), claude_list))
                                })
                                .when(!codex_list.is_empty(), |col| {
                                    col.child(render_group("ChatGPT", "openai", kind_accent(AgentKind::CodexCli, is_dark), codex_list))
                                })
                                .when(!free_list.is_empty(), |col| {
                                    col.child(render_group(crate::i18n::t("Free", "Gratis"), "free", free_col, free_list))
                                })
                                .when(total_connected == 0, |col| {
                                    col.child(
                                        v_flex()
                                            .w_full()
                                            .py_4()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(muted)
                                                    .child(crate::i18n::t("No connected accounts yet", "Aún no tienes cuentas conectadas")),
                                            )
                                            .child(
                                                Button::new("simple-connect-accounts")
                                                    .xsmall()
                                                    .rounded_full()
                                                    .outline()
                                                    .label(crate::i18n::t("Connect accounts", "Conectar cuentas"))
                                                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                                        v_acc.update(cx, |this, cx| {
                                                            this.model_picker_browse = false;
                                                            this.active_modal = Some(ActiveModal::Accounts);
                                                            cx.notify();
                                                        });
                                                        dismiss(pop, window, cx);
                                                    })),
                                            ),
                                    )
                                }),
                        ),
                )
                .into_any_element()
}
