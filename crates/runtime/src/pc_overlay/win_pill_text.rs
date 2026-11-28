//! Rasterización GDI anti-aliased de las máscaras de texto para la píldora flotante.

use std::ffi::c_void;
use std::ptr::null_mut;

use super::win_ffi::{
    colorref, utf16_z, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
    DrawTextW, GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor, ANTIALIASED_QUALITY,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD, RECT, TRANSPARENT_BK,
};

pub(super) const TEXT_SLOT_TITLE: u8 = 0;
pub(super) const TEXT_SLOT_SUBTITLE: u8 = 1;
pub(super) const TEXT_SLOT_EXIT: u8 = 2;

/// Rasteriza `"Control PC"`, el subtítulo activo y `"Esc · Salir"` en píxeles `(idx, cov, slot)`.
pub(super) unsafe fn rasterize_pill_glyphs(
    width: i32,
    height: i32,
    scale: f32,
    pad_x: f32,
    pad_t: f32,
    cap_h: f32,
    subtitle: &str,
    out: &mut Vec<(usize, u8, u8)>,
) {
    unsafe {
        out.clear();
        let screen_dc = GetDC(0);
        if screen_dc == 0 {
            return;
        }
        let scratch_dc = CreateCompatibleDC(screen_dc);
        ReleaseDC(0, screen_dc);
        if scratch_dc == 0 {
            return;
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
        let mut scratch_bits: *mut c_void = null_mut();
        let scratch_bm = CreateDIBSection(scratch_dc, &bmi, DIB_RGB_COLORS, &mut scratch_bits, 0, 0);
        if scratch_bm == 0 || scratch_bits.is_null() {
            DeleteDC(scratch_dc);
            return;
        }
        let old_bm = SelectObject(scratch_dc, scratch_bm);
        SetBkMode(scratch_dc, TRANSPARENT_BK);
        SetTextColor(scratch_dc, colorref(255, 255, 255));

        let s = |v: f32| (v * scale).round() as i32;
        let cap_x0 = pad_x;
        let cap_y0 = pad_t;
        let cap_y1 = cap_y0 + cap_h;
        let btn_x0 = cap_x0 + 300.0;
        let btn_x1 = cap_x0 + 382.0;
        let btn_y0 = cap_y0 + 6.0;
        let btn_y1 = cap_y0 + 30.0;

        let font_name = utf16_z("Segoe UI");
        let make_font = |px_h: f32, weight: i32| -> isize {
            let h = -((px_h * scale).round() as i32).max(9);
            CreateFontW(
                h, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, ANTIALIASED_QUALITY, 0, font_name.as_ptr(),
            )
        };

        let f_title = make_font(12.5, FW_SEMIBOLD);
        let f_sub = make_font(12.5, FW_NORMAL);
        let f_exit = make_font(11.5, FW_SEMIBOLD);

        let total_bytes = (width as usize) * (height as usize) * 4;
        let w_usize = width as usize;

        let mut capture_pass = |text: &str, font: isize, mut rc: RECT, flags: u32, slot: u8| {
            if font == 0 || text.is_empty() {
                return;
            }
            std::ptr::write_bytes(scratch_bits as *mut u8, 0, total_bytes);
            let old_f = SelectObject(scratch_dc, font);
            let wide: Vec<u16> = text.encode_utf16().collect();
            DrawTextW(scratch_dc, wide.as_ptr(), wide.len() as i32, &mut rc, flags);
            SelectObject(scratch_dc, old_f);

            let buf = std::slice::from_raw_parts(scratch_bits as *const u8, total_bytes);
            let y0 = rc.top.clamp(0, height) as usize;
            let y1 = rc.bottom.clamp(0, height) as usize;
            let x0 = rc.left.clamp(0, width) as usize;
            let x1 = rc.right.clamp(0, width) as usize;
            for y in y0..y1 {
                let row = y * w_usize;
                for x in x0..x1 {
                    let idx = (row + x) * 4;
                    let cov = buf[idx].max(buf[idx + 1]).max(buf[idx + 2]);
                    if cov > 0 {
                        out.push((idx, cov, slot));
                    }
                }
            }
        };

        capture_pass(
            "Control PC",
            f_title,
            RECT {
                left: s(cap_x0 + 28.0),
                top: s(cap_y0 - 0.5),
                right: s(cap_x0 + 104.0),
                bottom: s(cap_y1 - 0.5),
            },
            DT_SINGLELINE | DT_VCENTER | DT_LEFT,
            TEXT_SLOT_TITLE,
        );
        capture_pass(
            subtitle,
            f_sub,
            RECT {
                left: s(cap_x0 + 118.0),
                top: s(cap_y0 - 0.5),
                right: s(cap_x0 + 292.0),
                bottom: s(cap_y1 - 0.5),
            },
            DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS,
            TEXT_SLOT_SUBTITLE,
        );
        capture_pass(
            "Esc · Salir",
            f_exit,
            RECT {
                left: s(btn_x0),
                top: s(btn_y0 - 0.5),
                right: s(btn_x1),
                bottom: s(btn_y1 - 0.5),
            },
            DT_SINGLELINE | DT_VCENTER | DT_CENTER,
            TEXT_SLOT_EXIT,
        );

        for f in [f_title, f_sub, f_exit] {
            if f != 0 {
                DeleteObject(f);
            }
        }
        SelectObject(scratch_dc, old_bm);
        DeleteObject(scratch_bm);
        DeleteDC(scratch_dc);
    }
}
