//! Frame-rate-independent spring animator for Codex-slim Adaptive ("Después") timelines.

use std::f32::consts::TAU;

use super::audio::{blend_audio_sources, synthesize_voice_bands};
use super::legacy::eval_legacy;
use super::model::{
    BAND_COUNT, RenderedBar, SlotKind, TimelineConfig, TimelineFrame, TimelineFrameInput,
    TimelineSlotInput, TimelineStyle, VoiceActivity, slot_pitch_for,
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
        if config.style == TimelineStyle::Legacy {
            let legacy_pitch = ((config.rail_height - 20.0).min(240.0) / count.max(1) as f32).min(14.0);
            let legacy_max_w = (config.rail_width - 12.0).max(16.0);
            return eval_legacy(slots, config, input, legacy_pitch, legacy_max_w);
        }
        if self.bars_state.len() != count {
            self.bars_state.resize(count, SmoothedBar::default());
        }

        let max_tick_width = (config.rail_width - 10.0).max(20.0);
        let slot_pitch = slot_pitch_for(count, config.rail_height);
        let target_expand = if input.hovered || input.hover_slot.is_some() { 1.0 } else { 0.0 };
        let voice_active = input.voice.is_active();
        let any_audio = voice_active || input.system_active;
        let target_wake = if any_audio { 1.0 } else { 0.0 };
        let target_cursor = input.hover_cursor_slot.or_else(|| input.hover_slot.map(|i| i as f32));
        let (spring_active, interactive_spring) = self.advance_springs(
            config.reduce_motion,
            target_expand,
            target_wake,
            target_cursor,
            dt_secs,
        );
        let mut animating = spring_active;
        let mut interactive_animating = interactive_spring;

        let expand_eased = self.expand.pos.clamp(0.0, 1.0);
        let wake = smoothstep(self.audio_wake.pos.clamp(0.0, 1.0));
        let compact_scale = config.compact_scale.clamp(0.70, 1.25);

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
            0.62 + 0.38 * (0.5 - 0.5 * (phase * TAU).cos())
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

            // Codex-calibrated localized hover fan (26, 20, 14.5, 9.8, 6.4 -> 6px beyond 4 slots)
            // with a razor-focused contrast peak ONLY on the directly hovered bar.
            let (fan, focus) = if expand_eased > 0.001 && self.hover_cursor_init {
                let d = (idx as f32 - self.hover_cursor.pos).abs();
                let u = (1.0 - d / 4.2).clamp(0.0, 1.0);
                let fan_w = u.powf(1.32) * expand_eased;
                let focal = (1.0 - d / 0.85).clamp(0.0, 1.0).powi(2) * expand_eased;
                (fan_w, focal)
            } else {
                (0.0, 0.0)
            };

            let (raw_band, voice_tint_band) = if instant {
                (if is_voice_playing { 0.45 } else { 0.0 }, if is_voice_playing { 0.9 } else { 0.0 })
            } else {
                blend_audio_sources(&voice_bands, voice_active, &input.system_bands, input.system_active, idx, count)
            };

            let st = &mut self.bars_state[idx];
            let band_rate = if raw_band > st.band { 19.0 } else { 9.0 };
            let (band, band_moving) = exp_follow(st.band, raw_band, band_rate, dt_secs, instant);
            st.band = if band < 0.003 { 0.0 } else { band };
            if band_moving || st.band > 0.003 || any_audio {
                animating = true;
            }

            let max_h = (slot_pitch * 0.50).clamp(3.0, 4.0);
            let dot_d = (4.0 * compact_scale).clamp(3.0, max_h);
            let base_w = rest_base_width(slot, dot_d, compact_scale);
            let stretch_span = (max_tick_width - base_w).max(12.0);
            let audio_lift = st.band * (1.0 - fan * 0.45) * stretch_span * 0.90 * (0.35 + 0.65 * wake);
            let target_w = (base_w + fan * stretch_span + audio_lift).clamp(dot_d, max_tick_width);

            // True circular dots (4x4px) at rest morph into sleek capsules (up to 26x4.4px) on hover/audio.
            let focus_h = (slot_pitch * 0.52).clamp(3.0, 4.4);
            let target_h = (lerp(dot_d, focus_h, focus) + st.band * 0.25).min(focus_h);
            let wave_energy = fan.max(st.band);

            let idle_op = idle_opacity(slot, is_act, is_running);
            let neighbor_op = (idle_op + fan * 0.14 + st.band * 0.46).clamp(0.16, 0.96);
            let mut target_op = lerp(neighbor_op, 0.96, focus).clamp(0.16, 1.0);
            if is_running {
                animating = true;
                target_op = (target_op * running_pulse).clamp(0.24, 1.0);
            }

            let target_voice_mix = compute_voice_mix(
                is_voice_playing, voice_active, slot.has_voice_note, st.band, voice_tint_band, focus,
            );
            let audio_primary = if voice_active { 0.0 } else { st.band * 0.72 };
            let target_primary_mix = (focus * 0.92)
                .max(audio_primary)
                .mul_add(1.0 - target_voice_mix * 0.45, 0.0)
                .clamp(0.0, 1.0);

            if !st.init || instant {
                st.width = target_w;
                st.height = target_h;
                st.opacity = target_op;
                st.voice_mix = target_voice_mix;
                st.primary_mix = target_primary_mix;
                st.init = true;
            } else {
                let geom_rate = if target_w > st.width { 46.0 } else { 36.0 };
                let (w, wm) = exp_follow(st.width, target_w, geom_rate, dt_secs, false);
                let (h, hm) = exp_follow(st.height, target_h, 40.0, dt_secs, false);
                let (op, om) = exp_follow(st.opacity, target_op, 38.0, dt_secs, false);
                let (vm, vmm) = exp_follow(st.voice_mix, target_voice_mix, 30.0, dt_secs, false);
                let (pm, pmm) = exp_follow(st.primary_mix, target_primary_mix, 38.0, dt_secs, false);
                st.width = w;
                st.height = h;
                st.opacity = op;
                st.voice_mix = vm;
                st.primary_mix = pm;
                let geom_moving = wm | hm | om | vmm | pmm;
                animating |= geom_moving;
                if input.hovered || expand_eased > 0.001 {
                    interactive_animating |= wm | hm | pmm;
                }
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
                is_starred: slot.is_starred,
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
            max_tick_width,
            avg_width: width_sum / count.max(1) as f32,
            max_width: max_w,
            animating: !instant && animating,
            interactive_animating: !instant && interactive_animating,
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
    ) -> (bool, bool) {
        if reduce_motion {
            self.expand.snap(target_expand);
            self.audio_wake.snap(target_wake);
            if let Some(c) = target_cursor {
                self.hover_cursor.snap(c);
                self.hover_cursor_init = true;
            }
            return (false, false);
        }
        // Snappy critically-damped springs (~130ms open, ~170ms settle, ~95ms cursor track).
        let (ek, ed) = if target_expand > self.expand.pos { (380.0, 39.0) } else { (260.0, 32.2) };
        let (ak, ad) = if target_wake > self.audio_wake.pos { (220.0, 29.6) } else { (110.0, 21.0) };
        let expand_active = self.expand.step(target_expand, dt, ek, ed);
        let wake_active = self.audio_wake.step(target_wake, dt, ak, ad);
        let mut cursor_active = false;
        if let Some(c) = target_cursor {
            if !self.hover_cursor_init || self.expand.pos < 0.03 {
                self.hover_cursor.snap(c);
                self.hover_cursor_init = true;
            } else {
                cursor_active = self.hover_cursor.step(c, dt, 520.0, 45.6);
            }
        }
        let interactive = expand_active || cursor_active;
        (interactive || wake_active, interactive)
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
    if is_act || is_running { 0.92 }
    else if slot.kind == SlotKind::Error { 0.86 }
    else if slot.is_starred { 0.84 }
    else if slot.has_voice_note { 0.60 }
    else if slot.kind == SlotKind::Modified { 0.44 }
    else if slot.is_landmark { 0.36 }
    else if slot.is_hidden { 0.18 }
    else { 0.26 }
}

fn compute_voice_mix(
    is_voice_playing: bool,
    voice_active: bool,
    has_voice_note: bool,
    band: f32,
    voice_tint_band: f32,
    focus: f32,
) -> f32 {
    if is_voice_playing { (0.78 + 0.22 * band).clamp(0.0, 1.0) }
    else if voice_active { (voice_tint_band * 0.92).clamp(0.0, 1.0) }
    else if has_voice_note { (0.48 + focus * 0.35).clamp(0.0, 0.92) }
    else { 0.0 }
}

fn rest_base_width(slot: &TimelineSlotInput, dot_d: f32, compact_scale: f32) -> f32 {
    if slot.is_marked { (14.0 * compact_scale).max(dot_d) }
    else if slot.is_active || slot.kind == SlotKind::Running { (12.0 * compact_scale).max(dot_d) }
    else { dot_d }
}
