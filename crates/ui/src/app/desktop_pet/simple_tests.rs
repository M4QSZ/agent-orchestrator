use super::*;

#[test]
fn saved_indices_and_custom_rgb_round_trip() {
    let shapes = [
        "Bloom", "Orb", "Peak", "Pebble", "Bunny", "Heart", "Diamond", "Bear", "Skipper",
        "Seedling", "Tide", "Comet", "Nimbus", "Luma", "Dew", "Mochi",
    ];
    let styles = ["Flight", "Wings", "North star", "Orbit"];
    for (shape, name) in shapes.iter().enumerate() {
        for (eyes, style) in styles.iter().enumerate() {
            let pet = Simple::parse(&format!("simple:{shape}:{eyes}:00AcFE")).unwrap();
            assert_eq!(SHAPES[pet.shape].0, *name);
            assert_eq!(EYES[pet.eyes].0, *style);
            assert_eq!(pet.id(), format!("simple:{shape}:{eyes}:00acfe"));
            assert_eq!(pet.accent(), "#00acfe");
        }
    }
    assert_eq!(Simple::parse("simple:1:4:abcdef"), None);
    assert_eq!(Simple::parse("rana"), None);
}

#[test]
fn eye_styles_are_distinct_even_on_dark_custom_colors() {
    for color in [0x080614, COLORS[0]] {
        let faces: Vec<_> = (0..EYES.len())
            .map(|eyes| {
                Simple {
                    shape: 1,
                    eyes,
                    color,
                }
                .render(4, false, 0, false)
            })
            .collect();
        for (i, image) in faces.iter().enumerate() {
            assert!(!faces[..i].contains(image));
            for x in [50, 78] {
                let eye = image.get_pixel(x, 63)[0];
                let body = image.get_pixel(64, 43)[0];
                // The star has a contrasting center, so sample its rim too.
                let rim = image.get_pixel(x, 68)[0];
                assert!(eye.abs_diff(body).max(rim.abs_diff(body)) > 120);
            }
        }
    }
}

#[test]
fn features_stay_inside_the_silhouette_at_extreme_gazes() {
    for shape in 0..SHAPES.len() {
        let mut mask = Pixmap::new(128, 128).unwrap();
        fill(&mut mask, &outline(shape), Color::WHITE);
        let body = pixels(mask);
        for eyes in 0..EYES.len() {
            let pet = Simple {
                shape,
                eyes,
                color: COLORS[4],
            };
            for look in [0, 2, 6, 8] {
                let frame = pet.render(look, false, 0, false);
                assert!(
                    frame.pixels().zip(body.pixels()).all(|(a, b)| a[3] == b[3]),
                    "shape={shape} eyes={eyes} look={look}"
                );
            }
        }
    }
}

#[test]
fn all_designs_round_trip_and_track_without_clipping() {
    for shape in 0..SHAPES.len() {
        for eyes in 0..EYES.len() {
            let pet = Simple {
                shape,
                eyes,
                color: COLORS[shape % COLORS.len()],
            };
            assert_eq!(Simple::parse(&pet.id()), Some(pet));
            let a = pet.render(0, false, 3, false);
            assert_ne!(a, pet.render(8, false, 3, false));
            assert_ne!(a, pet.render(0, true, 3, false));
            assert!(
                a.enumerate_pixels()
                    .all(|(x, y, p)| p[3] == 0 || (x > 0 && x < 127 && y > 0 && y < 127)),
                "shape={shape} eyes={eyes} clipped against 128x128 frame"
            );
            let icon = glyph(Some(&pet.id()), pet.color);
            assert_eq!(icon.get_pixel(64, 64)[3], 0);
            assert!(icon.pixels().any(|p| p[3] == 255));
        }
    }
    for bad in [
        "gato",
        "simple:16:0:abcdef",
        "simple:1:5:123456",
        "simple:1:1:+ffabc",
        "simple:0:0:ff0000:x",
    ] {
        assert_eq!(Simple::parse(bad), None);
    }
}

