//! Línea de tiempo lateral del chat y recuperación de turnos interrumpidos.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn render_chat_timeline(
        &self,
        thread: &ChatThread,
        rail_width: f32,
        bottom_clearance: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let primary_rgb = pal.primary;
        let with_alpha = |c: gpui::Rgba, a: f32| gpui::Rgba { alpha: a, ..c };
        let spine_col = pal.hairline;
        let tick_idle = with_alpha(pal.fg, if is_dark { 0.22 } else { 0.20 });
        let tick_landmark = with_alpha(pal.fg, if is_dark { 0.42 } else { 0.36 });
        let tick_modified = with_alpha(pal.fg, if is_dark { 0.56 } else { 0.48 });
        let tick_error = with_alpha(pal.err, if is_dark { 0.80 } else { 0.78 });
        let hover_row_bg = pal.row_hover;
        let active_mono = primary_rgb;
        let active_halo = with_alpha(primary_rgb, 0.16);
        let chevron_hover = pal.row_hover;

        let near_bottom = self.chat_list_state.is_following_tail()
            || self.chat_list_state.is_scrolled_to_end().unwrap_or(false)
            || (self.chat_list_state.max_offset_for_scrollbar().y
                + self.chat_list_state.scroll_px_offset_for_scrollbar().y
                <= px(16.));
        let is_running = thread.is_running();
        let markers: Vec<(usize, &ChatTurn)> = thread
            .turns
            .iter()
            .enumerate()
            .filter(|(_, turn)| turn.is_user)
            .collect();
        let total = markers.len();
        let start_ix = 0usize;
        let visible_index = self
            .chat_list_state
            .logical_scroll_top()
            .item_ix
            .min(thread.turns.len().saturating_sub(1));
        let first_marker_ix = markers.first().map(|(index, _)| *index).unwrap_or(0);
        let selected = if near_bottom {
            markers.last().map(|(index, _)| *index)
        } else {
            markers
                .iter()
                .rev()
                .find(|(index, _)| *index <= visible_index)
                .map(|(index, _)| *index)
                .or_else(|| markers.first().map(|(index, _)| *index))
        };
        let active_pos = selected
            .and_then(|sel| markers.iter().position(|(ix, _)| *ix == sel))
            .map(|p| p + 1)
            .unwrap_or(total);
        let near_top = active_pos <= 1;

        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        enum SlotKind {
            Normal = 0,
            Modified = 1,
            Error = 2,
            Running = 3,
        }

        struct TimelineSlot {
            slot_id: usize,
            target_turn_ix: usize,
            is_active: bool,
            kind: SlotKind,
            is_landmark: bool,
            is_hidden: bool,
            tooltip: String,
        }

        let describe_turn = |pos_0: usize, turn_ix: usize, turn: &ChatTurn| -> (SlotKind, bool, usize, String) {
            let next_reply = thread.turns.get(turn_ix + 1).filter(|t| !t.is_user);
            let reply_running = next_reply.is_some_and(|t| t.status.is_active());
            let reply_error = next_reply.is_some_and(|t| t.status == AgentStatus::Error);
            let mod_count = next_reply.map(|t| t.modified_files.len()).unwrap_or(0);
            let tool_count = next_reply.map(|t| t.tools.len()).unwrap_or(0);
            let kind = if reply_running {
                SlotKind::Running
            } else if reply_error {
                SlotKind::Error
            } else if mod_count > 0 {
                SlotKind::Modified
            } else {
                SlotKind::Normal
            };
            let is_landmark = mod_count > 0 || tool_count >= 3;
            let first_line = turn
                .user_text
                .split("\n\n[Adjuntos:")
                .next()
                .unwrap_or(&turn.user_text)
                .lines()
                .find(|line| !line.trim().is_empty())
                .unwrap_or_default()
                .trim();
            let snippet = if first_line.is_empty() {
                "(adjunto)".to_string()
            } else {
                clip_chars(first_line, 110)
            };
            let mut tags = Vec::new();
            if reply_running {
                tags.push("● En curso".to_string());
            } else if reply_error {
                tags.push("● Error".to_string());
            } else if mod_count > 0 {
                tags.push(format!("● {mod_count} arch."));
            }
            if tool_count > 0 {
                tags.push(format!("{tool_count} pasos"));
            }
            if turn_ix < start_ix {
                tags.push("clic para cargar".to_string());
            }
            let suffix = if tags.is_empty() {
                String::new()
            } else {
                format!(" · {}", tags.join(" · "))
            };
            let tip = format!("#{} de {total}{suffix}\n{snippet}", pos_0 + 1);
            (kind, is_landmark, mod_count, tip)
        };

        // Bounded density engine:
        // <= 22 turns -> 1:1 turns; > 22 turns -> 22 priority-pinned buckets (active/running/code/error preserved).
        // Expanded band is capped at ~240px centered vertically so hover never explodes to full screen.
        const MAX_BUCKETS: usize = 22;
        let is_dense = total > MAX_BUCKETS;
        let slots: Vec<TimelineSlot> = if !is_dense {
            markers
                .iter()
                .enumerate()
                .map(|(pos_0, (turn_ix, turn))| {
                    let (kind, is_landmark, _, tooltip) = describe_turn(pos_0, *turn_ix, turn);
                    TimelineSlot {
                        slot_id: turn.id,
                        target_turn_ix: *turn_ix,
                        is_active: selected == Some(*turn_ix),
                        kind,
                        is_landmark,
                        is_hidden: *turn_ix < start_ix,
                        tooltip,
                    }
                })
                .collect()
        } else {
            let mut out = Vec::with_capacity(MAX_BUCKETS);
            for b in 0..MAX_BUCKETS {
                let lo = b * total / MAX_BUCKETS;
                let hi = ((b + 1) * total / MAX_BUCKETS).max(lo + 1).min(total);
                if lo >= total {
                    break;
                }
                let mut best_pos = lo;
                let mut best_kind = SlotKind::Normal;
                let mut best_landmark = false;
                let mut best_active = false;
                let mut best_tip = String::new();
                let mut any_visible = false;
                for pos in lo..hi {
                    let (t_ix, turn) = markers[pos];
                    if t_ix >= start_ix {
                        any_visible = true;
                    }
                    let is_act = selected == Some(t_ix);
                    let (k, lm, _, tip) = describe_turn(pos, t_ix, turn);
                    let promote = is_act
                        || (!best_active && (k > best_kind || (k == best_kind && lm && !best_landmark)));
                    if pos == lo || promote {
                        best_pos = pos;
                        best_kind = k;
                        best_landmark = lm;
                        best_active = best_active || is_act;
                        best_tip = tip;
                    }
                }
                let (target_turn_ix, _) = markers[best_pos];
                let range_hdr = if hi - lo > 1 {
                    format!("Turnos #{}–#{} ({} mensajes)\n", lo + 1, hi, hi - lo)
                } else {
                    String::new()
                };
                out.push(TimelineSlot {
                    slot_id: b,
                    target_turn_ix,
                    is_active: best_active,
                    kind: best_kind,
                    is_landmark: best_landmark,
                    is_hidden: !any_visible,
                    tooltip: format!("{range_hdr}{best_tip}"),
                });
            }
            out
        };

        let slot_count = slots.len().max(1);
        let hover_slot = if self.timeline_hovered { self.timeline_hover_slot } else { None };
        let thread_salt = {
            use std::hash::{Hash as _, Hasher as _};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            thread.id.hash(&mut h);
            (h.finish() as usize).wrapping_mul(1009)
        };
        let _ = (near_top, is_running, first_marker_ix, active_pos, chevron_hover, spine_col, active_halo, hover_row_bg);

        // Single exact vertical mode: all slots stay permanently visible at fixed uniform pitch
        // (zero idle<->expanded jump), while keeping the smooth Gaussian proximity wave animation.
        let fixed_slot_h: f32 = (240.0 / slot_count as f32).clamp(10.0, 14.0);
        let wave_spring = gpui::spring(420., 26., 1.);
        let blend_rgba = |a: gpui::Rgba, b: gpui::Rgba, t: f32| -> gpui::Rgba {
            let k = t.clamp(0.0, 1.0);
            gpui::Rgba::new(
                a.red + (b.red - a.red) * k,
                a.green + (b.green - a.green) * k,
                a.blue + (b.blue - a.blue) * k,
                a.alpha + (b.alpha - a.alpha) * k,
            )
        };

        let (audio_bands, _audio_energy, audio_active) = if self.game_mode {
            (
                [0.0_f32; orchestrator_runtime::system_audio::BAND_COUNT],
                0.0_f32,
                false,
            )
        } else {
            orchestrator_runtime::system_audio::snapshot()
        };

        let tick_inset = 6.0_f32;
        let max_tick_width = (rail_width - tick_inset * 2.0).max(16.0);
        let capsule_bg = if self.timeline_hovered {
            pal.glass_card_bg()
        } else {
            rgba(0x00000000)
        };
        let capsule_border = if self.timeline_hovered {
            pal.glass_border()
        } else {
            rgba(0x00000000)
        };
        v_flex()
            .id("chat-timeline-rail")
            .absolute()
            .left(px(6.))
            .top(px(54.))
            .bottom(px(bottom_clearance.clamp(148., 260.)))
            .w(px(rail_width))
            .min_h_0()
            .items_start()
            .justify_center()
            .child(
                v_flex()
                    .id("chat-timeline-hover-zone")
                    .w_full()
                    .py_2p5()
                    .rounded(crate::theme::radius::surface())
                    .rounded_smoothing_ios()
                    .bg(capsule_bg)
                    .border_1()
                    .border_color(capsule_border)
                    .items_start()
                    .justify_center()
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        let changed = this.timeline_hovered != *hovered
                            || (!*hovered && this.timeline_hover_slot.is_some());
                        if changed {
                            this.timeline_hovered = *hovered;
                            if !*hovered {
                                this.timeline_hover_slot = None;
                            }
                            cx.notify();
                        }
                    }))
                    .children(slots.into_iter().enumerate().map(|(idx, slot)| {
                        let target_ix = slot.target_turn_ix;
                        let is_act = slot.is_active;
                        let is_slot_running = slot.kind == SlotKind::Running;

                        // Smooth Gaussian Dock proximity wave centered on the hovered tick.
                        let prox: f32 = match hover_slot {
                            Some(h_idx) => {
                                let d = (idx as f32 - h_idx as f32).abs();
                                (-0.5 * (d / 1.55_f32).powi(2)).exp()
                            }
                            None => 0.0,
                        };

                        let base_w: f32 = if is_act {
                            15.0
                        } else if is_slot_running {
                            13.5
                        } else if slot.kind == SlotKind::Modified {
                            10.5
                        } else if slot.kind == SlotKind::Error || slot.is_landmark {
                            9.5
                        } else {
                            7.5
                        };
                        let base_tick_h: f32 = if is_act || is_slot_running { 2.5 } else { 2.0 };
                        let band = if audio_active {
                            orchestrator_runtime::system_audio::sample_band_for_slot(
                                &audio_bands,
                                idx,
                                slot_count,
                            )
                        } else {
                            0.0
                        };
                        let wave_energy = prox.max(band);
                        let target_bar_w = (base_w
                            + prox * 11.5
                            + band * (1.0 - prox * 0.45) * 14.5)
                            .min(max_tick_width);
                        let row_op: f32 = if is_act || is_slot_running {
                            1.0
                        } else if slot.is_hidden && slot.kind == SlotKind::Normal {
                            (0.62 + wave_energy * 0.38).min(1.0)
                        } else {
                            (0.86 + wave_energy * 0.14).min(1.0)
                        };
                        let base_col: gpui::Rgba = if is_slot_running {
                            primary_rgb
                        } else if is_act {
                            active_mono
                        } else {
                            match slot.kind {
                                SlotKind::Running => active_mono,
                                SlotKind::Error => tick_error,
                                SlotKind::Modified => tick_modified,
                                SlotKind::Normal => {
                                    if slot.is_landmark {
                                        tick_landmark
                                    } else {
                                        tick_idle
                                    }
                                }
                            }
                        };
                        let tick_col = blend_rgba(base_col, active_mono, wave_energy * 0.88);
                        let tip = slot.tooltip;
                        let slot_key = thread_salt.wrapping_add(slot.slot_id);

                        let tick_bar = div()
                            .rounded_full()
                            .bg(tick_col)
                            .with_spring(
                                ("chat-timeline-tick", slot_key),
                                gpui::SpringAnimation::new(wave_spring).to(target_bar_w),
                                move |bar, raw_w| {
                                    let w = raw_w.clamp(0.0, max_tick_width);
                                    let bloom = ((w - base_w) / 8.5).clamp(0.0, 1.0);
                                    let h = base_tick_h + bloom * 1.25;
                                    bar.w(px(w)).h(px(h))
                                },
                            );

                        div()
                            .id(("chat-timeline-slot", slot_key))
                            .w_full()
                            .h(px(fixed_slot_h))
                            .opacity(row_op)
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_start()
                            .pl(px(tick_inset))
                            .cursor_pointer()
                            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                if *hovered {
                                    if !this.timeline_hovered || this.timeline_hover_slot != Some(idx) {
                                        this.timeline_hovered = true;
                                        this.timeline_hover_slot = Some(idx);
                                        cx.notify();
                                    }
                                } else if this.timeline_hover_slot == Some(idx) {
                                    this.timeline_hover_slot = None;
                                    cx.notify();
                                }
                            }))
                            .tooltip(move |window, cx| make_wrapped_tooltip(tip.clone(), window, cx))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                                this.timeline_hover_slot = Some(idx);
                                this.jump_to_turn(target_ix, cx);
                            }))
                            .on_mouse_move(cx.listener(move |this, ev: &gpui::MouseMoveEvent, _, cx| {
                                if ev.pressed_button == Some(MouseButton::Left)
                                    && this.timeline_hover_slot != Some(idx)
                                {
                                    this.timeline_hover_slot = Some(idx);
                                    this.jump_to_turn(target_ix, cx);
                                }
                            }))
                            .child(if is_slot_running {
                                div()
                                    .flex()
                                    .items_center()
                                    .child(tick_bar)
                                    .with_animation(
                                        ("chat-timeline-pulse", slot_key),
                                        Animation::new(Duration::from_millis(1500))
                                            .repeat_synced()
                                            .with_max_fps(8.)
                                            .with_easing(gpui::pulsating_between(0.48, 1.0)),
                                        |el, op| el.opacity(op),
                                    )
                                    .into_any_element()
                            } else {
                                tick_bar.into_any_element()
                            })
                    })),
            )
    }

    pub(in crate::app) fn recover_interrupted(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.active_thread_ref() else { return; };
        if thread.is_running() || !thread.turns.last().is_some_and(|t| t.status_reason.as_deref() == Some("Interrumpido al apagarse")) { return; }
        let id = thread.id;
        let kind = thread.last_kind;
        let label = thread.last_model_label.clone();
        let previous_turn = thread.turns.iter().rev().find(|turn| turn.is_user);
        let previous = previous_turn.map(|turn| clip_chars(&turn.user_text, 6000)).unwrap_or_default();
        let attachments = previous_turn.map(|turn| turn.attachments.clone()).unwrap_or_default();
        let model = self.available_models().into_iter().find(|m| m.kind == kind && m.label == label)
            .or_else(|| self.available_models().into_iter().find(|m| m.kind == kind)).unwrap_or_else(|| self.current_model());
        let prompt = format!("Continúa el turno interrumpido. Verifica el estado actual de los archivos antes de actuar y conserva el trabajo ya hecho. Objetivo pendiente:\n{previous}");
        let kind = model.kind;
        self.dispatch_turn_in_thread(Some(id), prompt, model, kind, kind_slot(kind), attachments, self.current_effort(), Some("Recuperando el turno anterior".into()), cx);
    }

}
