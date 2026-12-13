//! Indicador de continuidad de contexto, avisos de rebase y compactación asistida.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_continuity(
        &self,
        has_content_behind: bool,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        // Keep the status in the dock even after the voice controls disappear.
        // Anonymous layout wrappers preserve its AccessKit id across both paths.
        let voice = &self.live_voice;
        let status = super::live_voice_banner::status_region(
            self.ui_language,
            voice.state,
            voice.mic_active,
            voice.session_ended,
        );
        let Some(tray) = self.render_continuity_tray(has_content_behind, cx) else {
            return Some(status.into_any_element());
        };
        Some(v_flex().w_full().min_w_0().child(status).child(tray).into_any_element())
    }

    fn render_continuity_tray(
        &self,
        has_content_behind: bool,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let is_dark = cx.theme().is_dark();
        let muted = cx.theme().muted_foreground;
        let active_th = self.active_thread_ref();
        let active_tid_str = self.active_thread.map(|id| id.to_string());
        let active_dir = active_th
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        let active_is_general = is_general_chat_dir(&active_dir);
        let visible_timers: Vec<orchestrator_runtime::timers::AgentTimer> = self
            .agent_timers
            .iter()
            .filter(|t| {
                t.thread_id == "active"
                    || active_tid_str
                        .as_deref()
                        .is_some_and(|tid| t.thread_id == tid)
            })
            .cloned()
            .collect();
        // Active terminal process rundown is visible in Developer Mode only (hidden in Simple Mode).
        let visible_procs: Vec<&orchestrator_runtime::resource_guard::ActiveTerminalProcess> =
            if self.simple_mode {
                Vec::new()
            } else {
                self.active_processes
                    .iter()
                    .filter(|p| {
                        if let Some(ref ptid) = p.thread_id {
                            return active_tid_str.as_deref() == Some(ptid.as_str());
                        }
                        if active_is_general {
                            return false;
                        }
                        p.cwd.as_deref().is_some_and(|c| {
                            orchestrator_runtime::resource_guard::path_within_workspace(
                                c,
                                &active_dir,
                            )
                        })
                    })
                    .collect()
            };

        let active_queue: Vec<QueuedPrompt> = active_th
            .map(|t| t.queued_prompts.clone())
            .unwrap_or_default();
        let queue_tid = active_th.map(|t| t.id);
        let is_running = active_th.is_some_and(|t| t.is_running());
        let interrupting = active_th.is_some_and(|t| t.interrupting);
        let queue_paused = active_th.is_some_and(|t| t.queue_paused);
        let has_auto_resume = active_th.is_some_and(|t| t.auto_resume_at.is_some());
        let is_interrupted = active_th
            .filter(|t| !t.turns.is_empty())
            .is_some_and(|t| {
                t.turns
                    .last()
                    .is_some_and(|turn| turn.status_reason.as_deref() == Some("Interrumpido al apagarse"))
            });
        let has_compact_pending = active_th
            .filter(|t| !t.turns.is_empty())
            .is_some_and(|t| t.compact_pending);

        let has_live_voice = self.live_voice.has_top_hud();
        let has_live = !visible_timers.is_empty() || !visible_procs.is_empty();
        let has_queue = !active_queue.is_empty();
        if !has_live_voice && !has_live && !has_queue && !is_interrupted && !has_compact_pending {
            return None;
        }

        let pal = crate::theme::current_palette();
        let tray_bg_normal = pal.glass_composer_bg();
        let tray_bg_scrolled = pal.glass_composer_scrolled_bg();
        let scroll_backdrop_target = if has_content_behind { 1.0_f32 } else { 0.0_f32 };
        let tray_border = pal.glass_composer_border();
        let hairline = pal.hairline;
        let live_strip_bg = pal.row_hover;
        let badge_bg = pal.pill_bg;
        let badge_border = pal.hairline;
        let stop_hover_bg = pal.pill_active_bg;
        let stop_glyph_col = gpui::Rgba { alpha: 0.62, ..pal.fg };

        let mut tray = v_flex()
            .mx(px(16.))
            .min_w_0()
            .occlude()
            .rounded_tl(crate::theme::radius::panel())
            .rounded_tr(crate::theme::radius::panel())
            .rounded_smoothing_ios()
            .rounded_smoothing_ios()
            .border_t_1()
            .border_l_1()
            .border_r_1()
            .border_color(tray_border);

        let mut section_count = 0usize;

        // 0. Live Voice docked strip integrated directly onto the composer
        if has_live_voice {
            tray = tray.child(self.render_live_voice_dock_strip(cx));
            section_count += 1;
        }

        // 1. Live active processes + agent timers (slim unified docked strip)
        if has_live {
            let live_block = self.render_continuity_live_block(
                visible_procs,
                visible_timers,
                is_dark,
                muted,
                hairline,
                live_strip_bg,
                badge_bg,
                badge_border,
                stop_hover_bg,
                stop_glyph_col,
                cx,
            );
            tray = tray.child(
                div()
                    .w_full()
                    .when(section_count > 0, |d| d.border_t_1().border_color(hairline))
                    .child(live_block),
            );
            section_count += 1;
        }

        // 2. Redesigned "En fila" queue cards inside the docked upper tray
        if has_queue {
            tray = tray.child(self.render_continuity_queue_section(
                active_queue,
                queue_tid,
                is_running,
                interrupting,
                queue_paused,
                has_auto_resume,
                section_count,
                is_dark,
                muted,
                hairline,
                badge_bg,
                badge_border,
                cx,
            ));
            section_count += 1;
        }

        // 3. Interrupted turn banner
        if is_interrupted {
            tray = tray.child(
                h_flex()
                    .w_full()
                    .px_3()
                    .py_1p5()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .when(section_count > 0, |r| r.border_t_1().border_color(hairline))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(render_interrupted_glyph(is_dark))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(crate::i18n::t(
                                        "The last turn was interrupted.",
                                        "El último turno quedó interrumpido.",
                                    )),
                            ),
                    )
                    .child(
                        Button::new("recover-turn")
                            .xsmall()
                            .ghost()
                            .label(crate::i18n::t("Resume turn", "Continuar turno"))
                            .on_click(cx.listener(|this, _, _, cx| this.recover_interrupted(cx))),
                    ),
            );
            section_count += 1;
        }

        // 4. Manual `/compact` indicator (auto-compaction stays silent)
        if has_compact_pending
            && let Some(thread) = active_th
        {
            let draft = self.prompt_input.read(cx).value().to_string();
            let has_images = self.attachments.iter().any(|attachment| attachment.is_image);
            let model = self.resolve_model_for_send(&draft, has_images).0;
            let (_rebase, _has_resume, tokens, original) = thread.preview_continuity(&model);
            let delta_txt = if original > tokens.saturating_add(120) && tokens > 0 {
                format!(
                    " · {} → ~{} tok",
                    fmt_tokens_short(original),
                    fmt_tokens_short(tokens)
                )
            } else {
                String::new()
            };
            tray = tray.child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .when(section_count > 0, |r| r.border_t_1().border_color(hairline))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Icon::new(LucideIconName::Minimize2)
                                    .size(px(11.))
                                    .text_color(muted),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(muted)
                                    .child(format!(
                                        "{}{delta_txt}",
                                        crate::i18n::t("Will compact on send", "Se compactará al enviar")
                                    )),
                            ),
                    )
                    .child(
                        Button::new("cancel-manual-compact")
                            .xsmall()
                            .ghost()
                            .icon(LucideIconName::Close)
                            .tooltip(crate::i18n::t(
                                "Cancel pending compaction",
                                "Cancelar compactación pendiente",
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(t) = this.active_thread_mut() {
                                    t.compact_pending = false;
                                }
                                this.save_workspace_snapshot();
                                cx.notify();
                            })),
                    ),
            );
        }

        Some(
            tray.with_spring(
                "continuity-scroll-backdrop",
                gpui::SpringAnimation::new(snappy_ui_spring()).to(scroll_backdrop_target),
                move |el, t| {
                    let k = t.clamp(0.0, 1.0);
                    let bg = gpui::Rgba::new(
                        tray_bg_normal.red + (tray_bg_scrolled.red - tray_bg_normal.red) * k,
                        tray_bg_normal.green + (tray_bg_scrolled.green - tray_bg_normal.green) * k,
                        tray_bg_normal.blue + (tray_bg_scrolled.blue - tray_bg_normal.blue) * k,
                        tray_bg_normal.alpha + (tray_bg_scrolled.alpha - tray_bg_normal.alpha) * k,
                    );
                    el.bg(bg)
                },
            )
            .into_any_element(),
        )
    }

}
