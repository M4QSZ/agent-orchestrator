use super::*;

#[test]
fn synthesize_all_packs_and_cues_bounded_and_click_free() {
    assert_eq!(SoundCue::ALL.len(), SoundCue::COUNT);
    for pack in SoundPack::ALL {
        for cue in SoundCue::ALL {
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
fn nav_cues_stay_short_and_discreet() {
    for cue in SoundCue::ALL {
        if cue.category() == SoundCategory::NavUi {
            let ms = synth::cue_duration_ms(cue);
            assert!(ms <= 90.0, "{cue:?} too long for nav UI ({ms} ms)");
            assert!(cue.cooldown_ms() <= 60, "{cue:?} cooldown too slow");
            assert!(cue.gain_scale() <= 0.50, "{cue:?} too loud for nav UI");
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
fn category_classification_and_pet_pitch_match_contract() {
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

    assert_eq!(SoundCue::ChatSwitch.category(), SoundCategory::NavUi);
    assert_eq!(SoundCue::FolderExpand.category(), SoundCategory::NavUi);
    assert_eq!(SoundCue::FolderCollapse.category(), SoundCategory::NavUi);
    assert_eq!(SoundCue::PetPurr.category(), SoundCategory::Pet);
    assert_eq!(SoundCue::PetEat.category(), SoundCategory::Pet);
    assert_eq!(SoundCue::PetGreet.cooldown_ms(), 4_000);
    assert!(SoundCue::PetReportReady.is_pet_cue());
    assert!(!SoundCue::ChatSwitch.is_pet_cue());

    assert_eq!(pitch_for_profile(0), 1.0);
    for id in 1..=12 {
        let ratio = pitch_for_profile(id);
        assert!((0.90..=1.10).contains(&ratio), "profile {id} pitch={ratio}");
    }
    assert_ne!(pitch_for_profile(1), pitch_for_profile(2));

    let bunny = pitch_for_pet(1, Some(4));
    let bear = pitch_for_pet(1, Some(7));
    assert!(bunny > bear, "lighter shape should pitch higher: {bunny} vs {bear}");
    assert!((0.86..=1.16).contains(&bunny));
    assert!((0.86..=1.16).contains(&bear));

    let cfg = SoundConfig::default();
    assert!(cfg.enabled && cfg.micro_ui && cfg.nav_ui && cfg.pet_sfx);
}

