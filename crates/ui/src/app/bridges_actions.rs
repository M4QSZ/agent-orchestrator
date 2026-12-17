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

    pub(in crate::app) fn toggle_voice_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.voice_busy {
            return;
        }
        if let Some(rec) = self.voice_recorder.take() {
            self.voice_busy = true;
            self.voice_error = None;
            cx.notify();
            let proxy = self.vpn_proxy().map(str::to_string);
            let task = cx.background_spawn(async move {
                voice::stop_and_transcribe(rec, proxy.as_deref())
            });
            let w_input = self.prompt_input.clone();
            cx.spawn_in(window, async move |weak_self, cx| {
                let res = task.await;
                let _ = weak_self.update_in(cx, |this, window, cx| {
                    this.voice_busy = false;
                    match res {
                        Ok(text) => {
                            let existing = w_input.read(cx).value().to_string();
                            if existing.trim().is_empty()
                                && this.live_voice.config.voice_fast_reflexes
                                && let Some(reflex_res) =
                                    voice::execute_quick_voice_command(&text, this.pc_control)
                            {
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
                            let merged = if existing.trim().is_empty() {
                                text
                            } else if existing.ends_with(char::is_whitespace) {
                                format!("{existing}{text}")
                            } else {
                                format!("{existing} {text}")
                            };
                            w_input.update(cx, |input, cx| {
                                input.set_value(merged, window, cx);
                                input.focus(window, cx);
                            });
                        }
                        Err(e) => {
                            this.voice_error = Some(e);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        match VoiceRecorder::start() {
            Ok(rec) => {
                self.voice_recorder = Some(rec);
                self.voice_error = None;
            }
            Err(e) => {
                self.voice_error = Some(e);
            }
        }
        cx.notify();
    }

}
