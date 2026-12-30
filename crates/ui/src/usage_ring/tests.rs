//! Pruebas unitarias para la rasterización SVG del módulo `usage_ring`.

use std::sync::Arc;

use super::branding::{rasterize_official_antigravity, rasterize_official_gemini};

#[test]
fn official_gemini_svg_rasterizes_4_colors_and_smooth_edges_at_16px() {
    let renderer = gpui::SvgRenderer::new(Arc::new(gpui::AssetRegistry::default()));
    let img = rasterize_official_gemini(&renderer, 16).expect("16px gemini rasterize");
    assert_eq!(
        img.size(0),
        gpui::Size::new(gpui::DevicePixels(16), gpui::DevicePixels(16))
    );
    let bytes = img.as_bytes(0).expect("frame 0 bytes");
    assert_eq!(bytes.len(), 16 * 16 * 4);
    // GPUI almacena `RenderImage` en formato BGRA.
    let px_at = |x: usize, y: usize| -> (u8, u8, u8, u8) {
        let i = (y * 16 + x) * 4;
        (bytes[i + 2], bytes[i + 1], bytes[i], bytes[i + 3])
    };
    assert_eq!(px_at(0, 0).3, 0, "top-left corner must be transparent");
    assert_eq!(px_at(15, 0).3, 0, "top-right corner must be transparent");
    assert_eq!(px_at(0, 15).3, 0, "bottom-left corner must be transparent");
    assert_eq!(
        px_at(15, 15).3,
        0,
        "bottom-right corner must be transparent"
    );

    assert!(
        px_at(7, 0).3 > 20 || px_at(8, 0).3 > 20,
        "top tip must be visible at y=0"
    );
    assert!(
        px_at(7, 15).3 > 20 || px_at(8, 15).3 > 20,
        "bottom tip must be visible at y=15"
    );
    assert!(
        px_at(0, 7).3 > 20 || px_at(0, 8).3 > 20,
        "left tip must be visible at x=0"
    );
    assert!(
        px_at(15, 7).3 > 20 || px_at(15, 8).3 > 20,
        "right tip must be visible at x=15"
    );

    let partial_alpha = (0..16)
        .flat_map(|y| (0..16).map(move |x| px_at(x, y).3))
        .filter(|&a| (15..220).contains(&a))
        .count();
    assert!(
        partial_alpha >= 20,
        "expected smooth antialiasing, got only {partial_alpha} partial-alpha px"
    );

    let top = px_at(7, 2);
    let left = px_at(2, 8);
    let bottom = px_at(7, 13);
    let right = px_at(13, 8);
    assert!(
        top.0 > top.2 && top.0 > top.1,
        "top tip should be red, got {top:?}"
    );
    assert!(
        left.0 > left.2 && left.1 > left.2,
        "left tip should be yellow, got {left:?}"
    );
    assert!(
        bottom.1 > bottom.0,
        "bottom tip should be green, got {bottom:?}"
    );
    assert!(
        right.2 > right.0,
        "right tip should be blue, got {right:?}"
    );
}

#[test]
fn official_antigravity_svg_rasterizes_multicolor_at_24px() {
    let renderer = gpui::SvgRenderer::new(Arc::new(gpui::AssetRegistry::default()));
    let img = rasterize_official_antigravity(&renderer, 24).expect("24px antigravity rasterize");
    assert_eq!(
        img.size(0),
        gpui::Size::new(gpui::DevicePixels(24), gpui::DevicePixels(24))
    );
    let bytes = img.as_bytes(0).expect("frame 0 bytes");
    let visible = bytes.chunks_exact(4).filter(|px| px[3] > 20).count();
    assert!(visible >= 120 && visible < 24 * 24, "visible={visible}");
    let colorful = bytes
        .chunks_exact(4)
        .filter(|px| {
            px[3] > 60
                && (px[0].abs_diff(px[1]) > 25
                    || px[1].abs_diff(px[2]) > 25
                    || px[0].abs_diff(px[2]) > 25)
        })
        .count();
    assert!(
        colorful >= 60,
        "expected multicolor Google gradient on antigravity icon, got {colorful}/{visible}"
    );
}

