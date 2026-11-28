//! Pruebas unitarias de integridad, contraste WCAG y resolución de las 18 paletas.

use std::collections::HashSet;

use super::apply::{ActivePalette, resolved_primary};
use super::presets::{ALL_PRESETS, ThemeCategory, ThemePreset};

fn rel_lum(hex: u32) -> f64 {
    let ch = |shift: u32| -> f64 {
        let v = ((hex >> shift) & 0xff) as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}

fn contrast_ratio(a: u32, b: u32) -> f64 {
    let l1 = rel_lum(a);
    let l2 = rel_lum(b);
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

#[test]
fn catalog_has_exact_18_presets_in_4_groups() {
    assert_eq!(ALL_PRESETS.len(), 18);
    assert_eq!(ThemePreset::by_category(ThemeCategory::Neutral).len(), 3);
    assert_eq!(ThemePreset::by_category(ThemeCategory::Classic).len(), 6);
    assert_eq!(ThemePreset::by_category(ThemeCategory::Warm).len(), 6);
    assert_eq!(ThemePreset::by_category(ThemeCategory::Light).len(), 3);

    let mut ids = HashSet::new();
    for preset in ALL_PRESETS {
        let spec = preset.spec();
        assert!(ids.insert(spec.id), "duplicate preset id: {}", spec.id);
        assert_eq!(ThemePreset::from_id(spec.id), preset);
    }
    assert_eq!(ThemePreset::from_id("unknown-theme"), ThemePreset::CockpitGraphite);
    assert_eq!(ThemePreset::default(), ThemePreset::CockpitGraphite);
}

#[test]
fn all_presets_meet_wcag_aa_contrast_for_text_and_primary_cta() {
    for preset in ALL_PRESETS {
        let s = preset.spec();
        let text_ratio = contrast_ratio(s.fg, s.bg);
        assert!(
            text_ratio >= 4.5,
            "{} text contrast too low: {text_ratio:.2}",
            s.name
        );
        for mono in [false, true] {
            let (p, p_fg) = resolved_primary(s, mono);
            let cta_ratio = contrast_ratio(p_fg, p);
            assert!(
                cta_ratio >= 4.5,
                "{} (mono={mono}) primary CTA contrast too low: {cta_ratio:.2}",
                s.name
            );
            let active = ActivePalette::from_preset(preset, mono);
            assert_eq!(active.is_dark, s.is_dark);
        }
    }
}

#[test]
fn everforest_primary_distinct_from_ok_and_graphite_is_exact_default() {
    let g = ThemePreset::CockpitGraphite.spec();
    assert_eq!(g.bg, 0x18181c);
    assert_eq!(g.sidebar, 0x121215);
    assert_eq!(g.card, 0x1e1e23);
    assert_eq!(g.primary, 0xe8e8ed);

    let ef = ThemePreset::EverforestDark.spec();
    assert_ne!(ef.primary, ef.ok);
}
