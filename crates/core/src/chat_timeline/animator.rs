//! Frame-rate-independent spring animator for Adaptive ("Después") timelines.

use std::f32::consts::TAU;

use super::audio::{blend_audio_sources, synthesize_voice_bands};
use super::legacy::eval_legacy;
use super::model::{
    BAND_COUNT, RenderedBar, SlotKind, TimelineConfig, TimelineFrame, TimelineFrameInput,
    TimelineSlotInput, TimelineStyle, VoiceActivity,
};
use super::spring::{Spring1D, exp_follow, lerp, smoothstep};

#[derive(Debug, Clone, Copy, Default)]
struct SmoothedBar {
    width: f32,
    height: f32,
    opacity: f32,
    band: f32,
    voice_mix: f32,
    primary_mix: f32,
    init: bool,
}

/// Stateful pure-Rust timeline animator reusable by GPUI and the local web lab.
#[derive(Debug, Clone, Default)]
pub struct TimelineAnimator {
    expand: Spring1D,
    audio_wake: Spring1D,
    hover_cursor: Spring1D,
    hover_cursor_init: bool,
    bars_state: Vec<SmoothedBar>,
}

impl TimelineAnimator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Advances physics by `dt_secs` and computes the next `TimelineFrame`.
    pub fn step(
        &mut self,
        slots: &[TimelineSlotInput],
        config: TimelineConfig,
        input: TimelineFrameInput,
        dt_secs: f32,
    ) -> TimelineFrame {
        let count = slots.len();
        let max_tick_width = (config.rail_width - 12.0).max(16.0);
        let full_slot_h = ((config.rail_height - 20.0).min(240.0) / count.max(1) as f32).min(14.0);
        if config.style == TimelineStyle::Legacy {
            return eval_legacy(slots, config, input, full_slot_h, max_tick_width);
        }
        if self.bars_state.len() != count {
            self.bars_state.resize(count, SmoothedBar::default());
        }

        let target_expand = if input.hovered || input.hover_slot.is_some() { 1.0 } else { 0.0 };
        let voice_active = input.voice.is_active();
        let any_audio = voice_active || input.system_active;
        let target_wake = if any_audio { 1.0 } else { 0.0 };
        let target_cursor = input.hover_cursor_slot.or_else(|| input.hover_slot.map(|i| i as f32));
        let mut animating = self.advance_springs(
            config.reduce_motion,
            target_expand,
            target_wake,
            target_cursor,
            dt_secs,
        );

        let expand_raw = self.expand.pos.clamp(0.0, 1.0);
        let expand_eased = smoothstep(expand_raw);
        let wake = smoothstep(self.audio_wake.pos.clamp(0.0, 1.0));
        let open_factor = expand_eased.max(wake * 0.78);
        let compact_scale = config.compact_scale.clamp(0.65, 1.25);

        // Unmistakably compact at rest (~50% vertical stack, micro hair-ticks) -> full ribbon on hover.
        let compact_pitch = (full_slot_h * (0.46 + 0.08 * compact_scale)).max(5.4);
        let slot_pitch = lerp(compact_pitch, full_slot_h, open_factor);
        let voice_bands = voice_bands_for(
            input.voice,
            input.voice_bands_override,
            count,
            input.elapsed_secs,
            config.reduce_motion,
        );
        let running_pulse = if config.reduce_motion {
            1.0
        } else {
            let phase = (input.elapsed_secs / 1.8).fract();
            0.60 + 0.40 * (0.5 - 0.5 * (phase * TAU).cos())
        };
        let playing_slot = match input.voice {
            VoiceActivity::VoiceNotePlaying { slot_idx, .. } if voice_active => Some(slot_idx),
            _ => None,
        };

        let mut bars = Vec::with_capacity(count);
        let (mut width_sum, mut max_w) = (0.0_f32, 0.0_f32);
        let instant = config.reduce_motion;

        for (idx, slot) in slots.iter().enumerate() {
            let is_act = slot.is_active || slot.is_marked;
            let is_running = slot.kind == SlotKind::Running;
            let is_voice_playing = playing_slot == Some(idx);

            // Proximity ramps cleanly with `expand_eased` so hover entry never pops on frame 1.
            let prox = if expand_eased > 0.001 && self.hover_cursor_init {
                let d = (idx as f32 - self.hover_cursor.pos).abs();
                (-0.5 * (d / 1.75_f32).powi(2)).exp() * expand_eased
            } else {
                0.0
            };

            let (raw_band, voice_tint_band) = if instant {
                (if is_voice_playing { 0.45 } else { 0.0 }, if is_voice_playing { 0.9 } else { 0.0 })
            } else {
                blend_audio_sources(&voice_bands, voice_active, &input.system_bands, input.system_active, idx, count)
            };

            let st = &mut self.bars_state[idx];
            let band_rate = if raw_band > st.band { 18.0 } else { 8.5 };
            let (band, band_moving) = exp_follow(st.band, raw_band, band_rate, dt_secs, instant);
            st.band = if band < 0.003 { 0.0 } else { band };
            if band_moving || st.band > 0.003 || any_audio {
                animating = true;
            }

            let voice_idle_breath = if slot.has_voice_note && !instant {
                animating = true;
                0.5 + 0.5 * (input.elapsed_secs * 0.95 + idx as f32 * 0.85).sin()
            } else {
                0.0
            };

            let base_w = lerp(compact_base_width(slot) * compact_scale, expanded_base_width(slot), open_factor);
            let audio_lift = st.band * (1.0 - prox * 0.36) * 16.0 * (0.35 + 0.65 * wake);
            let whisper = if slot.has_voice_note { 0.65 * voice_idle_breath * (1.0 - open_factor * 0.5) } else { 0.0 };
            let target_w = (base_w + prox * 12.5 + audio_lift + whisper).clamp(2.0, max_tick_width + 2.0);

            let compact_h = if is_act || is_running { 1.75 } else if slot.has_voice_note { 1.65 } else { 1.35 };
            let base_h = lerp(compact_h, if is_act || is_running { 2.5 } else { 2.0 }, open_factor);
            let target_h = base_h + ((target_w - base_w) / 9.0).clamp(0.0, 1.0) * 1.25;
            let wave_energy = prox.max(st.band);

            let idle_op = idle_opacity(slot, is_act, is_running);
            let mut target_op = (lerp(idle_op, 0.88, open_factor).max(idle_op) + wave_energy * 0.22).clamp(0.22, 1.0);
            if is_running {
                animating = true;
                target_op = (target_op * running_pulse).clamp(0.22, 1.0);
            }
            let target_voice_mix = compute_voice_mix(
                is_voice_playing, voice_active, slot.has_voice_note, st.band, voice_tint_band, voice_idle_breath, prox,
            );
            let target_primary_mix = (wave_energy * 0.88 * (1.0 - target_voice_mix * 0.45)).clamp(0.0, 1.0);

            // Per-bar exponential smoothing guarantees C1 silky transitions on every mode/hover/click change.
            if !st.init || instant {
                st.width = target_w;
                st.height = target_h;
                st.opacity = target_op;
                st.voice_mix = target_voice_mix;
                st.primary_mix = target_primary_mix;
                st.init = true;
            } else {
                let geom_rate = if target_w > st.width { 16.0 } else { 11.5 };
                let (w, wm) = exp_follow(st.width, target_w, geom_rate, dt_secs, false);
                let (h, hm) = exp_follow(st.height, target_h, 14.0, dt_secs, false);
                let (op, om) = exp_follow(st.opacity, target_op, 12.0, dt_secs, false);
                let (vm, vmm) = exp_follow(st.voice_mix, target_voice_mix, 12.0, dt_secs, false);
                let (pm, pmm) = exp_follow(st.primary_mix, target_primary_mix, 13.0, dt_secs, false);
                st.width = w;
                st.height = h;
                st.opacity = op;
                st.voice_mix = vm;
                st.primary_mix = pm;
                animating |= wm | hm | om | vmm | pmm;
            }

            width_sum += st.width;
            max_w = max_w.max(st.width);
            bars.push(RenderedBar {
                slot_id: slot.slot_id,
                kind: slot.kind,
                width: st.width,
                height: st.height,
                y_offset: (idx as f32 + 0.5) * slot_pitch,
                opacity: st.opacity,
                primary_mix: st.primary_mix,
                voice_mix: st.voice_mix,
                wave_energy,
                is_active: is_act,
                is_marked: slot.is_marked,
                is_landmark: slot.is_landmark,
                has_voice_note: slot.has_voice_note,
                is_voice_playing,
            });
        }

        TimelineFrame {
            style: TimelineStyle::Adaptive,
            expand: expand_eased,
            audio_wake: wake,
            slot_pitch,
            total_height: slot_pitch * count as f32,
            max_tick_width: max_tick_width + 2.0,
            avg_width: width_sum / count.max(1) as f32,
            max_width: max_w,
            animating: !instant && animating,
            bars,
        }
    }

    fn advance_springs(
        &mut self,
        reduce_motion: bool,
        target_expand: f32,
        target_wake: f32,
        target_cursor: Option<f32>,
        dt: f32,
    ) -> bool {
        if reduce_motion {
            self.expand.snap(target_expand);
            self.audio_wake.snap(target_wake);
            if let Some(c) = target_cursor {
                self.hover_cursor.snap(c);
                self.hover_cursor_init = true;
            }
            return false;
        }
        // Unhurried, critically-damped springs (~340ms open, ~420ms fold-down) for velvety glide.
        let (ek, ed) = if target_expand > self.expand.pos { (155.0, 23.5) } else { (95.0, 19.5) };
        let (ak, ad) = if target_wake > self.audio_wake.pos { (160.0, 25.0) } else { (65.0, 16.5) };
        let mut active = self.expand.step(target_expand, dt, ek, ed);
        active |= self.audio_wake.step(target_wake, dt, ak, ad);
        if let Some(c) = target_cursor {
            if !self.hover_cursor_init || self.expand.pos < 0.03 {
                self.hover_cursor.snap(c);
                self.hover_cursor_init = true;
            } else {
                active |= self.hover_cursor.step(c, dt, 210.0, 29.0);
            }
        }
        active
    }
}

