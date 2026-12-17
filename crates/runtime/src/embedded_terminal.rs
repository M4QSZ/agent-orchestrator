//! Terminal interactiva embebida por worktree (perezosa: 0 RAM cuando está cerrada).
//!
//! - Windows usa ConPTY con PowerShell y recurre a tuberías si no está disponible.
//! - Linux y macOS usan una PTY con la shell del usuario o /bin/sh.
//! - Detecta automáticamente URLs locales (`http://localhost:<puerto>`) para Live Preview.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use orchestrator_core::{AnsiParser, AnsiStyle, StyledSegment};

const MAX_SCROLLBACK_LINES: usize = 1_200;

/// Instantánea inmutable de la terminal para renderizar en la UI sin bloquear la shell.
#[derive(Debug, Clone, Default)]
pub struct TerminalSnapshot {
    pub working_dir: PathBuf,
    pub running: bool,
    pub lines: Vec<String>,
    pub styled_lines: Vec<Vec<StyledSegment>>,
    pub detected_urls: Vec<String>,
    pub rows: u16,
    pub cols: u16,
}

struct SharedTermState {
    lines: VecDeque<Vec<StyledSegment>>,
    partial: Vec<StyledSegment>,
    detected_urls: Vec<String>,
    running: bool,
    rows: u16,
    cols: u16,
    last_cursor_row: Option<u16>,
}

fn plain_char_len(segs: &[StyledSegment]) -> usize {
    segs.iter().map(|s| s.text.chars().count()).sum()
}

fn push_spaces(line: &mut Vec<StyledSegment>, count: usize) {
    for _ in 0..count.min(80) {
        push_styled_char(line, ' ', AnsiStyle::default());
    }
}

fn parse_csi_cup_coords(params: &str) -> (u16, u16) {
    if params.is_empty() {
        return (1, 1);
    }
    let mut parts = params.split(';');
    let row = parts
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(1);
    let col = parts
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(1);
    (row, col)
}

fn segments_to_plain(segs: &[StyledSegment]) -> String {
    let mut out = String::new();
    for s in segs {
        out.push_str(&s.text);
    }
    out
}

fn push_styled_char(line: &mut Vec<StyledSegment>, ch: char, style: AnsiStyle) {
    if let Some(last) = line.last_mut()
        && last.style == style
    {
        last.text.push(ch);
        return;
    }
    line.push(StyledSegment {
        text: ch.to_string(),
        style,
    });
}

fn pop_styled_char(line: &mut Vec<StyledSegment>) {
    while let Some(last) = line.last_mut() {
        if last.text.pop().is_some() {
            if last.text.is_empty() {
                line.pop();
            }
            return;
        }
        line.pop();
    }
}

fn push_clean_line(st: &mut SharedTermState, segs: Vec<StyledSegment>) {
    let plain = segments_to_plain(&segs);
    extract_local_urls(&plain, &mut st.detected_urls);
    st.lines.push_back(segs);
    while st.lines.len() > MAX_SCROLLBACK_LINES {
        st.lines.pop_front();
    }
}

#[cfg(windows)]
fn push_plain_line(st: &mut SharedTermState, line: String) {
    let segs = if line.is_empty() {
        Vec::new()
    } else {
        vec![StyledSegment {
            text: line,
            style: AnsiStyle::default(),
        }]
    };
    push_clean_line(st, segs);
}

