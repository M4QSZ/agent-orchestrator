//! Pure-`std` + `serde_json` zero-spawn MCP gate (`COCKPIT_MCP_GATE`) and Windows hidden-console
//! launcher (`CREATE_NEW_CONSOLE | SW_HIDE` + Win32 `KILL_ON_JOB_CLOSE | BREAKAWAY_OK` Job Object
//! + parent-exit watchdog) for `cockpit-exec`.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

pub const ENV_GATE: &str = "COCKPIT_MCP_GATE";
pub const ENV_LEAN: &str = "COCKPIT_LEAN_MCP";
pub const ENV_ALLOWED: &str = "COCKPIT_ALLOWED_BRIDGES";
pub const ENV_DENY: &str = "COCKPIT_DENY_BRIDGES";

pub fn normalize_bridge_id(raw: &str) -> String {
    let clean = raw.trim().to_ascii_lowercase().replace('_', "-");
    match clean.as_str() {
        "roblox" | "roblox-studio" | "studio" => "roblox-studio".to_string(),
        "blender" | "blender-mcp" => "blender".to_string(),
        "godot" | "godot-mcp" | "godot-editor" => "godot-mcp".to_string(),
        "chrome" | "chrome-devtools" | "devtools" | "browser" => "chrome-devtools".to_string(),
        "unity" | "unity-mcp" => "unity-mcp".to_string(),
        "google" | "gmail" | "gsuite" | "workspace" | "google-workspace" => {
            "google-workspace".to_string()
        }
        "canva" | "canva-mcp" => "canva".to_string(),
        "excel" | "xlsx" => "excel".to_string(),
        "word" | "docx" => "word".to_string(),
        "powerpoint" | "pptx" | "ppt" => "powerpoint".to_string(),
        "pdf" | "pdf-mcp" => "pdf-mcp".to_string(),
        "cockpit" => "cockpit".to_string(),
        _ => clean,
    }
}

pub fn parse_exec_hidden_args(args: &[String]) -> (Option<&str>, &[String]) {
    if args.len() >= 3 && args[0] == "--bridge-id" {
        let id = args[1].trim();
        if !id.is_empty() {
            return (Some(id), &args[2..]);
        }
    }
    (None, args)
}

fn program_stem_lower(program: &str) -> String {
    let base = program.trim().rsplit(['/', '\\']).next().unwrap_or_default();
    let lower = base.to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".sh"] {
        if let Some(stem) = lower.strip_suffix(ext) {
            return stem.to_string();
        }
    }
    lower
}

