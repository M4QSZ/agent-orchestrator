//! Comparativa A/B ciega entre 2 modelos conectados con voto ciego (calibra el router)
//! y botón opcional "Sintetizar ambas" para fusionar lo mejor de ambas respuestas.

use super::*;

#[derive(Debug, Clone)]
pub(in crate::app) struct BlindSide {
    pub(in crate::app) kind: AgentKind,
    pub(in crate::app) model_id: String,
    pub(in crate::app) model_label: String,
    pub(in crate::app) answer: Option<String>,
    pub(in crate::app) error: Option<String>,
    pub(in crate::app) elapsed_ms: Option<u64>,
    pub(in crate::app) loading: bool,
}

#[derive(Debug, Clone)]
pub(in crate::app) struct BlindCompareState {
    pub(in crate::app) prompt: String,
    pub(in crate::app) side_a: BlindSide,
    pub(in crate::app) side_b: BlindSide,
    /// `None` = aún ciego; `Some("A" | "B" | "tie")` = votado y revelado.
    pub(in crate::app) verdict: Option<String>,
}

impl AgentCockpitApp {
    pub(in crate::app) fn open_blind_compare_modal(
        &mut self,
        initial_prompt: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal_standalone = true;
        self.active_modal = Some(ActiveModal::BlindCompare);
        if !initial_prompt.trim().is_empty() {
            let p = initial_prompt.trim().to_string();
            self.blind_compare_prompt
                .update(cx, |i, cx| i.set_value(p.clone(), window, cx));
            self.start_blind_compare(&p, cx);
        }
        cx.notify();
    }

    pub(in crate::app) fn start_blind_compare(&mut self, prompt: &str, cx: &mut Context<Self>) {
        if !self.coordinating() {
            self.command_result(crate::i18n::t("Enable Coordinator to compare models.",
                "Activa Coordinador para comparar modelos.").into(), cx);
            return;
        }
        let clean = prompt.trim().to_string();
        if clean.is_empty() {
            return;
        }
        let all = self.available_models();
        let connected: Vec<ActiveModel> = all
            .into_iter()
            .filter(|m| {
                self.is_model_connected_for_picker(m, true)
                    && !m.id.starts_with("opencode-go/")
                    && !m.id.eq_ignore_ascii_case("groq/qwen/qwen3.8-27b")
            })
            .collect();
        if connected.len() < 2 {
            self.command_result(
                crate::i18n::t(
                    "You need at least 2 connected models for Blind A/B Compare.",
                    "Necesitas al menos 2 modelos conectados para Comparativa A/B ciega.",
                )
                .into(),
                cx,
            );
            return;
        }
        // Elegir 2 motores distintos si es posible para evitar sesgo del mismo proveedor.
        let m1 = connected[0].clone();
        let m2 = connected
            .iter()
            .find(|m| m.kind != m1.kind)
            .cloned()
            .unwrap_or_else(|| connected[1].clone());

        // Mezcla determinista por timestamp impar/par para que el usuario no sepa cuál es A o B.
        let swap = (chrono::Utc::now().timestamp_millis() & 1) == 1;
        let (first, second) = if swap { (m2, m1) } else { (m1, m2) };

        self.blind_compare = Some(BlindCompareState {
            prompt: clean.clone(),
            side_a: BlindSide {
                kind: first.kind,
                model_id: first.id.clone(),
                model_label: first.label.to_string(),
                answer: None,
                error: None,
                elapsed_ms: None,
                loading: true,
            },
            side_b: BlindSide {
                kind: second.kind,
                model_id: second.id.clone(),
                model_label: second.label.to_string(),
                answer: None,
                error: None,
                elapsed_ms: None,
                loading: true,
            },
            verdict: None,
        });
        cx.notify();

        let cwd = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());

