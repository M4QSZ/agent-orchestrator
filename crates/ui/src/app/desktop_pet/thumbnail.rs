//! Reusable vector thumbnails and sprite strips for paired devices.
use super::{beta_raster, simple};
use std::{
    collections::VecDeque,
    sync::{LazyLock, Mutex},
};

// Five columns by two rows. The first nine frames look around a 3x3 grid,
// the tenth is a blink. Paired clients animate locally without pointer traffic.
fn mobile_gaze(id: &str) -> Option<image::RgbaImage> {
    use image::GenericImage;
    let side = 128u32;
    let mut strip = image::RgbaImage::new(side * 5, side * 2);
    if let Some(beta) = beta_raster::BetaDesign::parse(id) {
        for frame in 0..10 {
            let sprite = beta_raster::render_frame(
                beta,
                if frame == 9 { 4 } else { frame as usize },
                frame == 9,
                0,
                false,
                "idle",
                0,
                1,
            );
            strip.copy_from(&sprite, frame % 5 * side, frame / 5 * side).ok()?;
        }
        return Some(strip);
    }
    let pet = simple::Simple::parse(id).or_else(|| simple::Simple::migrate_legacy(id, 0))?;
    for frame in 0..10 {
        let sprite = pet.render(
            if frame == 9 { 4 } else { frame as usize },
            frame == 9,
            0,
            false,
        );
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
    let resolved_id = if let Some(beta) = beta_raster::BetaDesign::parse(id) {
        beta.id()
    } else {
        simple::Simple::parse(id)
            .or_else(|| simple::Simple::migrate_legacy(id, 0))?
            .id()
    };
    let side = 128u32;
    let clip = super::art::desktop_clip(&resolved_id, "walk", false)?;
    let count = clip.frame_count() as u32;
    let mut strip = image::RgbaImage::new(side * 4, side);
    for i in 0..4 {
        let idx = ((i * count) / 4) as usize;
        let mut frame = image::RgbaImage::from_raw(side, side, clip.as_bytes(idx)?.to_vec())?;
        for pixel in frame.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        strip.copy_from(&frame, i * side, 0).ok()?;
    }
    Some(strip)
}

#[test]
fn mobile_walk_is_a_moving_four_frame_strip() {
    for id in ["simple:4:1:f56ba8", "simple:12:0:5984ff", "simple:15:2:15bfa7"] {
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
        if let Some(beta) = beta_raster::BetaDesign::parse(id) {
            beta_raster::glyph(beta, accent)
        } else if simple::Simple::parse(id).is_some() {
            simple::glyph(Some(id), accent)
        } else {
            beta_raster::glyph(beta_raster::BetaDesign::fallback_flat(id, accent), accent)
        }
    } else if let Some(beta) = beta_raster::BetaDesign::parse(id) {
        beta_raster::render_frame(beta, 4, false, 0, false, "idle", 0, 1)
    } else {
        let pet = simple::Simple::parse(id).or_else(|| simple::Simple::migrate_legacy(id, accent))?;
        pet.render(4, false, 0, false)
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
