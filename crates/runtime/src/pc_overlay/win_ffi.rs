//! Declaraciones FFI Win32 (`user32` / `gdi32`) y utilidades compartidas para el overlay.

use std::ffi::c_void;
use std::ptr::null;

use super::state::{TRAY_WINDOW_CLASS, WM_PC_CONTROL_PULSE};

pub(super) const WDA_NONE: u32 = 0x0000_0000;
pub(super) const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;

pub(super) const WS_POPUP: u32 = 0x8000_0000;
pub(super) const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
pub(super) const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub(super) const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub(super) const WS_EX_LAYERED: u32 = 0x0008_0000;
pub(super) const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

pub(super) const SW_HIDE: i32 = 0;
pub(super) const SW_SHOWNOACTIVATE: i32 = 4;

pub(super) const HWND_TOPMOST: isize = -1;
pub(super) const SWP_NOACTIVATE: u32 = 0x0010;
pub(super) const SWP_SHOWWINDOW: u32 = 0x0040;

pub(super) const SM_CXSCREEN: i32 = 0;
pub(super) const SM_CYSCREEN: i32 = 1;
pub(super) const SM_XVIRTUALSCREEN: i32 = 76;
pub(super) const SM_YVIRTUALSCREEN: i32 = 77;
pub(super) const SM_CXVIRTUALSCREEN: i32 = 78;
pub(super) const SM_CYVIRTUALSCREEN: i32 = 79;

pub(super) const WM_DESTROY: u32 = 0x0002;
pub(super) const WM_ERASEBKGND: u32 = 0x0014;
pub(super) const WM_MOUSEACTIVATE: u32 = 0x0021;
pub(super) const WM_SETCURSOR: u32 = 0x0020;
pub(super) const WM_KEYDOWN: usize = 0x0100;
pub(super) const WM_SYSKEYDOWN: usize = 0x0104;
pub(super) const WM_TIMER: u32 = 0x0113;
pub(super) const WM_MOUSEMOVE: u32 = 0x0200;
pub(super) const WM_LBUTTONUP: u32 = 0x0202;
pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;
pub(super) const WM_APP: u32 = 0x8000;
pub(super) const WM_OVERLAY_ACTIVATE: u32 = WM_APP + 201;
pub(super) const WM_OVERLAY_DEACTIVATE: u32 = WM_APP + 202;

pub(super) const MA_NOACTIVATE: isize = 3;
pub(super) const TME_LEAVE: u32 = 0x0000_0002;
pub(super) const WH_KEYBOARD_LL: i32 = 13;
pub(super) const WH_MOUSE_LL: i32 = 14;
pub(super) const VK_RETURN: u32 = 0x0D;
pub(super) const VK_ESCAPE: u32 = 0x1B;
pub(super) const LLKHF_INJECTED: u32 = 0x10;
pub(super) const LLMHF_INJECTED: u32 = 0x01;

pub(super) const ULW_ALPHA: u32 = 0x0000_0002;
pub(super) const AC_SRC_OVER: u8 = 0x00;
pub(super) const AC_SRC_ALPHA: u8 = 0x01;
pub(super) const BI_RGB: u32 = 0;
pub(super) const DIB_RGB_COLORS: u32 = 0;
pub(super) const SMTO_ABORTIFHUNG: u32 = 0x0002;
pub(super) const TRANSPARENT_BK: i32 = 1;
pub(super) const DT_SINGLELINE: u32 = 0x0020;
pub(super) const DT_VCENTER: u32 = 0x0004;
pub(super) const DT_CENTER: u32 = 0x0001;
pub(super) const DT_LEFT: u32 = 0x0000;
pub(super) const DT_END_ELLIPSIS: u32 = 0x8000;
pub(super) const IDC_HAND: usize = 32649;
pub(super) const LOGPIXELSY: i32 = 90;
pub(super) const FW_SEMIBOLD: i32 = 600;
pub(super) const FW_NORMAL: i32 = 400;
pub(super) const ANTIALIASED_QUALITY: u32 = 4;
pub(super) const TIMER_ANIM_ID: usize = 1;

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(crate) struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub(crate) struct MSG {
    pub hwnd: isize,
    pub message: u32,
    pub w_param: usize,
    pub l_param: isize,
    pub time: u32,
    pub pt: POINT,
}

#[repr(C)]
pub(super) struct WNDCLASSEXW {
    pub cb_size: u32,
    pub style: u32,
    pub lpfn_wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
    pub cb_cls_extra: i32,
    pub cb_wnd_extra: i32,
    pub h_instance: isize,
    pub h_icon: isize,
    pub h_cursor: isize,
    pub hbr_background: isize,
    pub lpsz_menu_name: *const u16,
    pub lpsz_class_name: *const u16,
    pub h_icon_sm: isize,
}

