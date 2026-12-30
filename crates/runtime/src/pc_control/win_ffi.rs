//! Declaraciones FFI de Win32 (`user32` y `gdi32`), estructuras C y métricas virtuales de pantalla.

use std::ffi::c_void;
use std::sync::Once;

static DPI_INIT: Once = Once::new();

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(super) struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub(super) struct BitmapInfoHeader {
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
pub(super) struct BitmapInfo {
    pub bmi_header: BitmapInfoHeader,
    pub bmi_colors: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct MouseInput {
    pub dx: i32,
    pub dy: i32,
    pub mouse_data: u32,
    pub dw_flags: u32,
    pub time: u32,
    pub dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct KeybdInput {
    pub w_vk: u16,
    pub w_scan: u16,
    pub dw_flags: u32,
    pub time: u32,
    pub dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) union InputUnion {
    pub mi: MouseInput,
    pub ki: KeybdInput,
    pub _pad: [u64; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Input {
    pub r#type: u32,
    pub u: InputUnion,
}

pub(super) const SM_CXSCREEN: i32 = 0;
pub(super) const SM_CYSCREEN: i32 = 1;
pub(super) const SM_XVIRTUALSCREEN: i32 = 76;
pub(super) const SM_YVIRTUALSCREEN: i32 = 77;
pub(super) const SM_CXVIRTUALSCREEN: i32 = 78;
pub(super) const SM_CYVIRTUALSCREEN: i32 = 79;

pub(super) const SRCCOPY: u32 = 0x00CC_0020;
pub(super) const CAPTUREBLT: u32 = 0x4000_0000;
pub(super) const BI_RGB: u32 = 0;
pub(super) const DIB_RGB_COLORS: u32 = 0;

pub(super) const INPUT_MOUSE: u32 = 0;
pub(super) const INPUT_KEYBOARD: u32 = 1;

pub(super) const MOUSEEVENTF_MOVE: u32 = 0x0001;
pub(super) const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
pub(super) const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
pub(super) const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
pub(super) const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
pub(super) const MOUSEEVENTF_WHEEL: u32 = 0x0800;
pub(super) const MOUSEEVENTF_VIRTUALDESK: u32 = 0x4000;
pub(super) const MOUSEEVENTF_ABSOLUTE: u32 = 0x8000;

pub(super) const KEYEVENTF_KEYUP: u32 = 0x0002;
pub(super) const KEYEVENTF_UNICODE: u32 = 0x0004;

pub(super) const SW_HIDE: i32 = 0;
pub(super) const SW_RESTORE: i32 = 9;
pub(super) const SWP_NOSIZE: u32 = 0x0001;
pub(super) const SWP_NOMOVE: u32 = 0x0002;
pub(super) const SWP_NOZORDER: u32 = 0x0004;
pub(super) const SWP_NOACTIVATE: u32 = 0x0010;
pub(super) const SWP_HIDEWINDOW: u32 = 0x0080;

pub(super) const EVENT_OBJECT_CREATE: u32 = 0x8000;
pub(super) const EVENT_OBJECT_SHOW: u32 = 0x8002;
pub(super) const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
pub(super) const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;
pub(super) const OBJID_WINDOW: i32 = 0;
pub(super) const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;

#[repr(C)]
pub(super) struct ProcessEntry32W {
    pub dw_size: u32,
    pub cnt_usage: u32,
    pub th32_process_id: u32,
    pub th32_default_heap_id: usize,
    pub th32_module_id: u32,
    pub cnt_threads: u32,
    pub th32_parent_process_id: u32,
    pub pc_pri_class_base: i32,
    pub dw_flags: u32,
    pub sz_exe_file: [u16; 260],
}

pub(super) type WinEventProc = unsafe extern "system" fn(
    h_win_event_hook: *mut c_void,
    event: u32,
    hwnd: *mut c_void,
    id_object: i32,
    id_child: i32,
    dw_event_thread: u32,
    dwms_event_time: u32,
);

#[link(name = "user32")]
unsafe extern "system" {
    pub(super) fn SetProcessDPIAware() -> i32;
    pub(super) fn GetSystemMetrics(index: i32) -> i32;
    pub(super) fn GetDC(hwnd: *mut c_void) -> *mut c_void;
    pub(super) fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    pub(super) fn EnumWindows(
        cb: unsafe extern "system" fn(*mut c_void, isize) -> i32,
        lparam: isize,
    ) -> i32;
    pub(super) fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    pub(super) fn IsIconic(hwnd: *mut c_void) -> i32;
    pub(super) fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, max_count: i32) -> i32;
    pub(super) fn GetClassNameW(hwnd: *mut c_void, lp_class_name: *mut u16, max_count: i32) -> i32;
    pub(super) fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
    pub(super) fn GetWindowRect(hwnd: *mut c_void, rect: *mut Rect) -> i32;
    pub(super) fn GetForegroundWindow() -> *mut c_void;
    pub(super) fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    pub(super) fn SetWindowPos(
        hwnd: *mut c_void,
        hwnd_insert_after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    pub(super) fn ShowWindow(hwnd: *mut c_void, cmd_show: i32) -> i32;
    pub(super) fn ShowWindowAsync(hwnd: *mut c_void, cmd_show: i32) -> i32;
    pub(super) fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        hmod_win_event_proc: *mut c_void,
        pfn_win_event_proc: WinEventProc,
        id_process: u32,
        id_thread: u32,
        dw_flags: u32,
    ) -> *mut c_void;
    pub(super) fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    pub(super) fn GetCursorPos(lp_point: *mut Point) -> i32;
    pub(super) fn SetCursorPos(x: i32, y: i32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub(super) fn CreateToolhelp32Snapshot(dw_flags: u32, th32_process_id: u32) -> *mut c_void;
    pub(super) fn Process32FirstW(h_snapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
    pub(super) fn Process32NextW(h_snapshot: *mut c_void, lppe: *mut ProcessEntry32W) -> i32;
    pub(super) fn CloseHandle(h_object: *mut c_void) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub(super) fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
    pub(super) fn CreateCompatibleBitmap(hdc: *mut c_void, cx: i32, cy: i32) -> *mut c_void;
    pub(super) fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
    pub(super) fn BitBlt(
        hdc: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        hdc_src: *mut c_void,
        x1: i32,
        y1: i32,
        rop: u32,
    ) -> i32;
    pub(super) fn GetDIBits(
        hdc: *mut c_void,
        hbm: *mut c_void,
        start: u32,
        c_lines: u32,
        lpv_bits: *mut c_void,
        lpbmi: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
    pub(super) fn DeleteObject(ho: *mut c_void) -> i32;
    pub(super) fn DeleteDC(hdc: *mut c_void) -> i32;
}

/// Activa la conciencia DPI del proceso una sola vez para coordenadas físicas exactas.
pub(super) fn ensure_dpi_aware() {
    DPI_INIT.call_once(|| unsafe {
        let _ = SetProcessDPIAware();
    });
}

/// Obtiene las dimensiones del escritorio virtual (multimonitor) en Windows.
pub(super) fn virtual_bounds() -> (i32, i32, i32, i32) {
    ensure_dpi_aware();
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if vw > 0 && vh > 0 {
            (vx, vy, vw, vh)
        } else {
            (
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
            )
        }
    }
}
