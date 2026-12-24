//! Enumeración, enfoque, control de orden Z y ocultamiento de consolas en Windows.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::io::Write as _;
use std::sync::{LazyLock, Mutex, Once};

use super::types::WindowInfo;
use super::win_ffi::{
    CloseHandle, CreateToolhelp32Snapshot, EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, EnumWindows,
    GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, OBJID_WINDOW, Process32FirstW, Process32NextW, ProcessEntry32W,
    Rect, SW_HIDE, SW_RESTORE, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SetForegroundWindow, SetWinEventHook, SetWindowPos, ShowWindow, ShowWindowAsync,
    TH32CS_SNAPPROCESS, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, ensure_dpi_aware,
};
use crate::bridges::run_exec_hidden::{
    ensure_self_tracking_job, is_pid_in_any_cockpit_job, process_creation_time,
};
use crate::pc_overlay::win_ffi::{DispatchMessageW, GetMessageW, MSG, POINT, TranslateMessage};

const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const CONSOLE_LOG_MAX_BYTES: u64 = 256 * 1024;
static LOGGED_CONSOLES: LazyLock<Mutex<HashSet<(usize, u32)>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));
static ALLOWED_EXTERNAL_CONSOLES: LazyLock<Mutex<HashMap<u32, Option<u64>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn allow_external_console_pid(pid: u32) {
    if pid == 0 {
        return;
    }
    let created = process_creation_time(pid);
    if let Ok(mut map) = ALLOWED_EXTERNAL_CONSOLES.lock() {
        if map.len() >= 64 {
            map.retain(|&p, c| process_creation_time(p) == *c && c.is_some());
        }
        map.insert(pid, created);
    }
}

pub(super) fn is_pid_in_external_allowlist(
    target_pid: u32,
    allowed: &HashMap<u32, Option<u64>>,
    parent_of: &HashMap<u32, u32>,
    creation_of: impl Fn(u32) -> Option<u64>,
) -> bool {
    if allowed.is_empty() || target_pid == 0 {
        return false;
    }
    let mut cur = target_pid;
    let mut visited = HashSet::new();
    for _ in 0..16 {
        if cur == 0 || !visited.insert(cur) {
            break;
        }
        if let Some(expected_created) = allowed.get(&cur) {
            let matches_instance = match (expected_created, creation_of(cur)) {
                (Some(exp), Some(actual)) => *exp == actual,
                (None, _) => true,
                _ => false,
            };
            if matches_instance {
                return true;
            }
        }
        let Some(&parent) = parent_of.get(&cur) else {
            break;
        };
        cur = parent;
    }
    false
}

fn has_allowed_external_consoles() -> bool {
    ALLOWED_EXTERNAL_CONSOLES
        .lock()
        .is_ok_and(|m| !m.is_empty())
}

fn is_allowed_external_console(target_pid: u32, parent_of: &HashMap<u32, u32>) -> bool {
    let Ok(allowed) = ALLOWED_EXTERNAL_CONSOLES.lock() else {
        return false;
    };
    is_pid_in_external_allowlist(target_pid, &allowed, parent_of, process_creation_time)
}

pub(super) fn is_console_window_class(class_name: &str) -> bool {
    matches!(class_name, "ConsoleWindowClass" | "PseudoConsoleWindow")
}

fn console_window_pid_opts(hwnd: *mut c_void, require_visible: bool) -> Option<u32> {
    let mut class = [0u16; 96];
    let mut pid = 0;
    unsafe {
        let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32);
        if len <= 0 {
            return None;
        }
        let cls = String::from_utf16_lossy(&class[..len as usize]);
        let is_classic = is_console_window_class(&cls);
        let is_wt = cls == "CASCADIA_HOSTING_WINDOW_CLASS";
        if !is_classic && !is_wt {
            return None;
        }
        if require_visible && IsWindowVisible(hwnd) == 0 {
            return None;
        }
        let _ = GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        if is_classic {
            return Some(pid);
        }
        // Windows 11 terminal delegation: only match if strictly inside a Cockpit Job Object
        // (never touches user Windows Terminal or standalone `agy`).
        if is_pid_in_any_cockpit_job(pid) {
            return Some(pid);
        }
    }
    None
}

fn console_window_pid(hwnd: *mut c_void) -> Option<u32> {
    console_window_pid_opts(hwnd, true)
}

/// Mueve fuera de pantalla y oculta de inmediato una ventana de consola descendiente de Cockpit.
fn banish_console_window(hwnd: *mut c_void) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            -32_000,
            -32_000,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_HIDEWINDOW,
        );
        let _ = ShowWindow(hwnd, SW_HIDE);
        let _ = ShowWindowAsync(hwnd, SW_HIDE);
    }
}

