//! Acciones de puentes MCP, habilidades `/skills`, addon de Blender y grabación de voz.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn import_skill_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Selecciona carpeta(s) de skill con SKILL.md".into()),
        });
        cx.spawn(async move |weak_self, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = weak_self.update(cx, |this, cx| {
                    let mut ok = Vec::new();
                    let mut errs = Vec::new();
                    for p in paths {
                        match skills::import_skill(&p) {
                            Ok(names) => ok.extend(names),
                            Err(e) => errs.push(e),
                        }
                    }
                    this.skills = skills::discover_skills(&this.working_dir);
                    this.skill_notice = Some(match (ok.is_empty(), errs.is_empty()) {
                        (false, true) => format!("Añadidas: {}", ok.join(", ")),
                        (false, false) => format!("Añadidas: {} | {}", ok.join(", "), errs.join("; ")),
                        _ => errs.join("; "),
                    });
                    cx.notify();
                });
            }
        })
        .detach();
    }

    // --- Bridges ---
    pub(in crate::app) fn persist_bridges(&mut self) {
        self.bridge_notice = bridges::save_state_with_pc(&self.bridge_state, self.pc_control).err();
    }

    pub(in crate::app) fn toggle_custom_bridge(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(cb) = self.custom_bridges.iter_mut().find(|c| c.id == id) {
            cb.enabled = !cb.enabled;
            let state = cb.enabled;
            let name = cb.name.clone();
            match bridges::save_custom_bridges(&self.custom_bridges) {
                Ok(()) => {
                    self.bridge_notice = Some(format!(
                        "{name} {}",
                        if state { "activado" } else { "desactivado" }
                    ));
                }
                Err(e) => self.bridge_notice = Some(e),
            }
            cx.notify();
        }
    }

    pub(in crate::app) fn remove_custom_bridge_by_id(&mut self, id: &str, cx: &mut Context<Self>) {
        match bridges::remove_custom_bridge(id) {
            Ok(_) => {
                self.custom_bridges = bridges::load_custom_bridges();
                self.bridge_notice = Some(crate::i18n::t("Connection removed", "Conexión eliminada").into());
            }
            Err(e) => self.bridge_notice = Some(e),
        }
        cx.notify();
    }

    pub(in crate::app) fn save_new_custom_bridge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_bridge_name.read(cx).value().trim().to_string();
        let cmd_or_url = self.new_bridge_cmd.read(cx).value().trim().to_string();
        let args_str = self.new_bridge_args.read(cx).value().trim().to_string();
        if name.is_empty() || cmd_or_url.is_empty() {
            self.bridge_notice = Some(crate::i18n::t("Enter a name and an MCP command or URL", "Escribe un nombre y un comando o URL MCP").into());
            cx.notify();
            return;
        }
        let is_http = cmd_or_url.starts_with("http://") || cmd_or_url.starts_with("https://");
        let bridge = CustomBridge {
            id: bridges::slugify_id(&name),
            name: name.clone(),
            description: if is_http {
                "Conexión MCP HTTP".into()
            } else {
                "Conexión MCP stdio".into()
            },
            kind: if is_http { "http".into() } else { "stdio".into() },
            command_or_url: cmd_or_url,
            args: args_str
                .split_whitespace()
                .map(str::to_string)
                .collect(),
            env: Default::default(),
            enabled: true,
        };
        match bridges::upsert_custom_bridge(bridge) {
            Ok(()) => {
                self.custom_bridges = bridges::load_custom_bridges();
                self.show_new_bridge_form = false;
                self.new_bridge_name.update(cx, |i, cx| i.set_value("", window, cx));
                self.new_bridge_cmd.update(cx, |i, cx| i.set_value("", window, cx));
                self.new_bridge_args.update(cx, |i, cx| i.set_value("", window, cx));
                self.bridge_notice = Some(crate::i18n::format_text!("Connection `{name}` saved and enabled.", "Conexión `{name}` guardada y activada."));
            }
            Err(e) => self.bridge_notice = Some(e),
        }
        cx.notify();
    }

    pub(in crate::app) fn sync_bridges_to_antigravity(&mut self, cx: &mut Context<Self>) {
        let pc = self.pc_control;
        self.bridge_notice = Some(crate::i18n::t("Syncing bridges with Antigravity CLI…", "Sincronizando puentes con Antigravity CLI…").into());
        cx.notify();
        let task = cx.background_spawn(async move { bridges::sync_to_antigravity(pc) });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.bridge_notice = Some(match res {
                    Ok(m) | Err(m) => m,
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn install_blender_addon_action(&mut self, cx: &mut Context<Self>) {
        self.bridge_notice = Some(crate::i18n::t("Installing the official Blender MCP add-on…", "Instalando add-on oficial de Blender MCP…").into());
        cx.notify();
        let task = cx.background_spawn(async move { bridges::install_blender_addon() });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.bridge_notice = Some(match res {
                    Ok(m) | Err(m) => m,
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn launch_chrome_work_action(&mut self, cx: &mut Context<Self>) {
        self.bridge_notice = Some(crate::i18n::t("Opening Chrome Trabajo with a persistent profile and no pop-ups…", "Abriendo Chrome Trabajo (perfil persistente sin popups)…").into());
        cx.notify();
        let task = cx.background_spawn(async move { bridges::launch_chrome_work_profile() });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.bridge_notice = Some(match res {
                    Ok(m) | Err(m) => m,
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn launch_scarlet_action(&mut self, cx: &mut Context<Self>) {
        self.bridge_notice = Some(crate::i18n::t("Checking and opening Scarlet (AI video)…", "Comprobando / abriendo Scarlet (Video IA)…").into());
        cx.notify();
        let task = cx.background_spawn(async move { bridges::launch_scarlet_app() });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.bridge_notice = Some(match res {
                    Ok(m) | Err(m) => m,
                });
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn connect_bridge_oauth_action(
        &mut self,
        bridge_id: &'static str,
        bridge_name: &'static str,
        mcp_url: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.bridge_notice = Some(if crate::i18n::current() == crate::i18n::UiLanguage::En {
            format!("Opening browser to authorize {bridge_name} (OAuth 2.1)…")
        } else {
            format!("Abriendo navegador para autorizar {bridge_name} (OAuth 2.1)…")
        });
        cx.notify();
        let task = cx.background_spawn(async move {
            bridges::oauth_login_bridge_blocking(bridge_id, mcp_url)
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                match res {
                    Ok(msg) => {
                        this.bridge_state = bridges::load_state();
                        this.persist_bridges();
                        this.bridge_notice = Some(msg);
                    }
                    Err(err) => {
                        this.bridge_notice = Some(err);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn read_voice_target_value(&self, target_hub: bool, cx: &Context<Self>) -> String {
        if target_hub {
            self.project_hub_prompt_input.read(cx).value().to_string()
        } else {
            self.prompt_input.read(cx).value().to_string()
        }
    }

    fn set_voice_target_value(
        &self,
        target_hub: bool,
        value: String,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if target_hub {
            self.project_hub_prompt_input.update(cx, |input, cx| {
                input.set_value(value, window, cx);
                if focus {
                    input.focus(window, cx);
                }
            });
        } else {
            self.prompt_input.update(cx, |input, cx| {
                input.set_value(value, window, cx);
                if focus {
                    input.focus(window, cx);
                }
            });
        }
    }

    pub(in crate::app) fn toggle_voice_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice_busy {
            return;
        }
        if let Some(rec) = self.voice_recorder.take() {
            self.voice_busy = true;
            self.voice_error = None;
            let base_draft = std::mem::take(&mut self.voice_base_draft);
            let target_hub = self.voice_target_hub;
            self.voice_target_hub = false;
            cx.notify();
            let proxy = self.vpn_proxy().map(str::to_string);
            let task = cx.background_spawn(async move {
                voice::stop_and_transcribe(rec, proxy.as_deref())
            });
            cx.spawn_in(window, async move |weak_self, cx| {
                let res = task.await;
                let _ = weak_self.update_in(cx, |this, window, cx| {
                    this.voice_busy = false;
                    match res {
                        Ok(text) => {
                            if base_draft.trim().is_empty()
                                && this.live_voice.config.voice_fast_reflexes
                                && let Some(reflex_res) =
                                    voice::execute_quick_voice_command(&text, this.pc_control)
                            {
                                this.set_voice_target_value(target_hub, String::new(), false, window, cx);
                                match reflex_res {
                                    Ok(msg) => {
                                        this.attach_notice = Some(format!("🎙 {text} → {msg}"));
                                    }
                                    Err(err) => {
                                        this.voice_error = Some(err);
                                    }
                                }
                                cx.notify();
                                return;
                            }
                            let merged = voice::merge_voice_draft(&base_draft, &text);
                            this.set_voice_target_value(target_hub, merged, true, window, cx);
                        }
                        Err(e) => {
                            if this.read_voice_target_value(target_hub, cx).trim().is_empty()
                                && !base_draft.is_empty()
                            {
                                this.set_voice_target_value(target_hub, base_draft, false, window, cx);
                            }
                            this.voice_error = Some(e);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        let target_hub = self.project_hub_dir.is_some();
        let base_draft = self.read_voice_target_value(target_hub, cx);
        let prefer_es = self.ui_language == crate::i18n::UiLanguage::Es;
        match VoiceRecorder::start_with_language(prefer_es) {
            Ok(rec) => {
                self.voice_recorder = Some(rec);
                self.voice_base_draft = base_draft.clone();
                self.voice_target_hub = target_hub;
                self.voice_error = None;
                self.set_voice_target_value(target_hub, base_draft.clone(), true, window, cx);
                cx.spawn_in(window, async move |weak_self, cx| {
                    let mut last_rev = 0u64;
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(50))
                            .await;
                        let mut keep_going = false;
                        let _ = weak_self.update_in(cx, |this, window, cx| {
                            let Some(rec) = this.voice_recorder.as_ref() else {
                                return;
                            };
                            keep_going = true;
                            let (rev, spoken) = rec.live_snapshot();
                            if rev != last_rev && !spoken.is_empty() {
                                last_rev = rev;
                                let merged = voice::merge_voice_draft(&base_draft, &spoken);
                                this.set_voice_target_value(target_hub, merged, false, window, cx);
                                cx.notify();
                            }
                        });
                        if !keep_going {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(e) => {
                self.voice_error = Some(e);
            }
        }
        cx.notify();
    }

}
