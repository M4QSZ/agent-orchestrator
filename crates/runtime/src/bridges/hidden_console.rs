//! Lanzador Win32 con consola privada oculta desde el frame 0 (`SW_HIDE` + `CREATE_NEW_CONSOLE`).
//!
//! A diferencia de `CREATE_NO_WINDOW` (que Windows no hereda a procesos nietos y provoca que
//! `cmd.exe`/`powershell.exe`/`node.exe` hijos abran ventanas visibles de `conhost.exe`),
//! `CreateProcessW` con `CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP` y
//! `STARTF_USESHOWWINDOW (SW_HIDE) | STARTF_USESTDHANDLES` crea una consola privada invisible
//! que todos los descendientes heredan sin parpadeos y sin afectar a instancias externas de `agy`.

/// Formatea un comando y argumentos siguiendo las reglas exactas de `CommandLineToArgvW` en Windows.
#[cfg(any(windows, test))]
pub(crate) fn format_windows_cmdline(program: &str, args: &[String]) -> String {
    let mut out = String::new();
    append_windows_arg(&mut out, program, true);
    for arg in args {
        out.push(' ');
        append_windows_arg(&mut out, arg, false);
    }
    out
}

#[cfg(any(windows, test))]
fn append_windows_arg(out: &mut String, arg: &str, force_quote_if_space_only: bool) {
    let needs_quotes = arg.is_empty()
        || arg.bytes().any(|b| b == b' ' || b == b'\t' || b == b'"');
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

#[cfg(windows)]
mod win_impl {
    use std::ffi::c_void;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::PathBuf;

    use super::format_windows_cmdline;

    pub(crate) struct HiddenConsoleChild {
        pub(crate) handle: OwnedHandle,
        pub(crate) pid: u32,
    }

    impl HiddenConsoleChild {
        pub(crate) fn wait(&self) -> Option<i32> {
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

    /// Devuelve el ejecutable GUI shim (`cockpit-exec.exe` ligero preferido, o `cockpit-mcp.exe`)
    /// para envolver CLIs headless/delegados con consola privada oculta en producción.
    pub(crate) fn agent_hidden_exec_shim() -> Option<PathBuf> {
        if cfg!(test) {
            return None;
        }
        let exec_target = crate::bridges::tools::stable_cockpit_exec_target();
        if exec_target.is_file() {
            return Some(exec_target);
        }
        let stable = crate::bridges::tools::stable_cockpit_mcp_target();
        if stable.is_file() {
            return Some(stable);
        }
        let cur = std::env::current_exe().ok()?;
        let sibling_exec = cur.with_file_name("cockpit-exec.exe");
        if sibling_exec.is_file() {
            return Some(sibling_exec);
        }
        let stem = cur
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            stem.as_str(),
            "cockpit-exec" | "cockpit-mcp" | "orchestrator-ui" | "cockpit"
        ) && cur.is_file()
        {
            Some(cur)
        } else {
            None
        }
    }

    /// Construye un `std::process::Command` que en Windows se envuelve automáticamente por el shim
    /// GUI `--exec-hidden` para heredar una consola privada oculta (0 flashes para hijos y nietos).
    pub(crate) fn hidden_console_command(program: &str, args: &[String]) -> std::process::Command {
        use std::os::windows::process::CommandExt;

        let (spawn_prog, spawn_args) = if let Some(shim) = agent_hidden_exec_shim() {
            crate::bridges::wrap_windows_stdio_hidden(program, args, &shim)
                .unwrap_or_else(|| (program.to_string(), args.to_vec()))
        } else {
            (program.to_string(), args.to_vec())
        };
        let mut cmd = std::process::Command::new(spawn_prog);
        cmd.args(spawn_args);
        cmd.creation_flags(0x0800_0000);
        cmd
    }

    /// Lanza `program` con consola privada oculta (`CREATE_NEW_CONSOLE` + `SW_HIDE`) heredando
    /// los handles stdio del proceso actual. Incluso los scripts `.cmd`/`.bat` se ejecutan vía
    /// `cmd.exe /d /c` dentro de la misma consola privada oculta (cero flashes en hijos/nietos).
    pub(crate) fn spawn_with_hidden_console(
        program: &str,
        args: &[String],
    ) -> Option<HiddenConsoleChild> {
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
            si.h_std_input = if h_in == INVALID_HANDLE {
                std::ptr::null_mut()
            } else {
                h_in
            };
            si.h_std_output = if h_out == INVALID_HANDLE {
                std::ptr::null_mut()
            } else {
                h_out
            };
            si.h_std_error = if h_err == INVALID_HANDLE {
                std::ptr::null_mut()
            } else {
                h_err
            };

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
            // SAFETY: CreateProcessW succeeded and returned an owned process handle.
            let handle = OwnedHandle::from_raw_handle(pi.h_process);
            Some(HiddenConsoleChild {
                handle,
                pid: pi.dw_process_id,
            })
        }
    }
}

#[cfg(windows)]
pub(crate) use win_impl::{
    agent_hidden_exec_shim, hidden_console_command, spawn_with_hidden_console,
};

#[cfg(not(windows))]
pub(crate) fn hidden_console_command(program: &str, args: &[String]) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_windows_cmdline_quotes_spaces_quotes_and_backslashes() {
        let cmd = format_windows_cmdline(
            r"C:\Program Files\nodejs\node.exe",
            &[
                "script.js".into(),
                "hello world".into(),
                r#"say "hi""#.into(),
                r"C:\dir with space\".into(),
                String::new(),
            ],
        );
        assert_eq!(
            cmd,
            r#""C:\Program Files\nodejs\node.exe" script.js "hello world" "say \"hi\"" "C:\dir with space\\" """#
        );
    }

    #[cfg(windows)]
    #[test]
    fn spawn_with_hidden_console_runs_and_exits_cleanly() {
        let child = spawn_with_hidden_console(
            "cmd.exe",
            &["/d".into(), "/c".into(), "exit".into(), "0".into()],
        )
        .expect("cmd.exe should spawn with hidden console");
        assert_ne!(child.pid, 0);
        assert_eq!(child.wait(), Some(0));
    }
}
