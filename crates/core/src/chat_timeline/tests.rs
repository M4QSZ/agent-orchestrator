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
            has_voice_note: i == 2 || i == 9,
        })
        .collect()
}

#[test]
fn adaptive_rest_is_unmistakably_smaller_and_calmer_than_legacy() {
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
    assert!(adaptive.avg_width < legacy.avg_width * 0.42);
    assert!(adaptive.total_height < legacy.total_height * 0.62);
    assert!(adaptive.bars[0].width <= 2.4 && legacy.bars[0].width >= 7.5);
    assert!(adaptive.bars[0].opacity < legacy.bars[0].opacity * 0.5);
}

#[test]
fn hover_glides_velvet_smoothly_without_frame1_jump_and_collapses_cleanly() {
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
    assert!((frame1.bars[6].width - rest.bars[6].width).abs() < 1.2);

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
    assert!(frame.bars[6].width > rest.bars[6].width * 5.0);
    assert!(frame.total_height > rest.total_height * 1.6);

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
    assert!((frame.bars[0].width - rest.bars[0].width).abs() < 0.4);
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