#[repr(C)]
pub(super) struct TRACKMOUSEEVENT {
    pub cb_size: u32,
    pub dw_flags: u32,
    pub hwnd_track: isize,
    pub dw_hover_time: u32,
}

#[repr(C)]
pub(super) struct BLENDFUNCTION {
    pub blend_op: u8,
    pub blend_flags: u8,
    pub source_constant_alpha: u8,
    pub alpha_format: u8,
}

#[repr(C)]
pub(super) struct BITMAPINFOHEADER {
    pub bi_size: u32,
    pub bi_width: i32,
    pub bi_height: i32,
    pub bi_planes: u16,
    pub bi_bit_count: u16,
    pub bi_compression: u32,
    pub bi_size_image: u32,
    pub bi_x_pels_per_meter: i32,
    pub bi_y_pels_per_meter: i32,
    pub bi_clr_used: u32,
    pub bi_clr_important: u32,
}

#[repr(C)]
pub(super) struct BITMAPINFO {
    pub bmi_header: BITMAPINFOHEADER,
    pub bmi_colors: [u32; 3],
}

#[repr(C)]
pub(super) struct KBDLLHOOKSTRUCT {
    pub vk_code: u32,
    pub scan_code: u32,
    pub flags: u32,
    pub time: u32,
    pub dw_extra_info: usize,
}

#[repr(C)]
pub(super) struct MSLLHOOKSTRUCT {
    pub pt: POINT,
    pub mouse_data: u32,
    pub flags: u32,
    pub time: u32,
    pub dw_extra_info: usize,
}

/// Devuelve los límites del escritorio virtual multi-monitor `(x, y, w, h)` con fallback al monitor primario.
pub(super) fn virtual_screen_bounds() -> (i32, i32, i32, i32) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if vw >= 640 && vh >= 480 {
            (vx, vy, vw, vh)
        } else {
            (
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN).max(640),
                GetSystemMetrics(SM_CYSCREEN).max(480),
            )
        }
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    pub(super) fn GetModuleHandleW(lpModuleName: *const u16) -> isize;
    pub(super) fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    pub(super) fn CreateWindowExW(
        dwExStyle: u32, lpClassName: *const u16, lpWindowName: *const u16, dwStyle: u32,
        X: i32, Y: i32, nWidth: i32, nHeight: i32, hWndParent: isize, hMenu: isize,
        hInstance: isize, lpParam: *const c_void,
    ) -> isize;
    pub(super) fn DefWindowProcW(hWnd: isize, Msg: u32, wParam: usize, lParam: isize) -> isize;
    pub(crate) fn GetMessageW(lpMsg: *mut MSG, hWnd: isize, min: u32, max: u32) -> i32;
    pub(crate) fn TranslateMessage(lpMsg: *const MSG) -> i32;
    pub(crate) fn DispatchMessageW(lpMsg: *const MSG) -> isize;
    pub(super) fn PostMessageW(hWnd: isize, Msg: u32, wParam: usize, lParam: isize) -> i32;
    pub(super) fn SendMessageTimeoutW(
        hWnd: isize, Msg: u32, wParam: usize, lParam: isize,
        fuFlags: u32, uTimeout: u32, lpdwResult: *mut usize,
    ) -> isize;
    pub(super) fn FindWindowW(lpClassName: *const u16, lpWindowName: *const u16) -> isize;
    pub(super) fn GetSystemMetrics(index: i32) -> i32;
    pub(super) fn SetWindowDisplayAffinity(hWnd: isize, dwAffinity: u32) -> i32;
    pub(super) fn UpdateLayeredWindow(
        hWnd: isize, hdcDst: isize, pptDst: *const POINT, psize: *const SIZE,
        hdcSrc: isize, pptSrc: *const POINT, crKey: u32, pblend: *const BLENDFUNCTION, dwFlags: u32,
    ) -> i32;
    pub(super) fn TrackMouseEvent(lpEventTrack: *mut TRACKMOUSEEVENT) -> i32;
    pub(super) fn DrawTextW(hdc: isize, lpchText: *const u16, cchText: i32, lprc: *mut RECT, format: u32) -> i32;
    pub(super) fn SetTimer(hWnd: isize, nIDEvent: usize, uElapse: u32, lpTimerFunc: isize) -> usize;
    pub(super) fn KillTimer(hWnd: isize, uIDEvent: usize) -> i32;
    pub(super) fn LoadCursorW(hInstance: isize, lpCursorName: usize) -> isize;
    pub(super) fn SetCursor(hCursor: isize) -> isize;
    pub(super) fn SetWindowsHookExW(
        idHook: i32, lpfn: unsafe extern "system" fn(i32, usize, isize) -> isize, hmod: isize, dwThreadId: u32,
    ) -> isize;
    pub(super) fn UnhookWindowsHookEx(hhk: isize) -> i32;
    pub(super) fn CallNextHookEx(hhk: isize, nCode: i32, wParam: usize, lParam: isize) -> isize;
}

