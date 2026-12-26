//! Captura de pantalla nativa en Windows vía GDI (`BitBlt`), compresión JPEG y diffing.

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

use base64::Engine as _;
use image::ImageEncoder as _;

use super::diff::compute_rgb_diff_bbox;
use super::types::{ScreenCapture, ScreenDiffCapture};
use super::win_ffi::{
    BI_RGB, BitmapInfo, BitmapInfoHeader, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SRCCOPY, SelectObject, virtual_bounds,
};

struct PrevFrameState {
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
    rgb: Vec<u8>,
}

static PREV_FRAME: OnceLock<Mutex<Option<PrevFrameState>>> = OnceLock::new();

/// Captura la pantalla completa o una región y devuelve el JPEG codificado en Base64.
pub(super) fn capture_screen(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenCapture, String> {
    crate::pc_overlay::begin_pc_action("Observando pantalla")?;
    capture_screen_quiet(max_width, jpeg_quality, region)
}

pub(super) fn capture_screen_quiet(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenCapture, String> {
    let (raw_img, sx, sy, sw, sh) = capture_raw_rgb(region)?;
    encode_rgb_capture(raw_img, sx, sy, sw, sh, max_width, jpeg_quality)
}

/// Captura diferencial de pantalla: devuelve `Unchanged` si cambió menos del 0.15% o recorta
/// la zona alterada cuando ocupa menos del 65% del fotograma.
pub(super) fn capture_screen_diff(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenDiffCapture, String> {
    crate::pc_overlay::begin_pc_action("Observando pantalla")?;
    capture_screen_diff_quiet(max_width, jpeg_quality, region)
}

pub(super) fn capture_screen_diff_quiet(
    max_width: u32,
    jpeg_quality: u8,
    region: Option<(i32, i32, i32, i32)>,
) -> Result<ScreenDiffCapture, String> {
    let (raw_img, sx, sy, sw, sh) = capture_raw_rgb(region)?;
    let curr_rgb = raw_img.as_raw().clone();
    let store = PREV_FRAME.get_or_init(|| Mutex::new(None));
    let diff_info = store.lock().ok().and_then(|guard| {
        let prev = guard.as_ref()?;
        if prev.sx == sx && prev.sy == sy && prev.sw == sw && prev.sh == sh {
            compute_rgb_diff_bbox(&prev.rgb, &curr_rgb, sw as u32, sh as u32, 18)
        } else {
            None
        }
    });
    if let Ok(mut guard) = store.lock() {
        *guard = Some(PrevFrameState {
            sx,
            sy,
            sw,
            sh,
            rgb: curr_rgb,
        });
    }

    if let Some((bx, by, bw, bh, changed_pct)) = diff_info {
        if changed_pct < 0.15 {
            return Ok(ScreenDiffCapture::Unchanged { changed_pct });
        }
        let area_ratio = ((bw as u64) * (bh as u64)) as f64
            / ((sw.max(1) as u64) * (sh.max(1) as u64)) as f64;
        if area_ratio < 0.65 && bw >= 32 && bh >= 32 {
            let cropped = image::imageops::crop_imm(&raw_img, bx, by, bw, bh).to_image();
            let cap = encode_rgb_capture(
                cropped,
                sx + bx as i32,
                sy + by as i32,
                bw as i32,
                bh as i32,
                max_width,
                jpeg_quality,
            )?;
            return Ok(ScreenDiffCapture::Changed {
                capture: cap,
                changed_pct,
                cropped_diff: true,
            });
        }
        let cap = encode_rgb_capture(raw_img, sx, sy, sw, sh, max_width, jpeg_quality)?;
        return Ok(ScreenDiffCapture::Changed {
            capture: cap,
            changed_pct,
            cropped_diff: false,
        });
    }

    let cap = encode_rgb_capture(raw_img, sx, sy, sw, sh, max_width, jpeg_quality)?;
    Ok(ScreenDiffCapture::Changed {
        capture: cap,
        changed_pct: 100.0,
        cropped_diff: false,
    })
}

fn capture_raw_rgb(
    region: Option<(i32, i32, i32, i32)>,
) -> Result<(image::RgbImage, i32, i32, i32, i32), String> {
    let (vx, vy, vw, vh) = virtual_bounds();
    let (sx, sy, sw, sh) = match region {
        Some((rx, ry, rw, rh)) if rw > 16 && rh > 16 => (rx, ry, rw.min(vw), rh.min(vh)),
        _ => (vx, vy, vw, vh),
    };
    if sw <= 0 || sh <= 0 {
        return Err("No active display bounds reported by Windows".into());
    }

    let mut bgra = vec![0u8; (sw as usize) * (sh as usize) * 4];
    unsafe {
        let hdc_screen = GetDC(std::ptr::null_mut());
        if hdc_screen.is_null() {
            return Err("GetDC(screen) failed".into());
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm = CreateCompatibleBitmap(hdc_screen, sw, sh);
        if hdc_mem.is_null() || hbm.is_null() {
            if !hbm.is_null() {
                DeleteObject(hbm);
            }
            if !hdc_mem.is_null() {
                DeleteDC(hdc_mem);
            }
            ReleaseDC(std::ptr::null_mut(), hdc_screen);
            return Err("CreateCompatibleBitmap failed".into());
        }

        let old = SelectObject(hdc_mem, hbm);
        let ok = BitBlt(hdc_mem, 0, 0, sw, sh, hdc_screen, sx, sy, SRCCOPY | CAPTUREBLT);
        if ok != 0 {
            let mut bmi = BitmapInfo {
                bmi_header: BitmapInfoHeader {
                    bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    bi_width: sw,
                    bi_height: -sh,
                    bi_planes: 1,
                    bi_bit_count: 32,
                    bi_compression: BI_RGB,
                    bi_size_image: 0,
                    bi_x_pels_per_meter: 0,
                    bi_y_pels_per_meter: 0,
                    bi_clr_used: 0,
                    bi_clr_important: 0,
                },
                bmi_colors: [0; 3],
            };
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                sh as u32,
                bgra.as_mut_ptr() as *mut c_void,
                &mut bmi,
                DIB_RGB_COLORS,
            );
        }
        SelectObject(hdc_mem, old);
        DeleteObject(hbm);
        DeleteDC(hdc_mem);
        ReleaseDC(std::ptr::null_mut(), hdc_screen);
        if ok == 0 {
            return Err("BitBlt screen capture failed".into());
        }
    }

    let mut rgb_bytes = Vec::with_capacity((sw as usize) * (sh as usize) * 3);
    for px in bgra.chunks_exact(4) {
        rgb_bytes.push(px[2]);
        rgb_bytes.push(px[1]);
        rgb_bytes.push(px[0]);
    }

    let raw_img = image::RgbImage::from_raw(sw as u32, sh as u32, rgb_bytes)
        .ok_or_else(|| "Failed to construct image buffer".to_string())?;
    Ok((raw_img, sx, sy, sw, sh))
}

fn encode_rgb_capture(
    raw_img: image::RgbImage,
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
    max_width: u32,
    jpeg_quality: u8,
) -> Result<ScreenCapture, String> {
    let target_w = max_width.clamp(240, 1920);
    let final_img = if raw_img.width() > target_w {
        let scaled_h = ((raw_img.height() as u64 * target_w as u64) / raw_img.width() as u64)
            .max(1) as u32;
        image::imageops::resize(
            &raw_img,
            target_w,
            scaled_h,
            image::imageops::FilterType::Triangle,
        )
    } else {
        raw_img
    };

    let mut jpg_bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
        &mut jpg_bytes,
        jpeg_quality.clamp(45, 92),
    );
    encoder
        .write_image(
            final_img.as_raw(),
            final_img.width(),
            final_img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| format!("JPEG encode failed: {e}"))?;

    Ok(ScreenCapture {
        base64_data: base64::engine::general_purpose::STANDARD.encode(jpg_bytes),
        mime_type: "image/jpeg".to_string(),
        screen_x: sx,
        screen_y: sy,
        screen_width: sw,
        screen_height: sh,
        image_width: final_img.width(),
        image_height: final_img.height(),
    })
}
