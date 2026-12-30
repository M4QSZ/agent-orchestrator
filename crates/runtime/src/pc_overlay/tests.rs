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
    assert!(is_internal_overlay_class(CURSOR_WINDOW_CLASS));
    assert!(is_internal_overlay_class(TARGET_WINDOW_CLASS));
    assert!(!is_internal_overlay_class("Chrome_WidgetWin_1"));
}

#[test]
fn cockpit_cursor_sdf_matches_rounded_arrowhead_and_glow_renders_valid_premul() {
    // Center of arrow body is inside (< 0), far corner is outside (> 0), inner notch is concave.
    assert!(sd_cockpit_cursor(0.28, 0.28) < -0.05);
    assert!(sd_cockpit_cursor(0.95, 0.95) > 0.15);
    assert!(sd_cockpit_cursor(0.75, 0.75) > 0.05);

    let dim = CURSOR_CANVAS_LOGICAL;
    let mut rgba = vec![0u8; (dim * dim * 4) as usize];
    render_cursor_bitmap(
        &mut rgba,
        dim,
        dim,
        1.0,
        CursorRenderParams {
            accent_hex: 0x0EA5E9,
            glow_hex: derive_glow_hex(0x0EA5E9),
            phase: 0.7,
            scale: 1.0,
            tilt_rad: 0.05,
            glow_enabled: true,
            ripple_t: Some(0.35),
            voice_pulse: 0.5,
        },
        PixelFormat::RgbaPremul,
    );
    // All premultiplied RGBA pixels must maintain R,G,B <= A.
    let mut lit_pixels = 0usize;
    for px in rgba.chunks_exact(4) {
        assert!(
            px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3],
            "invalid premul RGBA {:?}",
            px
        );
        if px[3] > 20 {
            lit_pixels += 1;
        }
    }
    assert!(lit_pixels > 200, "expected cursor + glow pixels, got {lit_pixels}");
    // Top-left corner of canvas must remain completely transparent.
    assert_eq!(rgba[3], 0);
    // Under-glow below the arrow body must have non-zero translucent halo.
    let glow_y = (CURSOR_HOTSPOT_LOGICAL + 16.0) as usize;
    let glow_x = (CURSOR_HOTSPOT_LOGICAL + 12.0) as usize;
    let glow_a = rgba[(glow_y * dim as usize + glow_x) * 4 + 3];
    assert!(glow_a > 20, "expected under-glow alpha > 20, got {glow_a}");

    // BGRA layout swaps R and B cleanly.
    let mut bgra = vec![0u8; (dim * dim * 4) as usize];
    render_cursor_bitmap(
        &mut bgra,
        dim,
        dim,
        1.0,
        CursorRenderParams {
            accent_hex: 0xEF4444, // strong red
            glow_hex: derive_glow_hex(0xEF4444),
            ..Default::default()
        },
        PixelFormat::BgraPremul,
    );
    let body_idx = (((CURSOR_HOTSPOT_LOGICAL + 7.0) as usize) * dim as usize
        + ((CURSOR_HOTSPOT_LOGICAL + 7.0) as usize))
        * 4;
    assert!(bgra[body_idx + 2] > bgra[body_idx], "red channel should exceed blue in BGRA");

    if let Ok(out_path) = std::env::var("COCKPIT_DUMP_CURSOR_PNG") {
        let themes: [(u32, [u8; 3]); 5] = [
            (0x5cb3e3, [20, 26, 38]), // Kepler electric blue (matches @shot-2.png)
            (0xa886e8, [26, 24, 41]), // Cockpit violet
            (0x52c4b0, [20, 34, 38]), // Cluster teal
            (0xe08f7c, [36, 25, 28]), // Tess coral
            (0xe0ba60, [22, 23, 32]), // Obliterate amber
        ];
        let tile = (dim * 2) as usize;
        let mut sheet = image::RgbImage::new((tile * themes.len()) as u32, tile as u32);
        let mut tmp = vec![0u8; tile * tile * 4];
        for (ti, (hex, bg)) in themes.iter().enumerate() {
            render_cursor_bitmap(
                &mut tmp,
                tile as u32,
                tile as u32,
                2.0,
                CursorRenderParams {
                    accent_hex: *hex,
                    glow_hex: derive_glow_hex(*hex),
                    phase: 1.0,
                    scale: 1.2,
                    tilt_rad: 0.0,
                    glow_enabled: true,
                    ripple_t: if ti == 0 { Some(0.32) } else { None },
                    voice_pulse: 0.4,
                },
                PixelFormat::RgbaPremul,
            );
            for y in 0..tile {
                for x in 0..tile {
                    let i = (y * tile + x) * 4;
                    let a = tmp[i + 3] as f32 / 255.0;
                    let inv = 1.0 - a;
                    let r = (tmp[i] as f32 + bg[0] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                    let g = (tmp[i + 1] as f32 + bg[1] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                    let b = (tmp[i + 2] as f32 + bg[2] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                    sheet.put_pixel((ti * tile + x) as u32, y as u32, image::Rgb([r, g, b]));
                }
            }
        }
        let _ = sheet.save(&out_path);
    }
}

#[test]
fn cursor_flight_glides_smoothly_and_converts_macos_coordinates() {
    let mut flight = CursorFlight::default();
    flight.set_target(100.0, 100.0, 0, false);
    assert_eq!((flight.cur_x, flight.cur_y), (100.0, 100.0));
    flight.set_target(500.0, 300.0, 1, true);
    flight.step(0.05);
    assert!(flight.cur_x > 100.0 && flight.cur_x < 500.0);
    assert!(flight.ripple_progress().is_some());
    for _ in 0..20 {
        flight.step(0.03);
    }
    assert!((flight.cur_x - 500.0).abs() < 0.5);
    assert!((flight.cur_y - 300.0).abs() < 0.5);

    let (ax, ay, aw, ah) = cg_to_appkit_rect(200.0, 100.0, 96.0, 96.0, 1080.0);
    assert_eq!((ax, ay, aw, ah), (200.0, 884.0, 96.0, 96.0));

    // Speed presets scale cursor flight duration cleanly (Precise > Default > Fastest).
    let mut slow = CursorFlight::default();
    let mut fast = CursorFlight::default();
    slow.set_target_with_speed(0.0, 0.0, 0, false, 0);
    fast.set_target_with_speed(0.0, 0.0, 0, false, 2);
    slow.set_target_with_speed(1000.0, 500.0, 1, true, 0);
    fast.set_target_with_speed(1000.0, 500.0, 1, true, 2);
    assert!(slow.duration_secs > fast.duration_secs * 2.0);

    // Active highlight prefers non-expired annotation_rect over target_rect.
    let mut st = PcControlState::default();
    st.target_rect = Some([10, 20, 100, 40]);
    st.annotation_rect = Some([300, 400, 120, 50]);
    st.annotation_expires_ms = 5_000;
    assert_eq!(st.active_highlight_rect(4_000), Some([300, 400, 120, 50]));
    assert_eq!(st.active_highlight_rect(6_000), Some([10, 20, 100, 40]));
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
fn foreground_guard_and_soft_yield_do_not_lock_paused_state() {
    clear_pc_control_abort();
    assert!(!is_foreground_input_in_flight());
    {
        let _guard = begin_foreground_input_guard();
        assert!(is_foreground_input_in_flight());
        mark_synthetic_input_window(80);
        assert!(is_synthetic_input_active());
    }
    assert!(!is_foreground_input_in_flight());

    clear_user_yield();
    assert!(!is_user_yielding());
    assert!(wait_if_user_yielding(50).is_ok());

    note_user_pointer_activity(250);
    assert!(is_user_yielding());
    let t0 = std::time::Instant::now();
    assert!(wait_if_user_yielding(60).is_ok());
    assert!(t0.elapsed() >= std::time::Duration::from_millis(50));
    assert!(!load_state().paused_by_user);

    // Emergency Esc abort must interrupt wait_if_user_yielding immediately.
    note_user_pointer_activity(1_000);
    abort_pc_control("test esc");
    assert!(wait_if_user_yielding(500).is_err());
    clear_pc_control_abort();
    clear_user_yield();
    assert!(!is_user_yielding());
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
