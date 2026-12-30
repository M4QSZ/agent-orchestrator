//! Exact replica of Cockpit's previous ("Antes") timeline geometry for side-by-side comparison.

use std::f32::consts::TAU;

use super::audio::sample_band_for_slot;
use super::model::{
    RenderedBar, SlotKind, TimelineConfig, TimelineFrame, TimelineFrameInput, TimelineSlotInput,
    TimelineStyle,
};

/// Evaluates one frame using Cockpit's original static-width timeline constants.
pub(super) fn eval_legacy(
    slots: &[TimelineSlotInput],
    config: TimelineConfig,
    input: TimelineFrameInput,
    fixed_slot_h: f32,
    max_tick_width: f32,
) -> TimelineFrame {
    let count = slots.len();
    let pulse_op = if !config.reduce_motion {
        let phase = (input.elapsed_secs / 1.6).fract();
        0.48 + (1.0 - 0.48) * (0.5 - 0.5 * (phase * TAU).cos())
    } else {
        1.0
    };
    let mut bars = Vec::with_capacity(count);
    let mut width_sum = 0.0_f32;
    let mut max_w = 0.0_f32;

    for (idx, slot) in slots.iter().enumerate() {
        let is_act = slot.is_active || slot.is_marked;
        let is_running = slot.kind == SlotKind::Running;
        let prox = match input.hover_slot {
            Some(h) => (-0.5 * ((idx as f32 - h as f32).abs() / 1.55_f32).powi(2)).exp(),
            None => 0.0,
        };
        let base_w = legacy_base_width(slot);
        let base_tick_h = if is_act || is_running { 2.5 } else { 2.0 };
        let band = if input.system_active && !config.reduce_motion {
            sample_band_for_slot(&input.system_bands, idx, count)
        } else {
            0.0
        };
        let wave_energy = prox.max(band);
        let width = (base_w + prox * 11.5 + band * (1.0 - prox * 0.45) * 14.5)
            .clamp(0.0, max_tick_width);
        let bloom = ((width - base_w) / 8.5).clamp(0.0, 1.0);
        let height = base_tick_h + bloom * 1.25;
        let mut opacity = if is_running || is_act {
            1.0
        } else if slot.is_hidden && slot.kind == SlotKind::Normal {
            (0.62 + wave_energy * 0.38).min(1.0)
        } else {
            (0.86 + wave_energy * 0.14).min(1.0)
        };
        if is_running {
            opacity *= pulse_op;
        }
        width_sum += width;
        max_w = max_w.max(width);
        bars.push(RenderedBar {
            slot_id: slot.slot_id,
            kind: slot.kind,
            width,
            height,
            y_offset: (idx as f32 + 0.5) * fixed_slot_h,
            opacity,
            primary_mix: wave_energy * 0.88,
            voice_mix: 0.0,
            wave_energy,
            is_active: is_act,
            is_marked: slot.is_marked,
            is_landmark: slot.is_landmark,
            is_starred: slot.is_starred,
            has_voice_note: slot.has_voice_note,
            is_voice_playing: false,
        });
    }

    TimelineFrame {
        style: TimelineStyle::Legacy,
        expand: if input.hover_slot.is_some() { 1.0 } else { 0.0 },
        audio_wake: if input.system_active { 1.0 } else { 0.0 },
        slot_pitch: fixed_slot_h,
        total_height: fixed_slot_h * count as f32,
        max_tick_width,
        avg_width: width_sum / count.max(1) as f32,
        max_width: max_w,
        animating: input.system_active || slots.iter().any(|s| s.kind == SlotKind::Running),
        interactive_animating: false,
        bars,
    }
}

fn legacy_base_width(slot: &TimelineSlotInput) -> f32 {
    if slot.is_marked {
        21.0
    } else if slot.is_active {
        15.0
    } else if slot.kind == SlotKind::Running {
        13.5
    } else if slot.kind == SlotKind::Modified {
        10.5
    } else if slot.kind == SlotKind::Error || slot.is_landmark {
        9.5
    } else {
        7.5
    }
}
