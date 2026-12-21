//! Pruebas unitarias de integridad, contraste WCAG y resolución de las 23 paletas.

use std::collections::HashSet;

use super::apply::{ActivePalette, resolved_primary};
use super::presets::{ALL_PRESETS, ThemeCategory, ThemePreset};
use super::transform::{
    contrast_ratio, high_contrast_spec, monochrome_spec, resolve_theme_spec, rgb_to_hsl,
};

#[test]
fn catalog_has_exact_23_presets_in_5_groups() {
    assert_eq!(ALL_PRESETS.len(), 23);
    assert_eq!(ThemePreset::by_category(ThemeCategory::Suite).len(), 5);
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
    assert_eq!(ThemePreset::default(), ThemePreset::SuiteCockpit);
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
fn everforest_primary_distinct_from_ok_and_graphite_keeps_original_values() {
    let g = ThemePreset::CockpitGraphite.spec();
    assert_eq!(g.bg, 0x18181c);
    assert_eq!(g.sidebar, 0x121215);
    assert_eq!(g.card, 0x1e1e23);
    assert_eq!(g.primary, 0xe8e8ed);

    let ef = ThemePreset::EverforestDark.spec();
    assert_ne!(ef.primary, ef.ok);
}

#[test]
fn high_contrast_mode_meets_wcag_aaa_and_preserves_theme_identity() {
    for preset in ALL_PRESETS {
        let hc = high_contrast_spec(preset.spec());
        assert!(
            contrast_ratio(hc.fg, hc.bg) >= 12.5,
            "{} HC fg/bg too low: {:.2}",
            hc.name,
            contrast_ratio(hc.fg, hc.bg)
        );
        assert!(
            contrast_ratio(hc.muted, hc.bg) >= 7.0,
            "{} HC muted/bg too low: {:.2}",
            hc.name,
            contrast_ratio(hc.muted, hc.bg)
        );
        assert!(
            contrast_ratio(hc.border, hc.card) >= 3.5,
            "{} HC border/card too low: {:.2}",
            hc.name,
            contrast_ratio(hc.border, hc.card)
        );
        for (label, c) in [
            ("ok", hc.ok),
            ("warn", hc.warn),
            ("err", hc.err),
            ("sel", hc.sel),
        ] {
            let ref_surf = if hc.is_dark { hc.card } else { hc.bg };
            assert!(
                contrast_ratio(c, ref_surf) >= 6.8,
                "{} HC {label} contrast too low: {:.2}",
                hc.name,
                contrast_ratio(c, ref_surf)
            );
        }
        for mono in [false, true] {
            let res = resolve_theme_spec(preset.spec(), mono, true);
            let cta_ratio = contrast_ratio(res.primary_fg, res.primary);
            assert!(
                cta_ratio >= 7.0,
                "{} HC (mono={mono}) CTA too low: {cta_ratio:.2}",
                res.name
            );
            let (p, p_fg) = resolved_primary(&hc, mono);
            assert!(
                contrast_ratio(p_fg, p) >= 4.5,
                "{} HC resolved_primary (mono={mono}) too low",
                hc.name
            );
            let active = ActivePalette::from_preset_opts(preset, mono, true);
            assert_eq!(active.is_dark, hc.is_dark);
            assert_eq!(active.monochrome, mono);
            assert!(active.high_contrast);
        }
    }

    // Los temas oscuros en Alto Contraste conservan identidades distintas (no colapsan a negro/blanco).
    let hc_tokyo = high_contrast_spec(ThemePreset::TokyoNight.spec());
    let hc_gruvbox = high_contrast_spec(ThemePreset::GruvboxDark.spec());
    let hc_everforest = high_contrast_spec(ThemePreset::EverforestDark.spec());
    let hc_rose = high_contrast_spec(ThemePreset::RosePine.spec());
    assert_ne!(hc_tokyo.bg, hc_gruvbox.bg);
    assert_ne!(hc_everforest.bg, hc_rose.bg);
    assert_ne!(hc_tokyo.fg, hc_gruvbox.fg);
    assert_ne!(hc_tokyo.border, hc_everforest.border);

    // Los 3 temas claros en Alto Contraste también conservan sus superficies y tintas propias.
    let hc_paper = high_contrast_spec(ThemePreset::PaperLight.spec());
    let hc_tday = high_contrast_spec(ThemePreset::TokyoNightDay.spec());
    let hc_latte = high_contrast_spec(ThemePreset::CatppuccinLatte.spec());
    assert_ne!(hc_paper.bg, hc_tday.bg);
    assert_ne!(hc_tday.bg, hc_latte.bg);
    assert_ne!(hc_paper.fg, hc_tday.fg);
    assert_ne!(hc_tday.primary, hc_latte.primary);
}

#[test]
fn monochrome_mode_adapts_to_each_theme_and_desaturates_accents() {
    for preset in ALL_PRESETS {
        let base = preset.spec();
        let mono = monochrome_spec(base, false);
        for (label, hex) in [
            ("primary", mono.primary),
            ("sel", mono.sel),
            ("ok", mono.ok),
            ("warn", mono.warn),
            ("err", mono.err),
        ] {
            let (_, sat, _) = rgb_to_hsl(hex);
            assert!(
                sat <= 0.22,
                "{} mono {label} ({hex:#06x}) still too saturated: {sat:.2}",
                base.name
            );
        }
        assert!(contrast_ratio(mono.primary_fg, mono.primary) >= 5.0);
        // Incluso en Graphite/Obsidian/Paper, activar monocromo transforma los semánticos/sel.
        assert_ne!(mono.ok, base.ok, "{} mono did not transform ok", base.name);
        assert_ne!(mono.sel, base.sel, "{} mono did not transform sel", base.name);

        let active = ActivePalette::from_preset_opts(preset, true, false);
        assert!(active.monochrome);
        assert!(!active.high_contrast);
        assert_eq!(active.ok_hex, mono.ok);
        assert_eq!(active.err_hex, mono.err);
    }

    // Monocromático conserva el matiz propio de cada tema (Tokyo frío != Gruvbox cálido != Graphite neutro).
    let m_tokyo = monochrome_spec(ThemePreset::TokyoNight.spec(), false);
    let m_gruvbox = monochrome_spec(ThemePreset::GruvboxDark.spec(), false);
    let m_graphite = monochrome_spec(ThemePreset::CockpitGraphite.spec(), false);
    assert_ne!(m_tokyo.primary, m_gruvbox.primary);
    assert_ne!(m_tokyo.primary, m_graphite.primary);
    assert_ne!(m_gruvbox.ok, m_tokyo.ok);
}

#[test]
fn glass_surface_alphas_clamp_and_preserve_opaque_default() {
    use super::apply::{
        DEFAULT_GLASS_OPACITY_PCT, MAX_GLASS_OPACITY_PCT, MIN_GLASS_OPACITY_PCT,
        clamp_glass_opacity_pct, glass_surface_alphas, glass_surface_alphas_for,
    };

    assert_eq!(clamp_glass_opacity_pct(0), DEFAULT_GLASS_OPACITY_PCT);
    assert_eq!(clamp_glass_opacity_pct(10), MIN_GLASS_OPACITY_PCT);
    assert_eq!(clamp_glass_opacity_pct(20), MIN_GLASS_OPACITY_PCT);
    assert_eq!(clamp_glass_opacity_pct(40), 40);
    assert_eq!(clamp_glass_opacity_pct(55), DEFAULT_GLASS_OPACITY_PCT);
    assert_eq!(clamp_glass_opacity_pct(100), MAX_GLASS_OPACITY_PCT);
    assert_eq!(clamp_glass_opacity_pct(75), 75);

    assert_eq!(glass_surface_alphas(false, 55), (1.0, 1.0));
    let (native_bg, native_sb) = glass_surface_alphas_for(true, 55, true);
    let (fallback_bg, fallback_sb) = glass_surface_alphas_for(true, 55, false);
    assert!(native_sb < native_bg && native_bg < fallback_bg);
    assert!(fallback_sb < fallback_bg);
    // Sidebar keeps airy liquid-glass translucency while chat/hubs stay comfortably balanced.
    assert!(native_sb >= 0.20 && native_sb <= 0.35 && native_bg >= 0.55 && native_bg <= 0.70);
    let (liquid_bg, liquid_sb) = glass_surface_alphas_for(true, MIN_GLASS_OPACITY_PCT, true);
    let (frosted_bg, frosted_sb) = glass_surface_alphas_for(true, MAX_GLASS_OPACITY_PCT, true);
    assert!(
        (liquid_sb - 0.10).abs() < 0.001
            && (liquid_bg - 0.34).abs() < 0.001
            && (frosted_sb - 0.46).abs() < 0.001
            && (frosted_bg - 0.90).abs() < 0.001
            && liquid_bg < frosted_bg
            && liquid_sb < frosted_sb
    );

    let active = ActivePalette::from_preset_full(ThemePreset::CockpitGraphite, false, false, true, 55);
    assert!(active.glass);
    assert_eq!(active.glass_opacity_pct, 55);
    let card_a = active.glass_card_bg().alpha;
    assert!((0.0..card_a).contains(&active.glass_panel_card_bg().alpha));
    let hub_card_a = active.glass_hub_card_bg().alpha;
    let hub_modal_a = active.glass_hub_modal_bg().alpha;
    let comp_a = active.glass_composer_bg().alpha;
    let comp_scrolled = active.glass_composer_scrolled_bg();
    let pop_a = active.glass_surface(active.popover, 0.90).alpha;
    assert!(
        card_a < comp_a && comp_a < pop_a,
        "expected card({card_a}) < composer({comp_a}) < popover({pop_a})"
    );
    assert!(
        hub_card_a > card_a && hub_modal_a > hub_card_a,
        "expected hub modal({hub_modal_a}) > hub card({hub_card_a}) > feed card({card_a})"
    );
    assert!(
        comp_scrolled.alpha > comp_a && comp_scrolled.red < active.glass_composer_bg().red,
        "expected scrolled composer to be darker and more opaque than resting glass composer"
    );
    assert!(
        active.glass_border().alpha > active.border.alpha,
        "expected frosted glass card border rim to be sharper/more luminous than opaque border"
    );
    if crate::macos_glass::has_native_glass_view() {
        assert_eq!(
            active.glass_panel_border().alpha,
            0.0,
            "expected native OS glass panel border to stay transparent so native rim shines unobstructed"
        );
    } else {
        assert!(
            active.glass_panel_border().alpha > active.border.alpha,
            "expected fallback frosted glass panel border rim to be sharper/more luminous than opaque border"
        );
    }

    let opaque = ActivePalette::from_preset_full(ThemePreset::CockpitGraphite, false, false, false, 75);
    assert!((opaque.glass_card_bg().alpha - 1.0).abs() < 0.001);
    assert!((opaque.glass_hub_card_bg().alpha - 1.0).abs() < 0.001);
    assert!((opaque.glass_hub_modal_bg().alpha - 1.0).abs() < 0.001);
    assert!((opaque.glass_composer_bg().alpha - 1.0).abs() < 0.001);
    assert!((opaque.glass_composer_scrolled_bg().alpha - 1.0).abs() < 0.001);
    assert!(opaque.glass_composer_scrolled_bg().red < opaque.glass_composer_bg().red);
    assert_eq!(opaque.glass_border(), opaque.border);
    assert_eq!(opaque.glass_panel_border(), opaque.border);
    assert_eq!(opaque.glass_panel_card_bg(), opaque.glass_card_bg());
}

#[test]
fn simulated_glass_panels_adapt_to_dark_and_light_theme_hues_without_white_wash() {
    let t = super::apply::glass_opacity_t(72);

    // Dark SuiteCockpit (indigo) must preserve indigo hue instead of flat pure white wash
    // and stay noticeably more translucent than the deep center canvas (~0.90 at 72%).
    let cockpit = ActivePalette::from_preset_full(ThemePreset::SuiteCockpit, false, false, true, 72);
    let (c_top, c_bot) = cockpit.simulated_lens_stops(t);
    // At high opacity the desktop must still contribute to the panel tint while keeping dark smoked tint.
    let (top, bottom) = cockpit.simulated_lens_stops(super::apply::glass_opacity_t(92));
    assert!(top.alpha >= 0.56 && top.alpha <= 0.74 && bottom.alpha < top.alpha);
    assert!(c_top.blue > c_top.green && c_top.blue > c_top.red, "SuiteCockpit top={c_top:?}");
    assert!(c_top.red < 0.45 && c_top.green < 0.45 && c_top.alpha <= 0.74, "avoid milky white wash: {c_top:?}");
    assert!(c_bot.alpha < c_top.alpha && c_bot.alpha >= 0.44);

    // Dark SuiteCluster (teal) and SuiteTess (rose) must preserve their distinct theme hues.
    let cluster = ActivePalette::from_preset_full(ThemePreset::SuiteCluster, false, false, true, 72);
    let (cl_top, _) = cluster.simulated_lens_stops(t);
    assert!(cl_top.green > cl_top.red && cl_top.blue > cl_top.red, "SuiteCluster top={cl_top:?}");
    assert!(cl_top.red < 0.45 && cl_top.alpha <= 0.74);

    let tess_dark = ActivePalette::from_preset_full(ThemePreset::SuiteTess, false, false, true, 72);
    let (ts_top, _) = tess_dark.simulated_lens_stops(t);
    assert!(ts_top.red > ts_top.green && ts_top.red > ts_top.blue, "SuiteTess top={ts_top:?}");
    assert!(ts_top.red < 0.45 && ts_top.alpha <= 0.74);
    assert_ne!(c_top, cl_top);
    assert_ne!(c_top, ts_top);
    if !crate::macos_glass::has_native_glass_view() {
        assert_ne!(cockpit.glass_panel_border(), cluster.glass_panel_border());
        assert_ne!(cockpit.glass_panel_border(), tess_dark.glass_panel_border());
    }

    // Monochrome mode strips primary hue shift from the panel tint.
    let cockpit_mono = ActivePalette::from_preset_full(ThemePreset::SuiteCockpit, true, false, true, 72);
    let (mono_top, _) = cockpit_mono.simulated_lens_stops(t);
    assert_ne!(mono_top, c_top);

    // Light presets (PaperLight, TokyoNightDay, CatppuccinLatte) must stay bright frosted glass
    // while visibly tinting to each theme's hue (blue in Atlas, lavender in Nova, neutral in Luna).
    for preset in [ThemePreset::PaperLight, ThemePreset::TokyoNightDay, ThemePreset::CatppuccinLatte] {
        let light = ActivePalette::from_preset_full(preset, false, false, true, 72);
        let (l_top, l_bot) = light.simulated_lens_stops(t);
        assert!(l_top.red > 0.90 && l_top.green > 0.90 && l_top.blue > 0.90, "{preset:?} top={l_top:?}");
        assert!(l_top.alpha >= 0.56 && l_top.alpha <= 0.82 && l_bot.alpha < l_top.alpha);
        if !crate::macos_glass::has_native_glass_view() {
            assert!(light.glass_panel_border().alpha > light.border.alpha);
        }
    }
    let tday_72 = ActivePalette::from_preset_full(ThemePreset::TokyoNightDay, false, false, true, 72);
    let latte_72 = ActivePalette::from_preset_full(ThemePreset::CatppuccinLatte, false, false, true, 72);
    let paper_72 = ActivePalette::from_preset_full(ThemePreset::PaperLight, false, false, true, 72);
    let (td_top, _) = tday_72.simulated_lens_stops(t);
    let (lt_top, _) = latte_72.simulated_lens_stops(t);
    let (pp_top, _) = paper_72.simulated_lens_stops(t);
    assert!(td_top.blue > td_top.red + 0.03, "TokyoNightDay should carry cool blue tint: {td_top:?}");
    assert!(lt_top.blue > lt_top.green + 0.03 && lt_top.red > lt_top.green, "CatppuccinLatte should carry lavender tint: {lt_top:?}");
    assert_ne!(td_top, lt_top);
    assert_ne!(td_top, pp_top);

    // Composer and scroll-to-bottom surfaces preserve each theme's hue across dark and light presets.
    let tess = ActivePalette::from_preset_full(ThemePreset::SuiteTess, false, false, true, 55);
    let comp_cockpit = cockpit.glass_composer_bg();
    let comp_cluster = cluster.glass_composer_bg();
    let comp_tess = tess.glass_composer_bg();
    assert!(comp_cockpit.blue > comp_cockpit.green, "SuiteCockpit composer={comp_cockpit:?}");
    assert!(comp_cluster.green > comp_cluster.red && comp_cluster.blue > comp_cluster.red, "SuiteCluster composer={comp_cluster:?}");
    assert!(comp_tess.red > comp_tess.green && comp_tess.red > comp_tess.blue, "SuiteTess composer={comp_tess:?}");
    let scr_cluster = cluster.glass_composer_scrolled_bg();
    assert!(scr_cluster.green > scr_cluster.red && scr_cluster.blue > scr_cluster.red, "SuiteCluster scrolled={scr_cluster:?}");
    let tday = ActivePalette::from_preset_full(ThemePreset::TokyoNightDay, false, false, true, 55);
    let latte = ActivePalette::from_preset_full(ThemePreset::CatppuccinLatte, false, false, true, 55);
    assert_ne!(tday.glass_composer_bg(), latte.glass_composer_bg());
    assert_ne!(tday.glass_composer_border(), latte.glass_composer_border());
}

#[test]
fn menu_tint_preserves_opacity_and_respects_contrast() {
    for contrast in [false, true] {
        for glass in [false, true] {
            let pal = ActivePalette::from_preset_full(ThemePreset::SuiteCockpit, false, contrast, glass, 72);
            let base = pal.glass_surface(pal.popover, 0.90);
            let menu = pal.menu_surface();
            assert_eq!(menu.alpha, base.alpha);
            if contrast || !glass {
                assert_eq!(menu, base);
            } else {
                assert_ne!(menu, base);
            }
        }
    }
}
