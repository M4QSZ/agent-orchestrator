//! Verificación automática de turnos (Stop-Gate + Anti-Reward-Hacking + Critic ciego),
//! estilo Markdown y caché de bloques copiables.

use crate::readability::ui_px;
use super::*;

fn path_is_within_root(path: &Path, root: &Path, canon_root: Option<&Path>) -> bool {
    if path.starts_with(root) {
        return true;
    }
    if let (Some(croot), Ok(cpath)) = (canon_root, std::fs::canonicalize(path)) {
        return cpath.starts_with(croot);
    }
    false
}

fn detect_workspace_cargo_packages(cwd: &Path, files: &[String]) -> Vec<String> {
    let mut pkgs = std::collections::BTreeSet::new();
    let canon_cwd = std::fs::canonicalize(cwd).ok();
    for f in files {
        let norm = f.replace('\\', "/");
        if !norm.ends_with(".rs") {
            continue;
        }
        let abs = if Path::new(f).is_absolute() {
            PathBuf::from(f)
        } else {
            cwd.join(f)
        };
        if !path_is_within_root(&abs, cwd, canon_cwd.as_deref()) {
            continue;
        }
        let mut cur = abs.parent().map(Path::to_path_buf);
        for _ in 0..8 {
            let Some(dir) = cur.take() else { break };
            let manifest = dir.join("Cargo.toml");
            if manifest.is_file() {
                if let Ok(raw) = std::fs::read_to_string(&manifest) {
                    let mut in_pkg = false;
                    for line in raw.lines() {
                        let t = line.trim();
                        if t.starts_with('[') {
                            in_pkg = t == "[package]";
                            continue;
                        }
                        if in_pkg
                            && let Some(rest) = t.strip_prefix("name")
                            && let Some((_, val)) = rest.split_once('=')
                        {
                            let clean = val.trim().trim_matches(['"', '\'']);
                            if !clean.is_empty() {
                                pkgs.insert(clean.to_string());
                            }
                            break;
                        }
                    }
                }
                break;
            }
            if dir == cwd {
                break;
            }
            cur = dir.parent().map(Path::to_path_buf);
        }
    }
    pkgs.into_iter().collect()
}

fn resolve_manifest_root(
    cwd: &Path,
    files: &[String],
    manifest_name: &str,
    exts: &[&str],
    prefer_workspace_header: bool,
) -> Option<PathBuf> {
    if cwd.join(manifest_name).is_file() {
        return Some(cwd.to_path_buf());
    }
    let mut fallback: Option<PathBuf> = None;
    for f in files {
        let lower = f.to_ascii_lowercase();
        if !exts.iter().any(|ext| lower.ends_with(ext)) {
            continue;
        }
        let abs = if Path::new(f).is_absolute() {
            PathBuf::from(f)
        } else {
            cwd.join(f)
        };
        let mut cur = abs.parent().map(Path::to_path_buf);
        for _ in 0..12 {
            let Some(dir) = cur.take() else { break };
            let manifest = dir.join(manifest_name);
            if manifest.is_file() {
                if !prefer_workspace_header {
                    return Some(dir);
                }
                if fallback.is_none() {
                    fallback = Some(dir.clone());
                }
                if let Ok(raw) = std::fs::read_to_string(&manifest)
                    && raw.lines().any(|l| l.trim() == "[workspace]")
                {
                    return Some(dir);
                }
            }
            cur = dir.parent().map(Path::to_path_buf);
        }
    }
    fallback
}

pub(in crate::app) fn build_stop_gate_repair_prompt(err_txt: &str) -> Option<String> {
    let trimmed = err_txt.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(format!(
        "[Stop-Gate · Verificación automática falló]\n\
         Corrige estos errores exactos sin debilitar ni silenciar tests y vuelve a verificar:\n\
         ```text\n{trimmed}\n```"
    ))
}

pub(in crate::app) fn has_verifiable_code_files(files: &[String]) -> bool {
    files.iter().any(|f| {
        let l = f.to_ascii_lowercase();
        l.ends_with(".rs")
            || l.ends_with(".ts")
            || l.ends_with(".tsx")
            || l.ends_with(".py")
            || l.ends_with(".json")
    })
}

