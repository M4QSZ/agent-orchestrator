//! Gate de auditoría con 2º agente independiente (Read-Only + Diff Radar) sobre los cambios Git.

use super::*;

fn hidden_git_diff_for_review(root: &Path) -> Result<String, String> {
    let mut cmd = std::process::Command::new("git");
    cmd.current_dir(root)
        .args(["diff", "--unified=2", "--no-color"])
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("{}: {e}", crate::i18n::t("Could not run git diff", "No se pudo ejecutar git diff")))?;
    if !out.status.success() {
        return Err(crate::i18n::t(
            "git diff failed (check that the folder is a Git repository).",
            "git diff falló (verifica que la carpeta sea un repositorio Git).",
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

impl AgentCockpitApp {
    /// Elige un 2º modelo independiente del motor/modelo activo del chat para auditar el diff.
    fn pick_second_reviewer_model(&self) -> ActiveModel {
        let primary = self.current_model();
        let all = self.available_models();
        let is_safe_reviewer = |m: &ActiveModel| -> bool {
            let id_low = m.id.to_ascii_lowercase();
            !id_low.starts_with("opencode-go/") && !id_low.contains("qwen3.8-27b")
        };
        // 1) Preferir otro proveedor/motor diferente al del chat actual (revisión cruzada real).
        if let Some(m) = all.iter().find(|m| m.kind != primary.kind && is_safe_reviewer(m)) {
            return m.clone();
        }
        // 2) Mismo motor pero distinto modelo.
        if let Some(m) = all.iter().find(|m| m.id != primary.id && is_safe_reviewer(m)) {
            return m.clone();
        }
        primary
    }

    /// Ejecuta un 2º agente revisor en modo `SafeReadOnly` con `diff_radar` + `git diff`.
    pub(in crate::app) fn run_second_agent_diff_review(&mut self, cx: &mut Context<Self>) {
        if !self.coordinating() {
            self.diff_review_error = Some(crate::i18n::t(
                "Enable Coordinator for a second reviewer.", "Activa Coordinador para una segunda revisión.",
            ).into());
            cx.notify();
            return;
        }
        if self.diff_review_running {
            return;
        }
        let cwd = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        let reviewer = self.pick_second_reviewer_model();
        let reviewer_label = format!("{} · {}", kind_short(reviewer.kind), reviewer.label);
        let slot = match reviewer.kind {
            AgentKind::ClaudeCode => 0,
            AgentKind::CodexCli => 1,
            AgentKind::Antigravity => 2,
            AgentKind::OpenCode => 3,
        };
        let env = accounts::env_for(reviewer.kind, self.account_choice[slot].as_deref());

        self.diff_review_running = true;
        self.diff_review_model = Some(reviewer_label);
        self.diff_review_result = None;
        self.diff_review_error = None;
        cx.notify();

        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let raw_diff = hidden_git_diff_for_review(&cwd)?;
                    if raw_diff.trim().is_empty() {
                        return Err(crate::i18n::t(
                            "No uncommitted diff to audit.",
                            "No hay diff sin commitear para auditar.",
                        )
                        .into());
                    }
                    let radar_lines = match orchestrator_runtime::diff_radar::analyze_repo_diff(&cwd) {
                        Ok(hunks) if !hunks.is_empty() => hunks
                            .into_iter()
                            .take(6)
                            .map(|h| {
                                format!(
                                    "- [{} · {}/100] {} ({}) — {}",
                                    h.level,
                                    h.score,
                                    h.file,
                                    h.header,
                                    h.reasons.join(", ")
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => "(sin alertas RADAR)".into(),
                    };
                    let clipped_diff: String = raw_diff.chars().take(14_000).collect();
                    let trunc_note = if raw_diff.chars().count() > 14_000 {
                        "\n[... diff truncado a 14k chars ...]"
                    } else {
                        ""
                    };
                    let prompt = format!(
                        "Actúa como 2º agente REVISOR estricto (solo lectura). Audita el siguiente diff antes de aprobar/merge.\n\
                         Enfócate únicamente en bugs reales, regresiones, condiciones de carrera, seguridad, secretos o errores de compilación.\n\
                         Formato obligatorio y ultra conciso:\n\
                         - Si NO hay bloqueantes: responde exactamente `APROBADO` seguido de 1 línea breve.\n\
                         - Si HAY bloqueantes: empieza con `BLOQUEANTES` y lista viñetas `- archivo:Lxx — problema y corrección exacta`.\n\n\
                         [RADAR de riesgo ($0)]\n{radar_lines}\n\n\
                         [git diff]\n```diff\n{clipped_diff}{trunc_note}\n```"
                    );
                    let mut spec = AgentLaunchSpec {
                        permission_profile: PermissionProfile::SafeReadOnly,
                        browser: false,
                        pc_control: false,
                        lean_mcp: true,
                        env,
                        skills_expanded: true,
                        ..AgentLaunchSpec::new(reviewer.kind, prompt, cwd)
                    };
                    (spec.model, spec.effort) = resolve_active_model(&reviewer, Some("medium"));
                    let del = orchestrator_runtime::agent_runner::run_delegated_subagent(spec, 90)
                        .map_err(|e| e.to_string())?;
                    let txt = del.output.trim().to_string();
                    if txt.is_empty() {
                        Err(crate::i18n::t(
                            "The reviewer agent returned an empty response.",
                            "El agente revisor devolvió una respuesta vacía.",
                        )
                        .into())
                    } else {
                        Ok(txt)
                    }
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.diff_review_running = false;
                match res {
                    Ok(txt) => {
                        this.diff_review_result = Some(txt);
                        this.diff_review_error = None;
                    }
                    Err(e) => {
                        this.diff_review_error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Tarjeta compacta de resultados del 2º agente revisor + botón 1-clic «Corregir en chat».
    pub(in crate::app) fn render_second_agent_review_card(
        &self,
        is_dark: bool,
        muted: gpui::Hsla,
        border: gpui::Hsla,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.diff_review_running && self.diff_review_result.is_none() && self.diff_review_error.is_none() {
            return None;
        }
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let ok_col = gpui::rgb_to_hsla(pal.ok);
        let warn_col = gpui::rgb_to_hsla(pal.warn);
        let err_col = gpui::rgb_to_hsla(pal.err);
        let model_tag = self
            .diff_review_model
            .clone()
            .unwrap_or_else(|| crate::i18n::t("2nd agent", "2º agente").into());
        let is_approved = self
            .diff_review_result
            .as_deref()
            .is_some_and(|r| r.trim_start().to_ascii_uppercase().starts_with("APROBADO"));
        let accent_border = if self.diff_review_error.is_some() {
            err_col
        } else if is_approved {
            ok_col
        } else if self.diff_review_result.is_some() {
            warn_col
        } else {
            border
        };

        Some(
            v_flex()
                .w_full()
                .mx_2p5()
                .mt_2()
                .p_2()
                .gap_1p5()
                .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                .border_1()
                .border_color(accent_border)
                .bg(crate::theme::current_palette().glass_card_bg())
                .child(
                    h_flex()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_1p5()
                                .when(self.diff_review_running, |r| {
                                    r.child(crate::usage_ring::orbital_arc(
                                        "diff-review-gate-arc",
                                        12.,
                                        cx.theme().primary,
                                        is_dark,
                                    ))
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(crate::readability::ui_px(10.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(if self.diff_review_running {
                                            format!("{} ({model_tag})…", crate::i18n::t("Auditing diff", "Auditando diff"))
                                        } else if is_approved {
                                            format!("{} · {model_tag}", crate::i18n::t("Approved", "Aprobado"))
                                        } else if self.diff_review_error.is_some() {
                                            format!("{} · {model_tag}", crate::i18n::t("Audit error", "Error de auditoría"))
                                        } else {
                                            format!("{} · {model_tag}", crate::i18n::t("Findings", "Hallazgos"))
                                        }),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap_1()
                                .when_some(self.diff_review_result.clone().filter(|_| !is_approved), |r, finding| {
                                    r.child(
                                        Button::new("diff-review-send-fix")
                                            .xsmall()
                                            .primary()
                                            .label(crate::i18n::t("Fix in chat", "Corregir en chat"))
                                            .tooltip(crate::i18n::t(
                                                "Send this blocking checklist to the main agent to fix",
                                                "Envía este checklist bloqueante al agente principal para corregirlo",
                                            ))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                let prompt = format!(
                                                    "El 2º agente revisor encontró estos bloqueantes en el diff. Corrige cada punto y verifica:\n\n{finding}"
                                                );
                                                this.quick_send(&prompt, window, cx);
                                            })),
                                    )
                                })
                                .child(
                                    Button::new("diff-review-dismiss")
                                        .xsmall()
                                        .ghost()
                                        .icon(LucideIconName::Close)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.diff_review_result = None;
                                            this.diff_review_error = None;
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .when_some(self.diff_review_error.clone(), |col, err| {
                    col.child(
                        div()
                            .text_xs()
                            .text_color(err_col)
                            .whitespace_normal()
                            .child(err),
                    )
                })
                .when_some(self.diff_review_result.clone(), |col, res| {
                    col.child(
                        div()
                            .id("diff-review-result-scroll")
                            .w_full()
                            .max_h(crate::readability::ui_px(160.))
                            .overflow_y_scroll()
                            .text_xs()
                            .text_color(muted)
                            .whitespace_normal()
                            .child(res),
                    )
                })
                .into_any_element(),
        )
    }
}
