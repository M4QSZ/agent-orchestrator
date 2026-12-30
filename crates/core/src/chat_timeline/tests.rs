//! Unit tests for `orchestrator_core::chat_timeline`.

use super::*;

fn sample_slots() -> Vec<TimelineSlotInput> {
    (0..14)
        .map(|i| TimelineSlotInput {
            slot_id: i + 1,
            is_active: i == 11,
            is_marked: false,
            kind: match i {
                3 | 7 => SlotKind::Modified,
                5 => SlotKind::Error,
                13 => SlotKind::Running,
                _ => SlotKind::Normal,
            },
            is_landmark: i == 3 || i == 7,
            is_hidden: false,
            is_starred: i == 4,
            has_voice_note: i == 2 || i == 9,
        })
        .collect()
}

#[test]
fn adaptive_rest_matches_codex_slim_hairline_geometry() {
    let slots = sample_slots();
    let input = TimelineFrameInput::default();
    let legacy = TimelineAnimator::new().step(
        &slots,
        TimelineConfig { style: TimelineStyle::Legacy, ..Default::default() },
        input,
        1.0 / 60.0,
    );
    let adaptive = TimelineAnimator::new().step(
        &slots,
        TimelineConfig { style: TimelineStyle::Adaptive, ..Default::default() },
        input,
        1.0 / 60.0,
    );
    // All turns (including active/running) rest as crisp 4x4px circular dots; active pops via primary color + opacity.
    assert!(adaptive.avg_width < legacy.avg_width * 0.78);
    assert!((adaptive.slot_pitch - 10.0).abs() < 0.01);
    assert!(adaptive.total_height < legacy.total_height * 0.75);
    assert!((adaptive.bars[0].width - 4.0).abs() < 0.05);
    assert!((adaptive.bars[0].height - 4.0).abs() < 0.05);
    assert!((adaptive.bars[0].width - adaptive.bars[0].height).abs() < 0.05);
    assert!((adaptive.bars[11].width - 4.0).abs() < 0.05);
    assert!((adaptive.bars[11].height - 4.0).abs() < 0.05);
    assert!(adaptive.bars[11].is_active && adaptive.bars[11].opacity >= 0.94);
    assert!((adaptive.bars[13].width - 4.0).abs() < 0.05);
    assert!(adaptive.bars[4].is_starred && adaptive.bars[4].opacity >= 0.80);
    assert!(adaptive.bars[0].opacity < legacy.bars[0].opacity * 0.4);
}

