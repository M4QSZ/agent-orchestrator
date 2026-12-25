//! Línea de tiempo lateral del chat y recuperación de turnos interrumpidos.

use crate::readability::ui_px;
use std::cell::RefCell;
use std::rc::Rc;

use super::*;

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

// Inverse of the integer division used by the visual buckets below.
fn slot_for_exchange(position: usize, total: usize, count: usize) -> usize {
    ((position + 1) * count).div_ceil(total) - 1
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
    max_tick_width: f32,
    game_mode: bool,
}

struct TimelineAudioBarsView {
    spec: Rc<RefCell<TimelineBarsSpec>>,
    pulse_task: Option<Task<()>>,
}

impl TimelineAudioBarsView {
    fn new(spec: Rc<RefCell<TimelineBarsSpec>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_activation(window, |_, _, cx| cx.notify())
            .detach();
        Self {
            spec,
            pulse_task: None,
        }
    }
}

impl Render for TimelineAudioBarsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let spec = self.spec.borrow();
        let slot_count = spec.bars.len().max(1);
        let window_active = window.is_window_active()
            && !cx.reduce_motion()
            && !crate::tray::is_hidden_in_tray();
        let any_running = window_active && spec.bars.iter().any(|b| b.is_running);
        let pulse_op = if any_running {
            if self.pulse_task.is_none() {
                let delay_ms = crate::usage_ring::shared_tick_delay_ms();
                self.pulse_task = Some(cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(delay_ms))
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        this.pulse_task = None;
                        cx.notify();
                    });
                }));
            }
            let phase = ((crate::usage_ring::shared_anim_elapsed_secs() as f32) / 1.6).fract();
            let wave = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
            0.48 + (1.0 - 0.48) * wave
        } else {
            self.pulse_task = None;
            1.0
        };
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
                    .w(ui_px(w))
                    .h(ui_px(h))
                    .rounded_full()
                    .bg(tick_col);

                div()
                    .w_full()
                    .h(ui_px(fixed_slot_h))
                    .opacity(row_op)
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if bar.is_running && window_active {
                        div()
                            .flex()
                            .items_center()
                            .opacity(pulse_op)
                            .child(bar_div)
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
                        let entity = cx.new(|cx| TimelineAudioBarsView::new(shared_for_view, window, cx));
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
        viewport_height: f32,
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
        let tick_inset = 6.0_f32;
        let max_tick_width = (rail_width - tick_inset * 2.0).max(16.0);

        let mut bar_specs = Vec::with_capacity(slots.len());
        for (idx, slot) in slots.iter().enumerate() {
            let marked = selection.is_some_and(|ids| {
                markers[slot.range_lo..slot.range_hi].iter().any(|(_, turn)| ids.contains(&turn.id))
            });
            let is_act = slot.is_active || marked;
            let is_slot_running = slot.kind == SlotKind::Running;
            let prox: f32 = match hover_slot {
                Some(h_idx) => {
                    let d = (idx as f32 - h_idx as f32).abs();
                    (-0.5 * (d / 1.55_f32).powi(2)).exp()
                }
                None => 0.0,
            };
            let base_w: f32 = if marked {
                21.0
            } else if is_act {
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

        let panels_sliding = self.sidebar_anim_at.is_some() || self.right_panel_anim_at.is_some();
        let (_, _, audio_active_now) = if self.game_mode || panels_sliding || cx.reduce_motion() || !self.window_active {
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
                        .h(ui_px(fixed_slot_h))
                        .opacity(row_op)
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().w(ui_px(w)).h(ui_px(h)).rounded_full().bg(tick_col))
                }))
                .into_any_element()
        };
        let menu = hover_slot.map(|idx| {
            let slot = &slots[idx];
            let mid = rail_height * 0.5 + (idx as f32 + 0.5 - slot_count as f32 * 0.5) * fixed_slot_h;
            let (positions, kind, mods, tools) = if let Some(pos) = keyboard_pos {
                let (kind, _, mods, tools) = classify_turn(markers[pos].0);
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