/// Procesa un fragmento crudo de salida PTY/shell preservando colores ANSI SGR,
/// sobrescritura de barras de progreso (`\r`) y secuencias VT100 de limpieza (`ESC[2J`, `ESC[2K`).
fn ingest_terminal_chunk(st: &mut SharedTermState, parser: &mut AnsiParser, chunk: &str) {
    let bytes = chunk.as_bytes();
    let mut i = 0usize;
    let mut seg_start = 0usize;

    let flush_span = |st: &mut SharedTermState, parser: &mut AnsiParser, span: &str| {
        if span.is_empty() {
            return;
        }
        // Split around bare '\r' so progress bars overwrite the current line cleanly
        // without clobbering '\r\n' line endings.
        let mut cursor = 0usize;
        let sb = span.as_bytes();
        while cursor < sb.len() {
            if let Some(rel_cr) = span[cursor..].find('\r') {
                let cr_pos = cursor + rel_cr;
                let before = &span[cursor..cr_pos];
                for seg in parser.parse_chunk(before) {
                    for ch in seg.text.chars() {
                        match ch {
                            '\n' => {
                                let finished = std::mem::take(&mut st.partial);
                                push_clean_line(st, finished);
                                st.last_cursor_row = None;
                            }
                            '\x08' => pop_styled_char(&mut st.partial),
                            other => push_styled_char(&mut st.partial, other, seg.style),
                        }
                    }
                }
                if sb.get(cr_pos + 1) == Some(&b'\n') {
                    let finished = std::mem::take(&mut st.partial);
                    push_clean_line(st, finished);
                    st.last_cursor_row = None;
                    cursor = cr_pos + 2;
                } else {
                    st.partial.clear();
                    cursor = cr_pos + 1;
                }
            } else {
                for seg in parser.parse_chunk(&span[cursor..]) {
                    for ch in seg.text.chars() {
                        match ch {
                            '\n' => {
                                let finished = std::mem::take(&mut st.partial);
                                push_clean_line(st, finished);
                                st.last_cursor_row = None;
                            }
                            '\x08' => pop_styled_char(&mut st.partial),
                            other => push_styled_char(&mut st.partial, other, seg.style),
                        }
                    }
                }
                break;
            }
        }
    };

    while i < bytes.len() {
        if bytes[i] == 0x1B && i + 1 < bytes.len() {
            // OSC sequence: ESC ] ... BEL  or  ESC ] ... ESC \  (e.g. ConPTY window title)
            if bytes[i + 1] == b']' {
                flush_span(st, parser, &chunk[seg_start..i]);
                let mut j = i + 2;
                while j < bytes.len() {
                    if bytes[j] == 0x07 {
                        j += 1;
                        break;
                    }
                    if bytes[j] == 0x1B && j + 1 < bytes.len() && bytes[j + 1] == b'\\' {
                        j += 2;
                        break;
                    }
                    j += 1;
                }
                i = j;
                seg_start = i;
                continue;
            }
            // CSI sequence: ESC [ <params> <final>
            if bytes[i + 1] == b'[' {
                let mut j = i + 2;
                while j < bytes.len() && !(0x40..=0x7E).contains(&bytes[j]) {
                    j += 1;
                }
                if j < bytes.len() {
                    let final_b = bytes[j];
                    let params = chunk.get(i + 2..j).unwrap_or("");
                    if final_b == b'J' && matches!(params, "2" | "3") {
                        flush_span(st, parser, &chunk[seg_start..i]);
                        st.lines.clear();
                        st.partial.clear();
                        st.last_cursor_row = None;
                        i = j + 1;
                        seg_start = i;
                        continue;
                    }
                    if final_b == b'K' && matches!(params, "" | "0" | "2") {
                        flush_span(st, parser, &chunk[seg_start..i]);
                        if params == "2" {
                            st.partial.clear();
                        }
                        i = j + 1;
                        seg_start = i;
                        continue;
                    }
                    // Cursor Forward (`ESC[nC`): Windows ConPTY encodes horizontal spacing this way.
                    if final_b == b'C' {
                        flush_span(st, parser, &chunk[seg_start..i]);
                        let count = params.parse::<usize>().unwrap_or(1).clamp(1, 80);
                        push_spaces(&mut st.partial, count);
                        i = j + 1;
                        seg_start = i;
                        continue;
                    }
                    // Cursor Horizontal Absolute (`ESC[nG`): column 1 resets the current line
                    // (progress bars / spinners), while >1 pads to the target column.
                    if final_b == b'G' {
                        flush_span(st, parser, &chunk[seg_start..i]);
                        let col = params.parse::<usize>().unwrap_or(1).max(1);
                        if col <= 1 {
                            st.partial.clear();
                        } else {
                            let cur_len = plain_char_len(&st.partial);
                            if col - 1 > cur_len {
                                push_spaces(&mut st.partial, col - 1 - cur_len);
                            }
                        }
                        i = j + 1;
                        seg_start = i;
                        continue;
                    }
                    // Vertical Position Absolute (`ESC[nd`): flush row when jumping to another row.
                    if final_b == b'd' {
                        flush_span(st, parser, &chunk[seg_start..i]);
                        let row = params.parse::<u16>().unwrap_or(1).max(1);
                        if st.last_cursor_row != Some(row)
                            && !segments_to_plain(&st.partial).trim().is_empty()
                        {
                            let finished = std::mem::take(&mut st.partial);
                            push_clean_line(st, finished);
                        }
                        st.last_cursor_row = Some(row);
                        i = j + 1;
                        seg_start = i;
                        continue;
                    }
                    // Windows ConPTY and full-screen TUIs move between rows via CUP (`ESC[r;cH`/`f`)
                    // or CNL (`ESC[nE`) instead of emitting `\n`; flush on any row change or col-1 jump
                    // and preserve column indentation/spacing when `col > 1`.
                    if matches!(final_b, b'H' | b'f' | b'E') {
                        flush_span(st, parser, &chunk[seg_start..i]);
                        if final_b == b'E' {
                            if !segments_to_plain(&st.partial).trim().is_empty() {
                                let finished = std::mem::take(&mut st.partial);
                                push_clean_line(st, finished);
                            } else {
                                st.partial.clear();
                            }
                            st.last_cursor_row = None;
                        } else {
                            let (row, col) = parse_csi_cup_coords(params);
                            let row_changed = st.last_cursor_row.is_some_and(|prev| prev != row);
                            if row_changed || col == 1 {
                                if !segments_to_plain(&st.partial).trim().is_empty() {
                                    let finished = std::mem::take(&mut st.partial);
                                    push_clean_line(st, finished);
                                } else {
                                    st.partial.clear();
                                }
                                if col > 1 {
                                    push_spaces(&mut st.partial, (col as usize).saturating_sub(1));
                                }
                            } else {
                                let target_col = (col as usize).saturating_sub(1);
                                let cur_len = plain_char_len(&st.partial);
                                if target_col > cur_len {
                                    push_spaces(&mut st.partial, target_col - cur_len);
                                }
                            }
                            st.last_cursor_row = Some(row);
                        }
                        i = j + 1;
                        seg_start = i;
                        continue;
                    }
                    // Ignore non-SGR CSI control sequences (e.g. cursor show/hide `?25h`, DSR `6n`)
                    // while passing SGR (`m`) through to `AnsiParser`.
                    if final_b != b'm' {
                        flush_span(st, parser, &chunk[seg_start..i]);
                        i = j + 1;
                        seg_start = i;
                        continue;
                    }
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    flush_span(st, parser, &chunk[seg_start..]);
    let cur_preview = segments_to_plain(&st.partial);
    extract_local_urls(&cur_preview, &mut st.detected_urls);
}

// Reads can split UTF-8, CRLF, title changes and even the initial ConPTY cursor query.
// Keep only the unfinished suffix, separately for each output stream.
fn complete_prefix(bytes: &[u8]) -> usize {
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        match bytes[i] {
            b'\r' if i + 1 == bytes.len() => return i,
            0x1b => {
                let Some(&kind) = bytes.get(i + 1) else {
                    return i;
                };
                i += 2;
                match kind {
                    b'[' => {
                        while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                            i += 1;
                        }
                        if i == bytes.len() {
                            return start;
                        }
                        i += 1;
                    }
                    b']' => loop {
                        if i == bytes.len() {
                            return start;
                        }
                        if bytes[i] == 7 || (bytes[i] == b'\\' && bytes[i - 1] == 0x1b) {
                            i += 1;
                            break;
                        }
                        i += 1;
                    },
                    _ => {}
                }
            }
            0xc2..=0xf4 if bytes.len() - i < 4 => {
                if let Err(err) = std::str::from_utf8(&bytes[i..])
                    && err.error_len().is_none()
                {
                    return i + err.valid_up_to();
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    i
}

fn spawn_stream_reader<R: Read + Send + 'static>(
    name: &'static str,
    mut reader: R,
    state_bg: Arc<Mutex<SharedTermState>>,
    rev_bg: Arc<TerminalRevision>,
    dsr_writer: Option<Arc<Mutex<Option<Box<dyn Write + Send>>>>>,
    mark_stopped_on_eof: bool,
) -> Result<(), String> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let mut parser = AnsiParser::new();
            let mut buf = [0u8; 4096];
            let mut pending = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        pending.extend_from_slice(&buf[..n]);
                        let end = complete_prefix(&pending);
                        if end == 0 {
                            // Bound malformed unterminated escape sequences.
                            if pending.len() > 16_384 {
                                pending.clear();
                            }
                            continue;
                        }
                        let chunk = String::from_utf8_lossy(&pending[..end]);
                        // Answer VT100 Device Status Report (`ESC[6n` cursor position query)
                        // immediately so Windows ConPTY + PSReadLine never block waiting for CPR.
                        if chunk.contains("\x1b[6n")
                            && let Some(ref w_arc) = dsr_writer
                            && let Ok(mut guard) = w_arc.lock()
                            && let Some(ref mut w) = *guard
                        {
                            let _ = w.write_all(b"\x1b[1;1R");
                            let _ = w.flush();
                        }
                        let mut st = state_bg.lock().unwrap_or_else(|e| e.into_inner());
                        ingest_terminal_chunk(&mut st, &mut parser, &chunk);
                        drop(st);
                        pending.drain(..end);
                        rev_bg.bump();
                    }
                }
            }
            if mark_stopped_on_eof {
                if let Ok(mut st) = state_bg.lock() {
                    if !segments_to_plain(&st.partial).trim().is_empty() {
                        let rest = std::mem::take(&mut st.partial);
                        push_clean_line(&mut st, rest);
                    }
                    st.running = false;
                }
                rev_bg.bump();
            }
        })
        .map(|_| ())
        .map_err(|e| format!("No se pudo iniciar hilo lector de terminal: {e}"))
}

