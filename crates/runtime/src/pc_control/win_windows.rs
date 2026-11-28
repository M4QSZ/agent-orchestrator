//! Enumeración, enfoque, control de orden Z y ocultamiento de consolas en Windows.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::Once;

use super::types::WindowInfo;
use super::win_ffi::{
    CloseHandle, CreateToolhelp32Snapshot, EVENT_OBJECT_CREATE, EVENT_OBJECT_NAMECHANGE,
    EVENT_OBJECT_SHOW, EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, OBJID_WINDOW,
    Process32FirstW, Process32NextW, ProcessEntry32W, Rect, SW_HIDE, SW_RESTORE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWinEventHook, SetWindowPos, ShowWindow,
    ShowWindowAsync, TH32CS_SNAPPROCESS, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    ensure_dpi_aware,
};
use crate::bridges::run_exec_hidden::process_creation_time;
use crate::pc_overlay::win_ffi::{DispatchMessageW, GetMessageW, MSG, POINT, TranslateMessage};

pub(super) fn is_console_window_class(class_name: &str) -> bool {
    matches!(class_name, "ConsoleWindowClass" | "PseudoConsoleWindow")
}

fn console_window_pid(hwnd: *mut c_void) -> Option<u32> {
    let mut class = [0u16; 96];
    let mut pid = 0;
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            return None;
        }
        let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        if len <= 0 || !is_console_window_class(&String::from_utf16_lossy(&class[..len as usize])) {
            return None;
        }
        let _ = GetWindowThreadProcessId(hwnd, &mut pid);
    }
    (pid != 0).then_some(pid)
}

fn process_parents() -> HashMap<u32, u32> {
    let mut parent_of = HashMap::new();
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap.is_null() || snap == (-1isize) as *mut c_void {
        return parent_of;
    }
    unsafe {
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut found = Process32FirstW(snap, &mut entry);
        while found != 0 {
            parent_of.insert(entry.th32_process_id, entry.th32_parent_process_id);
            found = Process32NextW(snap, &mut entry);
        }
        let _ = CloseHandle(snap);
    }
    parent_of
}

pub(super) fn is_pid_descendant(
    target_pid: u32,
    extra_roots: &[u32],
    parent_of: &HashMap<u32, u32>,
    parent_matches: impl Fn(u32, u32) -> bool,
) -> bool {
    let self_pid = std::process::id();
    let mut pid = target_pid;
    // Bound the walk by the snapshot size so a cycle cannot loop indefinitely.
    for _ in 0..=parent_of.len() {
        if pid == 0 {
            break;
        }
        if pid == self_pid || extra_roots.contains(&pid) {
            let mut child = target_pid;
            while child != pid {
                let parent = parent_of[&child];
                if !parent_matches(child, parent) {
                    return false;
                }
                child = parent;
            }
            return true;
        }
        let Some(&parent) = parent_of.get(&pid) else {
            break;
        };
        pid = parent;
    }
    false
}

fn is_pid_descendant_of_cockpit(
    target_pid: u32,
    extra_roots: &[u32],
    parent_of: &HashMap<u32, u32>,
) -> bool {
    is_pid_descendant(target_pid, extra_roots, parent_of, |child, parent| {
        // The snapshot retains numeric parent PIDs after exit. Reject a link
        // if that PID now belongs to a process created after the child.
        process_creation_time(child)
            .zip(process_creation_time(parent))
            .is_some_and(|(child_time, parent_time)| parent_time <= child_time)
    })
}

fn visible_consoles() -> Vec<(*mut c_void, u32)> {
    unsafe extern "system" fn collect_cb(hwnd: *mut c_void, lparam: isize) -> i32 {
        if let Some(pid) = console_window_pid(hwnd) {
            let out = unsafe { &mut *(lparam as *mut Vec<(*mut c_void, u32)>) };
            out.push((hwnd, pid));
        }
        1
    }

    let mut consoles = Vec::new();
    unsafe {
        let _ = EnumWindows(collect_cb, (&mut consoles as *mut Vec<_>) as isize);
    }
    consoles
}

