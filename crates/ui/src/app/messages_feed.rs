//! Feed principal de mensajes del chat, burbujas, herramientas y cola pendiente.

use crate::readability::ui_px;
use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_messages_feed(
        &self,
        thread: &ChatThread,
        left_gutter: f32,
        right_gutter: f32,
        has_top_tasks_bar: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let thread_id = thread.id;
        let last_user_turn_ix = if thread.is_running() {
            None
        } else {
            thread.turns.iter().rposition(|t| t.is_user)
        };
        let view = cx.entity().clone();

        gpui::list(self.chat_list_state.clone(), move |turn_ix, _window, cx| {
            view.update(cx, |this, cx| {
                this.render_single_chat_turn(
                    thread_id,
                    turn_ix,
                    last_user_turn_ix,
                    left_gutter,
                    right_gutter,
                    has_top_tasks_bar,
                    cx,
                )
            })
        })
        .w_full()
        .min_w_0()
        .flex_1()
        .min_h_0()
        .overflow_x_hidden()
    }

    pub(in crate::app) fn render_single_chat_turn(
        &mut self,
        thread_id: ThreadId,
        turn_ix: usize,
        last_user_turn_ix: Option<usize>,
        left_gutter: f32,
        right_gutter: f32,
        has_top_tasks_bar: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let Some(t_ix) = self.threads.iter().position(|t| t.id == thread_id) else {
            return div().into_any_element();
        };
        if turn_ix >= self.threads[t_ix].turns.len() {
            return div().into_any_element();
        }
        // Lazily hydrate markdown TextViewState ONLY for the turn actually being rendered by GPUI's
        // virtualized list, and evict distant off-screen turns only when a new turn was hydrated.
        let (needs_md, was_unhydrated) = {
            let t = &self.threads[t_ix].turns[turn_ix];
            let needs = if t.is_user {
                !t.user_text.is_empty()
            } else {
                !t.markdown_text.is_empty()
            };
            (needs, t.markdown_state.is_none())
        };
        let hydrated_md = if needs_md {
            Some(self.threads[t_ix].turns[turn_ix].ensure_markdown_state(cx))
        } else {
            None
        };
        if needs_md && was_unhydrated {
            let hydrated_count = self.threads[t_ix]
                .turns
                .iter()
                .filter(|t| t.markdown_state.is_some())
                .count();
            if hydrated_count > 40 {
                let vis_top = self.chat_list_state.logical_scroll_top().item_ix;
                let keep_lo = vis_top.min(turn_ix).saturating_sub(16);
                let keep_hi = turn_ix
                    .max(vis_top.saturating_add(24))
                    .saturating_add(16);
                for (ix, t) in self.threads[t_ix].turns.iter_mut().enumerate() {
                    if ix < keep_lo || ix > keep_hi {
                        t.evict_heavy_ui_state();
                    }
                }
            }
        }
        {
            let mut copy_cache = self.copy_parts_cache.borrow_mut();
            if copy_cache.len() > 64 {
                copy_cache.clear();
            }
        }
        let thread = &self.threads[t_ix];
        let turn = &thread.turns[turn_ix];
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let thread_id_str = thread_id.to_string();
        let total_turns = thread.turns.len();
        let is_last_user_turn = turn.is_user && last_user_turn_ix == Some(turn_ix);

        let last_turn_pb = if turn_ix + 1 == total_turns {
            self.bottom_dock_clearance_px(cx)
        } else {
            0.0
        };

        h_flex()
            .w_full()
            .min_w_0()
            .justify_center()
            .pl(ui_px(left_gutter))
            .pr(ui_px(right_gutter))
            .when(turn_ix == 0, |row| {
                row.pt(ui_px(if has_top_tasks_bar { 10. } else { 62. }))
            })
            .when(turn_ix + 1 < total_turns, |row| {
                let base = match (crate::readability::compact(), turn.is_user) {
                    (true, true) => 4.,
                    (true, false) => 6.,
                    (false, _) => 20.,
                };
                row.pb(ui_px(crate::readability::group_gap(base)))
            })
            .when(turn_ix + 1 == total_turns, |row| row.pb(ui_px(last_turn_pb)))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .max_w(ui_px(780.))
                    .overflow_x_hidden()
                    .child(crate::pet_surfaces::edge(("turn", turn.id)))
                    .child(
                        if turn.is_user {
                            self.render_feed_user_turn(
                                thread_id,
                                thread.interrupting,
                                turn_ix,
                                is_last_user_turn,
                                turn,
                                hydrated_md.as_ref(),
                                is_dark,
                                muted,
                                cx,
                            )
                        } else {
                            let disp = self.space_display();
                            let real_tool_count = turn.tools.iter().filter(|(k, _)| k != STEER_TOOL_KEY).count();
                            let has_steers = turn.tools.iter().any(|(k, _)| k == STEER_TOOL_KEY);
                            let has_activity_entries = disp.tool_activity_and_subagents
                                && (!turn.tools.is_empty()
                                    || (disp.raw_console_and_tech_errors && !turn.process_logs.is_empty()));
                            let analyzed_count = if disp.analyzed_and_diffs {
                                turn.analyzed_files.len()
                            } else {
                                0
                            };
                            let modified_count = if disp.analyzed_and_diffs {
                                turn.modified_files.len()
                            } else {
                                0
                            };
                            let has_thought = !turn.thinking_text.trim().is_empty();
                            let show_tools = turn.show_tools;
                            let delegated = if !disp.tool_activity_and_subagents || self.delegated.is_empty() {
                                Vec::new()
                            } else {
                                self.delegated
                                    .iter()
                                    .filter(|session| {
                                        session.thread_id == thread_id_str
                                            && session.parent_run.as_ref() == self.turn_run_ids.get(&turn.id)
                                    })
                                    .collect::<Vec<_>>()
                            };
                            let show_thinking = turn.show_thinking;
                            let show_analyzed = disp.analyzed_and_diffs && turn.show_analyzed;
                            let show_diffs = disp.analyzed_and_diffs && turn.show_diffs;
                            let show_raw = disp.raw_console_and_tech_errors
                                && turn.show_raw
                                && !turn.ansi_lines.is_empty();
                            let open_table_link = Self::chat_link_opener(cx);
                            let has_ansi = !turn.ansi_lines.is_empty();
                            let is_active = turn.status.is_active();
                            let dir_differs = turn.working_dir != thread.working_dir;
                            let dir_full = if dir_differs || analyzed_count > 0 {
                                turn.working_dir.display().to_string()
                            } else {
                                String::new()
                            };
                            let dir_short = if dir_differs {
                                turn.working_dir
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| dir_full.clone())
                            } else {
                                String::new()
                            };
                            let analyzed_tip = if analyzed_count > 0 {
                                let files_list = turn
                                    .analyzed_files
                                    .iter()
                                    .take(20)
                                    .map(|p| format!("• {p}"))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                    format!("Analyzed files ({analyzed_count}) in {dir_full}:\n{files_list}")
                                } else {
                                    format!("Archivos analizados ({analyzed_count}) en {dir_full}:\n{files_list}")
                                }
                            } else {
                                String::new()
                            };
                            let fg = cx.theme().foreground;
                            let header_hover = if is_dark { rgba(0xffffff0c) } else { rgba(0x00000008) };
                            let existing = Self::resolve_turn_plan(thread, turn_ix);
                            let live = (existing.is_none() && is_active).then(|| {
                                super::turn_plan::live_progress(
                                    has_activity_entries || !turn.modified_files.is_empty(),
                                    !turn.markdown_text.trim().is_empty() && !has_activity_entries,
                                )
                            });
                            let resolved_plan = existing.or_else(|| live.as_ref().map(|plan| {
                                super::turn_plan::ResolvedTurnPlan {
                                    plan,
                                    expanded: turn.show_tasks,
                                    uses_thread_plan: false,
                                    is_last_assistant: false,
                                }
                            }));
                            let has_exec_card = resolved_plan.is_some() || has_activity_entries;

                            v_flex()
                                .w_full()
                                .min_w_0()
                                .overflow_x_hidden()
                                .gap_2()
                                .when_some(turn.compacted_note.clone(), |col, note| {
                                    let pal = crate::theme::current_palette();
                                    let line_col = pal.hairline;
                                    let pill_bg = pal.pill_bg;
                                    let pill_bd = pal.hairline;
                                    let soft_m = gpui::Hsla { alpha: 0.72, ..muted };
                                    col.child(
                                        h_flex()
                                            .w_full()
                                            .items_center()
                                            .gap_2p5()
                                            .py_0p5()
                                            .child(div().flex_1().h(px(1.)).bg(line_col))
                                            .child(
                                                h_flex()
                                                    .flex_shrink_0()
                                                    .items_center()
                                                    .gap_1()
                                                    .px_2()
                                                    .py(ui_px(1.5))
                                                    .rounded_full()
                                                    .bg(pill_bg)
                                                    .border_1()
                                                    .border_color(pill_bd)
                                                    .text_size(ui_px(10.))
                                                    .text_color(soft_m)
                                                    .child(
                                                        Icon::new(LucideIconName::Minimize2)
                                                            .size(ui_px(10.))
                                                            .text_color(soft_m),
                                                    )
                                                    .child(format!(
                                                        "{} · {note}",
                                                        crate::i18n::t("Compacted context", "Contexto compactado")
                                                    )),
                                            )
                                            .child(div().flex_1().h(px(1.)).bg(line_col)),
                                    )
                                })
                                .child(self.render_feed_turn_header(
                                    thread_id,
                                    turn_ix,
                                    turn,
                                    real_tool_count,
                                    analyzed_count,
                                    modified_count,
                                    has_thought,
                                    show_thinking,
                                    show_analyzed,
                                    show_diffs,
                                    show_raw,
                                    has_ansi,
                                    is_active,
                                    dir_differs,
                                    dir_full,
                                    dir_short,
                                    analyzed_tip.clone(),
                                    is_dark,
                                    fg,
                                    muted,
                                    header_hover,
                                    cx,
                                ))
                                .when(
                                    has_exec_card
                                        || (show_thinking && has_thought)
                                        || (show_analyzed && analyzed_count > 0),
                                    |col| {
                                        col.child(self.render_feed_turn_live_sections(
                                            thread_id,
                                            turn_ix,
                                            turn,
                                            resolved_plan,
                                            real_tool_count,
                                            has_steers,
                                            has_activity_entries,
                                            analyzed_count,
                                            analyzed_tip,
                                            has_thought,
                                            show_tools,
                                            show_thinking,
                                            show_analyzed,
                                            is_active,
                                            is_dark,
                                            fg,
                                            muted,
                                            header_hover,
                                            cx,
                                        ))
                                    },
                                )
                                .when_some(turn.tools.iter().rev().find(|(name, _)| name.starts_with("⚠ ")),
                                    |col, (tool, detail)| {
                                        let name = tool.trim_start_matches("⚠ ");
                                        let prefix = crate::i18n::t("Tool failed", "Falló la herramienta");
                                        let summary = if !disp.raw_console_and_tech_errors {
                                            format!("{prefix} · {name}")
                                        } else {
                                            format!("{prefix} · {name} · {detail}")
                                        };
                                        col.child(h_flex().gap_1p5().items_center().min_w_0().text_xs()
                                            .text_color(gpui::rgb_to_hsla(crate::theme::current_palette().warn))
                                            .child(Icon::new(LucideIconName::TriangleAlert).xsmall())
                                            .child(div().flex_1().min_w_0().truncate().child(summary)))
                                    })
                                .when(!delegated.is_empty(), |col| {
                                    col.child(self.render_feed_turn_subagents(
                                        turn,
                                        delegated,
                                        is_dark,
                                        muted,
                                        cx,
                                    ))
                                })
                                .when(show_raw, |col| {
                                    let id = turn.id;
                                    col.child(render_ansi_lines(id, &turn.ansi_lines,
                                        cx.listener(move |this, _, _, cx| this.copy_agent_output(id, cx))))

                                })
                                .when(!turn.markdown_text.is_empty(), |col| {
                                    let choices = turn.markdown_state.as_ref().and_then(|md| md.choices.as_ref());
                                    let col = if let Some(ref md_state) = hydrated_md
                                        && !choices.is_some_and(|menu| menu.start == 0)
                                    {
                                        col.child(
                                            div()
                                                .w_full()
                                                .min_w_0()
                                                .overflow_x_hidden()
                                                .child(
                                                    Self::chat_markdown_view(md_state, cx)
                                                        .text_size(px(crate::readability::text(16.)))
                                                        .w_full()
                                                        .min_w_0()
                                                        .overflow_x_hidden()
                                                        .style(Self::markdown_view_style(is_dark))
                                                        .markdown_block_parser(crate::markdown_table::parse_cockpit_table)
                                                        .markdown_block_renderer("cockpit-table", move |node, _, cx| {
                                                            crate::markdown_table::render_cockpit_table(
                                                                node,
                                                                cx,
                                                                open_table_link.clone(),
                                                            )
                                                        })
                                                        .selectable(true)
                                                        .stream_fade(is_active && turn.markdown_text.len() < 12_000)
                                                        // One-click copy in the corner of every ``` block (prompts, commands, code).
                                                        .code_block_actions(|block, _, _| {
                                                            let code = block.code();
                                                            let pal = crate::theme::current_palette();
                                                            div()
                                                                .rounded(crate::theme::radius::control())
                                                                .bg(pal.glass_surface(pal.popover, 0.90))
                                                                .border_1()
                                                                .border_color(pal.glass_border())
                                                                .child(
                                                                    Clipboard::new(remote_view::element_key("md-code-copy", &code))
                                                                        .xsmall()
                                                                        .tooltip(crate::i18n::t("Copy block", "Copiar bloque"))
                                                                        .value(code),
                                                                )
                                                        }),
                                            ),
                                        )
                                    } else {
                                        col
                                    };
                                    col.when_some(choices, |col, menu| col.child(menu.buttons(turn.id, &self.prompt_input)))
                                })
                                .when(!is_active && !turn.markdown_text.trim().is_empty(), |col| {
                                    col.child(self.render_copy_bar(turn, cx))
                                })
                                .when(modified_count > 0, |col| {
                                    col.child(self.render_feed_turn_diffs(
                                        thread_id,
                                        turn_ix,
                                        thread,
                                        turn,
                                        modified_count,
                                        show_diffs,
                                        is_dark,
                                        muted,
                                        cx,
                                    ))
                                })
                                .when(
                                    !show_raw
                                        && turn.markdown_text.is_empty()
                                        && turn.status.is_active()
                                        && !has_activity_entries,
                                    |col| {
                                        let status_heading = crate::i18n::t("Thinking…", "Pensando…").to_string();
                                        col.child(
                                            h_flex()
                                                .id(("live-thinking-pill", turn.id))
                                                .w_full()
                                                .min_w_0()
                                                .flex_wrap()
                                                .items_center()
                                                .gap_x_2()
                                                .gap_y_1()
                                                .py_0p5()
                                                .when(has_thought, |row| {
                                                    row.cursor_pointer().on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            if let Some(th) = this
                                                                .threads
                                                                .iter_mut()
                                                                .find(|t| t.id == thread_id)
                                                                && let Some(tu) =
                                                                    th.turns.get_mut(turn_ix)
                                                            {
                                                                tu.show_thinking = !tu.show_thinking;
                                                            }
                                                            cx.notify();
                                                        },
                                                    ))
                                                })
                                                // Bespoke concentric sonar ripple (never duplicates the AI brand logo)
                                                .child(
                                                    div().flex_shrink_0().child(
                                                        crate::usage_ring::thinking_ripple(turn.id, fg),
                                                    ),
                                                )
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .whitespace_normal()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(fg)
                                                        .child(status_heading),
                                                )
                                                .when(has_thought, |row| {
                                                    row.child(
                                                        div()
                                                            .flex_shrink_0()
                                                            .text_size(ui_px(10.5))
                                                            .text_color(muted)
                                                            .child(if show_thinking {
                                                                crate::i18n::t("▾ Hide", "▾ Ocultar")
                                                            } else {
                                                                crate::i18n::t("▸ Show thinking", "▸ Ver pensamiento")
                                                            }),
                                                    )
                                                }),
                                        )
                                    },
                                )
                                .when_some(turn.error_text.as_deref(), |col, error| {
                                    col.child(self.render_failure_card(turn, error, cx))
                                })
                                .when(!turn.is_user && !turn.cached_image_paths.is_empty(), |col| {
                                    let total_imgs = turn.cached_image_paths.len();
                                    let max_inline = 6usize;
                                    let hidden_imgs = total_imgs.saturating_sub(max_inline);
                                    let turn_imgs: Vec<PathBuf> = turn
                                        .cached_image_paths
                                        .iter()
                                        .take(max_inline)
                                        .cloned()
                                        .collect();
                                    let star_gold = crate::hex_hsla(0xf59e0b, 1.0);
                                    let star_gold_border = crate::hex_hsla(0xf59e0b, 0.55);
                                    col.child(
                                        h_flex()
                                            .flex_wrap()
                                            .gap_2()
                                            .pt_1()
                                            .children(turn_imgs.into_iter().enumerate().map(|(ix, path)| {
                                                let open_path = path.clone();
                                                let panel_path = path.clone();
                                                let dl_path = path.clone();
                                                let fav_path = path.clone();
                                                let is_fav = self.is_image_favorited(&path);
                                                let name = path
                                                    .file_name()
                                                    .map(|n| n.to_string_lossy().to_string())
                                                    .unwrap_or_else(|| {
                                                        format!("{} {}", crate::i18n::t("Image", "Imagen"), ix + 1)
                                                    });
                                                    let img_pal = crate::theme::current_palette();
                                                    v_flex()
                                                        .id(("assistant-img", turn.id * 100 + ix))
                                                        .w(ui_px(210.))
                                                        .p_1p5()
                                                        .gap_1()
                                                        .rounded(crate::theme::radius::control())
                                                        .border_1()
                                                        .border_color(if is_fav {
                                                            star_gold_border
                                                        } else {
                                                            gpui::rgb_to_hsla(img_pal.hairline)
                                                        })
                                                        .bg(img_pal.pill_bg)
                                                    .child(
                                                        div()
                                                            .id(("assistant-img-open", turn.id * 100 + ix))
                                                            .w_full()
                                                            .cursor_pointer()
                                                            .rounded(crate::theme::radius::compact())
                                                            .overflow_hidden()
                                                            .tooltip(|window, cx| {
                                                                make_wrapped_tooltip(
                                                                    crate::i18n::t(
                                                                        "Click to open in system viewer",
                                                                        "Clic para abrir en el visor del sistema",
                                                                    )
                                                                    .into(),
                                                                    window,
                                                                    cx,
                                                                )
                                                            })
                                                            .on_click(move |_, _, _| {
                                                                open_path_in_system(&open_path);
                                                            })
                                                            .child(
                                                                crate::thumb_cache::thumbnail_img(path, 160.0)
                                                                    .w_full()
                                                                    .h(ui_px(116.))
                                                                    .rounded(crate::theme::radius::compact()),
                                                            ),
                                                    )
                                                    .child(
                                                        h_flex()
                                                            .w_full()
                                                            .items_center()
                                                            .justify_between()
                                                            .gap_0p5()
                                                            .child(div().flex_1().min_w_0().truncate().text_size(ui_px(10.)).text_color(muted).child(name))
                                                            .child(
                                                                Button::new(("assistant-img-fav", turn.id * 100 + ix))
                                                                    .xsmall()
                                                                    .ghost()
                                                                    .tooltip(if is_fav {
                                                                        crate::i18n::t(
                                                                            "★ Favorite (protected from 48h cleanup)",
                                                                            "★ Favorita (protegida de limpieza 48h)",
                                                                        )
                                                                    } else {
                                                                        crate::i18n::t(
                                                                            "Save to favorites (not deleted after 48h)",
                                                                            "Guardar en favoritas (no se borra a las 48h)",
                                                                        )
                                                                    })
                                                                    .child(
                                                                        div()
                                                                            .text_size(ui_px(11.5))
                                                                            .text_color(if is_fav { star_gold } else { muted })
                                                                            .child(if is_fav { "★" } else { "☆" }),
                                                                    )
                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                        this.toggle_favorite_image(&fav_path, cx);
                                                                    })),
                                                            )
                                                            .child(
                                                                Button::new(("assistant-img-dl", turn.id * 100 + ix))
                                                                    .xsmall()
                                                                    .ghost()
                                                                    .icon(LucideIconName::Download)
                                                                    .tooltip(crate::i18n::t(
                                                                        "Download image to Downloads",
                                                                        "Descargar imagen a Descargas",
                                                                    ))
                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                        this.download_image_to_downloads(&dl_path, cx);
                                                                    })),
                                                            )
                                                            .child(
                                                                Button::new(("assistant-img-panel", turn.id * 100 + ix))
                                                                    .xsmall()
                                                                    .ghost()
                                                                    .icon(LucideIconName::Eye)
                                                                    .tooltip(crate::i18n::t(
                                                                        "View in right panel",
                                                                        "Ver en el panel derecho",
                                                                    ))
                                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                                        this.open_image_in_right_panel(panel_path.clone(), cx);
                                                                    })),
                                                            ),
                                                    )
                                            }))
                                            .when(hidden_imgs > 0, |row| {
                                                row.child(
                                                    Button::new(("assistant-img-more", turn.id))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Image)
                                                        .label(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                            format!("+{hidden_imgs} more in Gallery")
                                                        } else {
                                                            format!("+{hidden_imgs} más en Galería")
                                                        })
                                                        .on_click(cx.listener(|this, _, _, cx| {
                                                            this.right_panel_menu_open = false;
                                                            this.right_panel_media_open = true;
                                                            this.right_panel_open = true;
                                                            if let Some(tid) = this.active_thread {
                                                                this.ensure_thread_images_indexed_async(tid, cx);
                                                            }
                                                            cx.notify();
                                                        })),
                                                )
                                            }),
                                    )
                                })
                                .into_any_element()
                        }
                    ),
            )
            .into_any_element()
    }

}