fn voice_bands_for(
    v: VoiceActivity,
    override_bands: Option<[f32; BAND_COUNT]>,
    count: usize,
    t: f32,
    reduce_motion: bool,
) -> [f32; BAND_COUNT] {
    if !v.is_active() {
        [0.0; BAND_COUNT]
    } else if reduce_motion {
        [v.energy() * 0.65; BAND_COUNT]
    } else if let Some(bands) = override_bands {
        bands
    } else {
        synthesize_voice_bands(v, count, t)
    }
}

fn idle_opacity(slot: &TimelineSlotInput, is_act: bool, is_running: bool) -> f32 {
    if is_act || is_running { 0.84 } else if slot.has_voice_note { 0.72 }
    else if slot.kind != SlotKind::Normal || slot.is_landmark { 0.50 }
    else if slot.is_hidden { 0.24 } else { 0.34 }
}

fn compute_voice_mix(
    is_voice_playing: bool,
    voice_active: bool,
    has_voice_note: bool,
    band: f32,
    voice_tint_band: f32,
    voice_idle_breath: f32,
    prox: f32,
) -> f32 {
    if is_voice_playing { (0.75 + 0.25 * band).clamp(0.0, 1.0) }
    else if voice_active { (voice_tint_band * 0.92).clamp(0.0, 1.0) }
    else if has_voice_note { (0.45 + 0.25 * voice_idle_breath + prox * 0.25).clamp(0.0, 0.95) }
    else { 0.0 }
}

fn compact_base_width(slot: &TimelineSlotInput) -> f32 {
    if slot.is_marked { 7.5 } else if slot.is_active { 5.8 } else if slot.kind == SlotKind::Running { 5.0 }
    else if slot.has_voice_note { 4.4 } else if slot.kind == SlotKind::Modified { 3.5 }
    else if slot.kind == SlotKind::Error || slot.is_landmark { 3.0 } else { 2.2 }
}

fn expanded_base_width(slot: &TimelineSlotInput) -> f32 {
    if slot.is_marked { 20.0 } else if slot.is_active { 14.5 } else if slot.kind == SlotKind::Running { 13.0 }
    else if slot.has_voice_note { 11.2 } else if slot.kind == SlotKind::Modified { 10.2 }
    else if slot.kind == SlotKind::Error || slot.is_landmark { 9.2 } else { 7.2 }
}
