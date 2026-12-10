//! Línea de tiempo lateral del chat y recuperación de turnos interrumpidos.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;

#[derive(Clone, Copy, PartialEq)]
struct TimelineBarSpec {
    slot_key: usize,
    base_w: f32,
    base_tick_h: f32,
    prox: f32,
    base_col: gpui::Rgba,
    active_mono: gpui::Rgba,
    row_op_idle: f32,
    is_hidden: bool,
    is_normal: bool,
    is_running: bool,
}

#[derive(Clone, PartialEq)]
struct TimelineBarsSpec {
    bars: Vec<TimelineBarSpec>,
    fixed_slot_h: f32,
    tick_inset: f32,
    max_tick_width: f32,
    game_mode: bool,
}

struct TimelineAudioBarsView {
    spec: Rc<RefCell<TimelineBarsSpec>>,
}

impl TimelineAudioBarsView {
    fn new(spec: Rc<RefCell<TimelineBarsSpec>>, _cx: &mut Context<Self>) -> Self {
        Self { spec }
    }
}

impl Render for TimelineAudioBarsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let spec = self.spec.borrow();
        let slot_count = spec.bars.len().max(1);
        let window_active = window.is_window_active()
            && !cx.reduce_motion()
            && !crate::tray::is_hidden_in_tray();
        let (audio_bands, _audio_energy, audio_active) =
            if !window_active || spec.game_mode {
                (
                    [0.0_f32; orchestrator_runtime::system_audio::BAND_COUNT],
                    0.0_f32,
                    false,
                )
            } else {
                orchestrator_runtime::system_audio::snapshot()
            };
        let fixed_slot_h = spec.fixed_slot_h;
        let tick_inset = spec.tick_inset;
        let max_tick_width = spec.max_tick_width;
        let blend_rgba = |a: gpui::Rgba, b: gpui::Rgba, t: f32| -> gpui::Rgba {
            let k = t.clamp(0.0, 1.0);
            gpui::Rgba::new(
                a.red + (b.red - a.red) * k,
                a.green + (b.green - a.green) * k,
                a.blue + (b.blue - a.blue) * k,
                a.alpha + (b.alpha - a.alpha) * k,
            )
        };

        v_flex()
            .w_full()
            .items_start()
            .justify_center()
            .children(spec.bars.iter().enumerate().map(|(idx, bar)| {
                let band = if audio_active {
                    orchestrator_runtime::system_audio::sample_band_for_slot(
                        &audio_bands,
                        idx,
                        slot_count,
                    )
                } else {
                    0.0
                };
                let wave_energy = bar.prox.max(band);
                let w = (bar.base_w
                    + bar.prox * 11.5
                    + band * (1.0 - bar.prox * 0.45) * 14.5)
                    .clamp(0.0, max_tick_width);
                let bloom = ((w - bar.base_w) / 8.5).clamp(0.0, 1.0);
                let h = bar.base_tick_h + bloom * 1.25;
                let row_op = if bar.is_running || bar.row_op_idle >= 0.999 {
                    1.0
                } else if bar.is_hidden && bar.is_normal {
                    (0.62 + wave_energy * 0.38).min(1.0)
                } else {
                    (0.86 + wave_energy * 0.14).min(1.0)
                };
                let tick_col = blend_rgba(bar.base_col, bar.active_mono, wave_energy * 0.88);
                let bar_div = div()
                    .w(px(w))
                    .h(px(h))
                    .rounded_full()
                    .bg(tick_col);

                div()
                    .w_full()
                    .h(px(fixed_slot_h))
                    .opacity(row_op)
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_start()
                    .pl(px(tick_inset))
                    .child(if bar.is_running && window_active {
                        div()
                            .flex()
                            .items_center()
                            .child(bar_div)
                            .with_animation(
                                ("chat-timeline-pulse", bar.slot_key),
                                Animation::new(Duration::from_millis(1600))
                                    .repeat_synced()
                                    .with_max_fps(3.)
                                    .with_easing(gpui::pulsating_between(0.48, 1.0)),
                                |el, op| el.opacity(op),
                            )
                            .into_any_element()
                    } else {
                        bar_div.into_any_element()
                    })
            }))
    }
}

