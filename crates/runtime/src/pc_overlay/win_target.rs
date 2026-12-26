//! Superficie DIB 32-bit premultiplicada para el resaltado de controles y anotaciones (`pc_annotate`) en Windows.

use std::ffi::c_void;
use std::ptr::null_mut;

use super::cursor_render::{PixelFormat, render_target_highlight_bitmap};
use super::state::PcControlState;
use super::win_ffi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    HWND_TOPMOST, POINT, ReleaseDC, SIZE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
    SelectObject, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, ULW_ALPHA,
    UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE,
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
