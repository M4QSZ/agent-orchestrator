//! Pruebas unitarias de geometría SDF, alfa de borde y renderizado ARGB de la píldora.

use super::*;

#[test]
fn glow_alpha_peaks_at_rim_and_fades_to_zero_inside() {
    let rim = compute_glow_edge_alpha(0, 22, 1.0);
    let mid = compute_glow_edge_alpha(10, 22, 1.0);
    let out = compute_glow_edge_alpha(22, 22, 1.0);
    assert!(rim > 200, "rim={rim}");
    assert!(mid > 10 && mid < rim, "mid={mid}");
    assert_eq!(out, 0);
}

#[test]
fn recognizes_internal_cockpit_overlay_classes() {
    assert!(is_internal_overlay_class(GLOW_WINDOW_CLASS));
    assert!(is_internal_overlay_class(PILL_WINDOW_CLASS));
    assert!(is_internal_overlay_class(TRAY_WINDOW_CLASS));
    assert!(!is_internal_overlay_class("Chrome_WidgetWin_1"));
}

#[test]
fn formats_overlay_subtitle_clearly() {
    assert_eq!(format_overlay_subtitle(""), "IA activa");
    assert_eq!(format_overlay_subtitle("Pulsa Esc para salir"), "IA activa");
    assert_eq!(
        format_overlay_subtitle("  Observando pantalla  "),
        "Observando pantalla"
    );
}

#[test]
fn round_rect_sdf_distinguishes_inside_edge_and_outside_corners() {
    let inside = sd_round_rect(50.0, 25.0, 0.0, 0.0, 100.0, 50.0, 25.0);
    let top_edge = sd_round_rect(50.0, 0.0, 0.0, 0.0, 100.0, 50.0, 25.0);
    let corner_out = sd_round_rect(0.0, 0.0, 0.0, 0.0, 100.0, 50.0, 25.0);
    assert!(inside < -20.0, "inside={inside}");
    assert!(top_edge.abs() < 1e-4, "top_edge={top_edge}");
    assert!(corner_out > 5.0, "corner_out={corner_out}");
}

#[cfg(target_os = "windows")]
#[test]
fn pill_surface_renders_valid_premultiplied_bgra_and_glyphs() {
    let mut ps = unsafe { win_pill::PillSurface::create(1920) }.expect("PillSurface::create");
    unsafe { ps.paint_frame(0, 1.2, false, "Observando pantalla") };
    assert!(
        ps.glyph_pixels.len() > 200,
        "expected rasterized text glyphs, got {}",
        ps.glyph_pixels.len()
    );
    let w = ps.width as usize;
    let h = ps.height as usize;
    let buf = unsafe { std::slice::from_raw_parts(ps.bits, w * h * 4) };
    for px in buf.chunks_exact(4) {
        let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
        assert!(
            b <= a && g <= a && r <= a,
            "invalid premultiplied BGRA ({b},{g},{r},{a})"
        );
    }
    assert_eq!(buf[3], 0, "top-left shadow corner must be transparent");
    let center_a = buf[((h / 2) * w + (w / 2)) * 4 + 3];
    assert!(center_a >= 240, "capsule center alpha={center_a}");

    if let Ok(out_path) = std::env::var("COCKPIT_DUMP_PILL_PNG") {
        let variants: [([u8; 3], bool, &str); 4] = [
            ([18, 20, 26], false, "Observando pantalla"),
            ([242, 244, 248], false, "Clic en (840, 420)"),
            ([18, 20, 26], true, "Escribiendo texto"),
            ([242, 244, 248], false, ""),
        ];
        let pad = 20usize;
        let row_h = h + pad * 2;
        let img_w = (w + pad * 2) as u32;
        let img_h = (row_h * variants.len()) as u32;
        let mut img = image::RgbImage::new(img_w, img_h);
        for (vi, (bg, hovered, action)) in variants.iter().enumerate() {
            unsafe { ps.paint_frame(0, 1.2 + vi as f32 * 0.7, *hovered, action) };
            let buf = unsafe { std::slice::from_raw_parts(ps.bits, w * h * 4) };
            let y_off = vi * row_h;
            for yy in 0..row_h {
                for xx in 0..(w + pad * 2) {
                    img.put_pixel(xx as u32, (y_off + yy) as u32, image::Rgb(*bg));
                }
            }
            for y in 0..h {
                for x in 0..w {
                    let idx = (y * w + x) * 4;
                    let (sb, sg, sr, sa) = (
                        buf[idx] as f32,
                        buf[idx + 1] as f32,
                        buf[idx + 2] as f32,
                        buf[idx + 3] as f32 / 255.0,
                    );
                    let inv = 1.0 - sa;
                    let r = (sr + bg[0] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                    let g = (sg + bg[1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                    let b = (sb + bg[2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                    img.put_pixel((pad + x) as u32, (y_off + pad + y) as u32, image::Rgb([r, g, b]));
                }
            }
        }
        let _ = img.save(&out_path);
    }
}