struct TimelineAudioBarsSlot {
    entity: Entity<TimelineAudioBarsView>,
    spec: Rc<RefCell<TimelineBarsSpec>>,
}

struct TimelineAudioBarsElement {
    id: gpui::ElementId,
    spec: TimelineBarsSpec,
}

impl gpui::IntoElement for TimelineAudioBarsElement {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl gpui::Element for TimelineAudioBarsElement {
    type RequestLayoutState = gpui::AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, Self::RequestLayoutState) {
        let next_spec = self.spec.clone();
        window.with_element_state::<TimelineAudioBarsSlot, _>(
            global_id.unwrap(),
            |existing, window| {
                let slot = match existing {
                    Some(slot) => {
                        let changed = {
                            let mut guard = slot.spec.borrow_mut();
                            if *guard != next_spec {
                                *guard = next_spec;
                                true
                            } else {
                                false
                            }
                        };
                        if changed {
                            let ent = slot.entity.clone();
                            cx.defer(move |cx| {
                                ent.update(cx, |_, cx| cx.notify());
                            });
                        }
                        slot
                    }
                    None => {
                        let shared = Rc::new(RefCell::new(next_spec));
                        let shared_for_view = shared.clone();
                        let entity = cx.new(|cx| TimelineAudioBarsView::new(shared_for_view, cx));
                        TimelineAudioBarsSlot {
                            entity,
                            spec: shared,
                        }
                    }
                };
                let mut child = slot.entity.clone().into_any_element();
                let layout_id = child.request_layout(window, cx);
                ((layout_id, child), slot)
            },
        )
    }