fn process_snapshot() -> (HashMap<u32, u32>, HashMap<u32, String>) {
    let mut parent_of = HashMap::new();
    let mut name_of = HashMap::new();
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap.is_null() || snap == (-1isize) as *mut c_void {
        return (parent_of, name_of);
    }
    unsafe {
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut found = Process32FirstW(snap, &mut entry);
        while found != 0 {
            parent_of.insert(entry.th32_process_id, entry.th32_parent_process_id);
            let nul = entry
                .sz_exe_file
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.sz_exe_file.len());
            let exe = String::from_utf16_lossy(&entry.sz_exe_file[..nul]);
            name_of.insert(entry.th32_process_id, exe);
            found = Process32NextW(snap, &mut entry);
        }
        let _ = CloseHandle(snap);
    }
    (parent_of, name_of)
}

fn process_parents() -> HashMap<u32, u32> {
    process_snapshot().0
}

fn format_ancestor_chain(
    start_pid: u32,
    parent_of: &HashMap<u32, u32>,
    name_of: &HashMap<u32, String>,
) -> String {
    let mut parts = Vec::new();
    let mut cur = start_pid;
    let mut visited = HashSet::new();
    for _ in 0..8 {
        if cur == 0 || !visited.insert(cur) {
            break;
        }
        let name = name_of
            .get(&cur)
            .map(String::as_str)
            .unwrap_or("?");
        parts.push(format!("{name}({cur})"));
        let Some(&parent) = parent_of.get(&cur) else {
            break;
        };
        cur = parent;
    }
    parts.join(" <- ")
}