pub fn infer_mcp_bridge_id(program: &str, args: &[String]) -> Option<&'static str> {
    let stem = program_stem_lower(program);
    if matches!(
        stem.as_str(),
        "" | "agy"
            | "claude"
            | "codex"
            | "opencode"
            | "cockpit"
            | "cockpit-mcp"
            | "cockpit-exec"
            | "orchestrator-ui"
            | "cargo"
            | "rustc"
            | "git"
            | "gh"
            | "cmd"
            | "powershell"
            | "pwsh"
            | "bash"
            | "sh"
            | "zsh"
    ) {
        return None;
    }

    let mut probe = Vec::with_capacity(4);
    probe.push(program.to_ascii_lowercase());
    for arg in args.iter().take(3) {
        if matches!(arg.as_str(), "-p" | "--prompt" | "-c" | "/C" | "-Command") {
            break;
        }
        if arg.len() <= 260 {
            probe.push(arg.to_ascii_lowercase());
        }
    }
    let joined = probe.join(" ");

    if joined.contains("mcp-for-blender") || joined.contains("blender-mcp") || joined.contains("blender_mcp") {
        return Some("blender");
    }
    if joined.contains("chrome-devtools-mcp") {
        return Some("chrome-devtools");
    }
    if joined.contains("@playwright/mcp")
        || joined.contains("@playwright\\mcp")
        || joined.contains("playwright-mcp")
    {
        return Some("playwright");
    }
    if joined.contains("studiomcp")
        || joined.contains("roblox-studio-mcp")
        || joined.contains("roblox\\mcp.bat")
        || joined.contains("roblox/mcp.bat")
    {
        return Some("roblox-studio");
    }
    if stem == "obliterate" && args.iter().any(|a| a == "--mcp") {
        return Some("obliterate");
    }
    if joined.contains("windows-mcp") {
        return Some("windows");
    }
    if joined.contains("unity-mcp") || joined.contains("mcp-for-unity") {
        return Some("unity-mcp");
    }
    if joined.contains("godot-mcp") {
        return Some("godot-mcp");
    }
    if joined.contains("canva-mcp") {
        return Some("canva");
    }
    if joined.contains("figma-mcp") {
        return Some("figma");
    }
    if joined.contains("excel-mcp") {
        return Some("excel");
    }
    if joined.contains("word-mcp") {
        return Some("word");
    }
    if joined.contains("powerpoint-mcp") || joined.contains("pptx-mcp") {
        return Some("powerpoint");
    }
    if joined.contains("pdf-mcp") {
        return Some("pdf-mcp");
    }
    if joined.contains("markitdown-mcp") {
        return Some("markitdown");
    }
    if joined.contains("libreoffice-mcp") {
        return Some("libreoffice");
    }
    if joined.contains("reaper-mcp") {
        return Some("reaper-mcp");
    }
    if joined.contains("fl-studio-mcp") {
        return Some("fl-studio-mcp");
    }
    if joined.contains("lean-lsp-mcp") {
        return Some("lean-lsp-mcp");
    }
    if joined.contains("gmail-autoauth") {
        return Some("gmail-autoauth");
    }
    if joined.contains("workspace-mcp") || joined.contains("google-workspace-mcp") {
        return Some("google-workspace");
    }
    if joined.contains("ms-365-mcp") || joined.contains("ms365-mcp") {
        return Some("ms365");
    }
    if joined.contains("notion-mcp") {
        return Some("notion");
    }
    if joined.contains("firecrawl-mcp") {
        return Some("firecrawl");
    }
    if joined.contains("perplexity-mcp") {
        return Some("perplexity");
    }
    if joined.contains("slack-mcp") {
        return Some("slack");
    }
    if joined.contains("atlassian-mcp") {
        return Some("atlassian");
    }
    None
}

fn csv_contains_bridge(csv: &str, target_norm: &str) -> bool {
    csv.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|item| normalize_bridge_id(item).eq_ignore_ascii_case(target_norm))
}

pub fn should_gate_bridge(bridge_id: &str) -> bool {
    let gate = std::env::var(ENV_GATE).ok();
    if gate.as_deref().map(str::trim) != Some("1") {
        return false;
    }
    let norm = normalize_bridge_id(bridge_id);
    if norm.is_empty() || norm == "cockpit" {
        return false;
    }
    if let Ok(deny_csv) = std::env::var(ENV_DENY)
        && csv_contains_bridge(&deny_csv, &norm)
    {
        return true;
    }
    if let Ok(allowed_csv) = std::env::var(ENV_ALLOWED)
        && allowed_csv.split(',').any(|s| !s.trim().is_empty())
    {
        return !csv_contains_bridge(&allowed_csv, &norm);
    }
    std::env::var(ENV_LEAN).ok().as_deref().map(str::trim) == Some("1")
}

