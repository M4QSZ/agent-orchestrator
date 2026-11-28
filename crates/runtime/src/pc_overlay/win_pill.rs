//! Superficie ARGB 32-bit de la píldora flotante `"Control PC"` renderizada con SDF.

use std::ffi::c_void;
use std::ptr::null_mut;

use super::state::{format_overlay_subtitle, sd_round_rect};
use super::win_ffi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, GetDeviceCaps, ReleaseDC,
    SelectObject, UpdateLayeredWindow, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, LOGPIXELSY, POINT, SIZE, ULW_ALPHA,
};
use super::win_pill_text::{
    rasterize_pill_glyphs, TEXT_SLOT_EXIT, TEXT_SLOT_SUBTITLE, TEXT_SLOT_TITLE,
};

#[inline]
fn blend_over(dst: &mut [f32; 4], sr: f32, sg: f32, sb: f32, sa: f32) {
    if sa <= 0.0 {
        return;
    }
    let sa = sa.clamp(0.0, 1.0);
    let inv = 1.0 - sa;
    dst[0] = sr * sa + dst[0] * inv;
    dst[1] = sg * sa + dst[1] * inv;
    dst[2] = sb * sa + dst[2] * inv;
    dst[3] = sa + dst[3] * inv;
}

/// Píldora flotante monocromática (`#141418`, borde 1px `#ffffff24`) sobre `UpdateLayeredWindow`.
pub(super) struct PillSurface {
    pub(super) width: i32,
    pub(super) height: i32,
    pub(super) screen_w: i32,
    scale: f32,
    pub(super) win_x: i32,
    pub(super) win_y: i32,
    hdc: isize,
    hbm: isize,
    old_obj: isize,
    pub(super) bits: *mut u8,
    cached_subtitle: String,
    pub(super) glyph_pixels: Vec<(usize, u8, u8)>,
}

impl PillSurface {
    const PAD_X: f32 = 14.0;
    const PAD_T: f32 = 8.0;
    const PAD_B: f32 = 18.0;
    const CAP_W: f32 = 388.0;
    const CAP_H: f32 = 36.0;

