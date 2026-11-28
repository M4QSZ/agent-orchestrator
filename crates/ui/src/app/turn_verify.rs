//! Verificación automática de turnos, estilo Markdown y caché de bloques copiables.

use super::*;

impl AgentCockpitApp {
    /// Bar under a finished answer: copy the whole reply or specific apartados (prompts,
    pub(in crate::app) fn run_turn_verification(
        &mut self,
        turn_id: usize,
        cwd: PathBuf,
        files: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.turn_checks.get(&turn_id), Some(TurnCheckState::Running)) {
            return;
        }
        self.turn_checks.insert(turn_id, TurnCheckState::Running);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let has_rs = files.iter().any(|f| f.ends_with(".rs"));
                    let has_ts = files.iter().any(|f| f.ends_with(".ts") || f.ends_with(".tsx"));
                    let py_files: Vec<String> = files.iter().filter(|f| f.ends_with(".py")).cloned().collect();

                    let (prog, args, hint, needs_heavy_lock): (&str, Vec<String>, &str, bool) =
                        if has_rs && cwd.join("Cargo.toml").is_file() {
                            ("cargo", vec!["check".into(), "-q".into(), "-j".into(), "2".into()], "cargo check", true)
                        } else if has_ts && cwd.join("tsconfig.json").is_file() {
                            (
                                if cfg!(windows) { "npx.cmd" } else { "npx" },
                                vec!["--no-install".into(), "tsc".into(), "--noEmit".into()],
                                "tsc --noEmit",
                                true,
                            )
                        } else if !py_files.is_empty() {
                            let mut a = vec!["-m".into(), "py_compile".into()];
                            a.extend(py_files);
                            ("python", a, "python -m py_compile", false)
                        } else {
                            return TurnCheckState::Failed(
                                "No se detectó verificador (Cargo.toml, tsconfig.json o .py).".into(),
                            );
                        };

                    let _permit = if needs_heavy_lock {
                        match orchestrator_runtime::resource_guard::try_permit(&cwd) {
                            Some(p) => Some(p),
                            None => {
                                return TurnCheckState::Failed(
                                    "Otro proceso pesado activo (heavy-work.lock); reintenta en unos segundos.".into(),
                                );
                            }
                        }
                    } else {
                        None
                    };

                    let mut cmd = std::process::Command::new(prog);
                    cmd.args(&args).current_dir(&cwd);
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
                            orchestrator_runtime::cli_filter::record_compiler_outcome(&cwd, &combined, ok);
                            if ok {
                                TurnCheckState::Passed
                            } else {
                                let filtered = orchestrator_runtime::cli_filter::filter_cli_output(
                                    Some(hint),
                                    &combined,
                                    Some(900),
                                );
                                TurnCheckState::Failed(filtered.text)
                            }
                        }
                        Err(e) => TurnCheckState::Failed(format!("No se pudo ejecutar `{prog}`: {e}")),
                    }
                })
                .await;

            let _ = this.update(cx, |app, cx| {
                app.turn_checks.insert(turn_id, outcome);
                cx.notify();
            });
        })
        .detach();
    }

    /// Styled Markdown renderer fallback configuration (tables are rendered by our custom
    /// wrap-safe `markdown_table` block renderer so headers and right-hand prose never clip).
    pub(in crate::app) fn markdown_view_style(is_dark: bool) -> TextViewStyle {
        let table = gpui::StyleRefinement::default()
            .rounded(px(10.))
            .bg(if is_dark { rgb(0x16171d) } else { rgb(0xffffff) })
            .border_color(if is_dark { rgba(0xffffff1c) } else { rgba(0x00000016) });

        let table_head = gpui::StyleRefinement::default()
            .bg(if is_dark { rgb(0x21232e) } else { rgb(0xf1f5f9) })
            .text_color(if is_dark { rgb(0xf4f5f8) } else { rgb(0x0f172a) })
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_size(px(12.5));

        let table_cell = gpui::StyleRefinement::default()
            .px(px(12.))
            .py(px(8.))
            .text_size(px(13.))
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