fn log_caught_console_window(
    source: &str,
    hwnd: *mut c_void,
    pid: u32,
    in_job: bool,
    descendant: bool,
    action: &str,
    parent_of: &HashMap<u32, u32>,
    name_of: &HashMap<u32, String>,
) {
    if cfg!(test) {
        return;
    }
    let key = (hwnd as usize, pid);
    if let Ok(mut set) = LOGGED_CONSOLES.lock() {
        if set.len() > 2048 {
            set.clear();
        }
        if !set.insert(key) {
            return;
        }
    }
    let (cls, title) = unsafe {
        let mut cbuf = [0u16; 96];
        let clen = GetClassNameW(hwnd, cbuf.as_mut_ptr(), cbuf.len() as i32).max(0) as usize;
        let mut tbuf = [0u16; 256];
        let tlen = GetWindowTextW(hwnd, tbuf.as_mut_ptr(), tbuf.len() as i32).max(0) as usize;
        (
            String::from_utf16_lossy(&cbuf[..clen]),
            String::from_utf16_lossy(&tbuf[..tlen]),
        )
    };
    let chain = format_ancestor_chain(pid, parent_of, name_of);
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let line = format!(
        "[{ts}] src={source} action={action} in_job={in_job} desc={descendant} hwnd=0x{:x} cls={cls} pid={pid} title={title:?} chain=[{chain}]\n",
        hwnd as usize
    );
    let log_path = crate::skills::app_data_dir().join("console-catcher.log");
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::metadata(&log_path)
        .map(|m| m.len() > CONSOLE_LOG_MAX_BYTES)
        .unwrap_or(false)
    {
        let _ = std::fs::write(&log_path, "");
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        let _ = f.write_all(line.as_bytes());
    }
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

fn is_pid_or_ancestor_in_cockpit_job(target_pid: u32, parent_of: &HashMap<u32, u32>) -> bool {
    let mut cur = target_pid;
    for _ in 0..16 {
        if cur == 0 {
            break;
        }
        if is_pid_in_any_cockpit_job(cur) {
            return true;
        }
        let Some(&parent) = parent_of.get(&cur) else {
            break;
        };
        if parent == cur {
            break;
        }
        cur = parent;
    }
    false
}

fn is_pid_descendant_of_cockpit(
    target_pid: u32,
    extra_roots: &[u32],
    parent_of: &HashMap<u32, u32>,
) -> bool {
    if is_pid_or_ancestor_in_cockpit_job(target_pid, parent_of) {
        return true;
    }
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
    let snap = std::cell::OnceCell::new();
    for (hwnd, pid) in visible_consoles() {
        if ignored_hwnds.contains(&(hwnd as usize)) {
            continue;
        }
        if has_allowed_external_consoles() {
            let (parent_of, _) = snap.get_or_init(process_snapshot);
            if is_allowed_external_console(pid, parent_of) {
                ignored_hwnds.insert(hwnd as usize);
                continue;
            }
        }
        // Fast path (~10 µs): kernel Job Object membership without CreateToolhelp32Snapshot.
        if is_pid_in_any_cockpit_job(pid) {
            banish_console_window(hwnd);
            let (parent_of, name_of) = snap.get_or_init(process_snapshot);
            log_caught_console_window("POLL", hwnd, pid, true, true, "HIDDEN", parent_of, name_of);
            hidden += 1;
            continue;
        }
        let (parent_of, name_of) = snap.get_or_init(process_snapshot);
        let in_job = is_pid_or_ancestor_in_cockpit_job(pid, parent_of);
        let desc = in_job || is_pid_descendant_of_cockpit(pid, root_pids, parent_of);
        if desc {
            banish_console_window(hwnd);
            log_caught_console_window("POLL", hwnd, pid, in_job, desc, "HIDDEN", parent_of, name_of);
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
    event: u32,
    hwnd: *mut c_void,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.is_null() || id_object != OBJID_WINDOW || id_child != 0 {
        return;
    }
    // En EVENT_OBJECT_CREATE la consola aún no es visible: interceptarla aquí evita el parpadeo del frame 1.
    let require_visible = event != EVENT_OBJECT_CREATE;
    let Some(pid) = console_window_pid_opts(hwnd, require_visible) else {
        return;
    };
    let src = match event {
        EVENT_OBJECT_CREATE => "CREATE",
        EVENT_OBJECT_SHOW => "SHOW",
        EVENT_SYSTEM_FOREGROUND => "FOREGROUND",
        _ => "EVENT",
    };

    if has_allowed_external_consoles() {
        let (parent_of, name_of) = process_snapshot();
        if is_allowed_external_console(pid, &parent_of) {
            if event == EVENT_OBJECT_SHOW {
                log_caught_console_window(
                    src,
                    hwnd,
                    pid,
                    is_pid_in_any_cockpit_job(pid),
                    false,
                    "EXTERNAL_ALLOWED",
                    &parent_of,
                    &name_of,
                );
            }
            return;
        }
    }

    // Fast path (~10 µs): pertenencia directa al Job Object del kernel antes de cualquier snapshot o disco.
    if is_pid_in_any_cockpit_job(pid) {
        banish_console_window(hwnd);
        tracing::debug!(pid, src, "Instantly banished Cockpit job console window");
        let (parent_of, name_of) = process_snapshot();
        log_caught_console_window(src, hwnd, pid, true, true, "HIDDEN", &parent_of, &name_of);
        return;
    }

    let (parent_of, name_of) = process_snapshot();
    let in_job = is_pid_or_ancestor_in_cockpit_job(pid, &parent_of);
    let desc = in_job || is_pid_descendant_of_cockpit(pid, &[], &parent_of);
    if desc {
        banish_console_window(hwnd);
        tracing::debug!(pid, src, "Hiding Cockpit descendant console window");
        log_caught_console_window(src, hwnd, pid, in_job, desc, "HIDDEN", &parent_of, &name_of);
    } else if event == EVENT_OBJECT_SHOW {
        log_caught_console_window(src, hwnd, pid, in_job, desc, "EXTERNAL", &parent_of, &name_of);
    }
}

/// Inicia el supresor Win32 para consolas de procesos descendientes de Cockpit.
pub(super) fn start_windows_console_suppressor() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        // Registra el proceso actual en un Job de seguimiento heredable por todo el árbol hijo/nieto.
        let _ = ensure_self_tracking_job();
        let _ = std::thread::Builder::new()
            .name("cockpit-win-console-suppressor".into())
            .spawn(|| {
                unsafe extern "system" {
                    fn GetCurrentThread() -> *mut c_void;
                    fn SetThreadPriority(h_thread: *mut c_void, priority: i32) -> i32;
                }
                const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
                }
                let _ = hide_console_windows_for_roots(&[std::process::id()]);
                unsafe {
                    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
                    // Register CREATE and SHOW as two single-event hooks so EVENT_OBJECT_DESTROY
                    // (0x8001, between CREATE 0x8000 and SHOW 0x8002) is never delivered.
                    let _h1 = SetWinEventHook(
                        EVENT_OBJECT_CREATE,
                        EVENT_OBJECT_CREATE,
                        std::ptr::null_mut(),
                        win_event_console_cb,
                        0,
                        0,
                        flags,
                    );
                    let _h2 = SetWinEventHook(
                        EVENT_OBJECT_SHOW,
                        EVENT_OBJECT_SHOW,
                        std::ptr::null_mut(),
                        win_event_console_cb,
                        0,
                        0,
                        flags,
                    );
                    let _h3 = SetWinEventHook(
                        EVENT_SYSTEM_FOREGROUND,
                        EVENT_SYSTEM_FOREGROUND,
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
        .iter()
        .find(|w| w.title.to_ascii_lowercase().contains(&q))
        .cloned()
        .ok_or_else(|| {
            let open_sample: Vec<&str> = wins
                .iter()
                .map(|w| w.title.as_str())
                .filter(|t| !t.trim().is_empty())
                .take(8)
                .collect();
            if open_sample.is_empty() {
                format!("No visible window matching `{query}` (no visible windows found).")
            } else {
                format!(
                    "No visible window matching `{query}`. Open windows: [{}]. Pass a matching substring or call `pc_list_windows`.",
                    open_sample.join(" | ")
                )
            }
        })?;
    unsafe {
        let hwnd = target.hwnd as *mut c_void;
        if target.minimized {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
    Ok(format!("Focused window `{}`", target.title))
}