mod shared_ffi {
    use std::ffi::c_void;
    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn ShowWindow(hwnd: *mut c_void, cmd_show: i32) -> i32;
        pub fn SetWindowPos(
            hwnd: *mut c_void, hwnd_insert_after: *mut c_void,
            x: i32, y: i32, cx: i32, cy: i32, flags: u32,
        ) -> i32;
        pub fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        pub fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        pub fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        pub fn DeleteDC(hdc: *mut c_void) -> i32;
        pub fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
        pub fn DeleteObject(ho: *mut c_void) -> i32;
    }
}

#[allow(non_snake_case)]
pub(super) unsafe fn ShowWindow(hwnd: isize, cmd_show: i32) -> i32 {
    unsafe { shared_ffi::ShowWindow(hwnd as *mut c_void, cmd_show) }
}
#[allow(non_snake_case)]
pub(super) unsafe fn SetWindowPos(
    hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32,
) -> i32 {
    unsafe { shared_ffi::SetWindowPos(hwnd as *mut c_void, after as *mut c_void, x, y, cx, cy, flags) }
}
#[allow(non_snake_case)]
pub(super) unsafe fn GetDC(hwnd: isize) -> isize {
    unsafe { shared_ffi::GetDC(hwnd as *mut c_void) as isize }
}
#[allow(non_snake_case)]
pub(super) unsafe fn ReleaseDC(hwnd: isize, hdc: isize) -> i32 {
    unsafe { shared_ffi::ReleaseDC(hwnd as *mut c_void, hdc as *mut c_void) }
}
#[allow(non_snake_case)]
pub(super) unsafe fn CreateCompatibleDC(hdc: isize) -> isize {
    unsafe { shared_ffi::CreateCompatibleDC(hdc as *mut c_void) as isize }
}
#[allow(non_snake_case)]
pub(super) unsafe fn DeleteDC(hdc: isize) -> i32 {
    unsafe { shared_ffi::DeleteDC(hdc as *mut c_void) }
}
#[allow(non_snake_case)]
pub(super) unsafe fn SelectObject(hdc: isize, h: isize) -> isize {
    unsafe { shared_ffi::SelectObject(hdc as *mut c_void, h as *mut c_void) as isize }
}
#[allow(non_snake_case)]
pub(super) unsafe fn DeleteObject(ho: isize) -> i32 {
    unsafe { shared_ffi::DeleteObject(ho as *mut c_void) }
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub(super) fn CreateDIBSection(
        hdc: isize, pbmi: *const BITMAPINFO, usage: u32,
        ppvBits: *mut *mut c_void, hSection: isize, offset: u32,
    ) -> isize;
    pub(super) fn SetBkMode(hdc: isize, mode: i32) -> i32;
    pub(super) fn SetTextColor(hdc: isize, color: u32) -> u32;
    pub(super) fn CreateFontW(
        cHeight: i32, cWidth: i32, cEscapement: i32, cOrientation: i32, cWeight: i32,
        bItalic: u32, bUnderline: u32, bStrikeOut: u32, iCharSet: u32, iOutPrecision: u32,
        iClipPrecision: u32, iQuality: u32, iPitchAndFamily: u32, pszFaceName: *const u16,
    ) -> isize;
    pub(super) fn GetDeviceCaps(hdc: isize, index: i32) -> i32;
}

pub(super) fn utf16_z(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// Convierte RGB a `COLORREF` de Win32 (`0x00BBGGRR`).
pub(super) fn colorref(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub(super) fn send_pulse_to_tray() -> bool {
    let cls = utf16_z(TRAY_WINDOW_CLASS);
    unsafe {
        let tray = FindWindowW(cls.as_ptr(), null());
        if tray == 0 {
            return false;
        }
        let mut res: usize = 0;
        SendMessageTimeoutW(
            tray, WM_PC_CONTROL_PULSE, 0, 0, SMTO_ABORTIFHUNG, 250, &mut res,
        ) != 0
    }
}

pub(super) fn post_to_tray(msg: u32) {
    let cls = utf16_z(TRAY_WINDOW_CLASS);
    unsafe {
        let tray = FindWindowW(cls.as_ptr(), null());
        if tray != 0 {
            let _ = PostMessageW(tray, msg, 0, 0);
        }
    }
}

pub(super) fn set_capture_exclusion(hwnd: isize, exclude: bool) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let affinity = if exclude { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        let _ = SetWindowDisplayAffinity(hwnd, affinity);
    }
}