fn handle_stub_request(bridge_id: &str, req: &Value) -> Option<Value> {
    let id = req.get("id")?.clone();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").unwrap_or(&Value::Null);
    let result = match method {
        "initialize" => {
            let protocol = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("2025-03-26");
            json!({
                "protocolVersion": protocol,
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": format!("{bridge_id}-gated"),
                    "version": "0.0.0"
                }
            })
        }
        "tools/list" => json!({ "tools": [] }),
        "resources/list" => json!({ "resources": [] }),
        "resources/templates/list" => json!({ "resourceTemplates": [] }),
        "prompts/list" => json!({ "prompts": [] }),
        "ping" => json!({}),
        "tools/call" => json!({
            "content": [{
                "type": "text",
                "text": format!("MCP bridge `{bridge_id}` is gated in Lean MCP mode for this turn.")
            }],
            "isError": true
        }),
        _ => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {method}") }
            }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn run_gated_mcp_stub(bridge_id: &str) -> i32 {
    #[cfg(windows)]
    win_impl::spawn_parent_exit_watchdog(|| std::process::exit(0));

    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (payload, framed) = if let Some(rest) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            let Ok(len) = rest.trim().parse::<usize>() else {
                continue;
            };
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => return 0,
                    Ok(_) => {
                        if line.trim().is_empty() {
                            break;
                        }
                    }
                }
            }
            let mut buf = vec![0u8; len];
            if std::io::Read::read_exact(&mut reader, &mut buf).is_err() {
                break;
            }
            let Ok(text) = String::from_utf8(buf) else {
                continue;
            };
            (text, true)
        } else {
            (trimmed.to_string(), false)
        };
        let Ok(req) = serde_json::from_str::<Value>(&payload) else {
            continue;
        };
        if let Some(resp) = handle_stub_request(bridge_id, &req)
            && let Ok(encoded) = serde_json::to_string(&resp)
        {
            if framed {
                let _ = write!(out, "Content-Length: {}\r\n\r\n{}", encoded.len(), encoded);
            } else {
                let _ = writeln!(out, "{encoded}");
            }
            let _ = out.flush();
        }
    }
    0
}

#[cfg(windows)]
mod win_impl {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    fn append_windows_arg(out: &mut String, arg: &str, force_quote_if_space_only: bool) {
        let needs_quotes =
            arg.is_empty() || arg.bytes().any(|b| b == b' ' || b == b'\t' || b == b'"');
        if !needs_quotes {
            out.push_str(arg);
            return;
        }
        if force_quote_if_space_only && !arg.contains('"') {
            out.push('"');
            out.push_str(arg);
            out.push('"');
            return;
        }
        out.push('"');
        let mut backslashes = 0usize;
        for ch in arg.chars() {
            match ch {
                '\\' => backslashes += 1,
                '"' => {
                    for _ in 0..(backslashes * 2 + 1) {
                        out.push('\\');
                    }
                    out.push('"');
                    backslashes = 0;
                }
                _ => {
                    for _ in 0..backslashes {
                        out.push('\\');
                    }
                    out.push(ch);
                    backslashes = 0;
                }
            }
        }
        for _ in 0..(backslashes * 2) {
            out.push('\\');
        }
        out.push('"');
    }

    fn format_windows_cmdline(program: &str, args: &[String]) -> String {
        let mut out = String::new();
        append_windows_arg(&mut out, program, true);
        for arg in args {
            out.push(' ');
            append_windows_arg(&mut out, arg, false);
        }
        out
    }

    pub struct HiddenChild {
        pub handle: OwnedHandle,
        pub pid: u32,
    }

    impl HiddenChild {
        pub fn wait(&self) -> Option<i32> {
            const INFINITE: u32 = 0xFFFF_FFFF;
            unsafe extern "system" {
                fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
                fn GetExitCodeProcess(handle: *mut c_void, exit_code: *mut u32) -> i32;
            }
            unsafe {
                let _ = WaitForSingleObject(self.handle.as_raw_handle(), INFINITE);
                let mut code: u32 = 0;
                if GetExitCodeProcess(self.handle.as_raw_handle(), &mut code) != 0 {
                    Some(code as i32)
                } else {
                    None
                }
            }
        }
    }