#[cfg(windows)]
fn kill_shell_descendants(shell_pid: u32) -> usize {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

    let mut sys = System::new_with_specifics(
        RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()),
    );
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let root = Pid::from_u32(shell_pid);
    let mut to_kill = Vec::new();
    let mut frontier = vec![root];
    while let Some(parent) = frontier.pop() {
        for (&pid, proc_) in sys.processes() {
            if proc_.parent() == Some(parent) && pid != root && !to_kill.contains(&pid) {
                to_kill.push(pid);
                frontier.push(pid);
            }
        }
    }
    let mut killed = 0usize;
    for pid in to_kill.into_iter().rev() {
        if let Some(proc_) = sys.process(pid)
            && proc_.kill()
        {
            killed += 1;
        }
    }
    killed
}

// Coalesce bursts without dropping bytes or waking an idle UI.
struct TerminalRevision {
    seq: AtomicU64,
    wake: flume::Sender<()>,
    changes: flume::Receiver<()>,
}

impl TerminalRevision {
    fn new() -> Self {
        let (wake, changes) = flume::bounded(1);
        Self { seq: AtomicU64::new(1), wake, changes }
    }

    fn bump(&self) {
        self.seq.fetch_add(1, Ordering::Relaxed);
        let _ = self.wake.try_send(());
    }
}

