//! Superficie DIB 32-bit premultiplicada para el borde luminoso perimetral en Windows.

use std::ffi::c_void;
use std::ptr::null_mut;

use super::state::compute_glow_edge_alpha;
use super::win_ffi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    UpdateLayeredWindow, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, DIB_RGB_COLORS, POINT, SIZE, ULW_ALPHA,
};

pub(super) struct GlowSurface {
    pub width: i32,
    pub height: i32,
    hdc: isize,
    hbm: isize,
    old_obj: isize,
    bits: *mut u8,
    pub phase: f32,
}

impl GlowSurface {
    pub(super) unsafe fn create(width: i32, height: i32) -> Option<Self> {
        unsafe {
            let screen_dc = GetDC(0);
            if screen_dc == 0 {
                return None;
            }
            let hdc = CreateCompatibleDC(screen_dc);
            ReleaseDC(0, screen_dc);
            if hdc == 0 {
                return None;
            }
            let bmi = BITMAPINFO {
                bmi_header: BITMAPINFOHEADER {
                    bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    bi_width: width,
                    bi_height: -height,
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
            let mut bits: *mut c_void = null_mut();
            let hbm = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
            if hbm == 0 || bits.is_null() {
                DeleteDC(hdc);
                return None;
            }
            let old_obj = SelectObject(hdc, hbm);
            std::ptr::write_bytes(bits as *mut u8, 0, (width as usize) * (height as usize) * 4);
            Some(Self {
                width,
                height,
                hdc,
                hbm,
                old_obj,
                bits: bits as *mut u8,
                phase: 0.0,
            })
        }
    }

    pub(super) unsafe fn paint_frame(&mut self, hwnd: isize) {
        unsafe {
            let w = self.width as u32;
            let h = self.height as u32;
            if w < 64 || h < 64 || self.bits.is_null() {
                return;
            }
            self.phase = (self.phase + 0.065) % std::f32::consts::TAU;
            let pulse = 0.5 + 0.5 * self.phase.sin();
            let thick: u32 = 16;
            let slice = std::slice::from_raw_parts_mut(self.bits, (w as usize) * (h as usize) * 4);

            let (accent_hex, glow_hex) = super::state::current_theme_colors();
            let (ar, ag, ab) = super::cursor_render::hex_to_rgb_f32(accent_hex);
            let (gr, gg, gb) = super::cursor_render::hex_to_rgb_f32(glow_hex);

            let paint_px = |buf: &mut [u8], x: u32, y: u32, edge_dist: u32, phase: f32, pulse: f32| {
                let base_alpha = compute_glow_edge_alpha(edge_dist, thick, pulse);
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                if base_alpha == 0 {
                    buf[idx] = 0;
                    buf[idx + 1] = 0;
                    buf[idx + 2] = 0;
                    buf[idx + 3] = 0;
                    return;
                }
                let alpha = ((base_alpha as f32) * 0.72).round() as u8;
                let angle = (x as f32 / w as f32) * std::f32::consts::PI
                    + (y as f32 / h as f32) * std::f32::consts::PI
                    + phase;
                let mix = 0.5 + 0.5 * angle.sin();
                let r = (ar * (1.0 - mix) + gr * mix) * 255.0;
                let g = (ag * (1.0 - mix) + gg * mix) * 255.0;
                let b = (ab * (1.0 - mix) + gb * mix) * 255.0;
                let a_f = alpha as f32 / 255.0;
                buf[idx] = (b * a_f).round() as u8;
                buf[idx + 1] = (g * a_f).round() as u8;
                buf[idx + 2] = (r * a_f).round() as u8;
                buf[idx + 3] = alpha;
            };

            for y in 0..thick.min(h) {
                for x in 0..w {
                    let d = y.min(x).min(w - 1 - x);
                    paint_px(slice, x, y, d, self.phase, pulse);
                }
            }
            for y in h.saturating_sub(thick)..h {
                let dy = h - 1 - y;
                for x in 0..w {
                    let d = dy.min(x).min(w - 1 - x);
                    paint_px(slice, x, y, d, self.phase, pulse);
                }
            }
            let y_start = thick.min(h);
            let y_end = h.saturating_sub(thick);
            for y in y_start..y_end {
                for x in 0..thick.min(w) {
                    paint_px(slice, x, y, x, self.phase, pulse);
                }
                for x in w.saturating_sub(thick)..w {
                    paint_px(slice, x, y, w - 1 - x, self.phase, pulse);
                }
            }

            let dst_pt = POINT { x: 0, y: 0 };
            let src_pt = POINT { x: 0, y: 0 };
            let sz = SIZE {
                cx: self.width,
                cy: self.height,
            };
            let blend = BLENDFUNCTION {
                blend_op: AC_SRC_OVER,
                blend_flags: 0,
                source_constant_alpha: 255,
                alpha_format: AC_SRC_ALPHA,
            };
            let _ = UpdateLayeredWindow(
                hwnd, 0, &dst_pt, &sz, self.hdc, &src_pt, 0, &blend, ULW_ALPHA,
            );
        }
    }
}

impl Drop for GlowSurface {
    fn drop(&mut self) {
        unsafe {
            if self.hdc != 0 {
                if self.old_obj != 0 {
                    SelectObject(self.hdc, self.old_obj);
                }
                if self.hbm != 0 {
                    DeleteObject(self.hbm);
                }
                DeleteDC(self.hdc);
            }
        }
    }
}