    pub fn spawn_with_hidden_console(program: &str, args: &[String]) -> Option<HiddenChild> {
        let trimmed = program.trim();
        let low = trimmed.to_ascii_lowercase();
        if low.is_empty() {
            return None;
        }
        let (effective_prog, effective_args): (String, Vec<String>) =
            if low.ends_with(".cmd") || low.ends_with(".bat") {
                let mut wrapped = Vec::with_capacity(args.len() + 3);
                wrapped.push("/d".to_string());
                wrapped.push("/c".to_string());
                wrapped.push(trimmed.to_string());
                wrapped.extend(args.iter().cloned());
                ("cmd.exe".to_string(), wrapped)
            } else {
                (trimmed.to_string(), args.to_vec())
            };

        const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;
        const STARTF_USEPOSITION: u32 = 0x0000_0004;
        const STARTF_USESTDHANDLES: u32 = 0x0000_0100;
        const SW_HIDE: u16 = 0;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const STD_INPUT_HANDLE: u32 = (-10i32) as u32;
        const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
        const STD_ERROR_HANDLE: u32 = (-12i32) as u32;
        const HANDLE_FLAG_INHERIT: u32 = 0x0000_0001;
        const INVALID_HANDLE: *mut c_void = (-1isize) as *mut c_void;

        #[repr(C)]
        struct StartupInfoW {
            cb: u32,
            lp_reserved: *mut u16,
            lp_desktop: *mut u16,
            lp_title: *mut u16,
            dw_x: u32,
            dw_y: u32,
            dw_x_size: u32,
            dw_y_size: u32,
            dw_x_count_chars: u32,
            dw_y_count_chars: u32,
            dw_fill_attribute: u32,
            dw_flags: u32,
            w_show_window: u16,
            cb_reserved2: u16,
            lp_reserved2: *mut u8,
            h_std_input: *mut c_void,
            h_std_output: *mut c_void,
            h_std_error: *mut c_void,
        }

        #[repr(C)]
        struct ProcessInformation {
            h_process: *mut c_void,
            h_thread: *mut c_void,
            dw_process_id: u32,
            dw_thread_id: u32,
        }

        unsafe extern "system" {
            fn GetStdHandle(which: u32) -> *mut c_void;
            fn SetHandleInformation(handle: *mut c_void, mask: u32, flags: u32) -> i32;
            fn CreateProcessW(
                app_name: *const u16,
                cmd_line: *mut u16,
                proc_attrs: *mut c_void,
                thread_attrs: *mut c_void,
                inherit_handles: i32,
                creation_flags: u32,
                environment: *mut c_void,
                current_dir: *const u16,
                startup_info: *const StartupInfoW,
                process_info: *mut ProcessInformation,
            ) -> i32;
            fn CloseHandle(handle: *mut c_void) -> i32;
        }

        let cmdline = format_windows_cmdline(&effective_prog, &effective_args);
        let mut cmdline_w: Vec<u16> = cmdline.encode_utf16().chain(std::iter::once(0)).collect();

        unsafe {
            let h_in = GetStdHandle(STD_INPUT_HANDLE);
            let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
            let h_err = GetStdHandle(STD_ERROR_HANDLE);
            for h in [h_in, h_out, h_err] {
                if !h.is_null() && h != INVALID_HANDLE {
                    let _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
                }
            }
            let mut si: StartupInfoW = std::mem::zeroed();
            si.cb = std::mem::size_of::<StartupInfoW>() as u32;
            si.dw_flags = STARTF_USESHOWWINDOW | STARTF_USEPOSITION | STARTF_USESTDHANDLES;
            si.dw_x = (-32000i32) as u32;
            si.dw_y = (-32000i32) as u32;
            si.w_show_window = SW_HIDE;
            si.h_std_input = if h_in == INVALID_HANDLE { std::ptr::null_mut() } else { h_in };
            si.h_std_output = if h_out == INVALID_HANDLE { std::ptr::null_mut() } else { h_out };
            si.h_std_error = if h_err == INVALID_HANDLE { std::ptr::null_mut() } else { h_err };

            let mut pi: ProcessInformation = std::mem::zeroed();
            let ok = CreateProcessW(
                std::ptr::null(),
                cmdline_w.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                1,
                CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP,
                std::ptr::null_mut(),
                std::ptr::null(),
                &si,
                &mut pi,
            );
            if ok == 0 || pi.h_process.is_null() {
                return None;
            }
            if !pi.h_thread.is_null() {
                let _ = CloseHandle(pi.h_thread);
            }
            Some(HiddenChild {
                handle: OwnedHandle::from_raw_handle(pi.h_process),
                pid: pi.dw_process_id,
            })
        }
    }