#[test]
fn all_provider_svgs_parse_and_rasterize_cleanly_in_gpui() {
    let renderer = gpui::SvgRenderer::new(Arc::new(gpui::AssetRegistry::default()));
    let slugs = [
        "claude",
        "openai",
        "antigravity",
        "gemini",
        "opencode",
        "openrouter",
        "groq",
        "copilot",
        "deepseek",
        "qwen",
        "zhipu",
        "nvidia",
        "meta",
        "mistral",
        "kimi",
        "cohere",
        "baidu",
        "gemma",
        "xai",
    ];
    for slug in slugs {
        let parsed = renderer
            .parse_svg(super::branding::provider_svg_bytes_by_slug(slug))
            .unwrap_or_else(|e| panic!("provider svg `{slug}` failed to parse: {e}"));
        let img = renderer
            .render_parsed(
                &parsed,
                gpui::SvgSize::ExactSize(gpui::Size::new(
                    gpui::DevicePixels(24),
                    gpui::DevicePixels(24),
                )),
            )
            .unwrap_or_else(|e| panic!("provider svg `{slug}` failed to render: {e}"));
        let bytes = img.as_bytes(0).expect("frame 0 bytes");
        let visible = bytes.chunks_exact(4).filter(|px| px[3] > 20).count();
        assert!(
            visible >= 30 && visible < 24 * 24,
            "provider svg `{slug}` rendered abnormally ({visible}/576 visible px)"
        );
    }
}

#[test]
fn quota_rings_rasterize_unclipped_symmetric_circles_at_1x_and_2x() {
    let fg = gpui::Rgba::new(0.95, 0.95, 0.97, 1.0);
    let warn = gpui::Rgba::new(0.96, 0.62, 0.04, 1.0);
    let err = gpui::Rgba::new(0.94, 0.27, 0.27, 1.0);

    for pixels in [20u32, 40u32] {
        let img = super::animations::rasterize_quota_rings_image(
            Some(72.0),
            Some(64.0),
            20.0,
            pixels,
            fg,
            warn,
            err,
        );
        let bytes = img.as_bytes(0).expect("quota ring bytes");
        let side = pixels as usize;
        assert_eq!(bytes.len(), side * side * 4);
        let alpha = |x: usize, y: usize| -> u8 { bytes[(y * side + x) * 4 + 3] };

        // All 4 perimeter border rows/cols must remain transparent (zero clipping).
        for i in 0..side {
            assert_eq!(alpha(i, 0), 0, "top edge clipped at x={i} (size={pixels})");
            assert_eq!(alpha(i, side - 1), 0, "bottom edge clipped at x={i} (size={pixels})");
            assert_eq!(alpha(0, i), 0, "left edge clipped at y={i} (size={pixels})");
            assert_eq!(alpha(side - 1, i), 0, "right edge clipped at y={i} (size={pixels})");
        }

        // Outer ring must have visible antialiased pixels symmetrically inside the bitmap.
        let mid = side / 2;
        let has_top = (1..mid).any(|y| alpha(mid, y) > 120);
        let has_right = (mid..side - 1).any(|x| alpha(x, mid) > 120);
        let has_bottom = (mid..side - 1).any(|y| alpha(mid, y) > 120);
        assert!(
            has_top && has_right && has_bottom,
            "expected continuous outer arc at top/right/bottom (size={pixels})"
        );
        // Center hole stays open (transparent).
        assert_eq!(alpha(mid, mid), 0, "center hole must stay transparent (size={pixels})");
    }
}

#[test]
fn tooltip_orders_active_provider_and_model_windows_first() {
    use super::tooltip::{ordered_provider_slots, ordered_windows_for_provider};
    use orchestrator_core::AgentKind;
    use orchestrator_runtime::accounts::PlanQuotaWindow;

    assert_eq!(ordered_provider_slots(None), [0, 1, 2, 3]);
    assert_eq!(ordered_provider_slots(Some(AgentKind::ClaudeCode)), [0, 1, 2, 3]);
    assert_eq!(ordered_provider_slots(Some(AgentKind::CodexCli)), [1, 0, 2, 3]);
    assert_eq!(ordered_provider_slots(Some(AgentKind::Antigravity)), [2, 0, 1, 3]);
    assert_eq!(ordered_provider_slots(Some(AgentKind::OpenCode)), [3, 0, 1, 2]);

    let windows = vec![
        PlanQuotaWindow {
            label: "Claude and GPT models · Five Hour Limit".into(),
            used_percent: 40.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: Some(300),
        },
        PlanQuotaWindow {
            label: "Gemini Models · Five Hour Limit".into(),
            used_percent: 20.0,
            reset_label: None,
            reset_at_epoch: None,
            window_minutes: Some(300),
        },
    ];
    let ordered = ordered_windows_for_provider(
        AgentKind::Antigravity,
        &windows,
        Some("gemini-4-neon"),
    );
    let labels: Vec<&str> = ordered.iter().map(|w| w.label.as_str()).collect();
    assert_eq!(
        labels,
        vec![
            "Gemini Models · Five Hour Limit",
            "Claude and GPT models · Five Hour Limit",
        ]
    );
}

