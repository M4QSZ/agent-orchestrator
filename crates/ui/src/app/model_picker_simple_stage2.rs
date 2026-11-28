//! Etapa 2 del selector de IA en Modo Simple: listado agrupado de motores conectados.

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
                else if m.id.starts_with("openrouter/") { "OpenRouter (gratis)" }
                else { "IA gratis" }
            }
        }
    };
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

            let render_simple_row = |ix: usize, m: ActiveModel| {
                let is_sel = !auto_mode && Some(ix) == selected_ix;
                let v = view.clone();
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
                    .px_2p5()
                    .py(px(6.5))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(if is_sel { hairline_strong } else { rgba(0x00000000) })
                    .bg(if is_sel { surface_elevated } else { rgba(0x00000000) })
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .when(!is_sel, |d| d.hover(move |s| s.bg(hover_bg)))
                    .on_click(pop_cx.listener(move |pop, _, window, cx| {
                        v.update(cx, |this, cx| {
                            let cur_pace = this.simple_pace_index();
                            let eff = match cur_pace {
                                0 => Some("low"),
                                2 => Some("high"),
                                _ => None,
                            };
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
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .size(px(20.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(crate::usage_ring::provider_mark_for_model(
                                        m.kind,
                                        &brand_hint,
                                        brand_color,
                                        18.,
                                    )),
                            )
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(1.))
                                    .child(
                                        div()
                                            .text_size(px(12.))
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
                                            .text_size(px(9.5))
                                            .text_color(muted)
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
                                        .py(px(1.5))
                                        .rounded_full()
                                        .bg(tint(free_col, 0.12))
                                        .text_size(px(9.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(free_col)
                                        .child("Gratis"),
                                )
                            })
                            .when_some(low_rem, |row, rem| {
                                row.child(
                                    div()
                                        .text_size(px(9.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(crate::usage_ring::remaining_color(rem))
                                        .child(format!("{rem:.0}%")),
                                )
                            })
                            .when(is_sel, |row| {
                                row.child(Icon::new(LucideIconName::Check).size(px(13.)).text_color(fg))
                            }),
                    )
            };

            let render_group = |title: &'static str,
                                icon_slug: &'static str,
                                icon_color: gpui::Rgba,
                                items: Vec<(usize, ActiveModel)>| {
                let icon_el = if icon_slug == "free" {
                    Icon::new(LucideIconName::Sparkles)
                        .size(px(11.5))
                        .text_color(gpui::rgb_to_hsla(icon_color))
                        .into_any_element()
                } else {
                    crate::usage_ring::provider_mark_by_slug(icon_slug, icon_color, 12.5)
                };
                v_flex()
                    .w_full()
                    .gap_0p5()
                    .child(
                        h_flex()
                            .px_1p5()
                            .pt_1p5()
                            .pb_0p5()
                            .items_center()
                            .gap_1p5()
                            .child(icon_el)
                            .child(
                                div()
                                    .text_size(px(9.5))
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
                .w(px(316.))
                .max_h(px(430.))
                .p(px(2.))
                .gap_2()
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .id("simple-stage2-back")
                                        .size(px(24.))
                                        .rounded(px(8.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg))
                                        .on_click(pop_cx.listener(move |_, _, _, cx| {
                                            view_back.update(cx, |this, cx| {
                                                this.model_picker_browse = false;
                                                cx.notify();
                                            });
                                        }))
                                        .child(Icon::new(LucideIconName::ChevronLeft).size(px(14.)).text_color(muted)),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child("Tus IAs disponibles"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.))
                                .text_color(muted)
                                .child(format!("{total_connected} activas")),
                        ),
                )
                .when(show_search, |col| {
                    col.child(
                        h_flex()
                            .w_full()
                            .h(px(30.))
                            .px_2p5()
                            .rounded(px(10.))
                            .bg(surface_subtle)
                            .border_1()
                            .border_color(hairline)
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(LucideIconName::Search).size(px(12.5)).text_color(muted))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&search_ui).xsmall().appearance(false)),
                            )
                            .when(has_search, |bar| {
                                bar.child(
                                    div()
                                        .id("simple-clear-model-search")
                                        .size(px(18.))
                                        .rounded_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg))
                                        .on_click(pop_cx.listener(move |_, _, window, cx| {
                                            search_clr.update(cx, |i, cx| i.set_value("", window, cx));
                                        }))
                                        .child(Icon::new(LucideIconName::Close).size(px(11.)).text_color(muted)),
                                )
                            }),
                    )
                })
                .child(
                    div()
                        .id("simple-model-pop-scroll")
                        .w_full()
                        .max_h(px(330.))
                        .overflow_y_scroll()
                        .pr_1()
                        .child(
                            v_flex()
                                .w_full()
                                .gap_1p5()
                                .child(
                                    // Pinned Automático option at top
                                    h_flex()
                                        .id("simple-pick-auto")
                                        .w_full()
                                        .px_2p5()
                                        .py(px(7.))
                                        .rounded(px(9.))
                                        .border_1()
                                        .border_color(if auto_mode {
                                            tint(free_col, 0.35)
                                        } else {
                                            hairline
                                        })
                                        .bg(if auto_mode {
                                            tint(free_col, if is_dark { 0.12 } else { 0.08 })
                                        } else {
                                            surface_subtle
                                        })
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .cursor_pointer()
                                        .when(!auto_mode, |d| d.hover(move |s| s.bg(hover_bg)))
                                        .on_click(pop_cx.listener(move |pop, _, window, cx| {
                                            v_auto.update(cx, |this, cx| {
                                                let cur_pace = this.simple_pace_index();
                                                let eff = match cur_pace {
                                                    0 => Some("low"),
                                                    2 => Some("high"),
                                                    _ => None,
                                                };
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
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .size(px(20.))
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            Icon::new(LucideIconName::Sparkles)
                                                                .size(px(15.))
                                                                .text_color(free_col),
                                                        ),
                                                )
                                                .child(
                                                    v_flex()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .gap(px(1.))
                                                        .child(
                                                            div()
                                                                .text_size(px(12.))
                                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                .text_color(fg)
                                                                .child("Automático"),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(9.5))
                                                                .text_color(muted)
                                                                .truncate()
                                                                .child("Elige tu mejor IA y subagentes según la tarea"),
                                                        ),
                                                ),
                                        )
                                        .when(auto_mode, |row| {
                                            row.child(
                                                Icon::new(LucideIconName::Check)
                                                    .size(px(13.))
                                                    .text_color(free_col),
                                            )
                                        }),
                                )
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
                                    col.child(render_group("Gratis", "free", free_col, free_list))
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
                                                    .child("Aún no tienes cuentas conectadas"),
                                            )
                                            .child(
                                                Button::new("simple-connect-accounts")
                                                    .xsmall()
                                                    .rounded_full()
                                                    .outline()
                                                    .label("Conectar cuentas")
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