#[test]
fn expressive_gestures_and_presets_are_distinct_and_animated() {
    let pet = Simple::parse("simple:12:0:5984ff").unwrap();
    let mut signatures = std::collections::HashSet::new();
    for name in [
        "idle",
        "walk",
        "climb",
        "drag",
        "eat",
        "pet",
        "thinking",
        "permission",
        "error",
        "done",
        "sleep",
        "dizzy",
        "greet",
        "hop-sync",
        "curious",
        "coding",
        "creative",
        "basic",
    ] {
        let clip = animation(pet, name, false, true);
        let (expected_frames, _) = state_spec(name);
        assert!(expected_frames >= 12, "{name} expected smooth >= 12 frames");
        assert_eq!(clip.frame_count(), expected_frames, "{name}");
        assert!(
            (1..clip.frame_count()).any(|i| clip.as_bytes(i) != clip.as_bytes(0)),
            "{name}"
        );
        assert!(
            signatures.insert(clip.as_bytes(0).unwrap().to_vec()),
            "{name} duplicated frame 0"
        );
        for i in 0..clip.frame_count() {
            let bytes = clip.as_bytes(i).unwrap();
            assert_eq!(bytes.len(), 128 * 128 * 4);
            assert!(
                bytes.chunks_exact(4).filter(|c| c[3] > 0).count() > 1000,
                "{name}"
            );
        }
    }
}

#[test]
fn custom_walkers_mirror_and_touch_floor_walls_and_ceiling() {
    for shape in 0..SHAPES.len() {
        let pet = Simple {
            shape,
            eyes: shape % EYES.len(),
            color: COLORS[3],
        };
        let walk = animation(pet, "walk", false, true);
        let left = animation(pet, "walk-left", false, true);
        for i in 0..walk.frame_count() {
            let a = walk.as_bytes(i).unwrap();
            let b = left.as_bytes(i).unwrap();
            for (x, y) in a.chunks_exact(512).zip(b.chunks_exact(512)) {
                assert!(x.chunks_exact(4).eq(y.chunks_exact(4).rev()));
            }
        }
        for (action, edge) in [
            ("walk", 0),
            ("ceiling", 1),
            ("ceiling-right", 1),
            ("wall-left", 2),
            ("wall-right", 3),
        ] {
            let clip = animation(pet, action, false, true);
            let data = clip.as_bytes(0).unwrap();
            assert!(
                (0..128).any(|i| {
                    let n = match edge {
                        0 => 127 * 128 + i,
                        1 => i,
                        2 => i * 128,
                        _ => i * 128 + 127,
                    };
                    data[n * 4 + 3] != 0
                }),
                "{shape} {action}"
            );
        }
    }
}

#[test]
fn smooth_high_fps_frame_counts_timing_and_idle_breathing() {
    assert_eq!(state_spec("paused"), (1, 1300));
    assert_eq!(frame_delay_ms("paused", 0, 1), 1300);
    assert_eq!(frame_delay_ms("done", 0, 20), 44);
    assert_eq!(frame_delay_ms("done", 19, 20), 1400);
    assert_eq!(frame_delay_ms("walk", 0, 12), 38);
    for pose in ["idle", "portrait", "look-0", "look-5", "look-8"] {
        assert_eq!(state_spec(pose), (16, 75), "{pose}");
        assert_eq!(frame_delay_ms(pose, 0, 16), 1150, "{pose}");
        assert_eq!(frame_delay_ms(pose, 1, 16), 80, "{pose}");
        assert_eq!(frame_delay_ms(pose, 2, 16), 105, "{pose}");
        assert_eq!(frame_delay_ms(pose, 3, 16), 80, "{pose}");
        assert_eq!(frame_delay_ms(pose, 4, 16), 75, "{pose}");
        assert_eq!(frame_delay_ms(pose, 15, 16), 75, "{pose}");
    }
    for pose in [
        "walk",
        "climb",
        "drag",
        "eat",
        "pet",
        "thinking",
        "permission",
        "error",
        "done",
        "sleep",
        "dizzy",
        "greet",
        "hop-sync",
        "curious",
        "coding",
        "creative",
        "basic",
    ] {
        assert!(state_spec(pose).0 >= 12, "{pose}");
    }
    for shape in [0, 1, 4, 8, 9, 12, 15] {
        let pet = Simple {
            shape,
            eyes: 0,
            color: COLORS[4],
        };
        for grounded in [false, true] {
            let idle = animation(pet, "idle", false, grounded);
            assert_eq!(idle.frame_count(), 16);
            assert_ne!(idle.as_bytes(0), idle.as_bytes(1), "shape={shape} blink 1");
            assert_ne!(idle.as_bytes(0), idle.as_bytes(3), "shape={shape} blink 2");
            assert_ne!(idle.as_bytes(0), idle.as_bytes(10), "shape={shape} breath");
            let peak = idle.as_bytes(10).unwrap();
            assert!(
                (0..128).all(|x| peak[x * 4 + 3] == 0),
                "shape={shape} grounded={grounded} clipped top edge during idle breath"
            );
        }
    }
}