#[test]
fn cockpit_liquid_logo_rasterizes_unclipped_with_animated_wave() {
    let fg = gpui::Rgba::new(0.95, 0.95, 0.97, 1.0);
    let warn = gpui::Rgba::new(0.96, 0.62, 0.04, 1.0);
    let err = gpui::Rgba::new(0.94, 0.27, 0.27, 1.0);

    for pixels in [22u32, 44u32] {
        // Single-quota mode fills whole mark from bottom to top.
        let img0 = super::liquid_logo::rasterize_liquid_logo_image(
            Some(50.0),
            None,
            0.0,
            0.0,
            pixels,
            fg,
            warn,
            err,
        );
        let img1 = super::liquid_logo::rasterize_liquid_logo_image(
            Some(50.0),
            None,
            0.5,
            1.0,
            pixels,
            fg,
            warn,
            err,
        );
        let b0 = img0.as_bytes(0).expect("frame 0 bytes");
        let b1 = img1.as_bytes(0).expect("frame 1 bytes");
        let side = pixels as usize;
        assert_eq!(b0.len(), side * side * 4);
        let alpha = |b: &[u8], x: usize, y: usize| -> u8 { b[(y * side + x) * 4 + 3] };

        for i in 0..side {
            assert_eq!(alpha(b0, i, 0), 0, "top clipped at x={i}");
            assert_eq!(alpha(b0, i, side - 1), 0, "bottom clipped at x={i}");
            assert_eq!(alpha(b0, 0, i), 0, "left clipped at y={i}");
            assert_eq!(alpha(b0, side - 1, i), 0, "right clipped at y={i}");
        }

        // Single quota at 50%: bottom half has strong liquid, top half stays subtle track.
        let top_opaque = (0..side / 2)
            .flat_map(|y| (0..side).map(move |x| alpha(b0, x, y)))
            .filter(|&a| a > 180)
            .count();
        let bottom_opaque = (side / 2..side)
            .flat_map(|y| (0..side).map(move |x| alpha(b0, x, y)))
            .filter(|&a| a > 180)
            .count();
        assert!(
            bottom_opaque > top_opaque * 2 && bottom_opaque >= 12,
            "expected single-quota liquid in bottom half at 50% (top={top_opaque}, bottom={bottom_opaque}, size={pixels})"
        );
        assert_ne!(b0, b1, "wave phase + slosh should visibly animate frames");

        // Dual-quota mode: top stroke = daily_5h (100%), bottom stroke = weekly (0%).
        let dual_top_full = super::liquid_logo::rasterize_liquid_logo_image(
            Some(100.0),
            Some(0.0),
            0.0,
            0.0,
            pixels,
            fg,
            warn,
            err,
        );
        let dt = dual_top_full.as_bytes(0).expect("dual top bytes");
        let dt_top = (0..side / 2)
            .flat_map(|y| (0..side).map(move |x| alpha(dt, x, y)))
            .filter(|&a| a > 180)
            .count();
        let dt_bottom = (side / 2..side)
            .flat_map(|y| (0..side).map(move |x| alpha(dt, x, y)))
            .filter(|&a| a > 180)
            .count();
        assert!(
            dt_top > dt_bottom * 2 && dt_top >= 12,
            "expected dual-quota top stroke (5h=100%, 7d=0%) filled in top half (top={dt_top}, bottom={dt_bottom}, size={pixels})"
        );

        // Dual-quota mode: top stroke = daily_5h (0%), bottom stroke = weekly (100%).
        let dual_bottom_full = super::liquid_logo::rasterize_liquid_logo_image(
            Some(0.0),
            Some(100.0),
            0.0,
            0.0,
            pixels,
            fg,
            warn,
            err,
        );
        let db = dual_bottom_full.as_bytes(0).expect("dual bottom bytes");
        let db_top = (0..side / 2)
            .flat_map(|y| (0..side).map(move |x| alpha(db, x, y)))
            .filter(|&a| a > 180)
            .count();
        let db_bottom = (side / 2..side)
            .flat_map(|y| (0..side).map(move |x| alpha(db, x, y)))
            .filter(|&a| a > 180)
            .count();
        assert!(
            db_bottom > db_top * 2 && db_bottom >= 12,
            "expected dual-quota bottom stroke (5h=0%, 7d=100%) filled in bottom half (top={db_top}, bottom={db_bottom}, size={pixels})"
        );
    }
}

