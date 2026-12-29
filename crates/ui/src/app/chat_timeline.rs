//! Línea de tiempo lateral adaptativa del chat y recuperación de turnos interrumpidos.

use crate::readability::ui_px;
use orchestrator_core::chat_timeline::{
    MAX_BUCKETS, SlotKind, TimelineSlotInput, VoiceActivity, is_audio_attachment_name,
    slot_for_exchange,
};
use orchestrator_runtime::live_voice::LiveVoiceState;

use super::*;

mod bars;
mod menu;

pub(super) const MIN_CHAT_WIDTH: f32 = 520.;

// Keyboard previews describe one exchange, even when the pointer groups
// multiple exchanges into one of the 22 visual slots.
fn keyboard_position(key: &str, rail_focused: bool, current: usize, total: usize) -> Option<usize> {
    let last = total.checked_sub(1)?;
    let current = current.min(last);
    match key {
        "enter" | "return" | "space" if rail_focused => Some(current),
        "up" => Some(current.saturating_sub(1)),
        "down" => Some((current + 1).min(last)),
        "home" => Some(0),
        "end" => Some(last),
        _ => None,
    }
}

#[cfg(test)]
#[test]
fn keyboard_previews_reach_every_exchange_even_in_dense_chats() {
    for total in [1, 22, 23, 65, 201] {
        let count = total.min(22);
        for pos in 0..total {
            let slot = slot_for_exchange(pos, total, count);
            assert!((slot * total / count..(slot + 1) * total / count).contains(&pos));
            assert_eq!(keyboard_position("up", false, pos, total), Some(pos.saturating_sub(1)));
            assert_eq!(keyboard_position("down", true, pos, total), Some((pos + 1).min(total - 1)));
        }
    }
    for key in ["enter", "return", "space"] {
        assert_eq!(keyboard_position(key, true, 3, 9), Some(3));
        assert_eq!(keyboard_position(key, false, 3, 9), None);
    }
    assert_eq!(keyboard_position("down", true, 0, 0), None);
    assert_eq!(keyboard_position("tab", true, 3, 9), None);
}

impl AgentCockpitApp {
    fn timeline_voice_activity(&self) -> VoiceActivity {
        if self.voice_recorder.is_some() {
            return VoiceActivity::UserSpeaking { level: 0.88 };
        }
        if !self.live_voice.is_active() {
            return VoiceActivity::Idle;
        }
        match self.live_voice.state {
            LiveVoiceState::Speaking => VoiceActivity::AssistantSpeaking { level: 0.90 },
            LiveVoiceState::Listening if self.live_voice.mic_active => {
                VoiceActivity::UserSpeaking { level: 0.72 }
            }
            LiveVoiceState::ExecutingTool => VoiceActivity::AssistantSpeaking { level: 0.55 },
            _ => VoiceActivity::Idle,
        }
    }