/// Sesión interactiva PTY real ligada a un directorio/worktree (macOS, Linux y Windows ConPTY).
pub struct EmbeddedTerminal {
    working_dir: PathBuf,
    master: Mutex<Option<Box<dyn portable_pty::MasterPty + Send>>>,
    writer: Arc<Mutex<Option<Box<dyn Write + Send>>>>,
    state: Arc<Mutex<SharedTermState>>,
    #[cfg(windows)]
    fallback_child: Arc<Mutex<Option<std::process::Child>>>,
    pty_child: Arc<Mutex<Option<Box<dyn portable_pty::Child + Send + Sync>>>>,
    revision: Arc<TerminalRevision>,
}

impl EmbeddedTerminal {
    pub fn spawn(working_dir: &Path) -> Result<Self, String> {
        Self::spawn_program(working_dir, None)
    }

    /// Start an allowlisted executable directly, never type a command into an existing session.
    pub fn spawn_cli(working_dir: &Path, id: &str) -> Result<Self, String> {
        let binary = crate::cli_catalog::resolve(id).ok_or_else(|| format!("CLI unavailable: {id}"))?;
        Self::spawn_program(working_dir, Some(&binary))
    }

    /// Arranca una shell interactiva PTY real (Windows ConPTY con fallback seguro a PowerShell
    /// con tuberías si ConPTY no está disponible en builds muy antiguos de Windows 10).
    #[cfg(windows)]
    fn spawn_program(working_dir: &Path, program: Option<&Path>) -> Result<Self, String> {
        if !working_dir.is_dir() {
            return Err(format!(
                "Directorio de terminal no disponible: {}",
                working_dir.display()
            ));
        }
        use portable_pty::{CommandBuilder, PtySize, native_pty_system};

        // Fast PATH probe for PowerShell 7 (`pwsh.exe`) without spawning a `.NET` child process.
        let has_pwsh_on_path = std::env::var_os("PATH").is_some_and(|paths| {
            std::env::split_paths(&paths).any(|dir| dir.join("pwsh.exe").is_file())
        });
        let prefer_piped_fallback = std::env::var_os("CI").is_some() && !cfg!(test);

        // 1) Try native Windows ConPTY for real interactive TTY, ANSI colors, Ctrl+C & resize
        //    (skip ConPTY on headless CI runners where CreatePseudoConsole can stall without a desktop).
        let pty_sys = native_pty_system();
        if !prefer_piped_fallback
            && let Ok(pair) = pty_sys.openpty(PtySize {
                rows: 32,
                cols: 110,
                pixel_width: 0,
                pixel_height: 0,
            })
        {
            let shell = if has_pwsh_on_path {
                "pwsh.exe"
            } else {
                "powershell.exe"
            };
            let is_cmd = program.is_some_and(|p| p.extension().is_some_and(|ext| ext == "cmd"));
            let mut cmd = CommandBuilder::new(program.filter(|_| !is_cmd).map(Path::as_os_str)
                .unwrap_or_else(|| std::ffi::OsStr::new(shell)));
            if let Some(path) = program {
                if is_cmd {
                    // npm shims. Treat the full path as data, never PowerShell syntax.
                    cmd.env("COCKPIT_CLI_BINARY", path);
                    cmd.args(["-NoLogo", "-NoProfile", "-Command", "& $env:COCKPIT_CLI_BINARY"]);
                }
            } else {
            cmd.arg("-NoLogo");
            cmd.arg("-NoProfile");
            // GPUI already edits and recalls commands. Avoid PSReadLine repainting the
            // prompt and writing to the user's console history from the embedded PTY.
            cmd.arg("-NoExit");
            cmd.arg("-Command");
            // A launcher may ignore Ctrl+C, a flag inherited even across ConPTY.
            // Reset it inside this shell only. Restricted PowerShell may forbid Add-Type.
            cmd.arg(r#"$OutputEncoding = [System.Text.UTF8Encoding]::new($false); try { [Console]::OutputEncoding = $OutputEncoding; [Console]::InputEncoding = $OutputEncoding } catch {}; Remove-Module PSReadLine -ErrorAction SilentlyContinue; try { Add-Type -Name ConsoleSignals -Namespace Cockpit -MemberDefinition '[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(System.IntPtr handler, bool ignore);' -ErrorAction Stop; [void][Cockpit.ConsoleSignals]::SetConsoleCtrlHandler([IntPtr]::Zero, $false) } catch {}"#);
            }
            cmd.cwd(working_dir);
            cmd.env("TERM", "xterm-256color");
            if let Ok(child) = pair.slave.spawn_command(cmd) {
                drop(pair.slave);
                if let (Ok(reader), Ok(writer)) =
                    (pair.master.try_clone_reader(), pair.master.take_writer())
                {
                    let state = Arc::new(Mutex::new(SharedTermState {
                        lines: VecDeque::with_capacity(256),
                        partial: Vec::new(),
                        detected_urls: Vec::new(),
                        running: true,
                        rows: 32,
                        cols: 110,
                        last_cursor_row: None,
                    }));
                    let revision = Arc::new(TerminalRevision::new());
                    let writer_arc: Arc<Mutex<Option<Box<dyn Write + Send>>>> =
                        Arc::new(Mutex::new(Some(writer)));
                    if spawn_stream_reader(
                        "cockpit-conpty-reader",
                        reader,
                        Arc::clone(&state),
                        Arc::clone(&revision),
                        Some(Arc::clone(&writer_arc)),
                        true,
                    )
                    .is_ok()
                    {
                        return Ok(Self {
                            working_dir: working_dir.to_path_buf(),
                            master: Mutex::new(Some(pair.master)),
                            writer: writer_arc,
                            state,
                            fallback_child: Arc::new(Mutex::new(None)),
                            pty_child: Arc::new(Mutex::new(Some(child))),
                            revision,
                        });
                    }
                }
            }
        }

        if program.is_some() { return Err("CLI requires Windows ConPTY".into()); }
        Self::spawn_piped(working_dir)
    }

    #[cfg(windows)]
    fn spawn_piped(working_dir: &Path) -> Result<Self, String> {
        // 2) Graceful fallback: piped persistent PowerShell (legacy Win10 / restricted sandbox).
        use std::os::windows::process::CommandExt as _;
        use std::process::{Command, Stdio};

        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoLogo", "-NoProfile", "-NoExit", "-Command", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        cmd.current_dir(working_dir);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("No se pudo iniciar PowerShell interactiva: {e}"))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "No se pudo abrir entrada de PowerShell.".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "No se pudo abrir salida de PowerShell.".to_string())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "No se pudo abrir stderr de PowerShell.".to_string())?;

        // Force UTF-8 output silently so accented text & Unicode render cleanly.
        // Wrap `[Console]::OutputEncoding` in try/catch because headless/piped Windows runners
        // have no attached console handle and would otherwise emit stderr noise.
        let _ = writeln!(
            stdin,
            "$OutputEncoding = [System.Text.UTF8Encoding]::new($false); try {{ [Console]::OutputEncoding = $OutputEncoding }} catch {{}}"
        );
        let _ = stdin.flush();

        let state = Arc::new(Mutex::new(SharedTermState {
            lines: VecDeque::with_capacity(256),
            partial: Vec::new(),
            detected_urls: Vec::new(),
            running: true,
            rows: 32,
            cols: 110,
            last_cursor_row: None,
        }));
        let revision = Arc::new(TerminalRevision::new());

        spawn_stream_reader(
            "cockpit-term-stdout",
            stdout,
            Arc::clone(&state),
            Arc::clone(&revision),
            None,
            true,
        )?;
        spawn_stream_reader(
            "cockpit-term-stderr",
            stderr,
            Arc::clone(&state),
            Arc::clone(&revision),
            None,
            false,
        )?;

        Ok(Self {
            working_dir: working_dir.to_path_buf(),
            master: Mutex::new(None),
            writer: Arc::new(Mutex::new(Some(Box::new(stdin)))),
            state,
            fallback_child: Arc::new(Mutex::new(Some(child))),
            pty_child: Arc::new(Mutex::new(None)),
            revision,
        })
    }

    /// Arranca una shell interactiva PTY en Unix/macOS (`$SHELL`).
    #[cfg(not(windows))]
    fn spawn_program(working_dir: &Path, program: Option<&Path>) -> Result<Self, String> {
        if !working_dir.is_dir() {
            return Err(format!(
                "Directorio de terminal no disponible: {}",
                working_dir.display()
            ));
        }
        use portable_pty::{CommandBuilder, PtySize, native_pty_system};

        let pty_sys = native_pty_system();
        let pair = pty_sys
            .openpty(PtySize {
                rows: 32,
                cols: 110,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("No se pudo abrir PTY: {e}"))?;

        let launch = |shell: &std::ffi::OsStr| {
            let mut cmd = CommandBuilder::new(shell);
            cmd.cwd(working_dir);
            cmd.env("TERM", "xterm-256color");
            pair.slave.spawn_command(cmd)
        };
        let shell = std::env::var_os("SHELL").filter(|s| !s.is_empty());
        let sh = std::ffi::OsStr::new("/bin/sh");
        let child = match (program, shell.as_deref()) {
            (Some(binary), _) => launch(binary.as_os_str()),
            (None, Some(path)) if path != sh => launch(path).or_else(|_| launch(sh)),
            _ => launch(sh),
        }
        .map_err(|e| format!("No se pudo iniciar shell interactiva: {e}"))?;
        drop(pair.slave);
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("No se pudo abrir lectura PTY: {e}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("No se pudo abrir escritura PTY: {e}"))?;

        let state = Arc::new(Mutex::new(SharedTermState {
            lines: VecDeque::with_capacity(256),
            partial: Vec::new(),
            detected_urls: Vec::new(),
            running: true,
            rows: 32,
            cols: 110,
            last_cursor_row: None,
        }));
        let revision = Arc::new(TerminalRevision::new());

        let writer_arc: Arc<Mutex<Option<Box<dyn Write + Send>>>> =
            Arc::new(Mutex::new(Some(writer)));

        spawn_stream_reader(
            "cockpit-pty-reader",
            reader,
            Arc::clone(&state),
            Arc::clone(&revision),
            Some(Arc::clone(&writer_arc)),
            true,
        )?;

        Ok(Self {
            working_dir: working_dir.to_path_buf(),
            master: Mutex::new(Some(pair.master)),
            writer: writer_arc,
            state,
            pty_child: Arc::new(Mutex::new(Some(child))),
            revision,
        })
    }

    pub fn working_dir(&self) -> &Path {
        &self.working_dir
    }

    pub fn changes(&self) -> flume::Receiver<()> {
        self.revision.changes.clone()
    }

    /// Monotonic counter bumped whenever new output arrives, buffer clears, or process exits.
    pub fn revision(&self) -> u64 {
        self.revision.seq.load(Ordering::Relaxed)
    }

    /// Envía texto o secuencia de control a la terminal.
    pub fn write_input(&self, data: &str) -> Result<(), String> {
        let mut guard = self.writer.lock().map_err(|e| e.to_string())?;
        let Some(ref mut w) = *guard else {
            return Err("Terminal cerrada.".into());
        };
        w.write_all(data.as_bytes()).map_err(|e| e.to_string())?;
        w.flush().map_err(|e| e.to_string())
    }

    /// Envía una línea de comando seguida de retorno de carro.
    pub fn send_command(&self, line: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            let is_pty = self.master.lock().ok().is_some_and(|m| m.is_some());
            if is_pty {
                self.write_input(&format!("{line}\r"))
            } else {
                if let Ok(mut st) = self.state.lock() {
                    push_plain_line(&mut st, format!("PS> {line}"));
                }
                self.revision.bump();
                self.write_input(&format!("{line}\r\n"))
            }
        }
        #[cfg(not(windows))]
        {
            self.write_input(&format!("{line}\n"))
        }
    }

    /// Redimensiona la PTY viva (columnas y filas) sin reiniciar la shell.
    pub fn resize(&self, rows: u16, cols: u16) {
        let rows = rows.clamp(8, 200);
        let cols = cols.clamp(30, 320);
        if let Ok(mut st) = self.state.lock() {
            if st.rows == rows && st.cols == cols {
                return;
            }
            st.rows = rows;
            st.cols = cols;
        }
        if let Ok(master_guard) = self.master.lock()
            && let Some(ref master) = *master_guard
        {
            let _ = master.resize(portable_pty::PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    pub fn send_ctrl_c(&self) -> Result<(), String> {
        #[cfg(windows)]
        {
            let is_pty = self.master.lock().ok().is_some_and(|m| m.is_some());
            if is_pty {
                return self.write_input("\x03");
            }
            let pid_opt = self
                .fallback_child
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|c| c.id()));
            let killed = pid_opt.map(kill_shell_descendants).unwrap_or(0);
            if let Ok(mut st) = self.state.lock() {
                push_plain_line(
                    &mut st,
                    if killed > 0 {
                        "^C (proceso detenido)".into()
                    } else {
                        "^C".into()
                    },
                );
            }
            self.revision.bump();
            Ok(())
        }
        #[cfg(not(windows))]
        {
            self.write_input("\x03")
        }
    }

    pub fn clear_buffer(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.lines.clear();
            st.partial.clear();
            st.last_cursor_row = None;
        }
        self.revision.bump();
    }

    pub fn snapshot(&self, tail_lines: usize) -> TerminalSnapshot {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let cap = tail_lines.clamp(20, MAX_SCROLLBACK_LINES);
        let skip = st.lines.len().saturating_sub(cap);
        let mut styled_lines: Vec<Vec<StyledSegment>> =
            st.lines.iter().skip(skip).cloned().collect();
        if !segments_to_plain(&st.partial).trim().is_empty() {
            styled_lines.push(st.partial.clone());
        }
        let lines = styled_lines
            .iter()
            .map(|segs| segments_to_plain(segs))
            .collect();
        TerminalSnapshot {
            working_dir: self.working_dir.clone(),
            running: st.running,
            lines,
            styled_lines,
            detected_urls: st.detected_urls.clone(),
            rows: st.rows,
            cols: st.cols,
        }
    }

    /// Devuelve el tail filtrado por `cli_filter` listo para pegar al chat ahorrando tokens.
    pub fn filtered_tail_for_chat(&self, tail_lines: usize) -> String {
        let snap = self.snapshot(tail_lines);
        let raw = snap.lines.join("\n");
        crate::cli_filter::filter_cli_output(Some("terminal"), &raw, Some(3_000)).text
    }

    pub fn shutdown(&self) {
        if let Ok(mut w) = self.writer.lock() {
            *w = None;
        }
        #[cfg(windows)]
        if let Ok(mut c) = self.fallback_child.lock()
            && let Some(mut ch) = c.take()
        {
            crate::resource_guard::kill_process_tree(&mut ch);
        }
        if let Ok(mut c) = self.pty_child.lock()
            && let Some(mut ch) = c.take()
        {
            #[cfg(windows)]
            let _ = ch.kill();
            #[cfg(unix)]
            if ch.kill().is_ok() {
                let _ = ch.wait();
            }
        }
        if let Ok(mut m) = self.master.lock() {
            *m = None;
        }
        if let Ok(mut st) = self.state.lock() {
            st.running = false;
        }
        self.revision.bump();
    }
}

impl Drop for EmbeddedTerminal {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Detecta URLs locales (`http://localhost:<puerto>` o `http://127.0.0.1:<puerto>`) en la salida.
pub fn extract_local_urls(line: &str, out: &mut Vec<String>) {
    for prefix in ["http://localhost", "http://127.0.0.1", "https://localhost"] {
        let mut rest = line;
        while let Some(idx) = rest.find(prefix) {
            let tail = &rest[idx..];
            let end = tail
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | '>' | ',' | ';')
                })
                .unwrap_or(tail.len());
            let candidate = tail[..end].trim_end_matches(['.', '/']).to_string();
            let port = candidate[prefix.len()..]
                .strip_prefix(':')
                .and_then(|s| s.split(['/', '?', '#']).next())
                .and_then(|s| s.parse::<u16>().ok());
            if port.is_some_and(|p| p > 0) && !out.contains(&candidate) {
                out.push(candidate);
                if out.len() > 8 {
                    out.remove(0);
                }
            }
            rest = &tail[end..];
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn terminal_changes_coalesce_without_losing_revisions() {
        let rev = super::TerminalRevision::new();
        assert!(rev.changes.try_recv().is_err());
        for _ in 0..200 { rev.bump(); }
        assert_eq!(rev.seq.load(std::sync::atomic::Ordering::Relaxed), 201);
        assert_eq!(rev.changes.len(), 1);
        rev.changes.try_recv().unwrap();
        rev.bump();
        assert!(rev.changes.try_recv().is_ok());
    }

    use super::*;

    #[test]
    fn fragmented_terminal_output_preserves_utf8_escapes_and_crlf() {
        let mut pending = Vec::new();
        let mut chunks = Vec::new();
        for &byte in "ñ🦊\r\n\x1b[6n\x1b[32m\x1b]0;title\x1b\\".as_bytes() {
            pending.push(byte);
            let end = complete_prefix(&pending);
            if end > 0 {
                chunks.push(String::from_utf8(pending.drain(..end).collect()).unwrap());
            }
        }
        assert_eq!(
            chunks,
            [
                "ñ",
                "🦊",
                "\r\n",
                "\x1b[6n",
                "\x1b[32m",
                "\x1b]0;title\x1b\\"
            ]
        );
    }

    #[test]
    fn invalid_worktree_never_runs_commands_in_the_app_directory() {
        assert!(
            EmbeddedTerminal::spawn(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("Cargo.toml")
                    .as_path()
            )
            .is_err()
        );
    }

    #[test]
    fn detects_local_dev_server_urls_without_duplicates() {
        let mut urls = Vec::new();
        extract_local_urls(
            "  ➜  Local:   http://localhost:5173/  (ready in 210 ms)",
            &mut urls,
        );
        extract_local_urls(
            "Listening on http://127.0.0.1:3000 and http://localhost:5173",
            &mut urls,
        );
        extract_local_urls("https://localhost:not-a-port http://localhost:99999", &mut urls);
        assert_eq!(urls, vec!["http://localhost:5173", "http://127.0.0.1:3000"]);
    }

    // ConPTY and piped PowerShell compete for cold startup on small Windows
    // runners. Serialize only these three integration tests, never user shells.
    #[cfg(windows)]
    static SHELL_TEST: Mutex<()> = Mutex::new(());

    #[test]
    fn interrupt_returns_control_to_the_same_pty() {
        #[cfg(windows)]
        let _shell = SHELL_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let term = EmbeddedTerminal::spawn(&std::env::temp_dir()).unwrap();
        if term.master.lock().unwrap().is_none() {
            // Legacy PowerShell pipes have no terminal signal support.
            return;
        }
        let wait_for = |marker: &str, seconds: u64| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
            loop {
                let snap = term.snapshot(40);
                if snap.lines.iter().any(|l| l.trim() == marker) {
                    return;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "{marker}: {:?}",
                    snap.lines
                );
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        };
        #[cfg(windows)]
        term.send_command("echo RUNNING; Start-Sleep -Seconds 20")
            .unwrap();
        #[cfg(not(windows))]
        term.send_command("echo RUNNING; sleep 20").unwrap();
        wait_for("RUNNING", if cfg!(windows) { 45 } else { 8 });
        std::thread::sleep(std::time::Duration::from_millis(150));
        term.send_ctrl_c().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        term.send_command("echo RESUMED").unwrap();
        // Stay below the 20s sleep so a lost Ctrl+C can never pass by timeout.
        wait_for("RESUMED", 8);
    }

    #[cfg(unix)]
    #[test]
    fn cli_program_does_not_fall_back_to_a_shell() {
        let dir = std::env::temp_dir();
        assert!(EmbeddedTerminal::spawn_cli(&dir, "codex; echo BAD").is_err());
        assert!(EmbeddedTerminal::spawn_program(&dir, Some(&dir.join("no-such-cockpit-cli"))).is_err());
        let cat = EmbeddedTerminal::spawn_program(&dir, Some(std::path::Path::new("/bin/cat"))).unwrap();
        cat.send_command("fake-session-101").unwrap();
        for _ in 0..100 {
            if cat.filtered_tail_for_chat(8).contains("fake-session-101") {
                cat.shutdown();
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        panic!("No line from CLI");
    }

    #[test]
    fn spawned_terminal_stays_alive_and_runs_persistent_commands() {
        #[cfg(windows)]
        let _shell = SHELL_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let term = EmbeddedTerminal::spawn(&std::env::temp_dir()).expect("spawn terminal");
        check_persistent_commands(term);
    }

    #[cfg(windows)]
    #[test]
    fn piped_powershell_runs_persistent_commands() {
        let _shell = SHELL_TEST.lock().unwrap_or_else(|e| e.into_inner());
        check_persistent_commands(EmbeddedTerminal::spawn_piped(&std::env::temp_dir()).unwrap());
    }

    fn check_persistent_commands(term: EmbeddedTerminal) {
        term.resize(24, 88);
        assert!(
            term.snapshot(20).running,
            "terminal closed immediately after spawn"
        );
        term.send_command("echo COCKPIT_TERM_OK_1")
            .expect("write 1");
        term.send_command("echo COCKPIT_TERM_OK_2")
            .expect("write 2");
        let timeout_secs = if cfg!(windows) { 45 } else { 6 };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
        let mut saw_both = false;
        while std::time::Instant::now() < deadline {
            let snap = term.snapshot(80);
            let has1 = snap.lines.iter().any(|l| l.trim() == "COCKPIT_TERM_OK_1");
            let has2 = snap.lines.iter().any(|l| l.trim() == "COCKPIT_TERM_OK_2");
            if has1 && has2 {
                saw_both = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        assert!(
            saw_both,
            "expected command outputs in snapshot: {:?}",
            term.snapshot(40).lines
        );
        term.shutdown();
        assert!(!term.snapshot(20).running);
        assert!(term.send_command("echo closed").is_err());
    }

    #[test]
    fn vt100_ingestion_preserves_ansi_colors_handles_cr_progress_and_clear_screen() {
        let mut st = SharedTermState {
            lines: VecDeque::new(),
            partial: Vec::new(),
            detected_urls: Vec::new(),
            running: true,
            rows: 32,
            cols: 110,
            last_cursor_row: None,
        };
        let mut parser = AnsiParser::new();

        // Styled ANSI line + carriage-return progress overwrite
        ingest_terminal_chunk(&mut st, &mut parser, "\x1b[32mPASS\x1b[0m build\r\n");
        ingest_terminal_chunk(&mut st, &mut parser, "Progress 10%\rProgress 100%\n");
        assert_eq!(st.lines.len(), 2);
        assert_eq!(segments_to_plain(&st.lines[0]), "PASS build");
        assert_eq!(
            st.lines[0][0].style.fg,
            Some(orchestrator_core::AnsiColor::Green)
        );
        assert_eq!(segments_to_plain(&st.lines[1]), "Progress 100%");

        // ESC[2J clears screen
        ingest_terminal_chunk(&mut st, &mut parser, "\x1b[2JFresh screen\n");
        assert_eq!(st.lines.len(), 1);
        assert_eq!(segments_to_plain(&st.lines[0]), "Fresh screen");

        // Windows ConPTY OSC window title + CUP row jumps flush lines cleanly
        ingest_terminal_chunk(
            &mut st,
            &mut parser,
            "\x1b]0;Windows PowerShell\x07\x1b[1;1HPS> echo ok\x1b[2;1HCOCKPIT_TERM_OK_1\x1b[3;1H",
        );
        let plain: Vec<String> = st.lines.iter().map(|l| segments_to_plain(l)).collect();
        assert!(
            plain.iter().any(|l| l.trim() == "COCKPIT_TERM_OK_1"),
            "got: {plain:?}"
        );
        assert!(
            !plain.iter().any(|l| l.contains("Windows PowerShell")),
            "OSC leaked: {plain:?}"
        );
    }

    #[test]
    fn conpty_cursor_forward_indented_cup_and_cha_progress_render_cleanly() {
        let mut st = SharedTermState {
            lines: VecDeque::new(),
            partial: Vec::new(),
            detected_urls: Vec::new(),
            running: true,
            rows: 32,
            cols: 110,
            last_cursor_row: None,
        };
        let mut parser = AnsiParser::new();

        // ConPTY `ESC[4C` spacing + indented row jump `ESC[2;5H` must not glue rows together.
        ingest_terminal_chunk(
            &mut st,
            &mut parser,
            "\x1b[1;1HCompiling\x1b[3Cdemo\x1b[2;5HFinished\x1b[3;1H",
        );
        // `ESC[1G` overwrites current progress line instead of concatenating.
        ingest_terminal_chunk(
            &mut st,
            &mut parser,
            "Building 10%\x1b[1GBuilding 100%\x1b[4dDone\n",
        );

        let plain: Vec<String> = st.lines.iter().map(|l| segments_to_plain(l)).collect();
        assert_eq!(
            plain,
            vec![
                "Compiling   demo",
                "    Finished",
                "Building 100%",
                "Done"
            ]
        );
    }
}
