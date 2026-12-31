//! Superficie DIB 32-bit premultiplicada para el resaltado de controles y anotaciones (`pc_annotate`) en Windows.

use std::ffi::c_void;
use std::ptr::null_mut;

use super::cursor_render::{PixelFormat, render_target_highlight_bitmap};
use super::state::PcControlState;
use super::win_ffi::{
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
    BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, CreateFontW, DIB_RGB_COLORS,
    DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW,
    FW_SEMIBOLD, GetDC, HWND_TOPMOST, POINT, RECT, ReleaseDC, SIZE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, SelectObject, SetBkMode, SetTextColor,
    SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TRANSPARENT_BK, ULW_ALPHA,
    UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE, colorref, utf16_z,
};

pub(super) struct TargetSurface {
    pub width: i32,
    pub height: i32,
    hdc: isize,
    hbm: isize,
    old_obj: isize,
    bits: *mut u8,
}

impl TargetSurface {
    pub(super) unsafe fn create(width: i32, height: i32) -> Option<Self> {
        let w = width.clamp(16, 2048);
        let h = height.clamp(16, 1440);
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
                    bi_width: w,
                    bi_height: -h,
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
            std::ptr::write_bytes(bits as *mut u8, 0, (w as usize) * (h as usize) * 4);
            Some(Self {
                width: w,
                height: h,
                hdc,
                hbm,
                old_obj,
                bits: bits as *mut u8,
            })
        }
    }

    pub(super) unsafe fn paint_frame(
        &mut self,
        hwnd: isize,
        win_x: i32,
        win_y: i32,
        st: &PcControlState,
        phase: f32,
    ) {
        if self.bits.is_null() || hwnd == 0 {
            return;
        }
        let w = self.width as u32;
        let h = self.height as u32;
        let slice =
            unsafe { std::slice::from_raw_parts_mut(self.bits, (w as usize) * (h as usize) * 4) };
        render_target_highlight_bitmap(
            slice,
            w,
            h,
            1.0,
            st.theme_accent_hex,
            st.theme_glow_hex,
            phase,
            PixelFormat::BgraPremul,
        );
        let badge = if !st.annotation_label.trim().is_empty() {
            st.annotation_label.trim()
        } else {
            st.action_label.trim()
        };
        if !badge.is_empty() && self.width >= 68 && self.height >= 26 {
            unsafe {
                self.paint_intent_badge(badge, st.theme_accent_hex);
            }
        }
        let dst_pt = POINT { x: win_x, y: win_y };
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
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                win_x,
                win_y,
                self.width,
                self.height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = UpdateLayeredWindow(
                hwnd, 0, &dst_pt, &sz, self.hdc, &src_pt, 0, &blend, ULW_ALPHA,
            );
        }
    }

    /// Draws a compact dark-glass intent badge chip at the top-left of the target highlight
    /// (`"Clic · Buscar"`, `"Guía · #1"`) so the user sees what Dive In is about to do.
    unsafe fn paint_intent_badge(&mut self, text: &str, accent_hex: u32) {
        let chip_w = (self.width - 12).clamp(56, 220);
        let chip_h = 20i32.min(self.height - 6);
        if chip_h < 14 {
            return;
        }
        let x0 = 6usize;
        let y0 = 4usize;
        let x1 = (x0 + chip_w as usize).min(self.width as usize);
        let y1 = (y0 + chip_h as usize).min(self.height as usize);
        let w_u = self.width as usize;
        let slice = unsafe {
            std::slice::from_raw_parts_mut(self.bits, w_u * (self.height as usize) * 4)
        };
        let ar = ((accent_hex >> 16) & 0xFF) as u8;
        let ag = ((accent_hex >> 8) & 0xFF) as u8;
        let ab = (accent_hex & 0xFF) as u8;
        for y in y0..y1 {
            let is_border_y = y == y0 || y + 1 == y1;
            for x in x0..x1 {
                let is_border = is_border_y || x == x0 || x + 1 == x1;
                let idx = (y * w_u + x) * 4;
                if is_border {
                    // Premultiplied accent rim at alpha ~220
                    slice[idx] = ((ab as u16 * 220) / 255) as u8;
                    slice[idx + 1] = ((ag as u16 * 220) / 255) as u8;
                    slice[idx + 2] = ((ar as u16 * 220) / 255) as u8;
                    slice[idx + 3] = 220;
                } else {
                    // Premultiplied dark slate glass (#0F172A @ alpha 216)
                    slice[idx] = 35;
                    slice[idx + 1] = 19;
                    slice[idx + 2] = 13;
                    slice[idx + 3] = 216;
                }
            }
        }
        unsafe {
            let font_name = utf16_z("Segoe UI");
            let font = CreateFontW(
                -12, 0, 0, 0, FW_SEMIBOLD, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY, 0,
                font_name.as_ptr(),
            );
            if font != 0 {
                let old_f = SelectObject(self.hdc, font);
                SetBkMode(self.hdc, TRANSPARENT_BK);
                SetTextColor(self.hdc, colorref(248, 250, 252));
                let mut rc = RECT {
                    left: (x0 + 6) as i32,
                    top: y0 as i32,
                    right: (x1.saturating_sub(4)) as i32,
                    bottom: y1 as i32,
                };
                let short: String = text.chars().take(28).collect();
                let wide: Vec<u16> = short.encode_utf16().collect();
                DrawTextW(
                    self.hdc,
                    wide.as_ptr(),
                    wide.len() as i32,
                    &mut rc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
                SelectObject(self.hdc, old_f);
                DeleteObject(font);
                // Ensure text pixels have opaque alpha after GDI DrawTextW
                for y in (y0 + 1)..y1.saturating_sub(1) {
                    for x in (x0 + 1)..x1.saturating_sub(1) {
                        let idx = (y * w_u + x) * 4;
                        if slice[idx + 3] == 0 {
                            slice[idx + 3] = 240;
                        }
                    }
                }
            }
        }
    }
}

impl Drop for TargetSurface {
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
