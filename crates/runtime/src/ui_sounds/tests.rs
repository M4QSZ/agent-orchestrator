use super::*;

#[test]
fn synthesize_all_packs_and_cues_bounded_and_click_free() {
    let cues = [
        SoundCue::TurnComplete,
        SoundCue::ApprovalRequired,
        SoundCue::TurnError,
        SoundCue::SubagentDone,
        SoundCue::MessageSent,
        SoundCue::MessageQueued,
        SoundCue::LiveVoiceStart,
        SoundCue::LiveVoiceStop,
        SoundCue::PetChirp,
        SoundCue::PetDispatched,
        SoundCue::PetReportReady,
        SoundCue::PetNeedsAttention,
        SoundCue::PetReact,
    ];
    for pack in SoundPack::ALL {
        for cue in cues {
            for pitch in [0.92, 1.0, 1.08] {
                let pcm = synthesize_pitched(pack, cue, 48_000, pitch);
                assert!(!pcm.is_empty(), "{pack:?}/{cue:?} empty");
                assert!(
                    pcm.iter().all(|s| s.is_finite() && *s >= -1.0 && *s <= 1.0),
                    "{pack:?}/{cue:?} out of bounds"
                );
                let peak = pcm.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
                assert!(peak > 0.05, "{pack:?}/{cue:?} nearly silent ({peak})");
                assert_eq!(*pcm.last().unwrap(), 0.0, "{pack:?}/{cue:?} trailing click");
            }
        }
    }
}

#[test]
fn volume_clamp_and_pack_parsing_defaults_safely() {
    assert_eq!(clamp_volume_pct(0), DEFAULT_SOUND_VOLUME_PCT);
    assert_eq!(clamp_volume_pct(5), MIN_SOUND_VOLUME_PCT);
    assert_eq!(clamp_volume_pct(150), MAX_SOUND_VOLUME_PCT);
    assert_eq!(clamp_volume_pct(72), 72);

    assert_eq!(SoundPack::from_id("tactile"), SoundPack::Tactile);
    assert_eq!(SoundPack::from_id("táctil"), SoundPack::Tactile);
    assert_eq!(SoundPack::from_id("synth"), SoundPack::Synth);
    assert_eq!(SoundPack::from_id("unknown"), SoundPack::Subtle);
    assert_eq!(SoundPack::parse("bogus"), None);
    assert_eq!(normalize_pack_id("Sutil"), Some("subtle"));
}

#[test]
fn micro_ui_classification_and_profile_pitch_match_contract() {
    assert!(!SoundCue::TurnComplete.is_micro_ui());
    assert!(!SoundCue::ApprovalRequired.is_micro_ui());
    assert!(!SoundCue::TurnError.is_micro_ui());
    assert!(!SoundCue::SubagentDone.is_micro_ui());
    assert!(!SoundCue::PetDispatched.is_micro_ui());
    assert!(!SoundCue::PetReportReady.is_micro_ui());
    assert!(!SoundCue::PetNeedsAttention.is_micro_ui());
    assert!(SoundCue::MessageSent.is_micro_ui());
    assert!(SoundCue::MessageQueued.is_micro_ui());
    assert!(SoundCue::LiveVoiceStart.is_micro_ui());
    assert!(SoundCue::LiveVoiceStop.is_micro_ui());
    assert!(SoundCue::PetChirp.is_micro_ui());
    assert!(SoundCue::PetReact.is_micro_ui());

    assert_eq!(pitch_for_profile(0), 1.0);
    for id in 1..=12 {
        let ratio = pitch_for_profile(id);
        assert!((0.90..=1.10).contains(&ratio), "profile {id} pitch={ratio}");
    }
    assert_ne!(pitch_for_profile(1), pitch_for_profile(2));
}
