use super::*;
#[test]
fn saved_indices_and_custom_rgb_round_trip() {
    let shapes = [
        "Bloom", "Orb", "Peak", "Pebble", "Bunny", "Heart", "Diamond", "Bear", "Skipper",
        "Seedling", "Tide", "Comet",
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
                    .all(|(x, y, p)| p[3] == 0 || (x > 0 && x < 127 && y > 0 && y < 127))
            );
            let icon = glyph(Some(&pet.id()), pet.color);
            assert_eq!(icon.get_pixel(64, 64)[3], 0);
            assert!(icon.pixels().any(|p| p[3] == 255));
        }
    }
    for bad in [
        "gato",
        "simple:12:0:abcdef",
        "simple:1:5:123456",
        "simple:1:1:+ffabc",
        "simple:0:0:ff0000:x",
    ] {
        assert_eq!(Simple::parse(bad), None);
    }
}
