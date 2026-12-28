//! Panel derecho de Terminal interactiva embebida por worktree (perezosa: 0 RAM cuando está cerrada).
// cockpit-size: Coordina el ciclo de vida del PTY, sesiones estacionadas, pestañas de procesos y render GPUI compartido.

use crate::readability::ui_px;
use super::*;

type TerminalSessionKey = (Option<ThreadId>, PathBuf, Option<&'static str>);

const MAX_PARKED_TERMINAL_SESSIONS: usize = 6;

thread_local! {
    static TERMINAL_SESSION_LRU: std::cell::RefCell<std::collections::VecDeque<TerminalSessionKey>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

impl AgentCockpitApp {
    pub(in crate::app) fn open_terminal_panel(&mut self, cx: &mut Context<Self>) {
        if self.right_panel_open && !self.right_panel_menu_open && self.right_panel_terminal_open {
            self.right_panel_terminal_open = false;
            self.right_panel_open = false;
            self.terminal_poll_task = None;
            cx.notify();
            return;
        }
        self.focus_terminal_panel(None, cx);
    }

    pub(in crate::app) fn refresh_terminal_processes_now(&self, cx: &mut Context<Self>) {
        let ws = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        let scoped_ws = (!is_general_chat_dir(&ws)).then_some(ws);
        let tid = self.active_thread.map(|id| id.to_string());
        cx.spawn(async move |weak_self, cx| {
            let procs = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::resource_guard::active_terminal_processes_scoped(
                        scoped_ws.as_deref(),
                        tid.as_deref(),
                        false,
                    )
                })
                .await;
            let _ = weak_self.update(cx, |this, cx| {
                let Some(owner) = this.active_thread.map(|id| id.to_string()) else {
                    if !this.active_processes.is_empty() {
                        this.active_processes.clear();
                        cx.notify();
                    }
                    return;
                };
                if procs.iter().any(|p| p.thread_id.as_deref() != Some(owner.as_str())) {
                    return;
                }
                if this.active_processes != procs {
                    this.active_processes = procs;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Abre (o mantiene abierto) el panel derecho en la pestaña Terminal, opcionalmente
    /// iniciando la shell interactiva en el directorio de un proceso activo seleccionado.
    pub(in crate::app) fn focus_terminal_panel(
        &mut self,
        preferred_dir: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.subagent_view = None;
        self.right_panel_menu_open = false;
        self.right_panel_changes_open = false;
        self.right_panel_media_open = false;
        self.right_panel_roblox_open = false;
        self.right_panel_preview_open = false;
        self.native_browser.hide_all();
        self.right_panel_terminal_open = true;
        self.right_panel_open = true;
        self.right_panel_tab_seq = self.right_panel_tab_seq.wrapping_add(1);
        let dir = preferred_dir.unwrap_or_else(|| self.terminal_project_dir());
        self.cli_picker.refresh();
        self.ensure_embedded_terminal_started(dir);
        self.start_terminal_poll(cx);
        self.refresh_terminal_processes_now(cx);
        cx.notify();
    }

    pub(in crate::app) fn start_terminal_poll(&mut self, cx: &mut Context<Self>) {
        if self.terminal_poll_task.is_some() {
            return;
        }
        let Some(term) = self.embedded_terminal.as_ref() else { return };
        let changes = term.changes();
        self.terminal_poll_task = Some(cx.spawn(async move |weak, cx| {
            while changes.recv_async().await.is_ok() {
                let keep = weak.update(cx, |this, cx| {
                    if !this.right_panel_open || !this.right_panel_terminal_open {
                        this.terminal_poll_task = None;
                        return false;
                    }
                    this.terminal_scroll.scroll_to_bottom();
                    cx.notify();
                    true
                }).unwrap_or(false);
                if !keep { break; }
            }
        }));
    }

    pub(in crate::app) fn show_process_output(
        &mut self,
        process: orchestrator_runtime::resource_guard::ActiveTerminalProcess,
        cx: &mut Context<Self>,
    ) {
        use orchestrator_runtime::resource_guard::{TerminalProcessSource, terminal_status_for_thread};
        let Some(owner) = self.active_thread.map(|id| id.to_string()) else { return; };
        if process.thread_id.as_deref() != Some(owner.as_str()) { return; }
        if !self.right_panel_open || !self.right_panel_terminal_open {
            // Selecting a job must not terminate another interactive shell.
            self.focus_terminal_panel(Some(self.terminal_dir()), cx);
        }
        self.process_log_task = None;
        let key = process.key.clone();
        let cmd = process.command.clone();
        self.process_log = Some((key.clone(), format!("$ {cmd}")));
        self.process_log_task = Some(cx.spawn(async move |weak, cx| {
            loop {
                let sample = process.clone();
                let job = cx.background_spawn(async move {
                    if let TerminalProcessSource::QueuedJob { job_id, .. } = sample.source
                        && let Some(dir) = sample.cwd
                    {
                        let data = terminal_status_for_thread(&dir, Some(&job_id), 60, sample.thread_id.as_deref());
                        let item = &data["jobs"][0];
                        let state = item["state"].as_str().unwrap_or("Unavailable");
                        let tail = item["tail"].as_str().unwrap_or("");
                        Some((format!("{state}\n{tail}"), matches!(state, "Ejecutando" | "En espera")))
                    } else {
                        None
                    }
                }).await;
                let keep = weak.update(cx, |this, cx| {
                    if !this.right_panel_open || !this.right_panel_terminal_open
                        || this.process_log.as_ref().is_none_or(|(k, _)| k != &key)
                    {
                        return false;
                    }
                    let (body, running) = job.unwrap_or_else(|| {
                        let active = this.active_processes.iter().any(|p| p.key == key && p.started_at == process.started_at);
                        let logs = process.thread_id.as_ref()
                            .and_then(|tid| this.threads.iter().find(|t| t.id.to_string() == *tid))
                            .and_then(|t| t.turns.last())
                            .map(|turn| turn.process_logs[turn.process_logs.len().saturating_sub(12)..].join("\n"))
                            .unwrap_or_default();
                        let where_from = crate::i18n::t(
                            "External process. Only agent activity is available.",
                            "Proceso externo. Solo está disponible la actividad del agente.",
                        );
                        let status = if active { "LIVE" } else { "OFF" };
                        (format!("PID {} · {status}\n{where_from}\n{logs}", process.pid.unwrap_or_default()), active)
                    });
                    let output = format!("$ {cmd}\n{body}");
                    if let Some((_, prev)) = &mut this.process_log && *prev != output {
                        *prev = output;
                        cx.notify();
                    }
                    running
                }).unwrap_or(false);
                if !keep { break; }
                cx.background_executor().timer(std::time::Duration::from_millis(600)).await;
            }
        }));
        cx.notify();
    }

    // A directory can be shared by several chats. Park the shell without
    // stopping its process, and never display its scrollback in the next chat.
    pub(super) fn switch_terminal_owner(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let previous = self.rendered_thread;
        self.terminal_poll_task = None;
        self.process_log_task = None;
        self.process_log = None;
        self.active_processes.clear();
        self.terminal_notice = None;
        self.terminal_history_idx = None;
        self.command_output.clear();
        if self.active_modal == Some(ActiveModal::Commands) { self.active_modal = None; }
        let value = self.terminal_input.read(cx).value().to_string();
        let dir = self.terminal_dir();
        let retain_previous = previous.is_none_or(|id| self.threads.iter().any(|t| t.id == id));
        if retain_previous && (self.embedded_terminal.is_some() || !value.is_empty() || !self.terminal_history.is_empty()) {
            self.terminal_drafts.insert(previous, (value, std::mem::take(&mut self.terminal_history), self.cli_active, dir));
        }
        if let Some(term) = self.embedded_terminal.take()
            && retain_previous && term.snapshot(1).running
        {
            let key = (previous, term.working_dir().to_owned(), self.cli_active);
            self.park_terminal_session(key, term);
        }
        self.terminal_history.clear();
        self.cli_active = None;
        let mut draft = String::new();
        if let Some((text, history, cli, dir)) = self.terminal_drafts.remove(&self.active_thread) {
            draft = text;
            self.terminal_history = history;
            self.embedded_terminal = self.take_parked_terminal_session(&(self.active_thread, dir, cli));
            if self.embedded_terminal.is_some() { self.cli_active = cli; }
        }
        self.terminal_input.update(cx, |input,cx| input.set_value(&draft, window, cx));
        if self.right_panel_open && self.right_panel_terminal_open {
            if self.embedded_terminal.is_none() {
                self.ensure_embedded_terminal_started(self.terminal_project_dir());
            }
            self.start_terminal_poll(cx);
            self.refresh_terminal_processes_now(cx);
        }
    }

    fn terminal_project_dir(&self) -> PathBuf {
        self.active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone())
    }

    fn terminal_dir(&self) -> PathBuf {
        self.embedded_terminal.as_ref()
            .map(|t| t.working_dir().to_path_buf())
            .unwrap_or_else(|| self.terminal_project_dir())
    }

    pub(in crate::app) fn show_cli(&mut self, id: &str, _window: &mut Window, cx: &mut Context<Self>) {
        use orchestrator_runtime::cli_catalog::by_id;
        if id.is_empty() {
            self.focus_terminal_panel(None, cx);
            self.cli_picker.expanded = true;
            cx.notify();
            return;
        }
        let target = if id == "shell" { None } else if let Some(cli) = by_id(id) {
            Some(cli.id)
        } else {
            self.command_result(crate::i18n::t("Unknown CLI. Open /cli for the list.", "CLI desconocida. Abre /cli para ver la lista.").into(), cx);
            return;
        };
        let dir = self.terminal_project_dir();
        if !self.terminal_input.read(cx).value().is_empty() && (self.cli_active != target || dir != self.terminal_dir()) {
            self.command_result(crate::i18n::t("Finish the current terminal draft before switching.", "Termina el borrador de la terminal antes de cambiar.").into(), cx);
            return;
        }
        self.switch_session(dir.clone(), target);
        self.cli_picker.expanded = self.terminal_notice.is_some();
        if self.terminal_notice.is_some() && self.embedded_terminal.is_none() {
            let error = self.terminal_notice.take().unwrap_or_default();
            self.command_result(error, cx);
            return;
        }
        if self.terminal_notice.is_none() {
            self.process_log = None;
            self.process_log_task = None;
            self.focus_terminal_panel(Some(dir), cx);
        }
        cx.notify();
    }

    fn park_terminal_session(
        &mut self,
        key: TerminalSessionKey,
        term: std::sync::Arc<orchestrator_runtime::embedded_terminal::EmbeddedTerminal>,
    ) {
        self.terminal_sessions.retain(|_, t| t.snapshot(1).running);
        self.terminal_sessions.insert(key.clone(), term);
        TERMINAL_SESSION_LRU.with(|cell| {
            let mut lru = cell.borrow_mut();
            lru.retain(|k| k != &key && self.terminal_sessions.contains_key(k));
            lru.push_back(key);
            while self.terminal_sessions.len() > MAX_PARKED_TERMINAL_SESSIONS {
                let victim = lru
                    .pop_front()
                    .or_else(|| self.terminal_sessions.keys().next().cloned());
                match victim {
                    Some(v) => {
                        self.terminal_sessions.remove(&v);
                    }
                    None => break,
                }
            }
        });
    }

    fn take_parked_terminal_session(
        &mut self,
        key: &TerminalSessionKey,
    ) -> Option<std::sync::Arc<orchestrator_runtime::embedded_terminal::EmbeddedTerminal>> {
        let removed = self.terminal_sessions.remove(key);
        if removed.is_some() {
            TERMINAL_SESSION_LRU.with(|cell| {
                cell.borrow_mut().retain(|k| k != key);
            });
        }
        removed
    }

    fn switch_session(&mut self, dir: PathBuf, active: Option<&'static str>) {
        use orchestrator_runtime::embedded_terminal::EmbeddedTerminal;
        if self.cli_active == active && self.embedded_terminal.as_ref()
            .is_some_and(|term| term.working_dir() == dir && term.snapshot(1).running) {
            self.terminal_notice = None;
            return;
        }
        self.terminal_sessions.retain(|_, term| term.snapshot(1).running);
        let next = self.take_parked_terminal_session(&(self.active_thread, dir.clone(), active)).map(Ok)
            .unwrap_or_else(|| match active {
                None => EmbeddedTerminal::spawn(&dir),
                Some(id) => EmbeddedTerminal::spawn_cli(&dir, id),
            }.map(std::sync::Arc::new));
        match next {
            Ok(next) => {
                self.terminal_poll_task = None;
                if let Some(old) = self.embedded_terminal.replace(next) {
                    if old.snapshot(1).running {
                        let key = (self.active_thread, old.working_dir().to_owned(), self.cli_active);
                        self.park_terminal_session(key, old);
                    }
                }
                self.cli_active = active;
                self.terminal_history.clear();
                self.terminal_history_idx = None;
                self.terminal_notice = None;
            }
            Err(e) => self.terminal_notice = Some(e),
        }
    }

    fn ensure_embedded_terminal_started(&mut self, target_dir: PathBuf) {
        let same_dir = self.embedded_terminal.as_ref().is_some_and(|term| term.working_dir() == target_dir);
        self.switch_session(target_dir, if same_dir { self.cli_active } else { None });
    }

    fn cli_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use orchestrator_runtime::cli_catalog::{by_id, CATALOG};
        use crate::i18n::t;
        let open = self.cli_picker.expanded;
        let active = self.cli_active;
        let pal = crate::theme::current_palette();
        let muted = cx.theme().muted_foreground;
        v_flex().w_full().min_w_0().gap_1().px_2().py_1()
            .child(h_flex().w_full().flex_wrap().gap_1().items_center()
                .child(Button::new("cli-toggle").rounded_full().tab_stop(true).xsmall().ghost()
                    .icon(if open {LucideIconName::ChevronDown} else {LucideIconName::ChevronRight})
                    .toggled(open).accessibility_label(t("Local AI CLIs", "CLI de IA locales")).label(format!("CLI · {}/4", self.cli_picker.pins.len()))
                    .tooltip(t("Local AI CLIs", "CLI de IA locales"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.cli_picker.refresh();
                        this.cli_picker.expanded = !this.cli_picker.expanded;
                        cx.notify();
                    })))
                .when(active.is_some(), |r| r.child(Button::new("cli-shell").rounded_full().tab_stop(true).xsmall().ghost()
                    .label("Shell").on_click(cx.listener(|this,_,window,cx| this.show_cli("shell",window,cx)))))
                .children(self.cli_picker.pins.iter().filter_map(|id| by_id(id)).enumerate().map(|(i,cli)| {
                    Button::new(("cli-fav",i)).rounded_full().tab_stop(true).xsmall().ghost().label(cli.name)
                        .on_click(cx.listener(move |this,_,window,cx| this.show_cli(cli.id,window,cx)))
                })))
            .when_some(active, |col,id| col.child(h_flex().flex_wrap().gap_1().items_center()
                .child(div().text_xs().text_color(cx.theme().primary).child(id))
                .children([("↑","\x1b[A"),("↓","\x1b[B"),("Tab","\t"),("Esc","\x1b")].into_iter().enumerate().map(|(i,(label,key))| {
                    Button::new(("cli-key",i)).rounded_full().tab_stop(true).xsmall().ghost().label(label)
                        .accessibility_label(match i { 0 => t("Up arrow","Flecha arriba"), 1 => t("Down arrow","Flecha abajo"), 2 => "Tab", _ => "Escape" })
                        .on_click(cx.listener(move |this,_,_,cx| {
                            if let Some(t) = &this.embedded_terminal {
                                this.terminal_notice = t.write_input(key).err();
                            }
                            cx.notify();
                        }))
                }))))
            .when(open, |col| col.child(v_flex().id("cli-picker").w_full().max_h(ui_px(174.)).overflow_y_scroll()
                .child(div().text_xs().text_color(muted).child(t("Start locally in this project · /cli <id>", "Iniciar en este proyecto · /cli <id>")))
                .children(CATALOG.iter().enumerate().map(|(i,cli)| {
                    let pinned = self.cli_picker.pins.iter().any(|id| id == cli.id);
                    let installed = self.cli_picker.installed.contains(&cli.id);
                    let install_tip = format!(
                        "{}: {}",
                        t("Install", "Instalar"),
                        cli.install_hint
                    );
                    let run_tip = if installed {
                        format!("/cli {}", cli.id)
                    } else {
                        format!("/cli {} · {}", cli.id, install_tip)
                    };
                    let missing_tip = install_tip.clone();
                    h_flex().items_center().w_full().gap_1()
                        .child(Button::new(("cli-pin",i)).rounded_full().tab_stop(true).xsmall().ghost()
                            .accessibility_label(format!("{} {}", if pinned {t("Unpin","Soltar")} else {t("Pin","Fijar")}, cli.name)).toggled(pinned)
                            .label(if pinned { t("Unpin","Soltar") } else {t("Pin","Fijar")})
                            .on_click(cx.listener(move |this,_,_,cx| {
                                this.terminal_notice = this.cli_picker.toggle(cli.id).err().map(|e| if e=="4/4" {
                                    t("Unpin a CLI first (4/4)", "Suelta una CLI primero (4/4)").to_string()
                                } else {e});
                                cx.notify();
                            })))
                        .child(Button::new(("cli-run",i)).rounded_full().tab_stop(true).xsmall().ghost()
                            .label(cli.name).tooltip(run_tip)
                            .disabled(!installed)
                            .on_click(cx.listener(move |this,_,window,cx| this.show_cli(cli.id,window,cx))))
                        .when(cli.free_or_oss, |row| {
                            row.child(
                                div()
                                    .flex_shrink_0()
                                    .px(ui_px(6.))
                                    .py(ui_px(1.))
                                    .rounded_full()
                                    .bg(pal.pill_bg)
                                    .text_size(ui_px(10.))
                                    .line_height(ui_px(13.))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(muted)
                                    .child(t("Free/OSS", "Libre/OSS")),
                            )
                        })
                        .child(div().id(("cli-status", i)).flex_1().min_w_0().truncate().text_xs().text_color(muted)
                            .when(!installed, |el| {
                                el.tooltip(move |window, cx| {
                                    make_wrapped_tooltip(missing_tip.clone().into(), window, cx)
                                })
                            })
                            .child(if installed {cli.id} else {t("Missing","Sin instalar")}))
                }))))
    }

    pub(in crate::app) fn send_terminal_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cmd = self.terminal_input.read(cx).value().to_string();
        // Send to the visible session, including one opened from a process's cwd.
        // Empty Enter is meaningful for interactive prompts.
        let Some(term) = self.embedded_terminal.as_ref() else {
            return;
        };
        if !term.snapshot(1).running {
            self.terminal_notice = Some(crate::i18n::t(
                "Session ended. Restart the terminal to continue.",
                "Sesión finalizada. Reinicia la terminal para continuar.",
            ).into());
            cx.notify();
            return;
        }
        if let Err(e) = term.send_command(&cmd) {
            self.terminal_notice = Some(e);
            cx.notify();
            return;
        }
        self.terminal_notice = None;
        if self.cli_active.is_none() && !cmd.trim().is_empty() && self.terminal_history.last().map(String::as_str) != Some(cmd.as_str()) {
            self.terminal_history.push(cmd.clone());
            if self.terminal_history.len() > 100 {
                let drop_n = self.terminal_history.len() - 100;
                self.terminal_history.drain(0..drop_n);
            }
        }
        self.terminal_history_idx = None;
        self.start_terminal_poll(cx);
        self.terminal_input.update(cx, |inp, cx| inp.set_value("", window, cx));
        self.terminal_scroll.scroll_to_bottom();
        cx.notify();
    }

    pub(in crate::app) fn step_terminal_history(
        &mut self,
        up: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.terminal_history.is_empty() {
            return;
        }
        let len = self.terminal_history.len();
        let next_idx = if up {
            match self.terminal_history_idx {
                None => Some(len - 1),
                Some(0) => Some(0),
                Some(i) => Some(i - 1),
            }
        } else {
            match self.terminal_history_idx {
                None => None,
                Some(i) if i + 1 < len => Some(i + 1),
                Some(_) => None,
            }
        };
        self.terminal_history_idx = next_idx;
        let val = next_idx
            .and_then(|i| self.terminal_history.get(i))
            .cloned()
            .unwrap_or_default();
        self.terminal_input.update(cx, |inp, cx| inp.set_value(&val, window, cx));
        cx.notify();
    }

    pub(in crate::app) fn open_native_terminal(&mut self, cx: &mut Context<Self>) {
        let dir = self.terminal_dir();
        #[cfg(target_os = "windows")]
        let res = {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
            let dir_s = dir.to_string_lossy().to_string();
            let spawn_detached = |mut cmd: std::process::Command, flags: u32| {
                cmd.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB);
                match cmd.spawn() {
                    Ok(child) => Ok(child),
                    Err(_) => {
                        cmd.creation_flags(flags);
                        cmd.spawn()
                    }
                }
            };
            let mut wt_cmd = std::process::Command::new("wt.exe");
            wt_cmd.args(["-d", &dir_s]);
            match spawn_detached(wt_cmd, CREATE_NEW_PROCESS_GROUP) {
                Ok(child) => {
                    orchestrator_runtime::pc_control::allow_external_console_pid(child.id());
                    Ok(())
                }
                Err(_) => {
                    // Explicit "External" action requests a visible PowerShell console that breaks
                    // out of Cockpit's Job Object and is exempted from the console suppressor.
                    let mut ps_cmd = std::process::Command::new("powershell.exe");
                    ps_cmd.current_dir(&dir).args(["-NoLogo", "-NoExit"]);
                    match spawn_detached(ps_cmd, CREATE_NEW_CONSOLE | CREATE_NEW_PROCESS_GROUP) {
                        Ok(child) => {
                            orchestrator_runtime::pc_control::allow_external_console_pid(child.id());
                            Ok(())
                        }
                        Err(e) => Err(format!(
                            "{}: {e}",
                            crate::i18n::t("Could not open native terminal", "No se pudo abrir terminal nativa")
                        )),
                    }
                }
            }
        };
        #[cfg(target_os = "macos")]
        let res = std::process::Command::new("open")
            .args(["-a", "Terminal", &dir.to_string_lossy()])
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("{}: {e}", crate::i18n::t("Could not open Terminal.app", "No se pudo abrir Terminal.app")));
        #[cfg(all(unix, not(target_os = "macos")))]
        let res = {
            let dir_s = dir.to_string_lossy().to_string();
            let env_term = std::env::var("TERMINAL").ok();
            let mut opened = false;
            if let Some(t) = env_term.filter(|s| !s.trim().is_empty()) {
                if std::process::Command::new(t).current_dir(&dir).spawn().is_ok() {
                    opened = true;
                }
            }
            if !opened {
                let candidates: &[(&str, &[&str])] = &[
                    ("x-terminal-emulator", &[]),
                    ("gnome-terminal", &["--working-directory", &dir_s]),
                    ("konsole", &["--workdir", &dir_s]),
                    ("alacritty", &["--working-directory", &dir_s]),
                    ("kitty", &["--directory", &dir_s]),
                    ("xterm", &[]),
                ];
                for &(bin, args) in candidates {
                    if std::process::Command::new(bin)
                        .args(args)
                        .current_dir(&dir)
                        .spawn()
                        .is_ok()
                    {
                        opened = true;
                        break;
                    }
                }
            }
            if opened {
                Ok(())
            } else {
                Err(crate::i18n::t(
                    "No terminal emulator found in PATH (set $TERMINAL).",
                    "No se encontró emulador de terminal en PATH (define $TERMINAL).",
                )
                .into())
            }
        };
        self.terminal_notice = res.err();
        cx.notify();
    }

    pub(in crate::app) fn copy_agent_output(&self, id: usize, cx: &mut Context<Self>) {
        if self.simple_mode { return; }
        if let Some(turn) = self.active_thread_ref().and_then(|t| t.turns.iter().find(|t| t.id == id)) {
            let text = turn.ansi_lines.iter().map(|line| {
                line.iter().map(|seg| seg.text.as_str()).collect::<String>()
            }).collect::<Vec<_>>().join("\n");
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
    }

    pub(in crate::app) fn render_terminal_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        if let Some(ref term) = self.embedded_terminal {
            let est_cols = ((self.right_panel_width - 36.0) / 6.6).clamp(44.0, 220.0) as u16;
            term.resize(32, est_cols);
        }
        let snap = self
            .embedded_terminal
            .as_ref()
            .map(|t| t.snapshot(220))
            .unwrap_or_default();
        let dir_label = snap
            .working_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "worktree".into());

        let panel_close = || {
            Button::new("term-close").rounded_full().tab_stop(true)
                .xsmall()
                .ghost()
                .icon(LucideIconName::Close)
                .tooltip(crate::i18n::t(
                    "Release PTY and back to panels menu",
                    "Liberar PTY y volver a paneles y herramientas",
                ))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.embedded_terminal = None;
                    this.cli_active = None;
                    this.terminal_poll_task = None;
                    this.process_log_task = None;
                    this.process_log = None;
                    this.right_panel_terminal_open = false;
                    this.right_panel_menu_open = true;
                    cx.notify();
                }))
        };
        let win_ctrl_pad = self.right_panel_win_ctrl_pad();

        let viewing_proc = self.process_log.is_some();
        let is_dark = pal.is_dark;
        let theme_bg = cx.theme().background;
        let border = cx.theme().border;
        let sel_bd = gpui::rgb_to_hsla(if is_dark { rgba(0xffffff42) } else { rgba(0x00000038) });
        let sel_bg = gpui::rgb_to_hsla(if is_dark { rgba(0xffffff12) } else { rgba(0x0000000a) });
        let ok_dot = gpui::rgb_to_hsla(pal.ok);
        let has_proc_tabs = !self.active_processes.is_empty() || self.process_log.is_some();

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                h_flex()
                    .w_full()
                    .h(ui_px(36.))
                    .flex_shrink_0()
                    .px_3()
                    .when(win_ctrl_pad > 0.0, |row| row.pr(ui_px(win_ctrl_pad)))
                    .border_b_1()
                    .border_color(pal.hairline)
                    .items_center()
                    .justify_between()
                    .gap_1p5()
                    .child(
                        h_flex()
                            .min_w_0()
                            .overflow_hidden()
                            .items_center()
                            .gap_1p5()
                            .child(Icon::new(LucideIconName::Terminal).size(ui_px(13.)).text_color(cx.theme().primary))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .truncate()
                                    .child(format!("Terminal · {dir_label}")),
                            )
                            .child(
                                div()
                                    .size(ui_px(6.))
                                    .rounded_full()
                                    .flex_shrink_0()
                                    .bg(if snap.running { ok_dot } else { muted }),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_0p5()
                            .when(!snap.running && !viewing_proc, |r| {
                                r.child(
                                    Button::new("term-restart").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::RefreshCw)
                                        .tooltip(crate::i18n::t(
                                            "Restart interactive shell in this folder",
                                            "Reiniciar shell interactiva en esta carpeta",
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let dir = this.terminal_dir();
                                            this.ensure_embedded_terminal_started(dir);
                                            this.start_terminal_poll(cx);
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                Button::new("term-open-native").rounded_full().tab_stop(true)
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::ExternalLink)
                                    .tooltip(crate::i18n::t(
                                        "Open this folder in the system native terminal (TUIs / Tab)",
                                        "Abrir esta carpeta en la terminal nativa del sistema (TUIs / Tab)",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_native_terminal(cx);
                                    })),
                            )
                            .when(!viewing_proc, |r| {
                                r.child(
                                    Button::new("term-ctrl-c").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Square)
                                        .tooltip(crate::i18n::t(
                                            "Send Ctrl+C (SIGINT) to active shell process",
                                            "Enviar Ctrl+C (SIGINT) al proceso activo",
                                        ))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(ref t) = this.embedded_terminal {
                                                this.terminal_notice = t.send_ctrl_c().err();
                                            }
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(
                                Button::new("term-copy-buf").rounded_full().tab_stop(true)
                                    .xsmall()
                                    .ghost()
                                    .icon(LucideIconName::Copy)
                                    .tooltip(crate::i18n::t(
                                        "Copy output",
                                        "Copiar salida",
                                    ))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some((_, ref out)) = this.process_log {
                                            if !out.trim().is_empty() {
                                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(out.clone()));
                                            }
                                        } else if let Some(ref t) = this.embedded_terminal {
                                            let text = t.snapshot(220).lines.join("\n");
                                            if !text.trim().is_empty() {
                                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                            .when(!viewing_proc, |r| {
                                r.child(
                                    Button::new("term-to-chat").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Send)
                                        .tooltip(crate::i18n::t(
                                            "Paste filtered output ($0 extra tokens) into composer",
                                            "Pegar salida filtrada ($0 tokens extra) al compositor",
                                        ))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            if let Some(ref t) = this.embedded_terminal {
                                                let tail = t.filtered_tail_for_chat(80);
                                                if !tail.trim().is_empty() {
                                                    let snippet = format!("```text\n{tail}\n```\n");
                                                    this.prompt_input.update(cx, |inp, cx| {
                                                        let cur = inp.value().to_string();
                                                        let next = if cur.is_empty() { snippet } else { format!("{cur}\n{snippet}") };
                                                        inp.set_value(&next, window, cx);
                                                    });
                                                }
                                            }
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("term-clear").rounded_full().tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Delete)
                                        .tooltip(crate::i18n::t("Clear terminal", "Limpiar terminal"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(ref t) = this.embedded_terminal {
                                                t.clear_buffer();
                                            }
                                            cx.notify();
                                        })),
                                )
                            })
                            .child(panel_close())
                            .map(Self::drawer_actions),
                    ),
            )
            .when(has_proc_tabs, |col| {
                let procs: Vec<_> = self.active_processes.clone();
                let now_ts = chrono::Utc::now().timestamp();
                let active_proc_key = self.process_log.as_ref().map(|(k, _)| k.clone());
                let detached_key = active_proc_key.as_ref().filter(|k| !procs.iter().any(|p| &p.key == *k)).cloned();
                let fmt_dur = |secs: i64| -> String {
                    let s = secs.max(0);
                    let h = s / 3600;
                    let m = (s % 3600) / 60;
                    let rem_s = s % 60;
                    if h > 0 {
                        format!("{h}h {m:02}m")
                    } else if m > 0 {
                        format!("{m}m {rem_s:02}s")
                    } else {
                        format!("{rem_s}s")
                    }
                };
                let shell_sel = !viewing_proc;
                col.child(
                    h_flex()
                        .w_full()
                        .flex_shrink_0()
                        .px_2p5()
                        .py_1p5()
                        .border_b_1()
                        .border_color(pal.hairline)
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1()
                                .flex_wrap()
                                .child(
                                    h_flex()
                                        .id("term-tab-shell")
                                        .items_center()
                                        .gap_1()
                                        .px_2()
                                        .py(ui_px(3.))
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(if shell_sel { sel_bd } else { border })
                                        .bg(if shell_sel { sel_bg } else { theme_bg })
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.process_log = None;
                                            this.process_log_task = None;
                                            cx.notify();
                                        }))
                                        .child(
                                            Icon::new(LucideIconName::Terminal)
                                                .size(ui_px(11.))
                                                .text_color(if shell_sel { cx.theme().primary } else { muted }),
                                        )
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .font_weight(if shell_sel {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::NORMAL
                                                })
                                                .text_color(if shell_sel { fg } else { muted })
                                                .child("Shell"),
                                        )
                                        .when(snap.running, |r| {
                                            r.child(div().size(ui_px(5.5)).rounded_full().bg(ok_dot))
                                        }),
                                )
                                .children(procs.into_iter().enumerate().map(|(ix, p)| {
                                    let is_sel = active_proc_key.as_deref() == Some(p.key.as_str());
                                    let selected = p.clone();
                                    let is_queued = matches!(
                                        p.source,
                                        orchestrator_runtime::resource_guard::TerminalProcessSource::QueuedJob {
                                            queued: true,
                                            ..
                                        }
                                    );
                                    let dur_lbl = if is_queued {
                                        crate::i18n::t("Queued", "En cola").to_string()
                                    } else {
                                        fmt_dur(now_ts.saturating_sub(p.started_at))
                                    };
                                    let pid_lbl = p.pid.map(|id| format!("PID {id}")).unwrap_or_default();
                                    let tip_text = {
                                        let mut parts = vec![p.command.clone(), dur_lbl];
                                        if !pid_lbl.is_empty() {
                                            parts.push(pid_lbl);
                                        }
                                        if let Some(cwd) = &p.cwd {
                                            parts.push(cwd.to_string_lossy().to_string());
                                        }
                                        parts.join("\n")
                                    };
                                    let tab_label = format!("#{} · {}", ix + 1, clip_chars(&p.label, 14));
                                    h_flex()
                                        .id(("term-tab-proc", ix))
                                        .items_center()
                                        .gap_1()
                                        .px_2()
                                        .py(ui_px(3.))
                                        .rounded(crate::theme::radius::control())
                                        .border_1()
                                        .border_color(if is_sel { sel_bd } else { border })
                                        .bg(if is_sel { sel_bg } else { theme_bg })
                                        .cursor_pointer()
                                        .tooltip(move |w, cx| make_wrapped_tooltip(tip_text.clone(), w, cx))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.show_process_output(selected.clone(), cx);
                                        }))
                                        .child(
                                            div()
                                                .text_size(ui_px(10.5))
                                                .font_weight(if is_sel {
                                                    gpui::FontWeight::SEMIBOLD
                                                } else {
                                                    gpui::FontWeight::NORMAL
                                                })
                                                .text_color(if is_sel { fg } else { muted })
                                                .child(tab_label),
                                        )
                                        .when(!is_queued, |r| {
                                            r.child(crate::usage_ring::orbital_arc(
                                                ("term-tab-arc", ix),
                                                10.5,
                                                fg,
                                                is_dark,
                                            ))
                                        })
                                }))
                                .when_some(detached_key, |r, dkey| {
                                    r.child(
                                        h_flex()
                                            .id("term-tab-detached")
                                            .items_center()
                                            .gap_1()
                                            .px_2()
                                            .py(ui_px(3.))
                                            .rounded(crate::theme::radius::control())
                                            .border_1()
                                            .border_color(sel_bd)
                                            .bg(sel_bg)
                                            .child(
                                                div()
                                                    .text_size(ui_px(10.5))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(fg)
                                                    .child(clip_chars(&dkey, 16)),
                                            ),
                                    )
                                }),
                        )
                        .child(
                            Button::new("term-refresh-procs").rounded_full().tab_stop(true)
                                .xsmall()
                                .ghost()
                                .icon(LucideIconName::RefreshCw)
                                .tooltip(crate::i18n::t("Refresh active processes", "Actualizar procesos activos"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_terminal_processes_now(cx);
                                })),
                        ),
                )
            })
            .when(!viewing_proc, |col| col.child(self.cli_bar(cx)))
            .when_some(self.active_thread_ref()
                .filter(|_| !self.simple_mode && self.process_log.is_none())
                .and_then(|t| t.turns.iter().rev().find(|turn| !turn.is_user))
                .filter(|turn| !turn.ansi_lines.is_empty()), |col, turn| {
                let expanded = self.terminal_agent_expanded;
                let id = turn.id;
                col.child(v_flex().min_w_0().mx_2p5().mb_1p5().px_2p5().py_1p5().gap_1()
                    .rounded(crate::theme::radius::control()).bg(pal.pill_bg)
                    .child(h_flex().gap_2().items_center()
                        .child(Button::new("agent-output").rounded_full().tab_stop(true).xsmall().ghost()
                            .icon(if expanded { LucideIconName::ChevronDown } else { LucideIconName::ChevronRight })
                            .label(crate::i18n::t("Agent output", "Salida del agente"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.terminal_agent_expanded = !this.terminal_agent_expanded;
                                cx.notify();
                            })))
                        .child(div().flex_1().min_w_0().truncate().text_xs().text_color(muted)
                            .child(turn.model_label.clone()))
                        .child(Button::new("copy-agent-output").rounded_full().tab_stop(true).xsmall().ghost().icon(LucideIconName::Copy)
                            .tooltip(crate::i18n::t("Copy buffer", "Copiar registro"))
                            .on_click(cx.listener(move |this, _, _, cx| this.copy_agent_output(id, cx)))))
                    .when(expanded, |col| col.child(
                        v_flex().id(("agent-output-scroll", id)).max_h(ui_px(186.)).overflow_y_scroll()
                            .gap_1().font_family(crate::theme::MONO_FONT).text_size(ui_px(11.)).text_color(fg)
                            .children(turn.ansi_lines.iter().rev().take(60).map(|line|
                                div().w_full().min_w_0().overflow_x_hidden()
                                    .child(crate::stream_viewer::render_styled_ansi_line(line, fg))))
                    )))
            })
            .when_some(self.process_log.as_ref(), |col, (key, output)| {
                let proc_meta = self.active_processes.iter().find(|p| &p.key == key).cloned();
                let err_col = gpui::rgb_to_hsla(pal.err);
                let now_ts = chrono::Utc::now().timestamp();
                let meta_title = proc_meta
                    .as_ref()
                    .map(|p| p.command.clone())
                    .unwrap_or_else(|| key.clone());
                let meta_pid = proc_meta
                    .as_ref()
                    .and_then(|p| p.pid)
                    .map(|id| format!("PID {id}"))
                    .unwrap_or_default();
                let meta_dur = proc_meta.as_ref().map(|p| {
                    let s = now_ts.saturating_sub(p.started_at).max(0);
                    if s >= 3600 {
                        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
                    } else if s >= 60 {
                        format!("{}m {:02}s", s / 60, s % 60)
                    } else {
                        format!("{s}s")
                    }
                });
                col.child(
                    h_flex()
                        .w_full()
                        .flex_shrink_0()
                        .px_2p5()
                        .py_1p5()
                        .border_b_1()
                        .border_color(pal.hairline)
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .when_some(meta_dur, |r, d| {
                                    r.child(
                                        div()
                                            .flex_shrink_0()
                                            .px(ui_px(4.))
                                            .py(ui_px(0.5))
                                            .rounded(crate::theme::radius::compact())
                                            .border_1()
                                            .border_color(pal.hairline)
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_size(ui_px(9.5))
                                            .text_color(muted)
                                            .child(d),
                                    )
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(crate::theme::MONO_FONT)
                                        .text_size(ui_px(10.5))
                                        .text_color(fg)
                                        .child(meta_title),
                                )
                                .when(!meta_pid.is_empty(), |r| {
                                    r.child(
                                        div()
                                            .flex_shrink_0()
                                            .font_family(crate::theme::MONO_FONT)
                                            .text_size(ui_px(9.5))
                                            .text_color(muted)
                                            .child(meta_pid),
                                    )
                                }),
                        )
                        .child(
                            h_flex()
                                .items_center()
                                .gap_0p5()
                                .when_some(proc_meta, |r, p| {
                                    let p_key = p.key.clone();
                                    let p_src = p.source.clone();
                                    r.child(
                                        Button::new("term-stop-active-proc")
                                            .rounded_full()
                                            .tab_stop(true)
                                            .xsmall()
                                            .ghost()
                                            .label(crate::i18n::t("Stop", "Detener"))
                                            .text_color(err_col)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let Some(owner) = this.active_thread.map(|id| id.to_string()) else { return; };
                                                if !this.active_processes.iter().any(|x| x.key == p_key && x.thread_id.as_deref() == Some(owner.as_str())) { return; }
                                                let src_c = p_src.clone();
                                                let key_c = p_key.clone();
                                                this.active_processes.retain(|x| x.key != key_c);
                                                this.process_log = None;
                                                this.process_log_task = None;
                                                cx.background_executor()
                                                    .spawn(async move {
                                                        let _ = orchestrator_runtime::resource_guard::stop_terminal_process(&src_c, Some(owner.as_str()));
                                                    })
                                                    .detach();
                                                cx.notify();
                                            })),
                                    )
                                })
                                .child(
                                    Button::new("process-log-close")
                                        .rounded_full()
                                        .tab_stop(true)
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .tooltip(crate::i18n::t("Back to Shell", "Volver a Shell"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.process_log = None;
                                            this.process_log_task = None;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("process-log-scroll")
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .overflow_y_scroll()
                        .p_2p5()
                        .when(!pal.glass || pal.high_contrast, |d| d.bg(cx.theme().background))
                        .when(pal.glass && !pal.high_contrast, |d| d.bg(pal.glass_card_bg()))
                        .font_family(crate::theme::MONO_FONT)
                        .text_size(ui_px(10.5))
                        .text_color(fg)
                        .child(if output.trim().is_empty() {
                            div()
                                .text_color(muted)
                                .child(crate::i18n::t("Waiting for process output…", "Esperando salida del proceso…"))
                                .into_any_element()
                        } else {
                            div().w_full().whitespace_normal().child(output.clone()).into_any_element()
                        }),
                )
            })
            .when(!viewing_proc && !snap.detected_urls.is_empty(), |col| {
                col.child(
                    h_flex()
                        .mx_2p5()
                        .mb_1p5()
                        .flex_wrap()
                        .px_2p5()
                        .py_1p5()
                        .gap_1p5()
                        .rounded(crate::theme::radius::control())
                        .bg(pal.pill_bg)
                        .children(snap.detected_urls.iter().enumerate().map(|(ix, url)| {
                            let url_open = url.clone();
                            Button::new(("term-url-pill", ix)).rounded_full().tab_stop(true)
                                .xsmall()
                                .outline()
                                .label(format!("{} {url}", crate::i18n::t("Open", "Abrir")))
                                        .when(crate::readability::underline(), |b| b.underline())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_url_in_native_browser(url_open.clone(), window, cx);
                                }))
                        })),
                )
            })
            .when_some(self.terminal_notice.clone(), |col, msg| {
                col.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_size(ui_px(10.5))
                        .text_color(pal.err)
                        .child(msg),
                )
            })
            .when(!viewing_proc, |col| {
                col.child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .when(!pal.glass || pal.high_contrast, |d| d.bg(cx.theme().background))
                        .when(pal.glass && !pal.high_contrast, |d| d.bg(pal.glass_card_bg()))
                        .child(
                            div()
                                .id("embedded-terminal-scroll")
                                .track_scroll(&self.terminal_scroll)
                                .size_full()
                                .overflow_y_scroll()
                                .p_2p5()
                                .pr_3()
                                .font_family(crate::theme::MONO_FONT)
                                .text_size(ui_px(10.5))
                                .text_color(fg)
                                .child(if snap.styled_lines.is_empty() && !snap.running {
                                    div().text_color(muted).child(crate::i18n::t(
                                        "Terminal offline", "Terminal desconectada",
                                    )).into_any_element()
                                } else if snap.styled_lines.is_empty() {
                                    div()
                                        .text_color(muted)
                                        .child(crate::i18n::t(
                                            "Shell ready. Type a command below and press Enter or Send (Ctrl+L clears, Ctrl+C interrupts).",
                                            "Shell lista. Escribe un comando abajo y pulsa Enter o Enviar (Ctrl+L limpia, Ctrl+C interrumpe).",
                                        ))
                                        .into_any_element()
                                } else {
                                    v_flex()
                                        .w_full()
                                        .gap(ui_px(1.))
                                        .children(snap.styled_lines.into_iter().map(|segs| {
                                            div()
                                                .w_full()
                                                .whitespace_normal()
                                                .child(crate::stream_viewer::render_styled_ansi_line(&segs, fg))
                                        }))
                                        .into_any_element()
                                }),
                        )
                        .child(
                            Scrollbar::vertical(&self.terminal_scroll)
                                .id("embedded-terminal-scrollbar")
                                .mode(ScrollbarMode::Hover),
                        ),
                )
                .child(
                    h_flex()
                        .w_full()
                        .p_2()
                        .gap_1p5()
                        .items_center()
                        .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, window, cx| {
                            let k = ev.keystroke.key.as_str();
                            let ctrl = ev.keystroke.modifiers.control;
                            if ctrl && k.eq_ignore_ascii_case("l") {
                                if let Some(ref t) = this.embedded_terminal {
                                    t.clear_buffer();
                                }
                                cx.notify();
                            } else if ctrl && k.eq_ignore_ascii_case("c") {
                                // Keep Ctrl+C available to copy text while typing in the input box;
                                // when empty, forward SIGINT to the live PTY.
                                if this.terminal_input.read(cx).value().is_empty()
                                    && let Some(ref t) = this.embedded_terminal
                                {
                                    this.terminal_notice = t.send_ctrl_c().err();
                                    cx.notify();
                                }
                            } else if k == "up" {
                                this.step_terminal_history(true, window, cx);
                            } else if k == "down" {
                                this.step_terminal_history(false, window, cx);
                            }
                        }))
                        .child(
                            Button::new("term-hist-up").rounded_full().tab_stop(true)
                                .xsmall()
                                .ghost()
                                .label("↑")
                                .tooltip(crate::i18n::t("Previous command (↑)", "Comando anterior (↑)"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.step_terminal_history(true, window, cx);
                                })),
                        )
                        .child(
                            Button::new("term-hist-down").rounded_full().tab_stop(true)
                                .xsmall()
                                .ghost()
                                .label("↓")
                                .tooltip(crate::i18n::t("Next command (↓)", "Comando siguiente (↓)"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.step_terminal_history(false, window, cx);
                                })),
                        )
                        .child(div().flex_1().min_w_0().child(Input::new(&self.terminal_input).small()))
                        .child(
                            Button::new("term-send-btn").rounded_full().tab_stop(true)
                                .small()
                                .primary()
                                .label(crate::i18n::t("Send", "Enviar"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.send_terminal_input(window, cx);
                                })),
                        ),
                )
            })
    }
}