/// Captura las consolas visibles ajenas a Cockpit antes de lanzar un agente.
pub(super) fn snapshot_visible_console_hwnds() -> HashSet<usize> {
    let consoles = visible_consoles();
    if consoles.is_empty() {
        return HashSet::new();
    }
    let parent_of = process_parents();
    consoles
        .into_iter()
        .filter(|&(_, pid)| !is_pid_descendant_of_cockpit(pid, &[], &parent_of))
        .map(|(hwnd, _)| hwnd as usize)
        .collect()
}

/// Oculta consolas nuevas cuyos procesos descienden de Cockpit o de las raíces explícitas.
pub(super) fn hide_new_console_windows_for_roots(
    root_pids: &[u32],
    ignored_hwnds: &mut HashSet<usize>,
) -> usize {
    let mut hidden = 0;
    let parent_of = std::cell::OnceCell::new();
    for (hwnd, pid) in visible_consoles() {
        if !ignored_hwnds.contains(&(hwnd as usize))
            && is_pid_descendant_of_cockpit(pid, root_pids, parent_of.get_or_init(process_parents))
            && console_window_pid(hwnd) == Some(pid)
        {
            unsafe {
                let _ = ShowWindowAsync(hwnd, SW_HIDE);
            }
            hidden += 1;
        }
    }
    hidden
}

pub(super) fn hide_console_windows_for_roots(root_pids: &[u32]) -> usize {
    let mut ignored = HashSet::new();
    hide_new_console_windows_for_roots(root_pids, &mut ignored)
}

unsafe extern "system" fn win_event_console_cb(
    _hook: *mut c_void,
    _event: u32,
    hwnd: *mut c_void,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.is_null() || id_object != OBJID_WINDOW || id_child != 0 {
        return;
    }
    if let Some(pid) = console_window_pid(hwnd)
        && is_pid_descendant_of_cockpit(pid, &[], &process_parents())
        && console_window_pid(hwnd) == Some(pid)
    {
        unsafe {
            let _ = ShowWindowAsync(hwnd, SW_HIDE);
        }
    }
}

/// Inicia el supresor Win32 para consolas de procesos descendientes de Cockpit.
pub(super) fn start_windows_console_suppressor() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("cockpit-win-console-suppressor".into())
            .spawn(|| {
                let _ = hide_console_windows_for_roots(&[std::process::id()]);
                unsafe {
                    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
                    let _h1 = SetWinEventHook(
                        EVENT_OBJECT_CREATE,
                        EVENT_OBJECT_SHOW,
                        std::ptr::null_mut(),
                        win_event_console_cb,
                        0,
                        0,
                        flags,
                    );
                    let _h2 = SetWinEventHook(
                        EVENT_OBJECT_NAMECHANGE,
                        EVENT_OBJECT_NAMECHANGE,
                        std::ptr::null_mut(),
                        win_event_console_cb,
                        0,
                        0,
                        flags,
                    );
                    let mut msg = MSG {
                        hwnd: 0,
                        message: 0,
                        w_param: 0,
                        l_param: 0,
                        time: 0,
                        pt: POINT::default(),
                    };
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        let _ = TranslateMessage(&msg);
                        let _ = DispatchMessageW(&msg);
                    }
                }
            });
    });
}

unsafe fn is_cockpit_or_overlay_hwnd(
    hwnd: *mut c_void,
    title: &str,
    cockpit_hwnd: usize,
    cockpit_pid: u32,
) -> bool {
    let id = hwnd as usize;
    if cockpit_hwnd != 0 && id == cockpit_hwnd {
        return true;
    }
    unsafe {
        let mut cls = [0u16; 64];
        let clen = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
        if clen > 0 {
            let class_name = String::from_utf16_lossy(&cls[..clen as usize]);
            if crate::pc_overlay::is_internal_overlay_class(&class_name) {
                return true;
            }
        }
        if cockpit_pid != 0 {
            let mut pid: u32 = 0;
            let _ = GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == cockpit_pid {
                return true;
            }
        }
    }
    title.eq_ignore_ascii_case("Cockpit")
}