#[test]
fn hover_fans_rightward_like_codex_without_fat_height_or_pitch_jump() {
    let slots = sample_slots();
    let cfg = TimelineConfig::default();
    let mut anim = TimelineAnimator::new();

    let rest = anim.step(&slots, cfg, TimelineFrameInput::default(), 1.0 / 60.0);
    let frame1 = anim.step(
        &slots,
        cfg,
        TimelineFrameInput {
            hovered: true,
            hover_slot: Some(6),
            hover_cursor_slot: Some(6.0),
            elapsed_secs: 1.0 / 60.0,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    // Zero harsh frame-1 pop: width grows gradually on the first 16ms tick.
    assert!((frame1.bars[6].width - rest.bars[6].width).abs() < 2.2);

    let mut frame = frame1;
    for step in 2..=45 {
        frame = anim.step(
            &slots,
            cfg,
            TimelineFrameInput {
                hovered: true,
                hover_slot: Some(6),
                hover_cursor_slot: Some(6.0),
                elapsed_secs: step as f32 / 60.0,
                ..Default::default()
            },
            1.0 / 60.0,
        );
    }
    assert!(frame.expand > 0.94);
    // Constant pitch: hit targets never drift vertically during hover.
    assert!((frame.slot_pitch - rest.slot_pitch).abs() < 0.01);
    // Dots morph into rightward capsules (4 -> 8.2 -> 13.4 -> 19.4 -> 26px) with sleek height (<= 4.4px).
    assert!(frame.bars[6].width >= 24.5 && frame.bars[6].width <= 26.1);
    assert!(frame.bars[5].width >= 18.0 && frame.bars[5].width <= 21.0);
    assert!(frame.bars[4].width >= 12.0 && frame.bars[4].width <= 15.0);
    assert!(frame.bars[0].width <= 4.2, "far dots must stay circular: {}", frame.bars[0].width);
    assert!(
        frame.bars.iter().all(|b| b.height >= 3.95 && b.height <= 4.45),
        "bars must stay crisp 4.0-4.4px dots/capsules without crowding slot_pitch"
    );
    // Only the focused peak pops high-contrast; normal/modified neighbors stay subtle while errors/stars stay legible.
    assert!(frame.bars[6].opacity > 0.90);
    assert!(frame.bars[7].opacity < 0.58 && frame.bars[3].opacity < 0.55);
    assert!(frame.bars[5].opacity > 0.80);

    for step in 46..=115 {
        frame = anim.step(
            &slots,
            cfg,
            TimelineFrameInput {
                hovered: false,
                hover_slot: None,
                elapsed_secs: step as f32 / 60.0,
                ..Default::default()
            },
            1.0 / 60.0,
        );
    }
    assert!(frame.expand < 0.03);
    assert!((frame.bars[6].width - rest.bars[6].width).abs() < 0.3);
}

#[test]
fn continuous_fractional_cursor_interpolates_adjacent_capsules_smoothly() {
    let slots = sample_slots();
    let cfg = TimelineConfig { reduce_motion: true, ..Default::default() };
    let mut anim = TimelineAnimator::new();
    let frame = anim.step(
        &slots,
        cfg,
        TimelineFrameInput {
            hovered: true,
            hover_slot: Some(6),
            hover_cursor_slot: Some(6.5),
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(
        (frame.bars[6].width - frame.bars[7].width).abs() < 0.25,
        "midpoint cursor should stretch adjacent dots equally: {} vs {}",
        frame.bars[6].width,
        frame.bars[7].width
    );
    assert!(frame.bars[6].width > 18.0 && frame.bars[6].width < 25.0);
}

#[test]
fn idle_timeline_without_running_turns_settles_to_zero_cpu() {
    let mut slots = sample_slots();
    slots[13].kind = SlotKind::Normal; // keep voice notes present, no active running turn
    let mut anim = TimelineAnimator::new();
    let frame = anim.step(&slots, TimelineConfig::default(), TimelineFrameInput::default(), 1.0 / 60.0);
    assert!(!frame.animating, "static idle timeline should not keep 60fps loop alive");
}

#[test]
fn speaking_and_voice_note_playback_wake_adaptive_but_not_legacy() {
    let slots = sample_slots();
    let mut legacy_anim = TimelineAnimator::new();
    let mut adaptive_anim = TimelineAnimator::new();

    let input = TimelineFrameInput {
        voice: VoiceActivity::VoiceNotePlaying { slot_idx: 9, level: 0.9 },
        elapsed_secs: 0.75,
        ..Default::default()
    };
    let legacy = legacy_anim.step(
        &slots,
        TimelineConfig { style: TimelineStyle::Legacy, ..Default::default() },
        input,
        1.0 / 60.0,
    );
    let mut adaptive = adaptive_anim.step(&slots, TimelineConfig::default(), input, 1.0 / 60.0);
    for i in 1..30 {
        let mut step_in = input;
        step_in.elapsed_secs = 0.75 + i as f32 / 60.0;
        adaptive = adaptive_anim.step(&slots, TimelineConfig::default(), step_in, 1.0 / 60.0);
    }

    assert_eq!(legacy.audio_wake, 0.0);
    assert_eq!(legacy.bars[9].voice_mix, 0.0);
    assert!(adaptive.audio_wake > 0.75);
    assert!(adaptive.bars[9].is_voice_playing);
    assert!(adaptive.bars[9].voice_mix > 0.7);
    assert!(adaptive.bars[9].wave_energy > adaptive.bars[0].wave_energy + 0.25);
}

#[test]
fn reduce_motion_snaps_without_continuous_animation() {
    let slots = sample_slots();
    let cfg = TimelineConfig { reduce_motion: true, ..Default::default() };
    let mut anim = TimelineAnimator::new();
    let frame = anim.step(
        &slots,
        cfg,
        TimelineFrameInput {
            hovered: true,
            hover_slot: Some(4),
            voice: VoiceActivity::UserSpeaking { level: 0.8 },
            elapsed_secs: 1.2,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(frame.expand, 1.0);
    assert!(!frame.animating);
}

#[test]
fn audio_filename_detection_matches_voice_notes_only() {
    for ok in ["nota.wav", "voice_01.M4A", "clip.ogg", "msg.opus", "audio.mp3", "demo.flac"] {
        assert!(is_audio_attachment_name(ok), "expected audio: {ok}");
    }
    for no in ["main.rs", "capture.png", "readme.md", "noext", ""] {
        assert!(!is_audio_attachment_name(no), "expected non-audio: {no}");
    }
}

#[test]
fn hover_progresses_at_real_time_even_under_80ms_frames() {
    let slots = sample_slots();
    let cfg = TimelineConfig::default();
    let mut anim = TimelineAnimator::new();
    let mut frame = anim.step(&slots, cfg, TimelineFrameInput::default(), 1.0 / 60.0);
    // 4 frames at 80ms = 320ms elapsed must reach full expansion without slow-motion drag.
    for i in 1..=4 {
        frame = anim.step(
            &slots,
            cfg,
            TimelineFrameInput {
                hovered: true,
                hover_slot: Some(6),
                hover_cursor_slot: Some(6.0),
                elapsed_secs: i as f32 * 0.08,
                ..Default::default()
            },
            0.08,
        );
    }
    assert!(frame.expand > 0.92, "expected near-full expand at 320ms: {}", frame.expand);
    assert!(frame.bars[6].width > 24.0, "expected expanded capsule: {}", frame.bars[6].width);
}
