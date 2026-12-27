use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::{LazyLock, Mutex};

static ACTIVE_JOBS: LazyLock<Mutex<Vec<usize>>> = LazyLock::new(|| Mutex::new(Vec::new()));
static SELF_TRACKING_JOB: LazyLock<Mutex<Option<WinJobGuard>>> =
    LazyLock::new(|| Mutex::new(None));

/// Asigna el proceso actual (`Cockpit.exe`) a un Job Object de seguimiento con
/// `JOB_OBJECT_LIMIT_BREAKAWAY_OK` (sin kill-on-close). En Windows 8/10/11 los Jobs anidados
/// se heredan automáticamente en el kernel por todos los hijos, nietos y bisnietos (`agy -> cmd`),
/// permitiendo verificar pertenencia en ~10 µs con `IsProcessInJob` sin bloquear
/// `CREATE_BREAKAWAY_FROM_JOB` para `--apply-update`, OTA ni terminales externas del usuario.
pub(crate) fn ensure_self_tracking_job() -> bool {
    if let Ok(slot) = SELF_TRACKING_JOB.lock()
        && slot.is_some()
    {
        return true;
    }
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn AssignProcessToJobObject(h_job: *mut c_void, h_process: *mut c_void) -> i32;
    }
    unsafe {
        let Some(job) = create_configured_job(JOB_OBJECT_LIMIT_BREAKAWAY_OK) else {
            return false;
        };
        if AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) == 0 {
            return false;
        }
        let guard = WinJobGuard::register(job);
        if let Ok(mut slot) = SELF_TRACKING_JOB.lock() {
            *slot = Some(guard);
        }
        true
    }
}

/// Devuelve `true` si algún ancestro vivo es el GUI principal `Cockpit.exe` / `orchestrator-ui.exe`
/// (en cuyo caso su supresor raíz y `SELF_TRACKING_JOB` ya cubren todo el árbol sin duplicar hooks).
pub(crate) fn has_cockpit_gui_ancestor() -> bool {
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    #[repr(C)]
    struct Entry {
        size: u32,
        usage: u32,
        pid: u32,
        default_heap_id: usize,
        module_id: u32,
        thread_count: u32,
        parent_pid: u32,
        base_priority: i32,
        flags: u32,
        exe_file: [u16; 260],
    }
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
        fn Process32FirstW(snapshot: *mut c_void, entry: *mut Entry) -> i32;
        fn Process32NextW(snapshot: *mut c_void, entry: *mut Entry) -> i32;
    }
    let mut parents = HashMap::new();
    let mut names = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == (-1isize) as *mut c_void {
            return false;
        }
        let snap = OwnedHandle::from_raw_handle(snap);
        let mut e: Entry = std::mem::zeroed();
        e.size = std::mem::size_of::<Entry>() as u32;
        let mut ok = Process32FirstW(snap.as_raw_handle(), &mut e);
        while ok != 0 {
            parents.insert(e.pid, e.parent_pid);
            let nul = e.exe_file.iter().position(|&c| c == 0).unwrap_or(e.exe_file.len());
            names.insert(e.pid, String::from_utf16_lossy(&e.exe_file[..nul]).to_ascii_lowercase());
            ok = Process32NextW(snap.as_raw_handle(), &mut e);
        }
    }
    let self_pid = std::process::id();
    let mut cur = parents.get(&self_pid).copied().unwrap_or(0);
    for _ in 0..8 {
        if cur == 0 || cur == self_pid {
            break;
        }
        if let Some(name) = names.get(&cur)
            && (name == "cockpit.exe" || name == "orchestrator-ui.exe")
        {
            return true;
        }
        cur = parents.get(&cur).copied().unwrap_or(0);
    }
    false
}

/// RAII Win32 Job Object guard (`KILL_ON_JOB_CLOSE`) registered for kernel-level
/// `IsProcessInJob` console suppression across grandchildren even after wrappers exit.
pub(crate) struct WinJobGuard {
    handle: OwnedHandle,
}

impl WinJobGuard {
    fn register(handle: OwnedHandle) -> Self {
        let raw = handle.as_raw_handle() as usize;
        if let Ok(mut list) = ACTIVE_JOBS.lock() {
            list.push(raw);
        }
        Self { handle }
    }
}