    #[repr(C)]
    #[derive(Default)]
    struct JobBasic {
        per_proc_user: i64,
        per_job_user: i64,
        limit_flags: u32,
        min_ws: usize,
        max_ws: usize,
        active_limit: u32,
        affinity: usize,
        priority: u32,
        sched: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct IoCounters {
        r: u64,
        w: u64,
        o: u64,
        rt: u64,
        wt: u64,
        ot: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    struct JobExtended {
        basic: JobBasic,
        io: IoCounters,
        proc_mem: usize,
        job_mem: usize,
        peak_proc_mem: usize,
        peak_job_mem: usize,
    }

    pub fn attach_kill_on_close_job(handle: *mut c_void) -> Option<OwnedHandle> {
        const EXTENDED_CLASS: u32 = 9;
        const BREAKAWAY_OK: u32 = 0x0000_0800;
        const KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
        unsafe extern "system" {
            fn CreateJobObjectW(attrs: *mut c_void, name: *const u16) -> *mut c_void;
            fn SetInformationJobObject(
                job: *mut c_void,
                class: u32,
                info: *const c_void,
                len: u32,
            ) -> i32;
            fn AssignProcessToJobObject(job: *mut c_void, proc_h: *mut c_void) -> i32;
        }
        unsafe {
            let raw = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if raw.is_null() {
                return None;
            }
            let job = OwnedHandle::from_raw_handle(raw);
            let mut info = JobExtended::default();
            info.basic.limit_flags = KILL_ON_JOB_CLOSE | BREAKAWAY_OK;
            if SetInformationJobObject(
                job.as_raw_handle(),
                EXTENDED_CLASS,
                (&info as *const JobExtended) as *const c_void,
                std::mem::size_of::<JobExtended>() as u32,
            ) == 0
            {
                return None;
            }
            if AssignProcessToJobObject(job.as_raw_handle(), handle) == 0 {
                return None;
            }
            Some(job)
        }
    }

    fn process_parents() -> Option<HashMap<u32, u32>> {
        const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
        const ERROR_NO_MORE_FILES: i32 = 18;
        #[repr(C)]
        struct Entry {
            size: u32,
            usage: u32,
            pid: u32,
            heap_id: usize,
            module_id: u32,
            threads: u32,
            parent_pid: u32,
            pri: i32,
            flags: u32,
            exe_file: [u16; 260],
        }
        unsafe extern "system" {
            fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
            fn Process32FirstW(snap: *mut c_void, entry: *mut Entry) -> i32;
            fn Process32NextW(snap: *mut c_void, entry: *mut Entry) -> i32;
        }
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap.is_null() || snap == (-1isize) as *mut c_void {
                return None;
            }
            let snap = OwnedHandle::from_raw_handle(snap);
            let mut e: Entry = std::mem::zeroed();
            e.size = std::mem::size_of::<Entry>() as u32;
            if Process32FirstW(snap.as_raw_handle(), &mut e) == 0 {
                return None;
            }
            let mut parents = HashMap::new();
            loop {
                parents.insert(e.pid, e.parent_pid);
                if Process32NextW(snap.as_raw_handle(), &mut e) == 0 {
                    return (std::io::Error::last_os_error().raw_os_error()
                        == Some(ERROR_NO_MORE_FILES))
                        .then_some(parents);
                }
            }
        }
    }

    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    fn process_creation_time(pid: u32) -> Option<u64> {
        const QUERY_LIMITED: u32 = 0x0000_1000;
        unsafe extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
            fn GetProcessTimes(
                proc_h: *mut c_void,
                creation: *mut FileTime,
                exit: *mut FileTime,
                kernel: *mut FileTime,
                user: *mut FileTime,
            ) -> i32;
        }
        unsafe {
            let h = OpenProcess(QUERY_LIMITED, 0, pid);
            if h.is_null() {
                return None;
            }
            let h = OwnedHandle::from_raw_handle(h);
            let (mut c, mut e, mut k, mut u) = (
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
                FileTime::default(),
            );
            (GetProcessTimes(h.as_raw_handle(), &mut c, &mut e, &mut k, &mut u) != 0)
                .then_some((u64::from(c.high) << 32) | u64::from(c.low))
        }
    }

    pub fn kill_pid_tree_fallback(pid: u32) {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }

    pub fn spawn_parent_exit_watchdog(on_parent_exit: impl FnOnce() + Send + 'static) {
        const SYNCHRONIZE: u32 = 0x0010_0000;
        const INFINITE: u32 = u32::MAX;
        const WAIT_OBJECT_0: u32 = 0;
        unsafe extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
            fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
        }
        let _ = std::thread::Builder::new()
            .name("cockpit-exec-parent".into())
            .spawn(move || {
                let Some(parents) = process_parents() else {
                    return;
                };
                let pid = std::process::id();
                let Some(parent_pid) = parents.get(&pid).copied().filter(|&p| p != 0) else {
                    return;
                };
                let parent = unsafe { OpenProcess(SYNCHRONIZE, 0, parent_pid) };
                if parent.is_null() {
                    if !parents.contains_key(&parent_pid)
                        || process_parents().is_some_and(|live| !live.contains_key(&parent_pid))
                    {
                        on_parent_exit();
                    }
                    return;
                }
                let parent = unsafe { OwnedHandle::from_raw_handle(parent) };
                let reused = process_creation_time(parent_pid)
                    .zip(process_creation_time(pid))
                    .is_some_and(|(pt, ot)| pt > ot);
                if reused
                    || unsafe { WaitForSingleObject(parent.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0
                {
                    on_parent_exit();
                }
            });
    }
}

/// Entrypoint for `--exec-hidden [--bridge-id <id>] <program> [args...]`.
pub fn run_exec_hidden(args: &[String]) -> i32 {
    let (explicit_bridge_id, inner_args) = parse_exec_hidden_args(args);
    let Some(program) = inner_args.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
        return 2;
    };
    let effective_bridge = explicit_bridge_id
        .map(str::to_string)
        .or_else(|| infer_mcp_bridge_id(program, &inner_args[1..]).map(str::to_string));
    if let Some(bridge_id) = effective_bridge
        && should_gate_bridge(&bridge_id)
    {
        return run_gated_mcp_stub(&bridge_id);
    }

    #[cfg(windows)]
    if let Some(child) = win_impl::spawn_with_hidden_console(program, &inner_args[1..]) {
        use std::os::windows::io::AsRawHandle;
        use std::sync::{Arc, Mutex};

        let child_pid = child.pid;
        let job_guard = win_impl::attach_kill_on_close_job(child.handle.as_raw_handle());
        let needs_tree_kill = job_guard.is_none();
        let job = Arc::new(Mutex::new(job_guard));
        let watchdog_job = Arc::clone(&job);
        win_impl::spawn_parent_exit_watchdog(move || {
            drop(watchdog_job.lock().unwrap_or_else(|e| e.into_inner()).take());
            if needs_tree_kill {
                win_impl::kill_pid_tree_fallback(child_pid);
            }
            std::process::exit(0);
        });
        let code = child.wait().unwrap_or(1);
        let guard = job.lock().unwrap_or_else(|e| e.into_inner()).take();
        if guard.is_none() {
            win_impl::kill_pid_tree_fallback(child_pid);
        }
        drop(guard);
        return code;
    }

    let mut cmd = std::process::Command::new(program);
    cmd.args(&inner_args[1..])
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = cmd.spawn() else {
        return 127;
    };
    #[cfg(windows)]
    let job = {
        use std::os::windows::io::AsRawHandle;
        use std::sync::{Arc, Mutex};

        let child_pid = child.id();
        let job_guard = win_impl::attach_kill_on_close_job(child.as_raw_handle());
        let needs_tree_kill = job_guard.is_none();
        let job = Arc::new(Mutex::new(job_guard));
        let watchdog_job = Arc::clone(&job);
        win_impl::spawn_parent_exit_watchdog(move || {
            drop(watchdog_job.lock().unwrap_or_else(|e| e.into_inner()).take());
            if needs_tree_kill {
                win_impl::kill_pid_tree_fallback(child_pid);
            }
            std::process::exit(0);
        });
        job
    };
    let status = child.wait();
    #[cfg(windows)]
    {
        let guard = job.lock().unwrap_or_else(|e| e.into_inner()).take();
        if guard.is_none() {
            win_impl::kill_pid_tree_fallback(child.id());
        }
        drop(guard);
    }
    match status {
        Ok(s) => s.code().unwrap_or(0),
        Err(_) => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cockpit_exec_stub_responds_to_initialize_and_empty_tools() {
        let init = handle_stub_request(
            "blender",
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}),
        )
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "blender-gated");
        let list = handle_stub_request("blender", &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        assert_eq!(list["result"]["tools"], json!([]));
    }
}