#[test]
fn cockpit_liquid_logo_area_calibration_matches_percentages() {
    use super::liquid_logo::{LiquidRegion, area_calibrated_level_y, rasterize_liquid_logo_image};

    // 1. Verificación analítica de puntos clave (50% cae dentro de la barra horizontal de cada L).
    let top_50 = area_calibrated_level_y(LiquidRegion::TopStroke, 0.5);
    assert!(
        (top_50 - 15.818).abs() < 0.05,
        "top stroke 50% level_y should be ~15.82 inside [8,20], got {top_50}"
    );
    let bottom_50 = area_calibrated_level_y(LiquidRegion::BottomStroke, 0.5);
    assert!(
        (bottom_50 - 48.182).abs() < 0.05,
        "bottom stroke 50% level_y should be ~48.18 inside [44,56], got {bottom_50}"
    );
    let full_50 = area_calibrated_level_y(LiquidRegion::FullMark, 0.5);
    assert!(
        (full_50 - 32.0).abs() < 0.05,
        "full mark 50% level_y should be 32.0 by symmetry, got {full_50}"
    );

    // 2. Verificación rasterizada en 64px: proporción de píxeles llenos a 25% / 50% / 75%.
    let fg = gpui::Rgba::new(0.95, 0.95, 0.97, 1.0);
    let warn = gpui::Rgba::new(0.96, 0.62, 0.04, 1.0);
    let err = gpui::Rgba::new(0.94, 0.27, 0.27, 1.0);
    let side = 64u32;

    let count_liquid = |d: Option<f32>, w: Option<f32>| -> usize {
        let img = rasterize_liquid_logo_image(d, w, 0.0, 0.0, side, fg, warn, err);
        let bytes = img.as_bytes(0).expect("frame 0 bytes");
        // Track tiene alpha ~56 (0.22*255); líquido tiene alpha >= 160.
        bytes.chunks_exact(4).filter(|px| px[3] > 140).count()
    };

    let full_top = count_liquid(Some(100.0), Some(0.0)) as f32;
    let full_bottom = count_liquid(Some(0.0), Some(100.0)) as f32;
    let full_single = count_liquid(Some(100.0), None) as f32;
    assert!(full_top > 400.0 && full_bottom > 400.0 && full_single > 800.0);

    for pct in [25.0_f32, 50.0, 75.0] {
        let expected = pct / 100.0;

        let top_ratio = count_liquid(Some(pct), Some(0.0)) as f32 / full_top;
        assert!(
            (top_ratio - expected).abs() < 0.09,
            "dual top stroke at {pct}%: expected ~{expected:.2}, got {top_ratio:.3}"
        );

        let bottom_ratio = count_liquid(Some(0.0), Some(pct)) as f32 / full_bottom;
        assert!(
            (bottom_ratio - expected).abs() < 0.09,
            "dual bottom stroke at {pct}%: expected ~{expected:.2}, got {bottom_ratio:.3}"
        );

        let single_ratio = count_liquid(Some(pct), None) as f32 / full_single;
        assert!(
            (single_ratio - expected).abs() < 0.09,
            "single quota at {pct}%: expected ~{expected:.2}, got {single_ratio:.3}"
        );
    }
}

#[test]
fn thinking_ripple_metrics_scale_proportionally_and_hold_visible_paused_frame() {
    use super::animations::thinking_ripple_metrics;

    // Chat (16 px) matches legacy exact geometry: core = 5 px, rings in [6, 16].
    let chat_start = thinking_ripple_metrics(16.0, 0.0, false);
    assert!((chat_start.core_size - 5.0).abs() < 1e-4);
    assert!((chat_start.rings[0].diameter - 6.0).abs() < 1e-4);
    assert!((chat_start.rings[0].inset - 5.0).abs() < 1e-4);
    assert!((chat_start.rings[0].alpha - 1.0).abs() < 1e-4);
    assert!((chat_start.rings[1].diameter - 11.0).abs() < 1e-4);
    assert!((chat_start.rings[1].inset - 2.5).abs() < 1e-4);
    assert!((chat_start.rings[1].alpha - 0.5).abs() < 1e-4);

    // Sidebar (14 px) scales proportionally without ever clipping outside [0, size].
    for step in 0..20 {
        let elapsed = step as f64 * 0.11;
        let sb = thinking_ripple_metrics(14.0, elapsed, false);
        assert!((sb.core_size - 14.0 * (5.0 / 16.0)).abs() < 1e-4);
        for ring in sb.rings {
            assert!(ring.diameter >= 14.0 * 0.375 - 1e-4 && ring.diameter <= 14.0 + 1e-4);
            assert!(ring.inset >= -1e-4 && ring.inset + ring.diameter <= 14.0 + 1e-4);
            assert!(ring.alpha >= 0.0 && ring.alpha <= 1.0);
        }
    }

    // Paused / reduced-motion frame matches iOS & Android static phase (0.35).
    let paused = thinking_ripple_metrics(14.0, 99.0, true);
    assert!((paused.rings[0].alpha - 0.65).abs() < 1e-4);
    assert!((paused.rings[1].alpha - 0.15).abs() < 1e-4);
}
