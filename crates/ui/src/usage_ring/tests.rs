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
