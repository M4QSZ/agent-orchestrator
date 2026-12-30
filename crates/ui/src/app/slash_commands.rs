//! Intérprete de comandos `/slash` y fusión de hilos restaurados en la interfaz.
// cockpit-size: Central slash command dispatcher handles all chat commands against unified AgentCockpitApp state transitions.

use super::*;

pub(super) const REVIEW: &str = "Revisa el diff Git actual. Busca fallos y riesgos, indica archivos y pruebas pendientes. No modifiques archivos.";

pub(super) const PLAN: &str = "Analiza y propone un plan concreto sin modificar archivos.";

impl AgentCockpitApp {
    pub(in crate::app) fn execute_slash(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((command, args)) = orchestrator_runtime::slash::parse(text) else { return false; };
        self.autocomplete_usage.record_slash(command);
        self.autocomplete_usage.save_async();
        self.prompt_input.update(cx, |input, cx| input.set_value("", window, cx));
        self.clear_composer_ephemeral_overlays();
        match command {
            "help" => self.command_result(orchestrator_runtime::slash::help(), cx),
            "clear" => {
                if self.active_thread_ref().is_some_and(|t| t.is_assistant_bot) {
                    self.clear_personal_bot_chat(window, cx);
                } else {
                    self.new_chat(window, cx);
                }
            }
            "diff" => self.open_changes_diff(cx),
            "radar" => {
                let dir = self
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| self.working_dir.clone());
                let msg = match orchestrator_runtime::diff_radar::analyze_repo_diff(&dir) {
                    Ok(hunks) if hunks.is_empty() => "Diff Risk Heatmap: sin cambios sin commitear en git diff.".into(),
                    Ok(hunks) => {
                        let lines: Vec<String> = hunks
                            .iter()
                            .take(12)
                            .map(|h| {
                                let why = if h.reasons.is_empty() { "normal".into() } else { h.reasons.join(", ") };
                                format!("[{} {}] {} {} (+{}/-{}) — {}", h.level.to_uppercase(), h.score, h.file, h.header, h.added_lines, h.removed_lines, why)
                            })
                            .collect();
                        format!("Diff Risk Heatmap (top {} de {} hunks):\n{}", lines.len(), hunks.len(), lines.join("\n"))
                    }
                    Err(e) => e,
                };
                self.command_result(msg, cx);
            }
            "fork" => {
                let Some(src_ix) = self
                    .active_thread
                    .and_then(|id| self.threads.iter().position(|t| t.id == id))
                else {
                    self.command_result("Abre un chat primero para ramificar con /fork [N].".into(), cx);
                    return true;
                };
                let keep = args
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .map(|n| n.min(self.threads[src_ix].turns.len()))
                    .unwrap_or(self.threads[src_ix].turns.len());
                let source = &self.threads[src_ix];
                let turns = source.turns[..keep]
                    .iter()
                    .map(|t| {
                        let mut turn = t.clone_for_fork(cx);
                        turn.id = self.next_turn_uid;
                        self.next_turn_uid += 1;
                        turn
                    })
                    .collect();
                let forked = source.fork_with_turns(format!("{} [fork@{}]", source.title, keep), turns);
                let new_id = forked.id;
                self.threads.insert(0, forked);
                self.active_thread = Some(new_id);
                self.command_result(
                    format!("Chat ramificado ({keep} turno(s) conservados). Puedes cambiar de modelo o probar otra hipótesis sin tocar el hilo original."),
                    cx,
                );
            }
            "offload" => {
                let dir = self
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| self.working_dir.clone());
                let dir_str = dir.display().to_string();
                let msg = if args.trim().is_empty() {
                    let dec = orchestrator_runtime::offload::evaluate_offload("", false);
                    let scc = orchestrator_runtime::offload::detect_sccache_path()
                        .unwrap_or_else(|| "no instalado".into());
                    let gm = if orchestrator_runtime::offload::is_game_mode() { "ON" } else { "OFF" };
                    format!("Estado /offload (Modo Juego: {gm}):\n{dec:?}\nsccache: {scc}\nUsa `/offload <tarea>` o `/juego` para derivar a tu PC remota.")
                } else if !self.coordinating() {
                    crate::i18n::t("Enable Coordinator to offload tasks.", "Activa Coordinador para delegar tareas.").into()
                } else {
                    orchestrator_runtime::offload::dispatch_to_peer(args.trim(), None, Some(&dir_str))
                        .unwrap_or_else(|e| e)
                };
                self.command_result(msg, cx);
            }
            "juego" => {
                let next = match args.trim().to_ascii_lowercase().as_str() {
                    "on" | "si" | "sí" | "1" | "activar" => true,
                    "off" | "no" | "0" | "desactivar" => false,
                    _ => !self.game_mode,
                };
                if next && self.peers.peers.is_empty() {
                    self.open_equipos(remote_view::EquiposTab::Add, cx);
                    self.command_result(
                        "Empareja primero tu laptop en Equipos › Añadir PC (detección Wi-Fi automática, 0 apps externas).".into(),
                        cx,
                    );
                } else {
                    self.game_mode = next;
                    let _ = orchestrator_runtime::offload::set_game_mode(next);
                    let peer_name = self
                        .peers
                        .peers
                        .iter()
                        .find(|p| p.trusted)
                        .or_else(|| self.peers.peers.first())
                        .map(|p| p.label.clone())
                        .unwrap_or_else(|| "equipo remoto".into());
                    self.command_result(
                        if next {
                            format!("Modo Juego ACTIVADO: todo envío y offload pesado irá a {peer_name} para dejar esta PC libre.")
                        } else {
                            "Modo Juego desactivado: los prompts vuelven a ejecutarse en esta PC.".into()
                        },
                        cx,
                    );
                }
            }
            "sound" => {
                let raw = args.trim().to_ascii_lowercase();
                let mut parts = raw.split_whitespace();
                let head = parts.next().unwrap_or("");
                let tail = parts.next().unwrap_or("");
                if raw.is_empty() {
                    let st = if self.sound_enabled { "ON" } else { "OFF" };
                    let nav = if self.sound_nav_ui { "ON" } else { "OFF" };
                    let pets = if self.sound_pet_sfx { "ON" } else { "OFF" };
                    let vol = orchestrator_runtime::ui_sounds::clamp_volume_pct(self.sound_volume_pct);
                    self.command_result(
                        format!(
                            "Sonidos: {st} · estilo: {} · vol: {vol}% · nav: {nav} · mascotas: {pets}\nUso: /sound [on|off|subtle|tactile|synth|nav on|off|pets on|off|test [ui|pet]|20..100]",
                            self.sound_pack.id()
                        ),
                        cx,
                    );
                } else if matches!(head, "nav" | "ui" | "navegacion" | "navegación") {
                    let next = match tail {
                        "on" | "si" | "sí" | "1" => Some(true),
                        "off" | "no" | "0" => Some(false),
                        "" => Some(!self.sound_nav_ui),
                        _ => None,
                    };
                    if let Some(enabled) = next {
                        self.sound_nav_ui = enabled;
                        self.sync_ui_sound_config();
                        if enabled {
                            orchestrator_runtime::ui_sounds::preview(
                                self.sound_pack,
                                orchestrator_runtime::ui_sounds::SoundCue::FolderExpand,
                            );
                        }
                        self.save_workspace_snapshot();
                        self.command_result(
                            format!("Sonidos de navegación: {}.", if enabled { "ON" } else { "OFF" }),
                            cx,
                        );
                    } else {
                        self.command_result("Uso: /sound nav [on|off]".into(), cx);
                    }
                } else if matches!(head, "pets" | "pet" | "mascotas" | "mascota") {
                    let next = match tail {
                        "on" | "si" | "sí" | "1" => Some(true),
                        "off" | "no" | "0" => Some(false),
                        "" => Some(!self.sound_pet_sfx),
                        _ => None,
                    };
                    if let Some(enabled) = next {
                        self.sound_pet_sfx = enabled;
                        self.sync_ui_sound_config();
                        if enabled {
                            orchestrator_runtime::ui_sounds::preview(
                                self.sound_pack,
                                orchestrator_runtime::ui_sounds::SoundCue::PetPurr,
                            );
                        }
                        self.save_workspace_snapshot();
                        self.command_result(
                            format!("Sonidos de mascotas: {}.", if enabled { "ON" } else { "OFF" }),
                            cx,
                        );
                    } else {
                        self.command_result("Uso: /sound pets [on|off]".into(), cx);
                    }
                } else if matches!(raw.as_str(), "on" | "si" | "sí" | "1" | "activar") {
                    self.sound_enabled = true;
                    self.sync_ui_sound_config();
                    orchestrator_runtime::ui_sounds::preview(
                        self.sound_pack,
                        orchestrator_runtime::ui_sounds::SoundCue::TurnComplete,
                    );
                    self.save_workspace_snapshot();
                    self.command_result("Sonidos de Cockpit activados.".into(), cx);
                } else if matches!(raw.as_str(), "off" | "no" | "0" | "desactivar" | "mute") {
                    self.sound_enabled = false;
                    self.sync_ui_sound_config();
                    self.save_workspace_snapshot();
                    self.command_result("Sonidos de Cockpit silenciados.".into(), cx);
                } else if head == "test" || head == "probar" {
                    let cue = match tail {
                        "ui" | "nav" | "carpeta" => orchestrator_runtime::ui_sounds::SoundCue::FolderExpand,
                        "pet" | "pets" | "mascota" | "mascotas" => {
                            orchestrator_runtime::ui_sounds::SoundCue::PetPurr
                        }
                        _ => orchestrator_runtime::ui_sounds::SoundCue::TurnComplete,
                    };
                    orchestrator_runtime::ui_sounds::preview(self.sound_pack, cue);
                    self.command_result(format!("Vista previa ({}): {cue:?}.", self.sound_pack.id()), cx);
                } else if let Some(pack) = orchestrator_runtime::ui_sounds::SoundPack::parse(&raw) {
                    self.sound_pack = pack;
                    self.sync_ui_sound_config();
                    orchestrator_runtime::ui_sounds::preview(
                        pack,
                        orchestrator_runtime::ui_sounds::SoundCue::TurnComplete,
                    );
                    self.save_workspace_snapshot();
                    self.command_result(format!("Estilo de sonido cambiado a '{}'.", pack.id()), cx);
                } else if let Ok(pct) = raw.trim_end_matches('%').parse::<u8>() {
                    let clamped = orchestrator_runtime::ui_sounds::clamp_volume_pct(pct);
                    self.sound_volume_pct = clamped;
                    self.sync_ui_sound_config();
                    orchestrator_runtime::ui_sounds::preview(
                        self.sound_pack,
                        orchestrator_runtime::ui_sounds::SoundCue::MessageSent,
                    );
                    self.save_workspace_snapshot();
                    self.command_result(format!("Volumen de sonidos ajustado a {clamped}%."), cx);
                } else {
                    self.command_result(
                        "Uso: /sound [on|off|subtle|tactile|synth|nav on|off|pets on|off|test [ui|pet]|20..100]".into(),
                        cx,
                    );
                }
            }
            "quotas" | "cuotas" => {
                self.modal_standalone = true;
                self.active_modal = Some(ActiveModal::Quotas);
                self.refresh_all_accounts_telemetry(cx);
            }
            "status" | "usage" => {
                self.modal_standalone = false;
                self.active_modal = Some(ActiveModal::Usage);
                self.refresh_all_accounts_telemetry(cx);
            }
            "dive-in" | "divein" | "dive" | "computer" | "cursor" => {
                self.modal_standalone = false;
                self.open_computer_control_modal(window, cx);
            }
            "model" => {
                if args.is_empty() { self.active_modal = Some(ActiveModal::Models); }
                else if let Some(ix) = self.available_models().iter().position(|m| m.id.eq_ignore_ascii_case(args) || m.label.eq_ignore_ascii_case(args)) {
                    self.set_model_selection(Some(ix), false, None);
                    self.command_result(format!("Modelo seleccionado: {}", self.current_model().label), cx);
                } else { self.command_result(format!("Modelo no encontrado: {args}. Usa /model para ver el catálogo."), cx); }
            }
            "effort" => {
                let effort = match args { "low" => Some("low"), "medium" => Some("medium"), "high" => Some("high"), "xhigh" => Some("xhigh"), "max" => Some("max"), "ultra" => Some("ultra"), "auto" | "" => None,
                    _ => { self.command_result("Usa /effort low|medium|high|xhigh|max|ultra|auto".into(), cx); return true; } };
                self.set_model_selection(None, self.automatic_model(), effort);
                self.command_result(format!("Esfuerzo: {}", effort.unwrap_or("automático")), cx);
            }
            "citar" => {
                self.add_code_quote(args, cx);
            }
            "undo" => {
                if args.eq_ignore_ascii_case("editar") {
                    self.rollback_and_edit_last_turn(window, cx);
                    return true;
                }
                let Some(thread) = self.active_thread_ref() else { self.command_result("Abre primero un chat con checkpoints.".into(), cx); return true; };
                let dir = thread.working_dir.clone(); let id = thread.id.to_string();
                if self.threads.iter().any(|t| t.working_dir == dir && t.is_running()) {
                    self.command_result("Espera a que terminen los turnos de este proyecto antes de restaurar.".into(), cx); return true;
                }
                let confirmed = args == "confirmar";
                let undo_model_key = thread
                    .turns
                    .iter()
                    .rev()
                    .find(|t| !t.is_user)
                    .map(|t| format!("{} · {}", kind_short(t.kind), t.model_label))
                    .unwrap_or_else(|| format!("{} · {}", kind_short(thread.last_kind), thread.last_model_label));
                let undo_hunks: u32 = thread
                    .turns
                    .iter()
                    .rev()
                    .find(|t| !t.is_user)
                    .map(|t| t.modified_files.len() as u32)
                    .unwrap_or(1)
                    .max(1);
                let undo_project = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let undo_preview = thread
                    .turns
                    .iter()
                    .rev()
                    .find(|t| t.is_user)
                    .map(|t| clip_chars(&t.user_text, 160))
                    .unwrap_or_else(|| clip_chars(&thread.title, 160));
                self.command_result("Comprobando checkpoint y cambios posteriores…".into(), cx);
                cx.spawn(async move |weak, cx| {
                    let result = cx.background_executor().spawn(async move { orchestrator_runtime::checkpoints::undo(&id, confirmed) }).await;
                    let _ = weak.update(cx, |this, cx| {
                        if result.is_ok() {
                            let now_ts = chrono::Utc::now().timestamp();
                            let df = orchestrator_runtime::telemetry::TelemetryEvent::DiffFeedback {
                                ts_utc: now_ts,
                                model_key: undo_model_key.clone(),
                                accepted: false,
                                hunks: undo_hunks,
                            };
                            let ev = orchestrator_runtime::telemetry::EvalCase {
                                ts_utc: now_ts,
                                project: undo_project,
                                model_key: undo_model_key,
                                category: "UserUndo".into(),
                                prompt_preview: undo_preview,
                                error_summary: "Usuario ejecutó /undo sobre el último checkpoint".into(),
                            };
                            this.telemetry_events.push(df.clone());
                            this.eval_cases.push(ev.clone());
                            std::thread::spawn(move || {
                                orchestrator_runtime::telemetry::append_event(&df);
                                orchestrator_runtime::telemetry::append_eval_case(&ev);
                            });
                        }
                        this.command_result(result.unwrap_or_else(|e| e), cx);
                    });
                }).detach();
            }
            "compact" => match args {
                "" => self.request_compaction(cx),
                "nuevo" => self.compact_to_new_chat(cx),
                "ia" => self.compact_with_model(cx),
                _ => self.command_result("Usa /compact, /compact nuevo o /compact ia.".into(), cx),
            },
            "resume" => self.recover_interrupted(cx),
            "goal" => {
                use orchestrator_runtime::long_run::{self, GoalCommand, LongRunState};
                let (tid_opt, dir) = self
                    .active_thread_ref()
                    .map(|t| (Some(t.id), t.working_dir.clone()))
                    .unwrap_or_else(|| (None, self.working_dir.clone()));
                match long_run::parse_goal_args(args) {
                    GoalCommand::Stop => {
                        if let Some(tid) = tid_opt {
                            let stopped = long_run::stop_run(&dir, &tid.to_string());
                            if let Some(th) = self.threads.iter_mut().find(|t| t.id == tid) {
                                th.auto_resume_at = None;
                                th.auto_resume_prompt = None;
                            }
                            let msg = if let Some(st) = stopped {
                                format!("Trabajo largo detenido en iteración {}/{}: {}", st.iteration, st.max_iterations, clip_chars(&st.goal, 90))
                            } else {
                                "No había un trabajo largo activo en este chat.".into()
                            };
                            self.command_result(msg, cx);
                        } else {
                            self.command_result("No hay un chat activo con trabajo largo.".into(), cx);
                        }
                    }
                    GoalCommand::Status => {
                        let msg = tid_opt
                            .and_then(|tid| long_run::load_run(&dir, &tid.to_string()))
                            .map(|st| {
                                let stage_lbl = match st.stage {
                                    long_run::LongRunStage::Planning => "Planificando",
                                    long_run::LongRunStage::AwaitingAnswers => "Esperando respuestas",
                                    long_run::LongRunStage::Executing => "Ejecutando",
                                    long_run::LongRunStage::Completed => "Completado",
                                };
                                let plan_detail = st
                                    .plan
                                    .as_ref()
                                    .filter(|p| !p.is_empty())
                                    .map(|p| {
                                        let (pd, pt) = p.parts_counts();
                                        let (sd, st_cnt) = p.steps_counts();
                                        format!(
                                            "\nPlan Maestro ({pd}/{pt} partes · {sd}/{st_cnt} pasos):\n{}\nArchivo: {}",
                                            p.render_compact_map(),
                                            long_run::plan_markdown_path(&dir, &st.thread_id).display()
                                        )
                                    })
                                    .unwrap_or_default();
                                format!(
                                    "Trabajo largo ({} · {stage_lbl}): iteración {}/{}\nObjetivo: {}\nVerificación: {}{plan_detail}",
                                    if st.active { "ACTIVO" } else { "DETENIDO" },
                                    st.iteration,
                                    st.max_iterations,
                                    st.goal,
                                    st.verify_cmd.as_deref().unwrap_or("ninguna")
                                )
                            })
                            .unwrap_or_else(|| {
                                "Sin trabajo largo activo. Usa `/goal [--no-ask] [--max N] [--verify \"cmd\"] <objetivo>` para arrancar o `/goal stop` para parar.".into()
                            });
                        self.command_result(msg, cx);
                    }
                    GoalCommand::Start {
                        goal,
                        verify_cmd,
                        max_iterations,
                        ask_clarifications,
                    } => {
                        let target_tid = if let Some(existing) = tid_opt {
                            existing
                        } else {
                            let new_id = ThreadId::new();
                            let model = self.current_model();
                            let mut th = ChatThread::blank(
                                new_id,
                                make_chat_title(&goal),
                                dir.clone(),
                                model.kind,
                                model.label.clone(),
                            );
                            th.model_selection = Some(SavedModelSelection {
                                kind: model.kind,
                                id: model.id.clone(),
                                label: model.label.clone(),
                                automatic: self.auto_mode && self.coordinator_mode,
                                coordinator: self.coordinator_mode,
                                effort: self.effort_choice.map(str::to_owned),
                                speed_tier: self.current_speed_tier().map(str::to_owned),
                            });
                            self.threads.insert(0, th);
                            self.active_thread = Some(new_id);
                            new_id
                        };
                        let state = LongRunState {
                            thread_id: target_tid.to_string(),
                            goal: goal.clone(),
                            verify_cmd,
                            active: true,
                            iteration: 1,
                            max_iterations,
                            consecutive_failures: 0,
                            last_error: None,
                            updated_at_utc: chrono::Utc::now().timestamp(),
                            stage: long_run::LongRunStage::Planning,
                            plan: None,
                            ask_clarifications,
                        };
                        let _ = long_run::save_run(&dir, &state);
                        std::thread::spawn(move || {
                            orchestrator_runtime::telemetry::record_long_run(
                                "start",
                                1,
                                max_iterations,
                                true,
                                "user_goal",
                            );
                        });
                        let initial_prompt = long_run::build_planning_prompt(&state);
                        let model = self.current_model();
                        let kind = model.kind;
                        self.dispatch_turn_in_thread(
                            Some(target_tid),
                            initial_prompt,
                            model,
                            kind,
                            kind_slot(kind),
                            Vec::new(),
                            self.current_effort(),
                            Some("Trabajo largo · planificando".into()),
                            cx,
                        );
                    }
                }
            }
            "recover" => self.recover_lost_chats(args, cx),
            "remote" => self.manage_remote(args, cx),
            "diagnostico" => self.open_bug_detector(cx),
            "cli" => self.show_cli(args.trim(), window, cx),
            "terminal" => self.open_terminal_panel(cx),
            "preview" | "browser" | "navegador" | "web" => {
                if args.trim().is_empty() {
                    self.open_preview_panel(cx);
                } else {
                    self.open_url_in_native_browser(args.trim().to_owned(), window, cx);
                }
            }
            "trust" => {
                let dir = self
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| self.working_dir.clone());
                let sub = args.trim().to_ascii_lowercase();
                let backend = orchestrator_runtime::hooks::sandbox_backend_name();
                let msg = match sub.as_str() {
                    "" | "on" | "yes" | "si" | "sí" | "approve" => {
                        match orchestrator_runtime::hooks::trust_workspace(&dir) {
                            Ok(_) => format!(
                                "Workspace aprobado para `.cockpit/hooks.json`: `{}` (sandbox activo: `{backend}`).",
                                dir.display()
                            ),
                            Err(e) => format!("No se pudo guardar confianza: {e}"),
                        }
                    }
                    "off" | "revoke" | "no" => {
                        match orchestrator_runtime::hooks::untrust_workspace(&dir) {
                            Ok(true) => format!("Confianza revocada para `{}`.", dir.display()),
                            Ok(false) => format!("`{}` no estaba en la lista de confianza.", dir.display()),
                            Err(e) => format!("Error revocando confianza: {e}"),
                        }
                    }
                    "list" => {
                        let items = orchestrator_runtime::hooks::list_trusted_workspaces();
                        if items.is_empty() {
                            format!("Ningún workspace aprobado todavía (sandbox: `{backend}`).")
                        } else {
                            let lines = items
                                .into_iter()
                                .map(|e| format!("- {}", e.path))
                                .collect::<Vec<_>>()
                                .join("\n");
                            format!("Workspaces confiables ({backend}):\n{lines}")
                        }
                    }
                    _ => {
                        let st = orchestrator_runtime::hooks::check_workspace_trust(&dir);
                        format!(
                            "Workspace Trust para `{}`: `{st:?}` · Sandbox OS: `{backend}`.\nUsa `/trust` para aprobar o `/trust off` para revocar.",
                            dir.display()
                        )
                    }
                };
                self.command_result(msg, cx);
            }
            "learn" => self.save_learned_rule(args, cx),
            "pin" => self.handle_pin_command(args, cx),
            "unpin" => self.handle_unpin_command(args, cx),
            "skill" => {
                let mut parts = args.split_whitespace();
                let sub = parts.next().unwrap_or("").to_ascii_lowercase();
                let target = parts.collect::<Vec<_>>().join(" ").trim().trim_start_matches('/').to_string();
                match sub.as_str() {
                    "" | "list" | "listar" => {
                        self.skills = skills::discover_skills(&self.current_project());
                        self.active_modal = Some(ActiveModal::Skills);
                        cx.notify();
                    }
                    "pin" | "fijar" => {
                        if target.is_empty() {
                            self.command_result("Usa `/skill pin <nombre>` (ej. `/skill pin catch-up`).".into(), cx);
                        } else if self.toggle_pin_skill_in_active_thread(&target, true, cx) {
                            self.command_result(format!("📌 Skill `/{target}` fijada en este chat."), cx);
                        } else {
                            self.command_result("Abre o inicia un chat primero para fijar una skill.".into(), cx);
                        }
                    }
                    "unpin" | "desfijar" | "quitar" => {
                        if target.eq_ignore_ascii_case("all") || target.eq_ignore_ascii_case("todas") {
                            if let Some(tid) = self.active_thread
                                && let Some(th) = self.threads.iter_mut().find(|t| t.id == tid)
                            {
                                th.pinned_skills.clear();
                                self.save_workspace_snapshot();
                                cx.notify();
                                self.command_result("Todas las skills fijadas fueron quitadas de este chat.".into(), cx);
                            }
                        } else if target.is_empty() {
                            self.command_result("Usa `/skill unpin <nombre|all>`.".into(), cx);
                        } else {
                            self.toggle_pin_skill_in_active_thread(&target, false, cx);
                            self.command_result(format!("Skill `/{target}` desfijada de este chat."), cx);
                        }
                    }
                    "mute" | "silenciar" => {
                        if target.is_empty() {
                            self.command_result("Usa `/skill mute <nombre>` para silenciar auto-activación en este chat.".into(), cx);
                        } else if self.set_skill_muted_in_active_thread(&target, true, cx) {
                            self.command_result(format!("🔇 Auto-activación de `/{target}` silenciada en este chat."), cx);
                        } else {
                            self.command_result("Abre o inicia un chat primero.".into(), cx);
                        }
                    }
                    "unmute" | "activar" => {
                        if target.is_empty() {
                            self.command_result("Usa `/skill unmute <nombre>`.".into(), cx);
                        } else {
                            self.set_skill_muted_in_active_thread(&target, false, cx);
                            self.command_result(format!("✨ Auto-activación de `/{target}` reactivada en este chat."), cx);
                        }
                    }
                    other => {
                        if self.toggle_pin_skill_in_active_thread(other, true, cx) {
                            self.command_result(format!("📌 Skill `/{other}` fijada en este chat."), cx);
                        } else {
                            self.active_modal = Some(ActiveModal::Skills);
                            cx.notify();
                        }
                    }
                }
            }
            "spec" => {
                let dir = self
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| self.working_dir.clone());
                match orchestrator_runtime::skills_sync::scaffold_spec(&dir, args) {
                    Ok(spec_dir) => {
                        self.command_result(
                            format!(
                                "Spec-Driven creado en `{}` (`requirements.md`, `design.md`, `tasks.md`). Edítalo o pídele a la IA que lo complete antes de tocar código.",
                                spec_dir.display()
                            ),
                            cx,
                        );
                    }
                    Err(e) => self.command_result(format!("Usa /spec <nombre-feature> ({e})"), cx),
                }
            }
            "sync-skills" => {
                let dir = self
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| self.working_dir.clone());
                let sync_dir = orchestrator_runtime::skills_sync::default_sync_dir();
                let mut parts = args.split_whitespace();
                let sub = parts.next().unwrap_or("status");
                let msg = match sub {
                    "init" => orchestrator_runtime::skills_sync::init_sync_repo(&sync_dir, parts.next())
                        .unwrap_or_else(|e| e),
                    "push" => orchestrator_runtime::skills_sync::push_sync(&dir, &sync_dir)
                        .unwrap_or_else(|e| e),
                    "pull" => orchestrator_runtime::skills_sync::pull_sync(&dir, &sync_dir)
                        .unwrap_or_else(|e| e),
                    _ => orchestrator_runtime::skills_sync::sync_status(&sync_dir),
                };
                self.command_result(msg, cx);
            }
            "gemini" => self.ask_gemini(args, cx),
            "run" => {
                use orchestrator_runtime::resource_guard;
                let owner = self.active_thread.map(|id| id.to_string());
                if args.is_empty() {
                    self.show_command_queue(cx);
                } else if let Some(id) = args.strip_prefix("cancelar ").or_else(|| args.strip_prefix("cancel ")) {
                    self.command_result(resource_guard::cancel_for_thread(id.trim(), owner.as_deref()).map(|_| crate::i18n::t("Cancellation requested", "Cancelación solicitada").into()).unwrap_or_else(|e| e), cx);
                } else {
                    self.command_result(resource_guard::submit_for_thread(args, &self.current_project(), 600, owner.as_deref())
                        .map(|job| format!("{} · {}\n{}", crate::i18n::t("Queued", "En espera"), job.id,
                            crate::i18n::t("Use /run to see the result.", "Usa /run para consultar el resultado."))).unwrap_or_else(|e| e), cx);
                }
            }
            "verify-play" => {
                let prompt = orchestrator_runtime::slash::build_verify_play_prompt(args);
                self.quick_send(&prompt, window, cx);
            }
            "make-tool" => {
                let prompt = orchestrator_runtime::slash::build_make_tool_prompt(args);
                self.quick_send(&prompt, window, cx);
            }
            "canva" => {
                if let Some(preset) = orchestrator_runtime::presets::resolve_preset(
                    "canva-studio",
                    Some(&self.working_dir),
                ) {
                    self.active_preset_id = Some(preset.id);
                    self.active_preset_instructions = (!preset.system_instructions.trim().is_empty())
                        .then_some(preset.system_instructions);
                }
                let prompt = orchestrator_runtime::slash::build_canva_template_prompt(args);
                self.quick_send(&prompt, window, cx);
            }
            "whatsapp" => {
                if let Some(preset) = orchestrator_runtime::presets::resolve_preset(
                    "whatsapp-studio",
                    Some(&self.working_dir),
                ) {
                    self.active_preset_id = Some(preset.id);
                    self.active_preset_instructions = (!preset.system_instructions.trim().is_empty())
                        .then_some(preset.system_instructions);
                }
                let prompt = orchestrator_runtime::slash::build_whatsapp_prompt(args);
                self.quick_send(&prompt, window, cx);
            }
            "marathon" | "maraton" => {
                let clean = args.trim();
                if clean.is_empty() || clean.eq_ignore_ascii_case("status") {
                    let msg = match self.active_thread_ref().and_then(|t| t.marathon.as_ref()) {
                        Some(m) if m.active => format!(
                            "🏃 Modo Maratón ACTIVO · paso {}/{} (auto-rebase cada {} pasos)\nObjetivo: {}\nUsa `/marathon stop` para detenerlo.",
                            m.step_count, m.max_steps, m.rebase_every_steps, m.goal
                        ),
                        Some(m) => format!(
                            "⏸ Modo Maratón detenido en paso {}/{}.\nÚltimo objetivo: {}\nUsa `/marathon <objetivo>` para iniciar otro.",
                            m.step_count, m.max_steps, m.goal
                        ),
                        None => "Modo Maratón inactivo. Usa `/marathon <objetivo>` para trabajo continuo autónomo (auto-continúa turnos, compacta contexto automáticamente y aprovecha failover/auto-resume de cuotas). Usa `/marathon stop` para frenarlo.".into(),
                    };
                    self.command_result(msg, cx);
                } else if clean.eq_ignore_ascii_case("stop") || clean.eq_ignore_ascii_case("off") {
                    if let Some(th) = self.active_thread_mut() {
                        if let Some(m) = th.marathon.as_mut() {
                            m.active = false;
                        }
                        th.queue_paused = true;
                        self.save_workspace_snapshot();
                    }
                    self.command_result("⏹ Modo Maratón detenido en este chat.".into(), cx);
                } else {
                    let now_epoch = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    let execution = if self.coordinating() {
                        "Si necesitas abrir un hilo paralelo limpio, usa cockpit_offload(action:'dispatch_local', prompt:...)."
                    } else {
                        "Trabaja solo con el modelo seleccionado en este chat."
                    };
                    let marathon_prompt = format!(
                        "[MODO MARATÓN CONTINUO · Paso 1]\n\
                         Objetivo principal: {clean}\n\n\
                         Reglas de ejecución continua:\n\
                         1. Crea o actualiza tu checklist persistente con `cockpit_tasks` y guarda hitos clave en `.cockpit/marathon_state.md` para sobrevivir compactaciones.\n\
                         2. Ejecuta trabajo real, verifica con tests/build/`/verify-play` y corrige errores antes de avanzar.\n\
                         3. NO te detengas a pedir confirmación intermedia; al cerrar este turno Cockpit continuará automáticamente el siguiente paso (con auto-compactación periódica).\n\
                         4. {execution}\n\
                         5. SOLO cuando el objetivo esté 100% completo y verificado, termina tu respuesta con la marca literal `[MARATHON_DONE]`. Si estás bloqueado y necesitas intervención humana obligatoria, termina con `[MARATHON_BLOCKED: <motivo>]`."
                    );
                    self.quick_send(&marathon_prompt, window, cx);
                    if let Some(th) = self.active_thread_mut() {
                        th.marathon = Some(SavedMarathonState {
                            goal: clean.to_string(),
                            active: true,
                            step_count: 1,
                            max_steps: 240,
                            rebase_every_steps: 8,
                            started_at_epoch: now_epoch,
                        });
                        th.queue_paused = false;
                    }
                    self.save_workspace_snapshot();
                }
            }
            "bot" | "dot" => {
                self.open_assistant_bot_modal(window, cx);
            }
            "preset" => {
                let dir = self
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| self.working_dir.clone());
                if args.trim().is_empty() {
                    self.active_modal = Some(ActiveModal::Presets);
                } else if args.trim().eq_ignore_ascii_case("off") || args.trim().eq_ignore_ascii_case("clear") {
                    self.active_preset_id = None;
                    self.active_preset_instructions = None;
                    self.command_result("Preset desactivado.".into(), cx);
                } else if let Some(p) = orchestrator_runtime::presets::resolve_preset(args, Some(&dir)) {
                    self.apply_preset_profile(&p, cx);
                } else {
                    self.command_result(format!("Preset `{args}` no encontrado. Usa `/preset` para ver la lista."), cx);
                }
            }
            "research" => {
                let dir = self
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| self.working_dir.clone());
                if args.trim().is_empty() {
                    let list = orchestrator_runtime::research::list_dossiers(&dir);
                    if list.is_empty() {
                        self.command_result("Sin investigaciones guardadas aún. Usa `/research <tema>`.".into(), cx);
                    } else {
                        let lines: Vec<String> = list
                            .iter()
                            .take(10)
                            .map(|d| format!("- `{}`: {} ({} fuentes, {} hallazgos)", d.slug, d.topic, d.sources.len(), d.findings.len()))
                            .collect();
                        self.command_result(format!("Investigaciones en `.cockpit/research/`:\n{}", lines.join("\n")), cx);
                    }
                } else {
                    match orchestrator_runtime::research::start_or_open_dossier(&dir, args) {
                        Ok(d) => {
                            let research_prompt = format!(
                                "[Deep Research Persistido · slug `{}`]\n\
                                 Tema: {}\n\
                                 Usa `cockpit_research(action:'fetch_source', slug:'{}', url:...)` y `cockpit_web_read` para recopilar fuentes fiables (todo texto externo pasa por filtro anti-injection). \
                                 Guarda hallazgos verificados y síntesis con `cockpit_research(action:'record', slug:'{}', findings:[...], summary:...)` y presenta un resumen claro con enlaces.",
                                d.slug, d.topic, d.slug, d.slug
                            );
                            self.quick_send(&research_prompt, window, cx);
                        }
                        Err(e) => self.command_result(e, cx),
                    }
                }
            }
            "memoria" => {
                let dir = self
                    .active_thread_ref()
                    .map(|t| t.working_dir.clone())
                    .unwrap_or_else(|| self.working_dir.clone());
                let (sub, rest) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
                let msg = match sub.to_ascii_lowercase().as_str() {
                    "" | "listar" | "list" => {
                        let scope = orchestrator_runtime::memory_db::normalize_project_scope(&dir);
                        match orchestrator_runtime::memory_db::list_memories(Some(&scope), 20) {
                            Ok(list) if list.is_empty() => "Memoria SQLite FTS5 vacía. Usa `/memoria guardar <título> :: <dato>`.".into(),
                            Ok(list) => list
                                .iter()
                                .map(|m| format!("#{} [{}] {}: {}", m.id, if m.scope == "global" { "global" } else { "proyecto" }, m.title, m.content))
                                .collect::<Vec<_>>()
                                .join("\n"),
                            Err(e) => e,
                        }
                    }
                    "guardar" | "save" | "remember" => {
                        let (title, body) = rest.split_once("::").unwrap_or(("Nota rápida", rest));
                        let scope = if self.simple_mode {
                            "global".to_string()
                        } else {
                            orchestrator_runtime::memory_db::normalize_project_scope(&dir)
                        };
                        match orchestrator_runtime::memory_db::remember(&scope, "fact", title.trim(), body.trim(), "") {
                            Ok(m) => format!("Guardado en SQLite FTS5 (#{} · {}): {}", m.id, m.title, m.content),
                            Err(e) => e,
                        }
                    }
                    "borrar" | "forget" | "delete" => match rest.trim().parse::<i64>() {
                        Ok(id) => match orchestrator_runtime::memory_db::forget(id) {
                            Ok(true) => format!("Memoria #{id} eliminada."),
                            Ok(false) => format!("No existe memoria #{id}."),
                            Err(e) => e,
                        },
                        Err(_) => "Usa `/memoria borrar <id>`.".into(),
                    },
                    _ => {
                        let q = if sub.eq_ignore_ascii_case("buscar") { rest } else { args };
                        match orchestrator_runtime::memory_db::recall(q, Some(&dir), 12) {
                            Ok(hits) if hits.is_empty() => format!("Sin memorias para `{q}`."),
                            Ok(hits) => hits
                                .iter()
                                .map(|m| format!("#{} [{}] {}: {}", m.id, if m.scope == "global" { "global" } else { "proyecto" }, m.title, m.content))
                                .collect::<Vec<_>>()
                                .join("\n"),
                            Err(e) => e,
                        }
                    }
                };
                self.command_result(msg, cx);
            }
            "nota" => {
                let trimmed = args.trim();
                let msg = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("listar") {
                    let list = orchestrator_runtime::personal_tools::list_notes(None);
                    if list.is_empty() {
                        "Sin notas locales. Usa `/nota Título :: contenido`.".into()
                    } else {
                        list.iter()
                            .take(15)
                            .map(|n| format!("- `{}` — {}", n.slug, n.title))
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                } else if let Some(slug) = trimmed.strip_prefix("leer ") {
                    orchestrator_runtime::personal_tools::read_note(slug).unwrap_or_else(|e| e)
                } else if let Some((title, body)) = trimmed.split_once("::") {
                    match orchestrator_runtime::personal_tools::save_note(title.trim(), body.trim(), true) {
                        Ok(n) => format!("Nota guardada en `{}`.", n.path),
                        Err(e) => e,
                    }
                } else {
                    match orchestrator_runtime::personal_tools::save_note("Notas rápidas", trimmed, true) {
                        Ok(n) => format!("Añadido a `{}`.", n.path),
                        Err(e) => e,
                    }
                };
                self.command_result(msg, cx);
            }
            "recordar" => {
                let trimmed = args.trim();
                let msg = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("listar") {
                    let list = orchestrator_runtime::personal_tools::list_reminders(false);
                    if list.is_empty() {
                        "Sin recordatorios pendientes. Usa `/recordar 30 Revisar correo`.".into()
                    } else {
                        list.iter()
                            .map(|r| format!("#{} · {} (vence ts {})", r.id, r.title, r.due_at_utc))
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                } else if let Some(id_s) = trimmed.strip_prefix("hecho ") {
                    match id_s.trim().parse::<u64>() {
                        Ok(id) => match orchestrator_runtime::personal_tools::complete_reminder(id) {
                            Ok(true) => format!("Recordatorio #{id} completado."),
                            Ok(false) => format!("No existe el recordatorio #{id}."),
                            Err(e) => e,
                        },
                        Err(_) => "Usa `/recordar hecho <id>`.".into(),
                    }
                } else {
                    let mut parts = trimmed.splitn(2, char::is_whitespace);
                    let first = parts.next().unwrap_or("");
                    let rest = parts.next().unwrap_or("");
                    let (mins, title) = if let Ok(m) = first.parse::<i64>()
                        && !rest.trim().is_empty()
                    {
                        (m, rest.trim())
                    } else {
                        (30, trimmed)
                    };
                    match orchestrator_runtime::personal_tools::add_reminder(title, mins) {
                        Ok(r) => format!("Recordatorio #{} creado para dentro de {mins} min: {}", r.id, r.title),
                        Err(e) => e,
                    }
                };
                self.command_result(msg, cx);
            }
            "agenda" => {
                let trimmed = args.trim();
                let msg = if let Some(rest) = trimmed.strip_prefix("agregar ") {
                    let (start, title) = rest.split_once("::").unwrap_or(("Hoy", rest));
                    match orchestrator_runtime::personal_tools::add_agenda_event_in(
                        &orchestrator_runtime::skills::app_data_dir(),
                        title.trim(),
                        start.trim(),
                        "",
                        "",
                    ) {
                        Ok(ev) => format!("Evento guardado en agenda local: {} · {}", ev.start, ev.title),
                        Err(e) => e,
                    }
                } else {
                    let days = trimmed.parse::<u64>().unwrap_or(7);
                    let val = orchestrator_runtime::personal_tools::list_calendar_events(days);
                    serde_json::to_string_pretty(&val).unwrap_or_default()
                };
                self.command_result(msg, cx);
            }
            "inbox" => {
                self.active_modal = Some(ActiveModal::TriageInbox);
            }
            "compare" => {
                self.open_blind_compare_modal(args, window, cx);
            }
            "publish" => {
                self.open_git_publish_modal(window, cx);
            }
            "colab" => {
                self.execute_colab_slash(args, cx);
            }
            "vocab" => {
                self.execute_vocab_slash(args, cx);
            }
            "plan" | "review" | "init" => {
                let instruction = match command {
                    "plan" => PLAN,
                    "review" => REVIEW,
                    _ => "Lee el proyecto y prepara o actualiza AGENTS.md con comandos reales de compilación, pruebas y convenciones. Conserva las instrucciones existentes.",
                };
                self.quick_send(&format!("{instruction}\n{args}"), window, cx);
            }
            _ => self.command_result("Acción aún no disponible en esta fase.".into(), cx),
        }
        self.save_workspace_snapshot(); cx.notify(); true
    }

    pub(in crate::app) fn merge_saved_threads_into_ui(
        &mut self,
        incoming: Vec<workspace_state::SavedThread>,
        _cx: &mut Context<Self>,
    ) -> workspace_state::MergeReport {
        let mut snap = self.build_workspace_snapshot();
        let before_ids: HashSet<String> = snap.threads.iter().map(|t| t.id.clone()).collect();
        let before_lens: HashMap<String, usize> = snap
            .threads
            .iter()
            .map(|t| (t.id.clone(), t.turns.len()))
            .collect();
        let report = workspace_state::merge_workspace_threads(&mut snap.threads, incoming);
        if report.added_threads == 0 && report.updated_threads == 0 {
            return report;
        }
        for st in &snap.threads {
            let is_new = !before_ids.contains(&st.id);
            let prev_len = before_lens.get(&st.id).copied().unwrap_or(0);
            if !is_new && st.turns.len() <= prev_len {
                continue;
            }
            let tid = AgentId::from_uuid_str(&st.id).unwrap_or_else(ThreadId::new);
            let tdir = if Path::new(&st.working_dir).exists() {
                PathBuf::from(&st.working_dir)
            } else {
                self.working_dir.clone()
            };
            if !is_general_chat_dir(&tdir) && !self.open_projects.contains(&tdir) {
                self.open_projects.push(tdir.clone());
            }
            if is_new {
                let mut turns = Vec::with_capacity(st.turns.len());
                for tu in &st.turns {
                    let uid = self.alloc_turn_id();
                    let cleaned_md = if tu.is_user {
                        tu.markdown_text.clone()
                    } else {
                        let base = clean_internal_agent_noise(&tu.markdown_text).0;
                        persistence_mode::strip_silent_placeholder_lines(&base).unwrap_or(base)
                    };
                    turns.push(ChatTurn {
                        id: uid,
                        is_user: tu.is_user,
                        user_text: tu.user_text.clone(),
                        attachments: tu
                            .attachments
                            .iter()
                            .cloned()
                            .map(AttachmentItem::from)
                            .collect(),
                        kind: tu.kind,
                        model_label: tu.model_label.clone(),
                        working_dir: tdir.clone(),
                        status: AgentStatus::Completed,
                        status_reason: None,
                        thinking_text: tu.thinking_text.clone(),
                        show_thinking: false,
                        analyzed_files: tu.analyzed_files.clone(),
                        show_analyzed: false,
                        modified_files: tu
                            .modified_files
                            .iter()
                            .map(|m| ModifiedFileEntry {
                                path: m.path.clone(),
                                snippet: m.snippet.clone(),
                            })
                            .collect(),
                        show_diffs: false,
                        frozen_markdown: (!cleaned_md.is_empty())
                            .then(|| gpui::SharedString::from(cleaned_md.clone())),
                        markdown_text: cleaned_md,
                        markdown_state: None,
                        ansi_parser: None,
                        ansi_lines: Vec::new(),
                        show_raw: false,
                        tools: tu.tools.clone(),
                        process_logs: Vec::new(),
                        show_tools: false,
                        usage: UsageTotals {
                            input: tu.usage.input,
                            output: tu.usage.output,
                            cache: tu.usage.cache,
                            thinking: tu.usage.thinking,
                            cost: tu.usage.cost,
                            has_cost: tu.usage.has_cost,
                            turns: tu.usage.turns,
                        },
                        error_text: tu.error_text.clone(),
                        cached_image_paths: Vec::new(),
                        show_tasks: tu.task_plan.is_some(),
                        task_plan: tu.task_plan.clone(),
                        compacted_note: None,
                        starred: tu.starred,
                    });
                }
                let mut restored = ChatThread {
                    id: tid,
                    title: st.title.clone(),
                    working_dir: tdir,
                    turns,
                    active_run_id: None,
                    active_turn_ix: None,
                    interrupting: false,
                    last_kind: st.last_kind,
                    last_model_label: st.last_model_label.clone(),
                    model_selection: st.model_selection.clone(),
                    permission_profile: st.permission_profile.unwrap_or(PermissionProfile::AcceptEdits),
                    cli_sessions: st.cli_sessions.clone(),
                    cli_synced_turns: st.cli_synced_turns,
                    cli_epoch_start: st.cli_epoch_start,
                    cli_epoch_lean: st.cli_epoch_lean,
                    cli_epoch_bridges: Default::default(),
                    cli_epoch_effort: [None; 4],
                    compact_pending: false,
                    draft_text: String::new(),
                    draft_attachments: Vec::new(),
                    cached_images: Vec::new(),
                    queue_paused: false,
                    queued_prompts: Vec::new(),
                    auto_resume_at: None,
                    auto_resume_prompt: None,
                    usage: UsageTotals {
                        input: st.usage.input,
                        output: st.usage.output,
                        cache: st.usage.cache,
                        thinking: st.usage.thinking,
                        cost: st.usage.cost,
                        has_cost: st.usage.has_cost,
                        turns: st.usage.turns,
                    },
                    quota: None,
                    pinned: st.pinned,
                    archived: st.archived,
                    archived_at: st.archived_at,
                    trashed_at: st.trashed_at,
                    is_assistant_bot: st.is_assistant_bot,
                    assistant_context: st.assistant_context.clone(),
                    pinned_rules: st.pinned_rules.clone(),
                    pinned_skills: st.pinned_skills.clone(),
                    muted_skills: st.muted_skills.clone(),
                    last_active_skills: Vec::new(),
                    persistent_mode: st.persistent_mode,
                    worktree: None,
                    needs_attention: st.needs_attention.clone(),
                    attention_dismissed_turns: st.attention_dismissed_turns,
                    action_plan: st.action_plan.clone(),
                    action_plan_collapsed: st.action_plan_collapsed,
                    marathon: st.marathon.clone(),
                    compaction_anchor: st.compaction_anchor.clone(),
                    epoch_base_sha: st.epoch_base_sha.clone(),
                    anchor_refresh_in_flight: false,
                    starred_count: 0,
                };
                restored.recompute_starred_count();
                restored.refresh_cached_images();
                self.threads.insert(0, restored);
            } else if let Some(existing_ix) = self.threads.iter().position(|t| t.id == tid) {
                let extra: Vec<workspace_state::SavedTurn> =
                    st.turns.iter().skip(prev_len).cloned().collect();
                let mut appended = Vec::with_capacity(extra.len());
                for tu in extra {
                    let uid = self.alloc_turn_id();
                    let cleaned_md = if tu.is_user {
                        tu.markdown_text.clone()
                    } else {
                        let base = clean_internal_agent_noise(&tu.markdown_text).0;
                        persistence_mode::strip_silent_placeholder_lines(&base).unwrap_or(base)
                    };
                    appended.push(ChatTurn {
                        id: uid,
                        is_user: tu.is_user,
                        user_text: tu.user_text,
                        attachments: tu.attachments.into_iter().map(AttachmentItem::from).collect(),
                        kind: tu.kind,
                        model_label: tu.model_label,
                        working_dir: tdir.clone(),
                        status: AgentStatus::Completed,
                        status_reason: None,
                        thinking_text: tu.thinking_text,
                        show_thinking: false,
                        analyzed_files: tu.analyzed_files,
                        show_analyzed: false,
                        modified_files: tu
                            .modified_files
                            .into_iter()
                            .map(|m| ModifiedFileEntry {
                                path: m.path,
                                snippet: m.snippet,
                            })
                            .collect(),
                        show_diffs: false,
                        frozen_markdown: (!cleaned_md.is_empty())
                            .then(|| gpui::SharedString::from(cleaned_md.clone())),
                        markdown_text: cleaned_md,
                        markdown_state: None,
                        ansi_parser: None,
                        ansi_lines: Vec::new(),
                        show_raw: false,
                        tools: tu.tools,
                        process_logs: Vec::new(),
                        show_tools: false,
                        usage: UsageTotals {
                            input: tu.usage.input,
                            output: tu.usage.output,
                            cache: tu.usage.cache,
                            thinking: tu.usage.thinking,
                            cost: tu.usage.cost,
                            has_cost: tu.usage.has_cost,
                            turns: tu.usage.turns,
                        },
                        error_text: tu.error_text,
                        cached_image_paths: Vec::new(),
                        show_tasks: tu.task_plan.is_some(),
                        task_plan: tu.task_plan,
                        compacted_note: None,
                        starred: tu.starred,
                    });
                }
                let thread = &mut self.threads[existing_ix];
                thread.turns.extend(appended);
                thread.recompute_starred_count();
                for i in 0..4 {
                    if thread.assistant_context == st.assistant_context
                        && thread.cli_sessions[i].is_none() && st.cli_sessions[i].is_some() {
                        thread.cli_sessions[i] = st.cli_sessions[i].clone();
                        thread.cli_synced_turns[i] = st.cli_synced_turns[i];
                        thread.cli_epoch_start[i] = st.cli_epoch_start[i];
                        thread.cli_epoch_lean[i] = st.cli_epoch_lean[i];
                        thread.cli_epoch_bridges[i].clear();
                    }
                }
                thread.refresh_cached_images();
            }
        }
        let updated_snap = self.build_workspace_snapshot();
        workspace_state::save_workspace_state_durable(&updated_snap);
        report
    }

}