    pub(super) unsafe fn create(screen_w: i32) -> Option<Self> {
        unsafe {
            let screen_dc = GetDC(0);
            if screen_dc == 0 {
                return None;
            }
            let dpi = GetDeviceCaps(screen_dc, LOGPIXELSY).max(96);
            let mut scale = dpi as f32 / 96.0;
            let logical_w = Self::CAP_W + Self::PAD_X * 2.0;
            let logical_h = Self::CAP_H + Self::PAD_T + Self::PAD_B;
            let max_w = (screen_w - 16).max(300) as f32;
            if logical_w * scale > max_w {
                scale = max_w / logical_w;
            }
            let width = (logical_w * scale).round() as i32;
            let height = (logical_h * scale).round() as i32;
            let win_x = ((screen_w - width) / 2).max(4);
            let win_y = ((12.0 - Self::PAD_T) * scale).round().max(0.0) as i32;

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
                screen_w,
                scale,
                win_x,
                win_y,
                hdc,
                hbm,
                old_obj,
                bits: bits as *mut u8,
                cached_subtitle: String::new(),
                glyph_pixels: Vec::new(),
            })
        }
    }

    pub(super) unsafe fn paint_frame(&mut self, hwnd: isize, phase: f32, hovered: bool, action_label: &str) {
        unsafe {
            if self.bits.is_null() || self.width <= 0 || self.height <= 0 {
                return;
            }
            let subtitle = format_overlay_subtitle(action_label);
            if subtitle != self.cached_subtitle || self.glyph_pixels.is_empty() {
                self.cached_subtitle = subtitle.clone();
                rasterize_pill_glyphs(
                    self.width,
                    self.height,
                    self.scale,
                    Self::PAD_X,
                    Self::PAD_T,
                    Self::CAP_H,
                    &subtitle,
                    &mut self.glyph_pixels,
                );
            }

            let w = self.width as usize;
            let h = self.height as usize;
            let sc = self.scale;
            let cap_x0 = Self::PAD_X * sc;
            let cap_y0 = Self::PAD_T * sc;
            let cap_x1 = (Self::PAD_X + Self::CAP_W) * sc;
            let cap_y1 = (Self::PAD_T + Self::CAP_H) * sc;
            let cap_r = (Self::CAP_H * 0.5) * sc;

            let btn_x0 = (Self::PAD_X + 300.0) * sc;
            let btn_y0 = (Self::PAD_T + 6.0) * sc;
            let btn_x1 = (Self::PAD_X + 382.0) * sc;
            let btn_y1 = (Self::PAD_T + 30.0) * sc;
            let btn_r = 12.0 * sc;

            let div_x = (Self::PAD_X + 108.0) * sc;
            let div_y0 = (Self::PAD_T + 11.0) * sc;
            let div_y1 = (Self::PAD_T + 25.0) * sc;

            let bx = (Self::PAD_X + 17.5) * sc;
            let by = (Self::PAD_T + 18.0) * sc;
            let pulse = 0.5 + 0.5 * phase.sin();
            let halo_r = (6.5 + 1.0 * pulse) * sc;
            let core_r = 3.2 * sc;

            let sh_dy = 5.0 * sc;
            let sh_blur = 12.0 * sc;
            let sh2_dy = 1.5 * sc;
            let sh2_blur = 4.0 * sc;
            let rim_w = (1.0 * sc).max(1.0);

            let slice = std::slice::from_raw_parts_mut(self.bits, w * h * 4);

            for y in 0..h {
                let py = y as f32 + 0.5;
                let row = y * w;
                for x in 0..w {
                    let px = x as f32 + 0.5;
                    let mut acc = [0.0f32; 4];

                    let d_sh = sd_round_rect(px, py - sh_dy, cap_x0, cap_y0, cap_x1, cap_y1, cap_r);
                    if d_sh < sh_blur {
                        let t = (1.0 - d_sh.max(0.0) / sh_blur).clamp(0.0, 1.0);
                        blend_over(&mut acc, 0.0, 0.0, 0.0, t * t * 0.36);
                    }
                    let d_sh2 = sd_round_rect(px, py - sh2_dy, cap_x0, cap_y0, cap_x1, cap_y1, cap_r);
                    if d_sh2 < sh2_blur {
                        let t = (1.0 - d_sh2.max(0.0) / sh2_blur).clamp(0.0, 1.0);
                        blend_over(&mut acc, 0.0, 0.0, 0.0, t * t * 0.22);
                    }

                    let d_cap = sd_round_rect(px, py, cap_x0, cap_y0, cap_x1, cap_y1, cap_r);
                    let cap_cov = (0.5 - d_cap).clamp(0.0, 1.0);
                    if cap_cov > 0.0 {
                        blend_over(&mut acc, 20.0, 20.0, 24.0, cap_cov * 0.96);

                        let inner_cov = (0.5 - (d_cap + rim_w)).clamp(0.0, 1.0);
                        let rim_cov = (cap_cov - inner_cov).clamp(0.0, 1.0);
                        if rim_cov > 0.0 {
                            let border_a = if hovered { 0.20 } else { 0.12 + 0.05 * pulse };
                            blend_over(&mut acc, 255.0, 255.0, 255.0, rim_cov * border_a);
                        }

                        let bdist = (px - bx).hypot(py - by);
                        if bdist < halo_r {
                            let ht = 1.0 - bdist / halo_r;
                            blend_over(&mut acc, 244.0, 244.0, 245.0, ht * ht * (0.12 + 0.10 * pulse));
                        }
                        let core_cov = (0.5 - (bdist - core_r)).clamp(0.0, 1.0);
                        if core_cov > 0.0 {
                            blend_over(&mut acc, 244.0, 244.0, 245.0, core_cov * (0.68 + 0.32 * pulse));
                        }

                        if py >= div_y0 && py <= div_y1 && (px - div_x).abs() <= 0.5 * sc.max(1.0) {
                            blend_over(&mut acc, 255.0, 255.0, 255.0, 0.14);
                        }

                        if px >= btn_x0 - 1.5 && px <= btn_x1 + 1.5 && py >= btn_y0 - 1.5 && py <= btn_y1 + 1.5 {
                            let d_btn = sd_round_rect(px, py, btn_x0, btn_y0, btn_x1, btn_y1, btn_r);
                            let b_cov = (0.5 - d_btn).clamp(0.0, 1.0);
                            if b_cov > 0.0 {
                                let fill_a = if hovered { 0.15 } else { 0.07 };
                                blend_over(&mut acc, 255.0, 255.0, 255.0, b_cov * fill_a);
                                let b_in = (0.5 - (d_btn + rim_w)).clamp(0.0, 1.0);
                                let b_rim = (b_cov - b_in).clamp(0.0, 1.0);
                                if b_rim > 0.0 {
                                    let stroke_a = if hovered { 0.24 } else { 0.12 };
                                    blend_over(&mut acc, 255.0, 255.0, 255.0, b_rim * stroke_a);
                                }
                            }
                        }
                    }

                    let idx = (row + x) * 4;
                    let a_u8 = (acc[3].clamp(0.0, 1.0) * 255.0).round() as u8;
                    let max_c = a_u8 as f32;
                    slice[idx] = acc[2].round().clamp(0.0, max_c) as u8;
                    slice[idx + 1] = acc[1].round().clamp(0.0, max_c) as u8;
                    slice[idx + 2] = acc[0].round().clamp(0.0, max_c) as u8;
                    slice[idx + 3] = a_u8;
                }
            }

            for &(idx, cov, slot) in &self.glyph_pixels {
                let (tr, tg, tb) = match slot {
                    TEXT_SLOT_TITLE => (244.0f32, 244.0f32, 245.0f32),
                    TEXT_SLOT_SUBTITLE => (161.0f32, 161.0f32, 170.0f32),
                    TEXT_SLOT_EXIT if hovered => (255.0f32, 255.0f32, 255.0f32),
                    TEXT_SLOT_EXIT => (212.0f32, 212.0f32, 216.0f32),
                    _ => (244.0f32, 244.0f32, 245.0f32),
                };
                let sa = cov as f32 / 255.0;
                let inv = 1.0 - sa;
                let out_a = (sa * 255.0 + slice[idx + 3] as f32 * inv).round().clamp(0.0, 255.0) as u8;
                let max_c = out_a as f32;
                slice[idx] = (tb * sa + slice[idx] as f32 * inv).round().clamp(0.0, max_c) as u8;
                slice[idx + 1] = (tg * sa + slice[idx + 1] as f32 * inv).round().clamp(0.0, max_c) as u8;
                slice[idx + 2] = (tr * sa + slice[idx + 2] as f32 * inv).round().clamp(0.0, max_c) as u8;
                slice[idx + 3] = out_a;
            }

            if hwnd != 0 {
                let dst_pt = POINT { x: self.win_x, y: self.win_y };
                let src_pt = POINT { x: 0, y: 0 };
                let sz = SIZE { cx: self.width, cy: self.height };
                let blend = BLENDFUNCTION {
                    blend_op: AC_SRC_OVER,
                    blend_flags: 0,
                    source_constant_alpha: 255,
                    alpha_format: AC_SRC_ALPHA,
                };
                let _ = UpdateLayeredWindow(hwnd, 0, &dst_pt, &sz, self.hdc, &src_pt, 0, &blend, ULW_ALPHA);
            }
        }
    }
}

impl Drop for PillSurface {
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