impl Drop for WinJobGuard {
    fn drop(&mut self) {
        let raw = self.handle.as_raw_handle() as usize;
        if let Ok(mut list) = ACTIVE_JOBS.lock() {
            list.retain(|&h| h != raw);
        }
    }
}

/// Returns true if `pid` belongs to any live Cockpit agent/MCP Job Object.
/// Kernel job membership is inherited by all descendants even if intermediate
/// wrappers (`cmd.exe`, `node.exe`) already exited, and never matches standalone `agy`.
pub(crate) fn is_pid_in_any_cockpit_job(pid: u32) -> bool {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn IsProcessInJob(proc_handle: *mut c_void, job_handle: *mut c_void, result: *mut i32) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    if pid == 0 {
        return false;
    }
    let Ok(jobs) = ACTIVE_JOBS.lock() else {
        return false;
    };
    if jobs.is_empty() {
        return false;
    }
    unsafe {
        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc_handle.is_null() {
            return false;
        }
        let mut matched = false;
        for &job_raw in jobs.iter() {
            let mut in_job: i32 = 0;
            if IsProcessInJob(proc_handle, job_raw as *mut c_void, &mut in_job) != 0 && in_job != 0 {
                matched = true;
                break;
            }
        }
        let _ = CloseHandle(proc_handle);
        matched
    }
}

#[repr(C)]
#[derive(Default)]
struct JobObjectBasicLimitInformation {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default)]
struct IoCounters {
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
    other_transfer_count: u64,
}

#[repr(C)]
#[derive(Default)]
struct JobObjectExtendedLimitInformation {
    basic_limit_information: JobObjectBasicLimitInformation,
    io_info: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
const JOB_OBJECT_LIMIT_BREAKAWAY_OK: u32 = 0x0000_0800;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

fn create_configured_job(limit_flags: u32) -> Option<OwnedHandle> {
    unsafe extern "system" {
        fn CreateJobObjectW(
            lp_job_attributes: *mut c_void,
            lp_name: *const u16,
        ) -> *mut c_void;
        fn SetInformationJobObject(
            h_job: *mut c_void,
            job_object_information_class: u32,
            lp_job_object_information: *const c_void,
            cb_job_object_information_length: u32,
        ) -> i32;
    }
    unsafe {
        let job = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        // SAFETY: CreateJobObjectW returned a new, non-inheritable handle.
        let job = OwnedHandle::from_raw_handle(job);
        let mut info = JobObjectExtendedLimitInformation::default();
        info.basic_limit_information.limit_flags = limit_flags;
        let ok_info = SetInformationJobObject(
            job.as_raw_handle(),
            JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
            (&info as *const JobObjectExtendedLimitInformation) as *const c_void,
            std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
        );
        (ok_info != 0).then_some(job)
    }
}

pub(crate) fn attach_kill_on_close_job(child: &std::process::Child) -> Option<WinJobGuard> {
    attach_kill_on_close_job_raw_handle(child.as_raw_handle())
}

pub(crate) fn attach_kill_on_close_job_raw_handle(handle: *mut c_void) -> Option<WinJobGuard> {
    unsafe extern "system" {
        fn AssignProcessToJobObject(h_job: *mut c_void, h_process: *mut c_void) -> i32;
    }
    unsafe {
        // Allow explicitly detached processes (`--apply-update`, OTA, external user terminals)
        // to opt out via `CREATE_BREAKAWAY_FROM_JOB`, while keeping normal MCP/CLI trees bound
        // to `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
        let job = create_configured_job(
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK,
        )?;
        let ok_assign = AssignProcessToJobObject(job.as_raw_handle(), handle);
        if ok_assign == 0 {
            return None;
        }
        Some(WinJobGuard::register(job))
    }
}

#[cfg(test)]
mod job_tests {
    use super::*;