    fn prepaint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        child: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&gpui::GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: gpui::Bounds<gpui::Pixels>,
        child: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut gpui::App,
    ) {
        child.paint(window, cx);
    }
}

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
        let tick_idle = with_alpha(pal.fg, if is_dark { 0.22 } else { 0.20 });
        let tick_landmark = with_alpha(pal.fg, if is_dark { 0.42 } else { 0.36 });
        let tick_modified = with_alpha(pal.fg, if is_dark { 0.56 } else { 0.48 });
        let tick_error = with_alpha(pal.err, if is_dark { 0.80 } else { 0.78 });
        let active_mono = primary_rgb;

        let near_bottom = self.chat_list_state.is_following_tail()
            || self.chat_list_state.is_scrolled_to_end().unwrap_or(false)
            || (self.chat_list_state.max_offset_for_scrollbar().y
                + self.chat_list_state.scroll_px_offset_for_scrollbar().y
                <= px(16.));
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
            pos_0: usize,
            range_lo: usize,
            range_hi: usize,
            mod_count: usize,
            tool_count: usize,
        }

        let classify_turn = |turn_ix: usize| -> (SlotKind, bool, usize, usize) {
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
            (kind, is_landmark, mod_count, tool_count)
        };

        // Bounded density engine:
        // <= 22 turns -> 1:1 turns; > 22 turns -> 22 priority-pinned buckets (active/running/code/error preserved).
        const MAX_BUCKETS: usize = 22;
        let is_dense = total > MAX_BUCKETS;
        let slots: Vec<TimelineSlot> = if !is_dense {
            markers
                .iter()
                .enumerate()
                .map(|(pos_0, (turn_ix, turn))| {
                    let (kind, is_landmark, mod_count, tool_count) = classify_turn(*turn_ix);
                    TimelineSlot {
                        slot_id: turn.id,
                        target_turn_ix: *turn_ix,
                        is_active: selected == Some(*turn_ix),
                        kind,
                        is_landmark,
                        is_hidden: *turn_ix < start_ix,
                        pos_0,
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
                for pos in lo..hi {
                    let (t_ix, _) = markers[pos];
                    if t_ix >= start_ix {
                        any_visible = true;
                    }
                    let is_act = selected == Some(t_ix);
                    let (k, lm, mc, tc) = classify_turn(t_ix);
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
                    pos_0: best_pos,
                    range_lo: lo,
                    range_hi: hi,
                    mod_count: best_mod,
                    tool_count: best_tools,
                });
            }
            out
        };

        let slot_count = slots.len().max(1);
        let hover_slot = if self.timeline_hovered { self.timeline_hover_slot } else { None };
        let thread_id = thread.id;
        let thread_salt = {
            use std::hash::{Hash as _, Hasher as _};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            thread.id.hash(&mut h);
            (h.finish() as usize).wrapping_mul(1009)
        };

        let fixed_slot_h: f32 = (240.0 / slot_count as f32).clamp(10.0, 14.0);
        let tick_inset = 6.0_f32;
        let max_tick_width = (rail_width - tick_inset * 2.0).max(16.0);

        let mut bar_specs = Vec::with_capacity(slots.len());
        for (idx, slot) in slots.iter().enumerate() {
            let is_act = slot.is_active;
            let is_slot_running = slot.kind == SlotKind::Running;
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
            let slot_key = thread_salt.wrapping_add(slot.slot_id);
            bar_specs.push(TimelineBarSpec {
                slot_key,
                base_w,
                base_tick_h,
                prox,
                base_col,
                active_mono,
                row_op_idle: if is_act || is_slot_running { 1.0 } else { 0.86 },
                is_hidden: slot.is_hidden,
                is_normal: slot.kind == SlotKind::Normal,
                is_running: is_slot_running,
            });
        }

        let panels_sliding = self
            .sidebar_anim_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(640))
            || self
                .right_panel_anim_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(640));
        let (_, _, audio_active_now) = if self.game_mode || panels_sliding {
            (
                [0.0_f32; orchestrator_runtime::system_audio::BAND_COUNT],
                0.0_f32,
                false,
            )
        } else {
            orchestrator_runtime::system_audio::snapshot()
        };
        let bars_layer: gpui::AnyElement = if audio_active_now && !panels_sliding {
            TimelineAudioBarsElement {
                id: gpui::ElementId::Name("chat-timeline-audio-bars".into()),
                spec: TimelineBarsSpec {
                    bars: bar_specs,
                    fixed_slot_h,
                    tick_inset,
                    max_tick_width,
                    game_mode: self.game_mode,
                },
            }
            .into_any_element()
        } else {
            let blend_rgba = |a: gpui::Rgba, b: gpui::Rgba, t: f32| -> gpui::Rgba {
                let k = t.clamp(0.0, 1.0);
                gpui::Rgba::new(
                    a.red + (b.red - a.red) * k,
                    a.green + (b.green - a.green) * k,
                    a.blue + (b.blue - a.blue) * k,
                    a.alpha + (b.alpha - a.alpha) * k,
                )
            };
            v_flex()
                .w_full()
                .items_start()
                .justify_center()
                .children(bar_specs.into_iter().map(|bar| {
                    let wave_energy = bar.prox;
                    let w = (bar.base_w + bar.prox * 11.5).clamp(0.0, max_tick_width);
                    let bloom = ((w - bar.base_w) / 8.5).clamp(0.0, 1.0);
                    let h = bar.base_tick_h + bloom * 1.25;
                    let row_op = if bar.is_running || bar.row_op_idle >= 0.999 {
                        1.0
                    } else if bar.is_hidden && bar.is_normal {
                        (0.62 + wave_energy * 0.38).min(1.0)
                    } else {
                        (0.86 + wave_energy * 0.14).min(1.0)
                    };
                    let tick_col = blend_rgba(bar.base_col, bar.active_mono, wave_energy * 0.88);
                    div()
                        .w_full()
                        .h(px(fixed_slot_h))
                        .opacity(row_op)
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_start()
                        .pl(px(tick_inset))
                        .child(div().w(px(w)).h(px(h)).rounded_full().bg(tick_col))
                }))
                .into_any_element()
        };
        let app_weak = cx.weak_entity();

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
                div()
                    .id("chat-timeline-hover-zone")
                    .relative()
                    .w_full()
                    .py_2p5()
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
                    // Visual bars layer (inline during panel slide / idle so it tracks sidebar spring 1:1).
                    .child(bars_layer)
                    // Transparent interactive hit-target stack with lazy tooltip formatting.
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
                                let weak_tip = app_weak.clone();
                                let kind = slot.kind;
                                let pos_0 = slot.pos_0;
                                let range_lo = slot.range_lo;
                                let range_hi = slot.range_hi;
                                let mod_count = slot.mod_count;
                                let tool_count = slot.tool_count;
                                let is_hidden = slot.is_hidden;

                                div()
                                    .id(("chat-timeline-slot", slot_key))
                                    .w_full()
                                    .h(px(fixed_slot_h))
                                    .cursor_pointer()
                                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                                        if *hovered {
                                            if !this.timeline_hovered
                                                || this.timeline_hover_slot != Some(idx)
                                            {
                                                this.timeline_hovered = true;
                                                this.timeline_hover_slot = Some(idx);
                                                cx.notify();
                                            }
                                        } else if this.timeline_hover_slot == Some(idx) {
                                            this.timeline_hover_slot = None;
                                            cx.notify();
                                        }
                                    }))
                                    .tooltip(move |window, cx| {
                                        let snippet = weak_tip
                                            .read_with(cx, |this, _| {
                                                this.threads
                                                    .iter()
                                                    .find(|t| t.id == thread_id)
                                                    .and_then(|t| t.turns.get(target_ix))
                                                    .map(|turn| {
                                                        let first = turn
                                                            .user_text
                                                            .split("\n\n[Adjuntos:")
                                                            .next()
                                                            .unwrap_or(&turn.user_text)
                                                            .lines()
                                                            .find(|line| !line.trim().is_empty())
                                                            .unwrap_or_default()
                                                            .trim();
                                                        if first.is_empty() {
                                                            "(adjunto)".to_string()
                                                        } else {
                                                            clip_chars(first, 110)
                                                        }
                                                    })
                                                    .unwrap_or_default()
                                            })
                                            .unwrap_or_default();
                                        let mut tags = Vec::new();
                                        if kind == SlotKind::Running {
                                            tags.push("● En curso".to_string());
                                        } else if kind == SlotKind::Error {
                                            tags.push("● Error".to_string());
                                        } else if mod_count > 0 {
                                            tags.push(format!("● {mod_count} arch."));
                                        }
                                        if tool_count > 0 {
                                            tags.push(format!("{tool_count} pasos"));
                                        }
                                        if is_hidden {
                                            tags.push("clic para cargar".to_string());
                                        }
                                        let suffix = if tags.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" · {}", tags.join(" · "))
                                        };
                                        let range_hdr = if range_hi.saturating_sub(range_lo) > 1 {
                                            format!(
                                                "Turnos #{}–#{} ({} mensajes)\n",
                                                range_lo + 1,
                                                range_hi,
                                                range_hi - range_lo
                                            )
                                        } else {
                                            String::new()
                                        };
                                        let tip = format!(
                                            "{range_hdr}#{} de {total}{suffix}\n{snippet}",
                                            pos_0 + 1
                                        );
                                        make_wrapped_tooltip(tip, window, cx)
                                    })
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.timeline_hover_slot = Some(idx);
                                            this.jump_to_turn(target_ix, cx);
                                        }),
                                    )
                                    .on_mouse_move(cx.listener(
                                        move |this, ev: &gpui::MouseMoveEvent, _, cx| {
                                            if ev.pressed_button == Some(MouseButton::Left)
                                                && this.timeline_hover_slot != Some(idx)
                                            {
                                                this.timeline_hover_slot = Some(idx);
                                                this.jump_to_turn(target_ix, cx);
                                            }
                                        },
                                    ))
                            })),
                    ),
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