/// Si Cockpit cubre el punto `(x, y)`, lo desliza detrás de la ventana destino en el orden Z.
pub(super) fn slip_cockpit_behind_target_at(x: i32, y: i32) {
    let (cockpit_hwnd, _) = crate::pc_overlay::cockpit_window_identity();
    if cockpit_hwnd == 0 {
        return;
    }
    unsafe {
        let c_ptr = cockpit_hwnd as *mut c_void;
        if IsWindowVisible(c_ptr) == 0 || IsIconic(c_ptr) != 0 {
            return;
        }
        let mut crect = Rect::default();
        if GetWindowRect(c_ptr, &mut crect) == 0 {
            return;
        }
        let covers_point =
            x >= crect.left && x <= crect.right && y >= crect.top && y <= crect.bottom;
        if !covers_point {
            return;
        }
        let wins = list_windows();
        let target = wins.iter().find(|w| {
            !w.minimized && x >= w.x && x <= w.x + w.width && y >= w.y && y <= w.y + w.height
        });
        if let Some(t) = target {
            let _ = SetWindowPos(
                c_ptr,
                t.hwnd as *mut c_void,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// Evita que la entrada de teclado caiga en el composer propio de Cockpit si tiene el foco.
pub(super) fn ensure_non_cockpit_foreground() {
    let (cockpit_hwnd, cockpit_pid) = crate::pc_overlay::cockpit_window_identity();
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return;
        }
        let mut buf = [0u16; 128];
        let len = GetWindowTextW(fg, buf.as_mut_ptr(), buf.len() as i32);
        let title = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
                .trim()
                .to_string()
        } else {
            String::new()
        };
        if !is_cockpit_or_overlay_hwnd(fg, &title, cockpit_hwnd, cockpit_pid) {
            return;
        }
        if let Some(behind) = list_windows().into_iter().find(|w| !w.minimized) {
            let _ = SetForegroundWindow(behind.hwnd as *mut c_void);
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    }
}

/// Enumera todas las ventanas visibles no pertenecientes a Cockpit.
pub(super) fn list_windows() -> Vec<WindowInfo> {
    ensure_dpi_aware();
    struct State {
        fg: usize,
        cockpit_hwnd: usize,
        cockpit_pid: u32,
        items: Vec<WindowInfo>,
    }
    unsafe extern "system" fn cb(hwnd: *mut c_void, lparam: isize) -> i32 {
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                return 1;
            }
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len <= 0 {
                return 1;
            }
            let title = String::from_utf16_lossy(&buf[..len as usize])
                .trim()
                .to_string();
            if title.is_empty() {
                return 1;
            }
            let state = &mut *(lparam as *mut State);
            if is_cockpit_or_overlay_hwnd(hwnd, &title, state.cockpit_hwnd, state.cockpit_pid) {
                return 1;
            }
            let mut rect = Rect::default();
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return 1;
            }
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w <= 1 || h <= 1 {
                return 1;
            }
            let id = hwnd as usize;
            state.items.push(WindowInfo {
                hwnd: id,
                title,
                x: rect.left,
                y: rect.top,
                width: w,
                height: h,
                minimized: IsIconic(hwnd) != 0,
                active: id == state.fg,
            });
            1
        }
    }
    let (cockpit_hwnd, cockpit_pid) = crate::pc_overlay::cockpit_window_identity();
    let mut state = State {
        fg: unsafe { GetForegroundWindow() as usize },
        cockpit_hwnd,
        cockpit_pid,
        items: Vec::new(),
    };
    unsafe {
        EnumWindows(cb, (&mut state as *mut State) as isize);
    }
    state.items
}

/// Restaura (si está minimizada) y enfoca la primera ventana que coincida con `query`.
pub(super) fn focus_window(query: &str) -> Result<String, String> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Err("Window title query cannot be empty".into());
    }
    crate::pc_overlay::begin_pc_action(&format!("Enfocando {}", query.trim()))?;
    let wins = list_windows();
    let target = wins
        .into_iter()
        .find(|w| w.title.to_ascii_lowercase().contains(&q))
        .ok_or_else(|| format!("No visible window matching `{query}`"))?;
    unsafe {
        let hwnd = target.hwnd as *mut c_void;
        if target.minimized {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
    Ok(format!("Focused window `{}`", target.title))
}
