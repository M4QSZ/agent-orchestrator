//! Each 48px tile has a different silhouette. Trim at the chin, retaining
//! ears, antennae and the full faces of the ghost and octopus.
use super::{ART, META, decode};
use gpui::{
    AnyElement, AppContext as _, DispatchPhase, IntoElement, MouseMoveEvent, Pixels, Point,
    RenderImage, Styled, canvas, px,
};
use image::{Frame, RgbaImage, imageops};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

fn face(id: &str, sheet: &RgbaImage, row: u32, mono: bool) -> RgbaImage {
    // Last included scanline and the visible x range at the bottom of the head.
    let (bottom, chin): (u32, &[(u32, u32)]) = match id {
        "robot" => (32, &[]),
        "estrella" => (34, &[(15, 31), (19, 27)]),
        "brote" => (33, &[(15, 31), (19, 27)]),
        "pato" | "pollito" | "rana" => (32, &[(15, 31), (19, 27)]),
        "pinguino" => (30, &[(15, 31), (19, 27)]),
        "oso" | "panda" => (32, &[(14, 32), (16, 30), (19, 27)]),
        "hongo" => (30, &[(16, 30), (20, 26)]),
        "gato" => (
            30,
            &[(5, 39), (9, 35), (10, 34), (12, 32), (13, 31), (16, 28)],
        ),
        "perro" => (
            30,
            &[(10, 34), (11, 33), (12, 32), (13, 31), (15, 29), (18, 26)],
        ),
        "zorro" => (
            32,
            &[
                (5, 35),
                (5, 35),
                (6, 34),
                (7, 33),
                (8, 32),
                (9, 31),
                (11, 29),
                (14, 26),
            ],
        ),
        "foca" => (
            30,
            &[(10, 34), (11, 33), (12, 32), (13, 31), (15, 29), (19, 25)],
        ),
        "pulpo" | "fantasma" => (
            29,
            &[(11, 35), (12, 34), (13, 33), (15, 31), (17, 29), (20, 26)],
        ),
        _ => (31, &[]),
    };
    let mut tile = imageops::crop_imm(sheet, 0, row * 48, 48, bottom + 1).to_image();
    let mut min_x = 48;
    let mut max_x = 0;
    let mut top = bottom;
    for (x, y, px) in tile.enumerate_pixels_mut() {
        let mask = chin.iter().rev().nth((bottom - y) as usize);
        if mask.is_some_and(|&(l, r)| x < l || x > r)
            || (id == "perro" && x > 35 && y >= 20)
            || (id == "zorro" && x > 35 && y >= 21)
        {
            px[3] = 0;
        }
        if px[3] == 0 {
            continue;
        }
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        top = top.min(y);
        if mono {
            let gray = ((54 * px[0] as u32 + 183 * px[1] as u32 + 19 * px[2] as u32) >> 8) as u8;
            px.0[..3].fill(gray);
        } else {
            px.0.swap(0, 2);
        }
    }
    if min_x > max_x {
        return RgbaImage::new(128, 128);
    }
    let width = max_x + 1 - min_x;
    let height = bottom + 1 - top;
    let side = width.max(height) + 2;
    let mut head = RgbaImage::new(side, side);
    imageops::overlay(
        &mut head,
        &tile,
        i64::from((side - width) / 2) - i64::from(min_x),
        i64::from((side - height) / 2) - i64::from(top),
    );
    imageops::resize(&head, 128, 128, imageops::FilterType::Nearest)
}

pub(crate) fn mobile_head(id: &str, sheet: &RgbaImage) -> Option<RgbaImage> {
    let center = META["states"].as_array()?.len() as u32 + 4;
    let mut head = face(id, sheet, center, false);
    // The GPUI cache uses BGRA. The paired iOS client expects an RGBA PNG.
    for p in head.pixels_mut() {
        p.0.swap(0, 2);
    }
    Some(head)
}

fn frames(id: &str, mono: bool) -> Option<Arc<RenderImage>> {
    type Cache = HashMap<(String, bool), Arc<RenderImage>>;
    static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().ok()?;
    let key = (id.to_owned(), mono);
    if let Some(pic) = cache.get(&key) {
        return Some(pic.clone());
    }
    let sheet = decode(&ART["pets"][id]["atlas"])?;
    let start = META["states"].as_array()?.len() as u32;
    let frames = (start..start + 9)
        .map(|row| Frame::new(face(id, &sheet, row, mono)))
        .collect::<Vec<_>>();
    let image = Arc::new(RenderImage::new(frames));
    cache.insert(key, image.clone());
    Some(image)
}

fn gaze(p: Point<Pixels>, center: Point<Pixels>) -> usize {
    let dx = (p.x - center.x).as_f32();
    let dy = (p.y - center.y).as_f32();
    let dead = (dx.abs().max(dy.abs()) * 0.4).max(6.);
    let axis = |v: f32| {
        if v < -dead {
            0
        } else if v > dead {
            2
        } else {
            1
        }
    };
    axis(dx) + 3 * axis(dy)
}

pub(crate) fn button_head(id: &str, mono: bool, side: f32) -> Option<AnyElement> {
    let pic = frames(id, mono)?;
    Some(
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                let center = bounds.center();
                let looking = gaze(w.mouse_position(), center);
                let _ = w.paint_image(bounds, bounds, Default::default(), 0., pic, looking, false);
                // Listen in capture, including movement outside the button. No idle timer.
                let view = w.current_view();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && gaze(e.position, center) != looking {
                        cx.notify(view);
                    }
                });
            },
        )
        .size(px(side))
        .flex_shrink_0()
        .into_any_element(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use gpui::point;
    #[test]
    fn tracks_all_directions_and_centers_over_button() {
        let center = point(px(250.), px(50.));
        for index in 0..9 {
            let pos = point(
                px(150. + 100. * (index % 3) as f32),
                px(-50. + 100. * (index / 3) as f32),
            );
            assert_eq!(gaze(pos, center), index);
        }
        assert_eq!(gaze(point(px(1200.), px(90.)), center), 5);
    }
    #[test]
    fn each_head_has_directional_eyes_and_transparent_margins() {
        for id in ART["pets"].as_object().unwrap().keys() {
            let pic = frames(id, false).unwrap();
            assert_eq!(pic.frame_count(), 9);
            assert_ne!(pic.as_bytes(3), pic.as_bytes(5), "{id}");
            for i in 0..9 {
                let data = pic.as_bytes(i).unwrap();
                assert!(
                    data.chunks_exact(4).filter(|p| p[3] > 0).count() > 3500,
                    "{id}"
                );
                assert!(
                    data.chunks_exact(4).enumerate().all(|(j, p)| p[3] == 0
                        || (j % 128 > 0 && j % 128 < 127 && j / 128 > 0 && j / 128 < 127)),
                    "{id}"
                );
            }
        }
    }
}
