//! Reusable thumbnails and sprite strips for paired devices.
use super::{ART, META, decode, simple};
use std::{
    collections::VecDeque,
    sync::{LazyLock, Mutex},
};

// Five columns by two rows. The first nine frames look around a 3x3 grid,
// the tenth is a blink. Paired clients animate locally without pointer traffic.
fn mobile_gaze(id: &str) -> Option<image::RgbaImage> {
    use image::GenericImage;
    let pet = simple::Simple::parse(id);
    let sheet = if pet.is_none() {
        Some(decode(&ART["pets"][id]["atlas"])?)
    } else {
        None
    };
    let side = if pet.is_some() {
        128
    } else {
        META["frame"].as_u64()? as u32
    };
    let mut strip = image::RgbaImage::new(side * 5, side * 2);
    let states = META["states"].as_array()?;
    let idle = states.iter().position(|s| s["id"] == "idle")? as u32;
    for frame in 0..10 {
        let sprite = if let Some(pet) = pet {
            pet.render(
                if frame == 9 { 4 } else { frame as usize },
                frame == 9,
                0,
                false,
            )
        } else {
            let (row, col) = match frame {
                4 => (idle, 0),
                9 => (idle, 3),
                _ => (states.len() as u32 + frame, 0),
            };
            image::imageops::crop_imm(sheet.as_ref()?, col * side, row * side, side, side)
                .to_image()
        };
        strip
            .copy_from(&sprite, frame % 5 * side, frame / 5 * side)
            .ok()?;
    }
    Some(strip)
}

// Four walk frames are cached once per design. Mobile playback uses a local
// clock, so motion never depends on the network snapshot refresh rate.
fn mobile_stride(id: &str) -> Option<image::RgbaImage> {
    use image::GenericImage;
    let pet = simple::Simple::parse(id);
    let side = if pet.is_some() {
        128
    } else {
        META["frame"].as_u64()? as u32
    };
    let sheet = if pet.is_none() {
        Some(decode(&ART["pets"][id]["atlas"])?)
    } else {
        None
    };
    let states = META["states"].as_array()?;
    let row = states.iter().position(|s| s["id"] == "walk")?;
    let count = states[row]["frames"].as_u64()? as u32;
    let mut strip = image::RgbaImage::new(side * 4, side);
    for i in 0..4 {
        let sprite = if pet.is_some() {
            let clip = super::art::desktop_clip(id, "walk", false)?;
            let mut frame = image::RgbaImage::from_raw(side, side, clip.as_bytes((i * count / 4) as usize)?.to_vec())?;
            for pixel in frame.pixels_mut() {
                pixel.0.swap(0, 2);
            }
            frame
        } else {
            image::imageops::crop_imm(
                sheet.as_ref()?,
                i * count / 4 * side,
                row as u32 * side,
                side,
                side,
            )
            .to_image()
        };
        strip.copy_from(&sprite, i * side, 0).ok()?;
    }
    Some(strip)
}

#[test]
fn mobile_walk_is_a_moving_four_frame_strip() {
    for id in ["rana", "simple:4:1:f56ba8"] {
        let strip = mobile_stride(id).unwrap();
        let side = strip.height();
        assert_eq!(strip.width(), side * 4);
        let tile = |i: u32| image::imageops::crop_imm(&strip, i * side, 0, side, side).to_image();
        assert!((1..4).any(|i| tile(i) != tile(0)));
    }
}

// Send transparent thumbnails to paired clients, never the private persona or memory.
pub(in crate::app) fn mobile_icon(id: &str, action: &'static str, accent: u32) -> Option<String> {
    use base64::Engine;
    type Icon = ((String, &'static str, u32), String);
    static ICONS: LazyLock<Mutex<VecDeque<Icon>>> = LazyLock::new(Default::default);
    let key = (
        id.to_owned(),
        action,
        if action == "head" { accent } else { 0 },
    );
    {
        let mut cache = ICONS.lock().ok()?;
        if let Some(index) = cache.iter().position(|(entry, _)| *entry == key) {
            let hit = cache.remove(index)?;
            let icon = hit.1.clone();
            cache.push_back(hit);
            return Some(icon);
        }
    }
    // The render and PNG encoding may be slow. Other paired clients can still read cached frames.
    let sprite = if action == "stride" {
        mobile_stride(id)?
    } else if action == "gaze" {
        mobile_gaze(id)?
    } else if action == "head" {
        simple::glyph(Some(id), accent)
    } else if let Some(pet) = simple::Simple::parse(id) {
        pet.render(4, false, 0, false)
    } else {
        let sheet = decode(&ART["pets"][id]["atlas"])?;
        let row = META["states"]
            .as_array()?
            .iter()
            .position(|s| s["id"] == action)?;
        let side = META["frame"].as_u64()? as u32;
        image::imageops::crop_imm(&sheet, 0, row as u32 * side, side, side).to_image()
    };
    // Filter repeated scanlines across neighboring poses to keep paired snapshots small.
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut bytes = Vec::new();
    let encoder = PngEncoder::new_with_quality(&mut bytes, CompressionType::Best, FilterType::Sub);
    sprite.write_with_encoder(encoder).ok()?;
    let icon = base64::engine::general_purpose::STANDARD.encode(bytes);
    let mut cache = ICONS.lock().ok()?;
    if !cache.iter().any(|(entry, _)| *entry == key) {
        if cache.len() >= 96 {
            cache.pop_front();
        }
        cache.push_back((key, icon.clone()));
    }
    Some(icon)
}
