//! Pila desplegable minimalista de subagentes delegados por turno dentro del feed principal.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_feed_turn_subagents(
        &self,
        turn: &ChatTurn,
        delegated: Vec<&orchestrator_runtime::coordination::ActiveSession>,
        is_dark: bool,
        muted: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let turn_id = turn.id;
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let primary = cx.theme().primary;
        let divider = pal.hairline;
        let ok_col: gpui::Hsla = gpui::rgb_to_hsla(pal.ok);
        let err_col: gpui::Hsla = gpui::rgb_to_hsla(pal.err);
        let header_hover = pal.row_hover;
        let selected_row_bg = pal.row_active;

        let stack_expanded = self.expanded_subagent_stacks.contains(&turn_id);
        let sub_total = delegated.len();
        let running_n = delegated
            .iter()
            .filter(|s| !matches!(s.status.as_str(), "Listo" | "Interrumpido" | "Error"))
            .count();
        let error_n = delegated
            .iter()
            .filter(|s| matches!(s.status.as_str(), "Interrumpido" | "Error"))
            .count();
        let total_tok: u64 = delegated.iter().map(|s| s.input_tokens + s.output_tokens).sum();
        let total_mods: usize = delegated.iter().map(|s| s.modified_files.len()).sum();
        let any_running = running_n > 0;
        let any_error = error_n > 0;

        let single_has_steps = sub_total == 1 && !delegated[0].activity.is_empty();
        let can_expand = sub_total > 1 || single_has_steps;
        let has_body = can_expand && stack_expanded;

        // Deduplicated clean model/agent brand marks (by actual model brand, not distributor CLI).
        let mut unique_marks: Vec<(&'static str, AgentKind, String, gpui::Rgba)> = Vec::new();
        let mut extra_brands = 0usize;
        for session in &delegated {
            let s_kind = Self::subagent_engine_kind(&session.engine, &session.model);
            let brand_key = crate::usage_ring::provider_brand_key(s_kind, &session.model);
            if !unique_marks.iter().any(|(b, _, _, _)| *b == brand_key) {
                if unique_marks.len() < 6 {
                    let s_brand =
                        crate::usage_ring::brand_accent_for_model(s_kind, &session.model, is_dark);
                    unique_marks.push((brand_key, s_kind, session.model.clone(), s_brand));
                } else {
                    extra_brands += 1;
                }
            }
        }

        let is_en = crate::i18n::current() == crate::i18n::UiLanguage::En;
        let localize_sub_status = |raw: &str| -> String {
            match raw {
                "Interrumpido" => crate::i18n::t("Interrupted", "Interrumpido").to_string(),
                "Listo" => crate::i18n::t("Done", "Listo").to_string(),
                "Error" => "Error".to_string(),
                other => other.to_string(),
            }
        };

        let stack_title = if sub_total == 1 {
            delegated[0]
                .model
                .rsplit('/')
                .next()
                .unwrap_or(&delegated[0].model)
                .to_string()
        } else if is_en {
            format!("{sub_total} subagents")
        } else {
            format!("{sub_total} subagentes")
        };

        let inline_subtitle: Option<(String, gpui::Hsla)> = if sub_total == 1 {
            let s = delegated[0];
            if any_running {
                s.activity
                    .last()
                    .map(|act| {
                        let (verb, summary) = Self::split_activity_step(act);
                        let line = match summary {
                            Some(rest) if !rest.is_empty() => format!("{verb} · {}", clip_chars(&rest, 48)),
                            _ => clip_chars(&verb, 56),
                        };
                        (line, muted)
                    })
            } else if any_error {
                Some((localize_sub_status(&s.status), err_col))
            } else {
                None
            }
        } else if any_running {
            Some((
                if is_en {
                    format!("{running_n}/{sub_total} active")
                } else {
                    format!("{running_n}/{sub_total} activos")
                },
                muted,
            ))
        } else if any_error {
            Some((
                if error_n == 1 {
                    "1 error".to_string()
                } else if is_en {
                    format!("{error_n} errors")
                } else {
                    format!("{error_n} errores")
                },
                err_col,
            ))
        } else {
            None
        };

        let mut right_parts: Vec<String> = Vec::new();
        if total_mods > 0 {
            right_parts.push(if is_en {
                format!("{total_mods} edited")
            } else if total_mods == 1 {
                "1 editado".to_string()
            } else {
                format!("{total_mods} editados")
            });
        }
        if total_tok > 0 {
            right_parts.push(format!("{} tok", fmt_tokens(total_tok)));
        }
        let right_summary = right_parts.join(" · ");

        let single_run_id = (sub_total == 1).then(|| delegated[0].run_id.clone());
        let single_run_id_hdr = single_run_id.clone();

        v_flex()
            .w_full()
            .min_w_0()
            .when(has_body, |card| {
                card.rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .border_1()
                    .border_color(pal.border)
                    .bg(pal.glass_card_bg())
            })
            .child(
                // Minimal frameless header matching `render_turn_activity_section`
                h_flex()
                    .id(gpui::SharedString::from(format!("subagent-stack-{turn_id}")))
                    .w_full()
                    .px(if has_body { ui_px(12.) } else { ui_px(10.) })
                    .py(if has_body { ui_px(8.) } else { ui_px(5.5) })
                    .when(has_body, |h| h.rounded_tl(crate::theme::radius::surface_inner()).rounded_tr(crate::theme::radius::surface_inner()))
                    .when(!has_body, |h| {
                        h.rounded(crate::theme::radius::control())
                            .when(pal.high_contrast, |hc| hc.border_1().border_color(pal.hairline))
                    })
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |s| s.bg(header_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if can_expand {
                            if !this.expanded_subagent_stacks.remove(&turn_id) {
                                this.expanded_subagent_stacks.insert(turn_id);
                            }
                        } else if let Some(ref rid) = single_run_id_hdr {
                            this.right_panel_menu_open = false;
                            this.right_panel_changes_open = false;
                            this.right_panel_media_open = false;
                            this.right_panel_roblox_open = false;
                            this.right_panel_terminal_open = false;
                            this.right_panel_preview_open = false;
                            this.set_active_subagent_view(Some(rid.clone()));
                            this.right_panel_open = true;
                        }
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(if any_running {
                                        crate::usage_ring::orbital_arc(
                                            ("sub-stack-arc", turn_id),
                                            13.,
                                            primary,
                                            is_dark,
                                        )
                                    } else if any_error {
                                        Icon::new(LucideIconName::Close)
                                            .size(ui_px(11.5))
                                            .text_color(err_col)
                                            .into_any_element()
                                    } else {
                                        Icon::new(LucideIconName::Check)
                                            .size(ui_px(11.5))
                                            .text_color(gpui::Hsla { alpha: 0.78, ..ok_col })
                                            .into_any_element()
                                    }),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1()
                                    .children(unique_marks.into_iter().map(|(_, k, model, brand)| {
                                        crate::usage_ring::provider_mark_for_model(k, &model, brand, 13.)
                                    }))
                                    .when(extra_brands > 0, |r| {
                                        r.child(
                                            div()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(format!("+{extra_brands}")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .font_weight(if any_running || has_body {
                                        gpui::FontWeight::MEDIUM
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(if any_running || has_body {
                                        fg
                                    } else {
                                        gpui::Hsla { alpha: 0.84, ..fg }
                                    })
                                    .child(stack_title),
                            )
                            .when_some(inline_subtitle, |row, (sub_txt, sub_col)| {
                                row.child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(ui_px(11.))
                                        .text_color(sub_col)
                                        .child(format!("· {sub_txt}")),
                                )
                            }),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1p5()
                            .text_size(ui_px(10.5))
                            .text_color(muted)
                            .when(!right_summary.is_empty(), |r| r.child(right_summary))
                            .when_some(single_run_id, |r, rid| {
                                r.child(
                                    h_flex()
                                        .id(gpui::SharedString::from(format!("sub-open-single-{turn_id}")))
                                        .items_center()
                                        .px_1()
                                        .py(ui_px(1.))
                                        .rounded(crate::theme::radius::compact())
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(header_hover).text_color(fg))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.right_panel_menu_open = false;
                                            this.right_panel_changes_open = false;
                                            this.right_panel_media_open = false;
                                            this.right_panel_roblox_open = false;
                                            this.right_panel_terminal_open = false;
                                            this.right_panel_preview_open = false;
                                            this.set_active_subagent_view(Some(rid.clone()));
                                            this.right_panel_open = true;
                                            cx.notify();
                                        }))
                                        .child(
                                            Icon::new(LucideIconName::ChevronRight)
                                                .size(ui_px(12.))
                                                .text_color(muted),
                                        ),
                                )
                            })
                            .when(can_expand, |r| {
                                r.child(
                                    Icon::new(if has_body {
                                        LucideIconName::ChevronUp
                                    } else {
                                        LucideIconName::ChevronDown
                                    })
                                    .size(ui_px(12.5))
                                    .text_color(muted),
                                )
                            }),
                    ),
            )
            .when(has_body && sub_total == 1, |card| {
                // Single subagent expanded: render only its unified step list (zero duplicate header).
                let session = delegated[0];
                let sub_running = !matches!(session.status.as_str(), "Listo" | "Interrumpido" | "Error");
                let sub_error = matches!(session.status.as_str(), "Interrumpido" | "Error");
                let tail_skip = session.activity.len().saturating_sub(5);
                let tail_total = session.activity.len().saturating_sub(tail_skip);
                card.child(
                    v_flex()
                        .w_full()
                        .px_1p5()
                        .py_1p5()
                        .border_t_1()
                        .border_color(divider)
                        .gap(ui_px(2.))
                        .children(session.activity.iter().skip(tail_skip).enumerate().map(|(idx, act)| {
                            let is_last = idx + 1 == tail_total;
                            let (label, summary) = Self::split_activity_step(act);
                            Self::render_unified_step_row(
                                tail_skip + idx + 1,
                                sub_running && is_last,
                                sub_error && is_last,
                                label,
                                summary,
                                is_dark,
                                fg,
                                muted,
                                primary,
                            )
                        })),
                )
            })
            .when(has_body && sub_total > 1, |card| {
                // Multi-subagent expanded: flat, borderless rows inside one clean unified card.
                card.child(
                    v_flex()
                        .w_full()
                        .px_1p5()
                        .py_1p5()
                        .border_t_1()
                        .border_color(divider)
                        .gap(ui_px(2.))
                        .children(delegated.iter().enumerate().map(|(s_ix, session)| {
                            let run_id = session.run_id.clone();
                            let is_selected = self.subagent_view.as_deref() == Some(run_id.as_str())
                                && self.right_panel_open;
                            let sub_running = !matches!(
                                session.status.as_str(),
                                "Listo" | "Interrumpido" | "Error"
                            );
                            let sub_error = matches!(session.status.as_str(), "Interrumpido" | "Error");
                            let sub_kind = Self::subagent_engine_kind(&session.engine, &session.model);
                            let sub_brand = crate::usage_ring::brand_accent_for_model(
                                sub_kind,
                                &session.model,
                                is_dark,
                            );
                            let short_sub_model = session
                                .model
                                .rsplit('/')
                                .next()
                                .unwrap_or(&session.model)
                                .to_string();
                            let row_tok = session.input_tokens + session.output_tokens;
                            let row_note = if sub_running {
                                session.activity.last().map(|act| {
                                    let (verb, summary) = Self::split_activity_step(act);
                                    match summary {
                                        Some(rest) if !rest.is_empty() => {
                                            format!("{verb} · {}", clip_chars(&rest, 44))
                                        }
                                        _ => clip_chars(&verb, 52),
                                    }
                                })
                            } else if sub_error {
                                Some(localize_sub_status(&session.status))
                            } else if !session.modified_files.is_empty() {
                                let n = session.modified_files.len();
                                Some(if is_en {
                                    format!("{n} edited")
                                } else if n == 1 {
                                    "1 editado".to_string()
                                } else {
                                    format!("{n} editados")
                                })
                            } else {
                                None
                            };
                            let live_steps_skip = session.activity.len().saturating_sub(2);
                            let live_steps_total = if sub_running {
                                session.activity.len().saturating_sub(live_steps_skip)
                            } else {
                                0
                            };

                            v_flex()
                                .w_full()
                                .gap(ui_px(1.))
                                .child(
                                    h_flex()
                                        .id(gpui::SharedString::from(format!("subagent-row-{run_id}")))
                                        .w_full()
                                        .px_2()
                                        .py(ui_px(4.5))
                                        .rounded(crate::theme::radius::control())
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .cursor_pointer()
                                        .when(is_selected, |r| r.bg(selected_row_bg))
                                        .hover(move |s| s.bg(header_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.right_panel_menu_open = false;
                                            this.right_panel_changes_open = false;
                                            this.right_panel_media_open = false;
                                            this.right_panel_roblox_open = false;
                                            this.right_panel_terminal_open = false;
                                            this.right_panel_preview_open = false;
                                            this.set_active_subagent_view(Some(run_id.clone()));
                                            this.right_panel_open = true;
                                            cx.notify();
                                        }))
                                        .child(
                                            h_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .size(ui_px(15.))
                                                        .flex_shrink_0()
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(if sub_running {
                                                            crate::usage_ring::orbital_arc(
                                                                (
                                                                    "sub-card-arc",
                                                                    turn_id.wrapping_mul(32).wrapping_add(s_ix),
                                                                ),
                                                                12.,
                                                                primary,
                                                                is_dark,
                                                            )
                                                        } else if sub_error {
                                                            Icon::new(LucideIconName::Close)
                                                                .size(ui_px(10.5))
                                                                .text_color(err_col)
                                                                .into_any_element()
                                                        } else {
                                                            Icon::new(LucideIconName::Check)
                                                                .size(ui_px(10.5))
                                                                .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                                                .into_any_element()
                                                        }),
                                                )
                                                .child(crate::usage_ring::provider_mark_for_model(
                                                    sub_kind,
                                                    &session.model,
                                                    sub_brand,
                                                    12.5,
                                                ))
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .text_size(ui_px(11.5))
                                                        .font_weight(if sub_running || is_selected {
                                                            gpui::FontWeight::MEDIUM
                                                        } else {
                                                            gpui::FontWeight::NORMAL
                                                        })
                                                        .text_color(if sub_running || is_selected {
                                                            fg
                                                        } else {
                                                            gpui::Hsla { alpha: 0.84, ..fg }
                                                        })
                                                        .child(short_sub_model),
                                                )
                                                .when_some(row_note, |r, note| {
                                                    r.child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .text_size(ui_px(11.))
                                                            .text_color(if sub_error { err_col } else { muted })
                                                            .truncate()
                                                            .child(format!("· {note}")),
                                                    )
                                                }),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1p5()
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .when(row_tok > 0, |r| r.child(fmt_tokens(row_tok)))
                                                .child(
                                                    Icon::new(LucideIconName::ChevronRight)
                                                        .size(ui_px(11.5))
                                                        .text_color(gpui::Hsla { alpha: 0.55, ..muted }),
                                                ),
                                        ),
                                )
                                .when(live_steps_total > 0, |item| {
                                    item.child(
                                        v_flex()
                                            .w_full()
                                            .pl_5()
                                            .gap(ui_px(1.))
                                            .children(
                                                session
                                                    .activity
                                                    .iter()
                                                    .skip(live_steps_skip)
                                                    .enumerate()
                                                    .map(|(idx, act)| {
                                                        let is_last = idx + 1 == live_steps_total;
                                                        let (label, summary) = Self::split_activity_step(act);
                                                        Self::render_unified_step_row(
                                                            live_steps_skip + idx + 1,
                                                            sub_running && is_last,
                                                            sub_error && is_last,
                                                            label,
                                                            summary,
                                                            is_dark,
                                                            fg,
                                                            muted,
                                                            primary,
                                                        )
                                                    }),
                                            ),
                                    )
                                })
                        })),
                )
            })
    }
}