/// Builds an augmented `PATH` (including `~/.cargo/bin`, Homebrew, `/usr/local/bin`, etc.)
/// and resolves `prog` so macOS/Linux GUI launches with a minimal `PATH` still find `cargo`,
/// `rustc`, `npx`, `python3`, etc.
fn resolve_verify_program_and_path(
    prog: &str,
    base_path: Option<&std::ffi::OsStr>,
    home_dir: Option<&Path>,
) -> (PathBuf, Option<std::ffi::OsString>) {
    let mut dirs: Vec<PathBuf> = base_path
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();

    #[cfg(not(windows))]
    {
        let mut extras: Vec<PathBuf> = Vec::new();
        if let Some(home) = home_dir {
            extras.push(home.join(".cargo").join("bin"));
            extras.push(home.join(".local").join("bin"));
            extras.push(home.join(".volta").join("bin"));
            extras.push(home.join(".bun").join("bin"));
            extras.push(home.join(".asdf").join("shims"));
            extras.push(home.join(".mise").join("shims"));
        }
        extras.push(PathBuf::from("/opt/homebrew/bin"));
        extras.push(PathBuf::from("/opt/homebrew/sbin"));
        extras.push(PathBuf::from("/usr/local/bin"));
        for d in extras {
            if d.is_dir() && !dirs.iter().any(|existing| existing == &d) {
                dirs.push(d);
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(home) = home_dir {
            let cargo_bin = home.join(".cargo").join("bin");
            if cargo_bin.is_dir() && !dirs.iter().any(|existing| existing == &cargo_bin) {
                dirs.push(cargo_bin);
            }
        }
    }

    let find_in_dirs = |name: &str| -> Option<PathBuf> {
        for dir in &dirs {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
            #[cfg(windows)]
            {
                let exe = dir.join(format!("{name}.exe"));
                if exe.is_file() {
                    return Some(exe);
                }
            }
        }
        None
    };

    let resolved = if Path::new(prog).is_absolute() {
        PathBuf::from(prog)
    } else if let Some(found) = find_in_dirs(prog) {
        found
    } else if !cfg!(windows) && prog == "python" {
        find_in_dirs("python3").unwrap_or_else(|| PathBuf::from(prog))
    } else {
        PathBuf::from(prog)
    };

    let joined_path = std::env::join_paths(&dirs).ok();
    (resolved, joined_path)
}

impl AgentCockpitApp {
    /// Manual trigger from turn menu ("Verificar compilación").
    pub(in crate::app) fn run_turn_verification(
        &mut self,
        turn_id: usize,
        cwd: PathBuf,
        files: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        self.run_turn_verification_with_gate(None, turn_id, cwd, files, false, cx);
    }

    /// Stop-Gate determinista post-turno: verifica JSON `$0`, compilación dirigida (`cargo check -p`,
    /// `tsc --noEmit`, `py_compile`) y auditoría anti-reward-hacking (`git diff`). Si `auto_repair_on_fail`
    /// está activo y falla con un error real de compilación/tests, encola máximo 1 turno de auto-reparación.
    pub(in crate::app) fn run_turn_verification_with_gate(
        &mut self,
        thread_id: Option<ThreadId>,
        turn_id: usize,
        cwd: PathBuf,
        files: Vec<String>,
        auto_repair_on_fail: bool,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.turn_checks.get(&turn_id), Some(TurnCheckState::Running)) {
            return;
        }
        self.turn_checks.insert(turn_id, TurnCheckState::Running);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let (outcome, is_actionable_fail) = cx
                .background_executor()
                .spawn(async move {
                    // 1. Validación instantánea `$0` de JSON modificados.
                    for jf in files.iter().filter(|f| f.to_ascii_lowercase().ends_with(".json")) {
                        let abs = if Path::new(jf).is_absolute() {
                            PathBuf::from(jf)
                        } else {
                            cwd.join(jf)
                        };
                        if let Ok(raw) = std::fs::read_to_string(&abs)
                            && let Err(e) = serde_json::from_str::<serde_json::Value>(&raw)
                        {
                            return (
                                TurnCheckState::Failed(format!("JSON inválido en `{jf}`: {e}")),
                                true,
                            );
                        }
                    }

                    let has_rs = files.iter().any(|f| f.ends_with(".rs"));
                    let has_ts = files.iter().any(|f| f.ends_with(".ts") || f.ends_with(".tsx"));
                    let py_files: Vec<String> = files
                        .iter()
                        .filter(|f| f.ends_with(".py"))
                        .cloned()
                        .collect();
                    let rust_root = if has_rs {
                        resolve_manifest_root(&cwd, &files, "Cargo.toml", &[".rs"], true)
                    } else {
                        None
                    };
                    let ts_root = if has_ts {
                        resolve_manifest_root(&cwd, &files, "tsconfig.json", &[".ts", ".tsx"], false)
                    } else {
                        None
                    };
                    let effective_cwd = rust_root
                        .as_ref()
                        .or(ts_root.as_ref())
                        .cloned()
                        .unwrap_or_else(|| cwd.clone());

                    // 2. Auditoría anti-reward-hacking (`$0` sobre `git diff`).
                    let tampering =
                        orchestrator_runtime::hooks::audit_diff_reward_hacking(&effective_cwd);
                    if !tampering.is_empty() {
                        return (
                            TurnCheckState::Failed(format!(
                                "Anti-reward-hacking: posible debilitamiento de tests en el diff:\n- {}",
                                tampering.join("\n- ")
                            )),
                            true,
                        );
                    }

                    let has_json_only = !has_rs
                        && !has_ts
                        && py_files.is_empty()
                        && files.iter().any(|f| f.to_ascii_lowercase().ends_with(".json"));
                    if has_json_only {
                        return (TurnCheckState::Passed, false);
                    }

                    let custom_verify_cmd =
                        orchestrator_runtime::project_config::load_project_config(&effective_cwd)
                            .verify_command;
                    let (prog, args, hint, needs_heavy_lock, run_cwd): (
                        &str,
                        Vec<String>,
                        String,
                        bool,
                        PathBuf,
                    ) = if let Some(custom_cmd) = custom_verify_cmd {
                        #[cfg(windows)]
                        let (shell, shell_args) = (
                            "powershell",
                            vec![
                                "-NoProfile".into(),
                                "-NonInteractive".into(),
                                "-Command".into(),
                                custom_cmd.clone(),
                            ],
                        );
                        #[cfg(not(windows))]
                        let (shell, shell_args) = ("sh", vec!["-c".into(), custom_cmd.clone()]);
                        (shell, shell_args, custom_cmd, true, effective_cwd.clone())
                    } else if let Some(cargo_root) = rust_root {
                        let pkgs = detect_workspace_cargo_packages(&cargo_root, &files);
                        let mut a = vec!["check".into()];
                        if !pkgs.is_empty() && pkgs.len() <= 3 {
                            for p in &pkgs {
                                a.push("-p".into());
                                a.push(p.clone());
                            }
                        }
                        a.extend(["-q".into(), "-j".into(), "2".into()]);
                        ("cargo", a, "cargo check".into(), true, cargo_root)
                    } else if let Some(tsconfig_root) = ts_root {
                        (
                            if cfg!(windows) { "npx.cmd" } else { "npx" },
                            vec!["--no-install".into(), "tsc".into(), "--noEmit".into()],
                            "tsc --noEmit".into(),
                            true,
                            tsconfig_root,
                        )
                    } else if !py_files.is_empty() {
                        let mut a = vec!["-m".into(), "py_compile".into()];
                        a.extend(py_files);
                        ("python", a, "python -m py_compile".into(), false, cwd.clone())
                    } else {
                        return (
                            TurnCheckState::Failed(
                                "No se detectó verificador (Cargo.toml, tsconfig.json o .py).".into(),
                            ),
                            false,
                        );
                    };

                    let _permit = if needs_heavy_lock {
                        match orchestrator_runtime::resource_guard::wait_permit(
                            &run_cwd,
                            std::time::Duration::from_secs(45),
                        ) {
                            Ok(p) => Some(p),
                            Err(orchestrator_runtime::resource_guard::PermitDenied::LockBusy) => {
                                return (
                                    TurnCheckState::Busy(
                                        "Otro proceso pesado sigue activo (heavy-work.lock); pulsa para reintentar.".into(),
                                    ),
                                    false,
                                );
                            }
                            Err(orchestrator_runtime::resource_guard::PermitDenied::ResourcePressure(label)) => {
                                return (
                                    TurnCheckState::Busy(format!(
                                        "Recursos del equipo al límite ({label}); pulsa para reintentar."
                                    )),
                                    false,
                                );
                            }
                            Err(orchestrator_runtime::resource_guard::PermitDenied::Io(e)) => {
                                return (
                                    TurnCheckState::Busy(format!(
                                        "No se pudo adquirir heavy-work.lock ({e}); pulsa para reintentar."
                                    )),
                                    false,
                                );
                            }
                        }
                    } else {
                        None
                    };

                    let home_dir = std::env::var_os("HOME")
                        .or_else(|| std::env::var_os("USERPROFILE"))
                        .map(PathBuf::from);
                    let (resolved_prog, augmented_path) = resolve_verify_program_and_path(
                        prog,
                        std::env::var_os("PATH").as_deref(),
                        home_dir.as_deref(),
                    );
                    let mut cmd = std::process::Command::new(&resolved_prog);
                    cmd.args(&args).current_dir(&run_cwd);
                    if let Some(path_env) = augmented_path {
                        cmd.env("PATH", path_env);
                    }
                    #[cfg(windows)]
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000);
                    }
                    match cmd.output() {
                        Ok(out) => {
                            let combined = format!(
                                "{}{}",
                                String::from_utf8_lossy(&out.stdout),
                                String::from_utf8_lossy(&out.stderr),
                            );
                            let ok = out.status.success();
                            orchestrator_runtime::cli_filter::record_compiler_outcome(&run_cwd, &combined, ok);
                            if ok {
                                (TurnCheckState::Passed, false)
                            } else {
                                let filtered = orchestrator_runtime::cli_filter::filter_cli_output(
                                    Some(hint.as_str()),
                                    &combined,
                                    Some(900),
                                );
                                let detail = if !filtered.text.trim().is_empty() {
                                    filtered.text
                                } else {
                                    clip_chars(combined.trim(), 900)
                                };
                                if detail.trim().is_empty() {
                                    let code_txt = out
                                        .status
                                        .code()
                                        .map(|c| format!("exit {c}"))
                                        .unwrap_or_else(|| "exit ?".into());
                                    (
                                        TurnCheckState::Failed(format!(
                                            "`{hint}` terminó con error ({code_txt}) sin salida diagnóstica."
                                        )),
                                        false,
                                    )
                                } else {
                                    (TurnCheckState::Failed(detail), true)
                                }
                            }
                        }
                        Err(e) => (
                            TurnCheckState::Failed(format!("No se pudo ejecutar `{prog}`: {e}")),
                            false,
                        ),
                    }
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                let fail_err_for_gate = if auto_repair_on_fail && is_actionable_fail {
                    if let TurnCheckState::Failed(ref err) = outcome {
                        Some(err.clone())
                    } else {
                        None
                    }
                } else {
                    None
                };
                app.turn_checks.insert(turn_id, outcome);

                if let (Some(tid), Some(err_txt)) = (thread_id, fail_err_for_gate) {
                    let Some(repair_prompt) = build_stop_gate_repair_prompt(&err_txt) else {
                        tracing::debug!(turn_id, "Stop-Gate skipped auto-repair: empty error output");
                        cx.notify();
                        return;
                    };
                    let retries = app.turn_verify_auto_retries.get(&tid).copied().unwrap_or(0);
                    let can_enqueue = retries < 1
                        && app.threads.iter().find(|t| t.id == tid).is_some_and(|th| {
                            !th.is_running()
                                && th.queued_prompts.is_empty()
                                && !th.queue_paused
                                && th.permission_profile != PermissionProfile::SafeReadOnly
                        });
                    if can_enqueue {
                        app.turn_verify_auto_retries.insert(tid, retries + 1);
                        let repair_model = app
                            .threads
                            .iter()
                            .find(|t| t.id == tid)
                            .and_then(|th| {
                                app.available_models()
                                    .into_iter()
                                    .find(|m| m.kind == th.last_kind && m.label == th.last_model_label)
                            })
                            .unwrap_or_else(|| app.current_model());
                        if let Some(th) = app.threads.iter_mut().find(|t| t.id == tid) {
                            th.queued_prompts.push(QueuedPrompt {
                                text: repair_prompt,
                                attachments: Vec::new(),
                                model_kind: repair_model.kind,
                                model_id: repair_model.id.to_string(),
                                model_label: repair_model.label.to_string(),
                                effort: th
                                    .model_selection
                                    .as_ref()
                                    .and_then(|s| saved_effort(s.effort.as_deref())),
                                routing_reason: Some("Stop-Gate · Auto-reparación (1/1)".into()),
                            });
                        }
                        app.pop_and_run_next_queued(tid, cx);
                        return;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Critic ciego automático (contexto limpio) al finalizar misiones largas con diff pendiente.
    pub(in crate::app) fn spawn_blind_critic_check(
        &mut self,
        thread_id: ThreadId,
        cwd: PathBuf,
        goal: String,
        cx: &mut Context<Self>,
    ) {
        if !self.threads.iter().find(|t| t.id == thread_id)
            .and_then(|t| t.model_selection.as_ref()).is_some_and(|pin| pin.coordinator)
        {
            return;
        }
        let proxy = self.vpn_proxy().map(str::to_string);
        cx.spawn(async move |weak, cx| {
            let review = cx
                .background_executor()
                .spawn(async move {
                    orchestrator_runtime::retrace::run_retrace(&cwd, &goal, proxy.as_deref())
                })
                .await;
            let _ = weak.update(cx, |app, cx| {
                if let Ok(output) = review {
                    let verdict = output.lines().last().map(str::trim).unwrap_or("");
                    if verdict == "VERDICT: FAIL" {
                        let summary = clip_chars(&output, 320);
                        if let Some(th) = app.threads.iter_mut().find(|t| t.id == thread_id) {
                            th.needs_attention =
                                Some("Critic ciego detectó posible regresión".into());
                        }
                        app.command_result(
                            format!("⚠ Critic ciego (RETRACE · FAIL):\n{summary}"),
                            cx,
                        );
                    }
                }
            });
        })
        .detach();
    }

    /// Styled Markdown renderer fallback configuration (tables are rendered by our custom
    /// wrap-safe `markdown_table` block renderer so headers and right-hand prose never clip).
    pub(in crate::app) fn markdown_view_style(is_dark: bool) -> TextViewStyle {
        let table = gpui::StyleRefinement::default()
            .rounded(crate::theme::radius::control())
            .bg(if is_dark { rgb(0x16171d) } else { rgb(0xffffff) })
            .border_color(if is_dark { rgba(0xffffff1c) } else { rgba(0x00000016) });

        let table_head = gpui::StyleRefinement::default()
            .bg(if is_dark { rgb(0x21232e) } else { rgb(0xf1f5f9) })
            .text_color(if is_dark { rgb(0xf4f5f8) } else { rgb(0x0f172a) })
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_size(ui_px(12.5));

        let table_cell = gpui::StyleRefinement::default()
            .px(ui_px(12.))
            .py(ui_px(8.))
            .text_size(ui_px(13.))
            .line_height(gpui::rems(1.45));

        let mut code_block = gpui::StyleRefinement::default()
            .max_w_full();
        code_block.overflow.x = Some(gpui::Overflow::Scroll);

        TextViewStyle::default()
            .code_block(code_block)
            .table(table)
            .table_head(table_head)
            .table_cell(table_cell)
    }

    pub(in crate::app) fn cached_copy_parts(&self, turn_id: usize, text: &str) -> std::sync::Arc<Vec<CopyPart>> {
        let key = (turn_id, text.len());
        let mut cache = self.copy_parts_cache.borrow_mut();
        if let Some(hit) = cache.get(&key) {
            return std::sync::Arc::clone(hit);
        }
        if cache.len() >= 256 {
            cache.clear();
        }
        let parsed = std::sync::Arc::new(extract_copy_parts(text));
        cache.insert(key, std::sync::Arc::clone(&parsed));
        parsed
    }
}

/// Computes the vertical sticky offset (in px) for a code-block copy button so it stays pinned
/// near the top-right of the visible code block while scrolling down, without leaving the block.
pub(in crate::app) fn sticky_code_action_offset(
    bounds_y: f32,
    btn_h: f32,
    mask_top: f32,
    mask_bottom: f32,
    pad: f32,
) -> f32 {
    if btn_h <= 0.0 || mask_bottom <= mask_top {
        return 0.0;
    }
    let desired_y = mask_top + pad;
    if desired_y <= bounds_y {
        return 0.0;
    }
    let max_y = (mask_bottom - btn_h - pad).max(bounds_y);
    (desired_y.min(max_y) - bounds_y).max(0.0)
}

/// Wrapper element that shifts its child vertically during prepaint to stay visible inside
/// the active scroll/code-block content mask.
pub(in crate::app) struct StickyCodeAction {
    child: gpui::AnyElement,
}

impl StickyCodeAction {
    pub(in crate::app) fn new(child: impl gpui::IntoElement) -> Self {
        Self {
            child: child.into_any_element(),
        }
    }
}

impl gpui::IntoElement for StickyCodeAction {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl gpui::Element for StickyCodeAction {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) -> (gpui::LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) {
        let mask = window.content_mask().bounds;
        let pad: f32 = ui_px(8.).into();
        let dy = sticky_code_action_offset(
            bounds.origin.y.into(),
            bounds.size.height.into(),
            mask.top().into(),
            mask.bottom().into(),
            pad,
        );
        window.with_element_offset(gpui::point(gpui::px(0.), gpui::px(dy)), |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut gpui::Window,
        cx: &mut gpui::App,
    ) {
        self.child.paint(window, cx);
    }
}

pub(in crate::app) fn render_sticky_code_copy_action(
    key_prefix: &'static str,
    code: gpui::SharedString,
) -> StickyCodeAction {
    let pal = crate::theme::current_palette();
    StickyCodeAction::new(
        div()
            .rounded(crate::theme::radius::control())
            .bg(pal.glass_surface(pal.popover, 0.90))
            .border_1()
            .border_color(pal.glass_border())
            .child(
                Clipboard::new(remote_view::element_key(key_prefix, &code))
                    .xsmall()
                    .tooltip(crate::i18n::t("Copy block", "Copiar bloque"))
                    .value(code),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticky_code_action_offset_tracks_scroll_and_clamps_to_block() {
        // Block fully visible below viewport top: no offset needed.
        assert_eq!(sticky_code_action_offset(120.0, 24.0, 100.0, 500.0, 8.0), 0.0);
        // Top of block scrolled 120px above viewport top: stays pinned at mask_top + pad.
        assert_eq!(sticky_code_action_offset(-20.0, 24.0, 100.0, 500.0, 8.0), 128.0);
        // Block almost scrolled off top: clamps to mask_bottom - btn_h - pad.
        assert_eq!(sticky_code_action_offset(-200.0, 24.0, 100.0, 120.0, 8.0), 288.0);
        // Empty / off-screen mask: no offset.
        assert_eq!(sticky_code_action_offset(-20.0, 24.0, 100.0, 100.0, 8.0), 0.0);
    }

    #[test]
    fn resolve_manifest_root_walks_up_from_edited_files_outside_cwd() {
        let base = std::env::temp_dir().join(format!(
            "cockpit-turn-verify-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let general = base.join("general-chats");
        let ws = base.join("repo");
        let crate_src = ws.join("crates").join("ui").join("src");
        let ts_src = base.join("web").join("src");
        std::fs::create_dir_all(&general).unwrap();
        std::fs::create_dir_all(&crate_src).unwrap();
        std::fs::create_dir_all(&ts_src).unwrap();

        std::fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/ui\"]\n").unwrap();
        std::fs::write(
            ws.join("crates").join("ui").join("Cargo.toml"),
            "[package]\nname = \"orchestrator-ui\"\n",
        )
        .unwrap();
        let rs_file = crate_src.join("lib.rs");
        std::fs::write(&rs_file, "pub fn ok() {}\n").unwrap();

        std::fs::write(base.join("web").join("tsconfig.json"), "{}").unwrap();
        let ts_file = ts_src.join("index.ts");
        std::fs::write(&ts_file, "export const x = 1;\n").unwrap();

        let rust_root = resolve_manifest_root(
            &general,
            &[rs_file.to_string_lossy().into_owned()],
            "Cargo.toml",
            &[".rs"],
            true,
        );
        assert_eq!(rust_root.as_deref(), Some(ws.as_path()));

        let ts_root = resolve_manifest_root(
            &general,
            &[ts_file.to_string_lossy().into_owned()],
            "tsconfig.json",
            &[".ts", ".tsx"],
            false,
        );
        assert_eq!(ts_root.as_deref(), Some(base.join("web").as_path()));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn detect_workspace_cargo_packages_ignores_crates_outside_workspace_root() {
        let base = std::env::temp_dir().join(format!(
            "cockpit-turn-verify-pkg-scope-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let ws = base.join("agent-orchestrator");
        let ui_src = ws.join("crates").join("ui").join("src");
        let foreign = base.join("Agenda-Equipo");
        let foreign_src = foreign.join("src");
        std::fs::create_dir_all(&ui_src).unwrap();
        std::fs::create_dir_all(&foreign_src).unwrap();

        std::fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/ui\"]\n").unwrap();
        std::fs::write(
            ws.join("crates").join("ui").join("Cargo.toml"),
            "[package]\nname = \"orchestrator-ui\"\n",
        )
        .unwrap();
        let ui_rs = ui_src.join("lib.rs");
        std::fs::write(&ui_rs, "pub fn ok() {}\n").unwrap();

        std::fs::write(
            foreign.join("Cargo.toml"),
            "[package]\nname = \"agenda-equipo\"\n",
        )
        .unwrap();
        let foreign_rs = foreign_src.join("main.rs");
        std::fs::write(&foreign_rs, "fn main() {}\n").unwrap();

        let pkgs = detect_workspace_cargo_packages(
            &ws,
            &[
                ui_rs.to_string_lossy().into_owned(),
                foreign_rs.to_string_lossy().into_owned(),
            ],
        );
        assert_eq!(pkgs, vec!["orchestrator-ui".to_string()]);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(not(windows))]
    #[test]
    fn resolve_verify_program_finds_cargo_when_gui_path_omits_cargo_bin() {
        let base = std::env::temp_dir().join(format!(
            "cockpit-verify-path-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let cargo_bin = base.join(".cargo").join("bin");
        std::fs::create_dir_all(&cargo_bin).unwrap();
        let fake_cargo = cargo_bin.join("cargo");
        std::fs::write(&fake_cargo, "#!/bin/sh\n").unwrap();

        let minimal_path = std::ffi::OsStr::new("/usr/bin:/bin");
        let (resolved, aug_path) =
            resolve_verify_program_and_path("cargo", Some(minimal_path), Some(&base));
        assert_eq!(resolved, fake_cargo);
        let dirs: Vec<PathBuf> = std::env::split_paths(&aug_path.unwrap()).collect();
        assert!(dirs.iter().any(|d| d == &cargo_bin));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn stop_gate_never_builds_repair_prompt_for_empty_error_output() {
        assert_eq!(build_stop_gate_repair_prompt(""), None);
        assert_eq!(build_stop_gate_repair_prompt("   \n\t\r\n  "), None);
        let prompt = build_stop_gate_repair_prompt("  error[E0425]: cannot find value `x`  \n").unwrap();
        assert!(prompt.starts_with("[Stop-Gate · Verificación automática falló]"));
        assert!(prompt.contains("```text\nerror[E0425]: cannot find value `x`\n```"));
    }
}