    pub(in crate::app) fn render_chat_timeline(
        &self,
        thread: &ChatThread,
        rail_width: f32,
        viewport_height: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let primary_rgb = pal.primary;
        let voice_col = if pal.monochrome { pal.primary } else { pal.ok };

        let near_bottom = self.chat_list_state.is_following_tail()
            || self.chat_list_state.is_scrolled_to_end().unwrap_or(false)
            || (self.chat_list_state.max_offset_for_scrollbar().y
                + self.chat_list_state.scroll_px_offset_for_scrollbar().y
                <= ui_px(16.));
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

        struct TimelineSlot {
            slot_id: usize,
            target_turn_ix: usize,
            is_active: bool,
            kind: SlotKind,
            is_landmark: bool,
            is_hidden: bool,
            has_voice_note: bool,
            range_lo: usize,
            range_hi: usize,
            mod_count: usize,
            tool_count: usize,
        }

        let classify_turn = |turn_ix: usize| -> (SlotKind, bool, usize, usize, bool) {
            let user_turn = thread.turns.get(turn_ix);
            let next_reply = thread.turns.get(turn_ix + 1).filter(|t| !t.is_user);
            let reply_running = next_reply.is_some_and(|t| t.status.is_active());
            let reply_error = next_reply.is_some_and(|t| t.status == AgentStatus::Error);
            let mod_count = next_reply.map(|t| t.modified_files.len()).unwrap_or(0);
            let tool_count = next_reply.map(|t| t.tools.len()).unwrap_or(0);
            let has_voice_note = user_turn
                .into_iter()
                .chain(next_reply)
                .any(|t| t.attachments.iter().any(|a| is_audio_attachment_name(&a.name)));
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
            (kind, is_landmark, mod_count, tool_count, has_voice_note)
        };

        // Bounded density engine:
        // <= 22 turns -> 1:1 turns; > 22 turns -> 22 priority-pinned buckets (active/running/code/error preserved).
        let is_dense = total > MAX_BUCKETS;
        let slots: Vec<TimelineSlot> = if !is_dense {
            markers
                .iter()
                .enumerate()
                .map(|(pos_0, (turn_ix, turn))| {
                    let (kind, is_landmark, mod_count, tool_count, has_voice_note) =
                        classify_turn(*turn_ix);
                    TimelineSlot {
                        slot_id: turn.id,
                        target_turn_ix: *turn_ix,
                        is_active: selected == Some(*turn_ix),
                        kind,
                        is_landmark,
                        is_hidden: *turn_ix < start_ix,
                        has_voice_note,
                        range_lo: pos_0,
                        range_hi: pos_0 + 1,
                        mod_count,
                        tool_count,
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
                let mut best_mod = 0usize;
                let mut best_tools = 0usize;
                let mut any_visible = false;
                let mut any_voice = false;
                for pos in lo..hi {
                    let (t_ix, _) = markers[pos];
                    if t_ix >= start_ix {
                        any_visible = true;
                    }
                    let is_act = selected == Some(t_ix);
                    let (k, lm, mc, tc, vn) = classify_turn(t_ix);
                    any_voice |= vn;
                    let promote = is_act
                        || (!best_active && (k > best_kind || (k == best_kind && lm && !best_landmark)));
                    if pos == lo || promote {
                        best_pos = pos;
                        best_kind = k;
                        best_landmark = lm;
                        best_active = best_active || is_act;
                        best_mod = mc;
                        best_tools = tc;
                    }
                }
                let (target_turn_ix, _) = markers[best_pos];
                out.push(TimelineSlot {
                    slot_id: b,
                    target_turn_ix,
                    is_active: best_active,
                    kind: best_kind,
                    is_landmark: best_landmark,
                    is_hidden: !any_visible,
                    has_voice_note: any_voice,
                    range_lo: lo,
                    range_hi: hi,
                    mod_count: best_mod,
                    tool_count: best_tools,
                });
            }
            out
        };

        let selection = self.timeline_selection.ids_for(thread.id);
        let slot_count = slots.len().max(1);
        let keyboard_pos = self.timeline_keyboard_turn
            .and_then(|id| markers.iter().position(|(_, turn)| turn.id == id));
        let hover_slot = keyboard_pos
            .map(|pos| slot_for_exchange(pos, total, slot_count))
            .or_else(|| self.timeline_hover_slot.filter(|idx| *idx < slots.len()));
        let current_ix = hover_slot.map(|idx| slots[idx].target_turn_ix).or(selected);
        let current_pos = keyboard_pos.or_else(|| {
            markers.iter().position(|(index, _)| Some(*index) == current_ix)
        }).unwrap_or(0);
        let thread_id = thread.id;
        let thread_salt = {
            use std::hash::{Hash as _, Hasher as _};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            thread.id.hash(&mut h);
            (h.finish() as usize).wrapping_mul(1009)
        };

        // The sidebar spans the entire window. The header and composer are
        // overlays, so keep both safe insets equal even as the draft grows.
        let rail_height = (viewport_height - 112.).max(160.);
        let fixed_slot_h = ((rail_height - 20.).min(240.) / slot_count as f32).min(14.);
        let full_stack_height = fixed_slot_h * slots.len() as f32;

        let slot_inputs: Vec<TimelineSlotInput> = slots
            .iter()
            .map(|slot| {
                let is_marked = selection.is_some_and(|ids| {
                    markers[slot.range_lo..slot.range_hi]
                        .iter()
                        .any(|(_, turn)| ids.contains(&turn.id))
                });
                TimelineSlotInput {
                    slot_id: slot.slot_id,
                    is_active: slot.is_active,
                    is_marked,
                    kind: slot.kind,
                    is_landmark: slot.is_landmark,
                    is_hidden: slot.is_hidden,
                    has_voice_note: slot.has_voice_note,
                }
            })
            .collect();

        let panels_sliding = self.sidebar_anim_at.is_some() || self.right_panel_anim_at.is_some();
        let system_audio_active = if self.game_mode || panels_sliding || cx.reduce_motion() || !self.window_active {
            false
        } else {
            orchestrator_runtime::system_audio::snapshot().2
        };
        let bars_layer: gpui::AnyElement = bars::TimelineAdaptiveBarsElement {
            id: gpui::ElementId::Name("chat-timeline-adaptive-bars".into()),
            spec: bars::AdaptiveBarsSpec {
                thread_salt,
                slots: slot_inputs,
                hovered: self.timeline_hovered || self.timeline_menu_hovered || hover_slot.is_some(),
                hover_slot,
                voice: self.timeline_voice_activity(),
                system_audio_active,
                rail_width,
                rail_height,
                full_stack_height,
                game_mode: self.game_mode,
                panels_sliding,
                is_dark,
                fg: pal.fg,
                primary: primary_rgb,
                voice_col,
                err: pal.err,
            },
        }
        .into_any_element();
        let menu = hover_slot.map(|idx| {
            let slot = &slots[idx];
            let mid = rail_height * 0.5 + (idx as f32 + 0.5 - slot_count as f32 * 0.5) * fixed_slot_h;
            let (positions, kind, mods, tools) = if let Some(pos) = keyboard_pos {
                let (kind, _, mods, tools, _) = classify_turn(markers[pos].0);
                (pos..pos + 1, kind, mods, tools)
            } else {
                (slot.range_lo..slot.range_hi, slot.kind, slot.mod_count, slot.tool_count)
            };
            let mut tags = Vec::new();
            if kind == SlotKind::Running {
                tags.push(crate::i18n::t("Running", "En curso").to_string());
            } else if kind == SlotKind::Error {
                tags.push("Error".to_owned());
            } else if mods > 0 {
                tags.push(format!("{} {}", mods, crate::i18n::t("files", "arch.")));
            }
            if tools > 0 {
                tags.push(format!("{} {}", tools, crate::i18n::t("steps", "pasos")));
            }
            self.timeline_menu(thread, &markers, menu::PreviewRange {
                positions,
                anchor: mid,
                left: rail_width,
                max_height: rail_height,
                status: tags.join(" · "),
            }, cx)
        });

        v_flex()
            .id("chat-timeline-rail")
            .track_focus(&self.timeline_focus)
            .role(gpui::Role::Group)
            .aria_label(crate::i18n::t("Conversation timeline", "Línea de tiempo de la conversación"))
            .aria_expanded(hover_slot.is_some())
            .aria_description(crate::i18n::t(
                "Enter shows options. Use Up and Down to browse exchanges, Tab for actions and Escape to close.",
                "Enter muestra las opciones. Usa las flechas arriba y abajo para recorrer intercambios, Tab para las acciones y Escape para cerrar.",
            ))
            .focus_visible(move |style| {
                style.shadow(vec![gpui::BoxShadow::new(
                    px(0.), px(0.), gpui::rgb_to_hsla(primary_rgb),
                ).spread_radius(px(2.))])
            })
            .capture_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.modifiers.modified() || this.active_modal.is_some()
                    || this.active_thread != Some(thread_id)
                {
                    return;
                }
                if key.key == "escape" && this.timeline_hover_slot.is_some() {
                    this.reset_timeline_hover();
                } else if let Some(pos) = keyboard_position(
                    &key.key, this.timeline_focus.is_focused(window), current_pos, total,
                ) {
                    let Some(turn_id) = this.active_thread_ref()
                        .and_then(|thread| thread.turns.iter().filter(|t| t.is_user).nth(pos))
                        .map(|turn| turn.id)
                    else {
                        return;
                    };
                    this.timeline_close_task = None;
                    this.timeline_keyboard_turn = Some(turn_id);
                    this.timeline_hover_slot = Some(slot_for_exchange(pos, total, slot_count));
                } else {
                    return;
                }
                window.focus(&this.timeline_focus, cx);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }))
            .absolute()
            .left(ui_px(8.))
            .top(ui_px(56.))
            .bottom(ui_px(56.))
            .w(ui_px(rail_width))
            .min_h_0()
            .items_start()
            .justify_center()
            .child(
                div()
                    .id("chat-timeline-hover-zone")
                    .relative()
                    .w_full()
                    .py_2p5()
                    .on_hover(cx.listener(|this, inside: &bool, window, cx| {
                        this.timeline_pointer(false, *inside, window, cx);
                    }))
                    // Visual bars layer (inline during panel slide / idle so it tracks sidebar spring 1:1).
                    .child(bars_layer)
                    // The menu is a sibling of the jump and scrub targets.
                    .child(
                        v_flex()
                            .absolute()
                            .inset_0()
                            .py_2p5()
                            .items_start()
                            .justify_center()
                            .children(slots.into_iter().enumerate().map(|(idx, slot)| {
                                let target_ix = slot.target_turn_ix;
                                let slot_key = thread_salt.wrapping_add(slot.slot_id);
                                div()
                                    .id(("chat-timeline-slot", slot_key))
                                    .w_full()
                                    .h(ui_px(fixed_slot_h))
                                    .cursor_pointer()
                                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                        if *hovered {
                                            if !this.timeline_hovered
                                                || this.timeline_keyboard_turn.is_some()
                                                || this.timeline_hover_slot != Some(idx)
                                            {
                                                this.timeline_keyboard_turn = None;
                                                this.timeline_hovered = true;
                                                this.timeline_hover_slot = Some(idx);
                                                cx.notify();
                                            }
                                        }
                                    }))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            crate::chat_clipboard::suppress_text_selection(cx);
                                            this.timeline_keyboard_turn = None;
                                            this.timeline_hover_slot = Some(idx);
                                            this.jump_to_turn(target_ix, cx);
                                        }),
                                    )
                                    .on_mouse_move(cx.listener(
                                        move |this, ev: &gpui::MouseMoveEvent, _, cx| {
                                            if ev.pressed_button == Some(MouseButton::Left)
                                                && this.timeline_hover_slot != Some(idx)
                                            {
                                                this.timeline_keyboard_turn = None;
                                                this.timeline_hover_slot = Some(idx);
                                                this.jump_to_turn(target_ix, cx);
                                            }
                                        },
                                    ))
                            })),
                    ),
            )
            .children(menu)
            // A selection survives leaving a preview and moving across buckets.
            .when_some(selection.filter(|_| hover_slot.is_none()), |rail, ids| {
                rail.child(
                    div()
                        .id("timeline-selection-bar")
                        .absolute()
                        .top_0()
                        .left(ui_px(rail_width))
                        .w(ui_px(310.))
                        .occlude()
                        .px_2()
                        .rounded(crate::theme::radius::surface())
                        .bg(pal.popover)
                        .border_1()
                        .border_color(pal.hairline)
                        .shadow(floating_card_shadow(is_dark, false))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(self.timeline_selection_actions(thread.id, ids, thread.history_busy(), cx)),
                )
            })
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
