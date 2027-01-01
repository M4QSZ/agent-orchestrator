//! Superficie DIB 32-bit premultiplicada para el cursor animado con resplandor en Windows.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::time::Instant;

use super::cursor_render::{
    CURSOR_CANVAS_LOGICAL, CURSOR_HOTSPOT_LOGICAL, CursorFlight, CursorRenderParams, PixelFormat,
    render_cursor_bitmap,
};
use super::state::PcControlState;
use super::win_ffi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    GetDeviceCaps, HWND_TOPMOST, LOGPIXELSY, POINT, ReleaseDC, SIZE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, SelectObject, SetWindowDisplayAffinity, SetWindowPos,
    ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE,
};

pub(super) struct CursorSurface {
    pub size: i32,
    dpi_scale: f32,
    hdc: isize,
    hbm: isize,
    old_obj: isize,
    bits: *mut u8,
    flight: CursorFlight,
    flight_init: bool,
    shown: bool,
    last_topmost: Instant,
    last_tick: Instant,
}

impl CursorSurface {
    pub(super) unsafe fn create() -> Option<Self> {
        unsafe {
            let screen_dc = GetDC(0);
            if screen_dc == 0 {
                return None;
            }
            let dpi = GetDeviceCaps(screen_dc, LOGPIXELSY);
            let dpi_scale = if dpi >= 96 { (dpi as f32 / 96.0).clamp(1.0, 3.0) } else { 1.0 };
            let size = ((CURSOR_CANVAS_LOGICAL as f32) * dpi_scale).round() as i32;
            let hdc = CreateCompatibleDC(screen_dc);
            ReleaseDC(0, screen_dc);
            if hdc == 0 {
                return None;
            }
            let bmi = BITMAPINFO {
                bmi_header: BITMAPINFOHEADER {
                    bi_size: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    bi_width: size,
                    bi_height: -size,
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
            std::ptr::write_bytes(bits as *mut u8, 0, (size as usize) * (size as usize) * 4);
            Some(Self {
                size,
                dpi_scale,
                hdc,
                hbm,
                old_obj,
                bits: bits as *mut u8,
                flight: CursorFlight::default(),
                flight_init: false,
                shown: false,
                last_topmost: Instant::now(),
                last_tick: Instant::now(),
            })
        }
    }

    pub(super) fn mark_hidden(&mut self) {
        self.shown = false;
        self.flight_init = false;
    }

    pub(super) unsafe fn paint_frame(&mut self, hwnd: isize, st: &PcControlState, phase: f32) {
        if self.bits.is_null() || hwnd == 0 {
            return;
        }
        let dt = self.last_tick.elapsed().as_secs_f32().clamp(0.004, 0.1);
        self.last_tick = Instant::now();
        self.flight.set_target_with_speed(
            st.cursor_x as f32,
            st.cursor_y as f32,
            st.click_seq,
            self.flight_init,
            st.speed_preset,
        );
        self.flight_init = true;
        self.flight.step(dt);

        let dim = self.size as u32;
        let slice =
            unsafe { std::slice::from_raw_parts_mut(self.bits, (dim as usize) * (dim as usize) * 4) };
        render_cursor_bitmap(
            slice,
            dim,
            dim,
            self.dpi_scale,
            CursorRenderParams {
                accent_hex: st.theme_accent_hex,
                glow_hex: st.theme_glow_hex,
                phase,
                scale: self.flight.click_scale(),
                tilt_rad: self.flight.tilt_rad,
                glow_enabled: st.cursor_glow_enabled,
                ripple_t: self.flight.ripple_progress(),
                voice_pulse: if st.voice_active {
                    0.5 + 0.5 * (phase * 2.0).sin()
                } else {
                    0.0
                },
            },
            PixelFormat::BgraPremul,
        );

        let hot = CURSOR_HOTSPOT_LOGICAL * self.dpi_scale;
        let win_x = (self.flight.cur_x - hot).round() as i32;
        let win_y = (self.flight.cur_y - hot).round() as i32;
        let dst_pt = POINT { x: win_x, y: win_y };
        let src_pt = POINT { x: 0, y: 0 };
        let sz = SIZE {
            cx: self.size,
            cy: self.size,
        };
        let blend = BLENDFUNCTION {
            blend_op: AC_SRC_OVER,
            blend_flags: 0,
            source_constant_alpha: 255,
            alpha_format: AC_SRC_ALPHA,
        };
        unsafe {
            // UpdateLayeredWindow moves & composites atomically in one DWM transaction (zero jitter).
            // Only assert HWND_TOPMOST / capture-exclusion on first show or periodic z-order refresh.
            let need_topmost = !self.shown || self.last_topmost.elapsed().as_millis() >= 1_500;
            let _ = UpdateLayeredWindow(
                hwnd, 0, &dst_pt, &sz, self.hdc, &src_pt, 0, &blend, ULW_ALPHA,
            );
            if need_topmost {
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    win_x,
                    win_y,
                    self.size,
                    self.size,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if !self.shown {
                    let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    self.shown = true;
                }
                self.last_topmost = Instant::now();
            }
        }
    }
}

impl Drop for CursorSurface {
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