    #[test]
    fn cockpit_job_objects_allow_explicit_breakaway() {
        unsafe extern "system" {
            fn QueryInformationJobObject(
                h_job: *mut c_void,
                job_object_information_class: u32,
                lp_job_object_information: *mut c_void,
                cb_job_object_information_length: u32,
                lp_return_length: *mut u32,
            ) -> i32;
        }
        let job = create_configured_job(
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK,
        )
        .expect("create job");
        let mut out = JobObjectExtendedLimitInformation::default();
        let mut ret_len: u32 = 0;
        let ok = unsafe {
            QueryInformationJobObject(
                job.as_raw_handle(),
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                (&mut out as *mut JobObjectExtendedLimitInformation) as *mut c_void,
                std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                &mut ret_len,
            )
        };
        assert_ne!(ok, 0);
        let flags = out.basic_limit_information.limit_flags;
        assert_ne!(flags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, 0);
        assert_ne!(flags & JOB_OBJECT_LIMIT_BREAKAWAY_OK, 0);
    }
}

fn process_parents() -> Option<HashMap<u32, u32>> {
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const ERROR_NO_MORE_FILES: i32 = 18;

    #[repr(C)]
    struct ProcessEntry32W {
        size: u32,
        usage: u32,
        pid: u32,
        default_heap_id: usize,
        module_id: u32,
        thread_count: u32,
        parent_pid: u32,
        base_priority: i32,
        flags: u32,
        exe_file: [u16; 260],
    }

    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
        fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry32W) -> i32;
    }

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.is_null() || snapshot == (-1isize) as *mut c_void {
            return None;
        }
        let snapshot = OwnedHandle::from_raw_handle(snapshot);
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.size = std::mem::size_of::<ProcessEntry32W>() as u32;
        if Process32FirstW(snapshot.as_raw_handle(), &mut entry) == 0 {
            return None;
        }
        let mut parents = HashMap::new();
        loop {
            parents.insert(entry.pid, entry.parent_pid);
            if Process32NextW(snapshot.as_raw_handle(), &mut entry) == 0 {
                return (std::io::Error::last_os_error().raw_os_error()
                    == Some(ERROR_NO_MORE_FILES))
                    .then_some(parents);
            }
        }
    }
}

unsafe extern "system" {
    fn OpenProcess(access: u32, inherit_handle: i32, pid: u32) -> *mut c_void;
}

pub(crate) fn process_creation_time(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::FILETIME;

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x0000_1000;
    unsafe extern "system" {
        fn GetProcessTimes(
            process: *mut c_void,
            creation: *mut FILETIME,
            exit: *mut FILETIME,
            kernel: *mut FILETIME,
            user: *mut FILETIME,
        ) -> i32;
    }

    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let process = OwnedHandle::from_raw_handle(process);
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        (GetProcessTimes(
            process.as_raw_handle(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        ) != 0)
            .then_some((u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime))
    }
}

pub(crate) fn spawn_parent_exit_watchdog(on_parent_exit: impl FnOnce() + Send + 'static) {
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const INFINITE: u32 = u32::MAX;
    const WAIT_OBJECT_0: u32 = 0;

    unsafe extern "system" {
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    }

    let _ = std::thread::Builder::new()
        .name("cockpit-parent-exit".into())
        .spawn(move || {
            let Some(parents) = process_parents() else {
                return;
            };
            let pid = std::process::id();
            let Some(parent_pid) = parents.get(&pid).copied().filter(|&pid| pid != 0) else {
                return;
            };
            let parent = unsafe { OpenProcess(SYNCHRONIZE, 0, parent_pid) };
            if parent.is_null() {
                // Refresh the snapshot if the original parent exited while opening it.
                if !parents.contains_key(&parent_pid)
                    || process_parents().is_some_and(|live| !live.contains_key(&parent_pid))
                {
                    on_parent_exit();
                }
                return;
            }
            let parent = unsafe { OwnedHandle::from_raw_handle(parent) };
            // A process created after us can only have inherited the original parent's PID.
            let parent_pid_reused = process_creation_time(parent_pid)
                .zip(process_creation_time(pid))
                .is_some_and(|(parent_time, our_time)| parent_time > our_time);
            if parent_pid_reused
                || unsafe { WaitForSingleObject(parent.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0
            {
                on_parent_exit();
            }
        });
}