        for (is_a, model) in [(true, first), (false, second)] {
            let prompt_run = clean.clone();
            let dir_run = cwd.clone();
            let slot = match model.kind {
                AgentKind::ClaudeCode => 0,
                AgentKind::CodexCli => 1,
                AgentKind::Antigravity => 2,
                AgentKind::OpenCode => 3,
            };
            let env = accounts::env_for(model.kind, self.account_choice[slot].as_deref());
            cx.spawn(async move |weak, cx| {
                let started = std::time::Instant::now();
                let res = cx
                    .background_executor()
                    .spawn(async move {
                        let mut spec = AgentLaunchSpec {
                            permission_profile: PermissionProfile::SafeReadOnly,
                            browser: false,
                            pc_control: false,
                            lean_mcp: true,
                            env,
                            skills_expanded: true,
                            ..AgentLaunchSpec::new(model.kind, prompt_run, dir_run)
                        };
                        (spec.model, spec.effort) = resolve_active_model(&model, Some("medium"));
                        orchestrator_runtime::agent_runner::run_delegated_subagent(spec, 90)
                    })
                    .await;
                let elapsed = started.elapsed().as_millis() as u64;
                let _ = weak.update(cx, |this, cx| {
                    if let Some(ref mut st) = this.blind_compare {
                        let side = if is_a { &mut st.side_a } else { &mut st.side_b };
                        side.loading = false;
                        side.elapsed_ms = Some(elapsed);
                        match res {
                            Ok(del) => {
                                let txt = del.output.trim().to_string();
                                if txt.is_empty() {
                                    side.error = Some(crate::i18n::t("Empty response.", "Respuesta vacía.").into());
                                } else {
                                    side.answer = Some(txt);
                                }
                            }
                            Err(e) => {
                                side.error = Some(e.to_string());
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(in crate::app) fn vote_blind_compare(&mut self, winner: &str, cx: &mut Context<Self>) {
        let Some(ref mut st) = self.blind_compare else {
            return;
        };
        if st.verdict.is_some() {
            return;
        }
        st.verdict = Some(winner.to_string());
        let now_ts = chrono::Utc::now().timestamp();
        let key_a = format!("{} · {}", kind_short(st.side_a.kind), st.side_a.model_label);
        let key_b = format!("{} · {}", kind_short(st.side_b.kind), st.side_b.model_label);
        let events = match winner {
            "A" => vec![
                orchestrator_runtime::telemetry::TelemetryEvent::DiffFeedback {
                    ts_utc: now_ts,
                    model_key: key_a,
                    accepted: true,
                    hunks: 1,
                },
                orchestrator_runtime::telemetry::TelemetryEvent::DiffFeedback {
                    ts_utc: now_ts,
                    model_key: key_b,
                    accepted: false,
                    hunks: 1,
                },
            ],
            "B" => vec![
                orchestrator_runtime::telemetry::TelemetryEvent::DiffFeedback {
                    ts_utc: now_ts,
                    model_key: key_a,
                    accepted: false,
                    hunks: 1,
                },
                orchestrator_runtime::telemetry::TelemetryEvent::DiffFeedback {
                    ts_utc: now_ts,
                    model_key: key_b,
                    accepted: true,
                    hunks: 1,
                },
            ],
            _ => Vec::new(),
        };
        for ev in events {
            self.telemetry_events.push(ev.clone());
            std::thread::spawn(move || orchestrator_runtime::telemetry::append_event(&ev));
        }
        cx.notify();
    }

    pub(in crate::app) fn synthesize_blind_compare(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(st) = self.blind_compare.clone() else {
            return;
        };
        let ans_a = st.side_a.answer.unwrap_or_else(|| crate::i18n::t("(no response)", "(sin respuesta)").into());
        let ans_b = st.side_b.answer.unwrap_or_else(|| crate::i18n::t("(no response)", "(sin respuesta)").into());
        let synth_prompt = if crate::i18n::current() == crate::i18n::UiLanguage::En {
            format!(
                "[A/B Comparison Synthesis]\n\
                 Combine the best of Response A and Response B into one clear, accurate, non-redundant solution.\n\n\
                 Original question:\n{}\n\n\
                 --- Response A ---\n{}\n\n\
                 --- Response B ---\n{}",
                clip_chars(&st.prompt, 1200),
                clip_chars(&ans_a, 3200),
                clip_chars(&ans_b, 3200),
            )
        } else {
            format!(
                "[Síntesis de Comparativa A/B]\n\
                 Combina lo mejor de la Respuesta A y la Respuesta B en una sola solución clara, precisa y sin redundancias.\n\n\
                 Pregunta original:\n{}\n\n\
                 --- Respuesta A ---\n{}\n\n\
                 --- Respuesta B ---\n{}",
                clip_chars(&st.prompt, 1200),
                clip_chars(&ans_a, 3200),
                clip_chars(&ans_b, 3200),
            )
        };
        self.active_modal = None;
        self.quick_send(&synth_prompt, window, cx);
    }

    pub(in crate::app) fn render_blind_compare_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().is_dark();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let float_pal = floating_palette(is_dark);
        let surface = modal_surface_bg(is_dark);
        let pal = crate::theme::current_palette();
        let err_col = gpui::rgb_to_hsla(pal.err);
        let ok_col = gpui::rgb_to_hsla(pal.ok);
        let warn_col = gpui::rgb_to_hsla(pal.warn);
        let warn_bg = gpui::Hsla {
            alpha: if pal.high_contrast { 0.22 } else if is_dark { 0.14 } else { 0.10 },
            ..warn_col
        };
        let warn_border = gpui::Hsla {
            alpha: if pal.high_contrast { 0.85 } else { 0.42 },
            ..warn_col
        };
        let coordinating = self.coordinating();

        let st_opt = self.blind_compare.clone();

        v_flex()
            .w_full()
            .gap_3()
            .when(!coordinating, |col| {
                col.child(
                    h_flex()
                        .id("blind-cmp-coordinator-banner")
                        .w_full()
                        .px_3()
                        .py_2()
                        .gap_2p5()
                        .items_center()
                        .justify_between()
                        .rounded(crate::theme::radius::control())
                        .bg(warn_bg)
                        .border_1()
                        .border_color(warn_border)
                        .child(
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .items_center()
                                .gap_2()
                                .child(
                                    Icon::new(LucideIconName::Zap)
                                        .size(crate::readability::ui_px(14.))
                                        .text_color(warn_col),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(fg)
                                        .whitespace_normal()
                                        .child(crate::i18n::t(
                                            "Coordinator is off. Enable it to run 2 models in parallel for Blind A/B comparison.",
                                            "El Coordinador está desactivado. Actívalo para ejecutar 2 modelos en paralelo en la Comparativa A/B ciega.",
                                        )),
                                ),
                        )
                        .child(
                            Button::new("blind-cmp-enable-coordinator")
                                .small()
                                .primary()
                                .label(crate::i18n::t("Enable Coordinator", "Activar Coordinador"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.set_composer_mode(None, false, true, this.current_effort());
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(Input::new(&self.blind_compare_prompt)))
                    .child(
                        Button::new("blind-cmp-run")
                            .small()
                            .primary()
                            .disabled(!coordinating)
                            .label(crate::i18n::t("Compare A/B", "Comparar A/B"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let p = this.blind_compare_prompt.read(cx).value().to_string();
                                this.start_blind_compare(&p, cx);
                            })),
                    ),
            )
            .when(st_opt.is_none(), |col| {
                col.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(crate::i18n::t(
                            "Sends the same prompt to 2 connected models in parallel without revealing identities. Your vote calibrates Cockpit's Auto Router.",
                            "Envía el mismo prompt a 2 modelos conectados en paralelo sin revelar identidades. Tu voto calibra el Auto Router de Cockpit.",
                        )),
                )
            })
            .when_some(st_opt, |col, st| {
                let revealed = st.verdict.is_some();
                let both_done = !st.side_a.loading && !st.side_b.loading;
                let render_side = |is_a: bool, tag: &'static str, side: &BlindSide| {
                    let title = if revealed {
                        format!(
                            "{tag} · {} ({} · {})",
                            side.model_label,
                            kind_short(side.kind),
                            side.model_id
                        )
                    } else {
                        format!("{tag} · {}", crate::i18n::t("Hidden model", "Modelo oculto"))
                    };
                    let latency = side
                        .elapsed_ms
                        .map(|ms| format!("{:.1}s", ms as f64 / 1000.0))
                        .unwrap_or_else(|| {
                            if side.loading {
                                crate::i18n::t("running…", "ejecutando…").into()
                            } else {
                                "—".into()
                            }
                        });
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .p_3()
                        .gap_2()
                        .rounded(crate::theme::radius::surface()).when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                        .bg(surface)
                        .border_1()
                        .border_color(float_pal.hairline)
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(fg)
                                        .child(title),
                                )
                                .child(menu_pill_badge(latency, false, false, is_dark, fg, muted)),
                        )
                        .child(
                            div()
                                .id(if is_a { "blind-ans-a" } else { "blind-ans-b" })
                                .w_full()
                                .max_h(crate::readability::ui_px(340.))
                                .overflow_y_scroll()
                                .text_xs()
                                .text_color(if side.error.is_some() { err_col } else { fg })
                                .whitespace_normal()
                                .child(if side.loading {
                                    crate::i18n::t(
                                        "Generating response in parallel…",
                                        "Generando respuesta en paralelo…",
                                    )
                                    .to_string()
                                } else if let Some(ref e) = side.error {
                                    format!("Error: {e}")
                                } else {
                                    side.answer.clone().unwrap_or_default()
                                }),
                        )
                };

                col.child(
                    h_flex()
                        .w_full()
                        .gap_3()
                        .items_stretch()
                        .child(render_side(true, crate::i18n::t("Option A", "Opción A"), &st.side_a))
                        .child(render_side(false, crate::i18n::t("Option B", "Opción B"), &st.side_b)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .child(
                            h_flex()
                                .gap_1p5()
                                .when(!revealed && both_done, |row| {
                                    row.child(
                                        Button::new("blind-vote-a")
                                            .small()
                                            .primary()
                                            .label(crate::i18n::t("A wins", "Gana A"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.vote_blind_compare("A", cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("blind-vote-tie")
                                            .small()
                                            .outline()
                                            .label(crate::i18n::t("Tie", "Empate"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.vote_blind_compare("tie", cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("blind-vote-b")
                                            .small()
                                            .primary()
                                            .label(crate::i18n::t("B wins", "Gana B"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.vote_blind_compare("B", cx);
                                            })),
                                    )
                                })
                                .when_some(st.verdict.clone(), |row, v| {
                                    row.child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(ok_col)
                                            .child(if crate::i18n::current() == crate::i18n::UiLanguage::En {
                                                format!(
                                                    "✓ Vote recorded ({v}) — identities revealed and calibration sent to router."
                                                )
                                            } else {
                                                format!(
                                                    "✓ Voto registrado ({v}) — identidades reveladas y calibración enviada al router."
                                                )
                                            }),
                                    )
                                }),
                        )
                        .when(both_done, |row| {
                            row.child(
                                Button::new("blind-synth-btn")
                                    .small()
                                    .secondary()
                                    .label(crate::i18n::t("Synthesize both in chat", "Sintetizar ambas en el chat"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.synthesize_blind_compare(window, cx);
                                    })),
                            )
                        }),
                )
            })
    }
}
