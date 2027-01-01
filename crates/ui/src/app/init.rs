//! Inicialización de `AgentCockpitApp`, restauración de sesión y tareas de fondo.
// cockpit-size: Input subscriptions must capture the window entities constructed before the root state is moved.

use super::*;

impl AgentCockpitApp {
    pub fn new(
        orchestrator: OrchestratorHandle,
        saved_ws: Option<workspace_state::SavedWorkspaceState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Apply persisted UI language early so `crate::i18n::t(...)` reflects the saved
        // language when constructing input/textarea placeholders below.
        if let Some(ref ws) = saved_ws {
            if !ws.ui_language.trim().is_empty() {
                crate::i18n::set_current(crate::i18n::UiLanguage::from_code(&ws.ui_language));
            }
        }
        let skip_list_delete_prompt = saved_ws.as_ref().is_some_and(|ws| ws.skip_list_delete_prompt);
        let initial_enter_newline = saved_ws
            .as_ref()
            .is_some_and(|ws| ws.enter_starts_new_line);
        let prompt_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 6)
                .submit_on_enter(!initial_enter_newline)
                .placeholder(crate::i18n::t("Write a message…", "Escribe un mensaje…"))
        });
        let new_bridge_name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Name (e.g. Notion, Unity, DB)",
                "Nombre (ej. Notion, Unity, DB)",
            ))
        });
        let pin_rule_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Write a rule…",
                "Escribe una regla…",
            ))
        });
        let subagent_steer_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Steer subagent live… (Enter)",
                "Guiar al subagente en vivo… (Enter)",
            ))
        });
        let _subagent_steer_sub = cx.subscribe_in(
            &subagent_steer_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_subagent_steer_input(window, cx);
                }
            },
        );
        let _pin_rule_sub = cx.subscribe_in(
            &pin_rule_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_pin_rule_input(window, cx);
                }
            },
        );
        let project_verify_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "E.g. cargo test -p my-crate --lib or npm run typecheck",
                "Ej. cargo test -p mi-crate --lib  o  npm run typecheck",
            ))
        });
        let _project_verify_sub = cx.subscribe_in(
            &project_verify_input,
            window,
            |this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.save_project_modal_text_fields(cx);
                }
            },
        );
        let project_instr_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "E.g. Rust + GPUI stack. Reply concisely, no unwrap.",
                "Ej. Stack Rust + GPUI. Responder en español, sin unwrap.",
            ))
        });
        let _project_instr_sub = cx.subscribe_in(
            &project_instr_input,
            window,
            |this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.save_project_modal_text_fields(cx);
                }
            },
        );
        let project_hub_desc_input = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(crate::i18n::t(
                "Describe the project: category, tone, goals, pillars…",
                "Describe el proyecto: categoría, tono, objetivos, pilares…",
            ))
        });
        let project_hub_instr_input = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(crate::i18n::t(
                "Add instructions to tailor responses in this project…",
                "Añade instrucciones para adaptar las respuestas en este proyecto…",
            ))
        });
        let project_hub_prompt_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "How can I help you today in this project?",
                "¿Cómo puedo ayudarte hoy en este proyecto?",
            ))
        });
        // The hub edits the same per-project new-chat draft as the full composer.
        // Also mirror programmatic edits such as inserting an autocomplete token.
        cx.observe_in(&project_hub_prompt_input, window, |this, field, window, cx| {
            if this.project_hub_dir.is_some() && this.composers.owner == this.rule_owner() {
                let value = field.read(cx).value().to_string();
                if this.prompt_input.read(cx).value().as_ref() != value.as_str() {
                    this.prompt_input.update(cx, |i, cx| i.set_value(value, window, cx));
                    cx.notify();
                }
            }
        }).detach();
        let _project_hub_prompt_sub = cx.subscribe_in(
            &project_hub_prompt_input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    this.inline_ghost_suggestion = None;
                    this.submit_project_hub_prompt(window, cx);
                }
                InputEvent::Change => {
                    this.on_secondary_composer_changed(
                        crate::app::thread_manage::GhostTarget::ProjectHub,
                        cx,
                    );
                }
                _ => {}
            },
        );
        let settings_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Search settings…",
                "Buscar ajustes…",
            ))
        });
        let _settings_search_sub = cx.subscribe_in(
            &settings_search_input,
            window,
            |this, state, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => {
                    let q = state.read(cx).value().to_string();
                    if let Some(first) = search_settings_items(&q).first() {
                        this.open_settings_search_item(first.id, window, cx);
                    }
                }
                _ => {}
            },
        );
        let project_hub_chat_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Filter project chats…",
                "Filtrar chats del proyecto…",
            ))
        });
        let _project_hub_chat_search_sub = cx.subscribe_in(
            &project_hub_chat_search,
            window,
            |_this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let project_hub_context_search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Search local files or cloud links…",
                "Buscar archivos locales o enlaces cloud…",
            ))
        });
        let _project_hub_context_search_sub = cx.subscribe_in(
            &project_hub_context_search,
            window,
            |_this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let project_hub_memory_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(project_hub::memory_hint(crate::i18n::current()))
        });
        let _project_hub_memory_sub = cx.subscribe_in(
            &project_hub_memory_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_project_hub_memory(window, cx);
                }
            },
        );
        let project_hub_cloud_label_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Name (e.g. Drive Folder, Figma, Notion)",
                "Nombre (ej. Carpeta Drive, Figma, Notion)",
            ))
        });
        let project_hub_cloud_url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://drive.google.com/…")
        });
        let _project_hub_cloud_url_sub = cx.subscribe_in(
            &project_hub_cloud_url_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_project_hub_cloud_link(window, cx);
                }
            },
        );
        let new_bridge_cmd = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Command (uvx / npx / exe) or https://.../mcp",
                "Comando (uvx / npx / exe) o https://.../mcp",
            ))
        });
        let new_bridge_args = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Space-separated arguments (optional)",
                "Argumentos separados por espacio (opcional)",
            ))
        });
        let bridge_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Search app: Gmail, Canva, Excel, Word, Godot…",
                "Buscar programa: Gmail, Canva, Excel, Word, Godot…",
            ))
        });
        let _bridge_search_sub = cx.subscribe_in(
            &bridge_search_input,
            window,
            |_this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let remote_address = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("https://cockpit-relay.tu-cuenta.workers.dev (Relay 4G)")
        });
        let initial_remote_addr = {
            let cfg = orchestrator_runtime::relay_bridge::load_config();
            if !cfg.relay_url.trim().is_empty() {
                Some(cfg.relay_url)
            } else {
                std::fs::read_to_string(skills::app_data_dir().join("remote_address.txt")).ok()
            }
        };
        if let Some(address) = initial_remote_addr {
            remote_address.update(cx, |input, cx| input.set_value(address, window, cx));
        }
        let peers = remote_view::PeerHub::new(window, cx);
        cx.subscribe_in(
            &peers.prompt_input,
            window,
            |this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.on_secondary_composer_changed(
                        crate::app::thread_manage::GhostTarget::Peer,
                        cx,
                    );
                }
            },
        )
        .detach();
        let new_model_id = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Exact model ID (e.g. meta/muse-spark-1.3)",
                "ID exacto del modelo (ej. meta/muse-spark-1.3)",
            ))
        });
        let new_model_label = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Short name (e.g. Muse Spark 1.3)",
                "Nombre corto (ej. Muse Spark 1.3)",
            ))
        });
        let new_model_hint = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Optional subtitle (e.g. New provider)",
                "Subtítulo opcional (ej. Nuevo proveedor)",
            ))
        });
        let model_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Search model, vendor, or use…",
                "Buscar modelo, marca o uso…",
            ))
        });
        let _model_search_sub = cx.subscribe_in(
            &model_search_input,
            window,
            |_this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let mod_key = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
        let quick_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(format!(
                "{} ({mod_key}F)…",
                crate::i18n::t(
                    "Search across all chats, prompts, and responses",
                    "Buscar en todos los chats, prompts y respuestas",
                )
            ))
        });
        cx.subscribe_in(
            &quick_search_input,
            window,
            |_this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        ).detach();
        let palette_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(format!(
                "{} ({mod_key}K)…",
                crate::i18n::t(
                    "Find a command, project, chat or assistant",
                    "Busca un comando, proyecto, chat o asistente",
                )
            ))
        });
        cx.subscribe_in(
            &palette_input,
            window,
            |this, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                } else if matches!(event, InputEvent::PressEnter { .. })
                    && this.active_modal == Some(ActiveModal::CommandPalette)
                {
                    let profile = this.assistant_bots.iter().find(|bot| bot.enabled
                        && modals_search_palette::assistant_shortcut(
                            input.read(cx).value().as_ref(), bot.display_name(),
                        )).map(|bot| bot.profile_id);
                    if let Some(id) = profile {
                        this.open_bot_chat(id, window, cx);
                    }
                }
            },
        ).detach();
        let skill_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Search by task or command",
                "Buscar por tarea o comando",
            ))
        });
        let _skill_search_sub = cx.subscribe_in(
            &skill_search_input,
            window,
            |_this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let new_skill_name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Command name (without /)",
                "Nombre del comando (sin /)",
            ))
        });
        let new_skill_desc = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "When to use this skill",
                "Cuándo usar esta skill",
            ))
        });
        let new_skill_body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 8)
                .placeholder(crate::i18n::t(
                    "Markdown instructions for the AI to follow…",
                    "Instrucciones Markdown que seguirá la IA…",
                ))
        });

        let bug_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Filter errors by text, model, tool, or project…",
                "Filtrar errores por texto, modelo, herramienta o proyecto…",
            ))
        });
        let bug_note_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Optional note: what were you doing when this happened?…",
                "Nota opcional: ¿qué estabas haciendo cuando pasó el error?…",
            ))
        });
        let _bug_search_sub = cx.subscribe_in(
            &bug_search_input,
            window,
            |_this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let rename_thread_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t("Chat name…", "Nombre del chat…"))
        });
        let rename_section_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::i18n::t("Section name…", "Nombre de la sección…"))
        });
        let new_section_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "New section (e.g. Clients, Personal)…",
                "Nueva sección (ej. Clientes, Personal)…",
            ))
        });
        let assistant_bots = orchestrator_runtime::assistant_bot::load_bot_profiles();
        let assistant_bot = &assistant_bots.primary;
        let bot_name_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(crate::i18n::t(
                "Assistant name…",
                "Nombre del asistente…",
            ));
            s.set_value(&assistant_bot.name, window, cx);
            s
        });
        let bot_tagline_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(crate::i18n::t(
                "Role or short description…",
                "Rol o descripción corta…",
            ));
            s.set_value(&assistant_bot.role_tagline, window, cx);
            s
        });
        let bot_persona_input = cx.new(|cx| {
            // Keep the preset visible before the first wrap measurement in narrow windows.
            let mut s = TextareaState::new(window, cx)
                .auto_grow(5, 10)
                .placeholder(crate::i18n::t(
                    "Describe your personal assistant's persona, tone, style, and rules…",
                    "Describe el personaje, tono, estilo y reglas de tu asistente personal…",
                ));
            s.set_value(&assistant_bot.persona_prompt, window, cx);
            s
        });
        for field in [&bot_name_input, &bot_tagline_input] {
            cx.subscribe(field, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) && this.active_modal == Some(ActiveModal::AssistantBot) {
                    cx.notify();
                }
            }).detach();
        }
        let profile_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Your display name (e.g. Alex)…",
                "Tu nombre visible (ej. Alex)…",
            ))
        });
        let profile_email_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Email or account to recognize you across devices…",
                "Correo o cuenta para reconocerte en otros equipos…",
            ))
        });
        for field in [&profile_name_input, &profile_email_input] {
            cx.observe(field, |this, _, cx| {
                if this.active_modal == Some(ActiveModal::Profile) {
                    cx.notify();
                }
            }).detach();
        }
        let license_state = orchestrator_runtime::license::load_license();
        let license_key_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Paste your license key (ckpt2.…)",
                "Pega tu clave de licencia (ckpt2.…)",
            ))
        });
        let cloud_config = orchestrator_runtime::cloud_session::load_supabase_config();
        let cloud_session = orchestrator_runtime::cloud_session::load_session();
        let privacy_config = orchestrator_runtime::telemetry::sharing::load_privacy_config();
        let cloud_email_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::i18n::t("you@example.com", "tu-correo@ejemplo.com"))
        });
        let cloud_password_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Password (min. 8 characters)",
                "Contraseña (mín. 8 caracteres)",
            ))
        });
        let cloud_otp_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::i18n::t("6-digit code", "Código de 6 dígitos"))
        });
        let agy_code_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Paste Google code here…",
                "Pega aquí el código de Google…",
            ))
        });
        let _agy_code_sub = cx.subscribe_in(
            &agy_code_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit_agy_auth_code(false, window, cx);
                }
            },
        );
        let cloud_sb_url_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder("https://tu-proyecto.supabase.co");
            if !cloud_config.url.is_empty() && !cloud_config.is_default_server() {
                s.set_value(&cloud_config.url, window, cx);
            }
            s
        });
        let cloud_sb_key_input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(crate::i18n::t("Publishable Key (sb_publishable_...)", "Clave publicable (sb_publishable_...)"));
            if !cloud_config.publishable_key.is_empty() && !cloud_config.is_default_server() {
                s.set_value(&cloud_config.publishable_key, window, cx);
            }
            s
        });
        let _rename_thread_sub = cx.subscribe_in(
            &rename_thread_input,
            window,
            |this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_rename_thread(cx);
                }
            },
        );
        let _rename_section_sub = cx.subscribe_in(
            &rename_section_input,
            window,
            |this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_rename_section(cx);
                }
            },
        );
        let _new_section_sub = cx.subscribe_in(
            &new_section_input,
            window,
            |this, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.commit_new_section(cx);
                }
            },
        );
        let [task_hint, project_hint, chat_hint] = Self::task_placeholders(crate::i18n::current());
        let todo_title_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(task_hint)
        });
        let _todo_title_sub = cx.subscribe_in(
            &todo_title_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add_todo_item(false, window, cx);
                }
            },
        );
        let project_hub_todo_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(project_hint)
        });
        let _project_hub_todo_sub = cx.subscribe_in(
            &project_hub_todo_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add_todo_from_project_hub(false, window, cx);
                }
            },
        );
        let chat_todo_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(chat_hint)
        });
        let _chat_todo_sub = cx.subscribe_in(
            &chat_todo_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add_todo_for_active_chat(window, cx);
                }
            },
        );

        // set_value intentionally skips InputEvent::Change. Queue edits, slash commands
        // and recovered prompts still need to update the same draft as typed input,
        // without forcing a full root re-render on every normal keystroke.
        cx.observe(&prompt_input, |this, field, cx| {
            let (value, cursor) = {
                let st = field.read(cx);
                (st.value().to_string(), st.cursor())
            };
            if this.composers.reload.is_none() && this.composers.text(&this.threads) != value.as_str() {
                let was_empty = this.draft_was_empty;
                let now_empty = value.trim().is_empty();
                this.draft_was_empty = now_empty;
                this.update_draft_text(value, cx);
                if was_empty != now_empty {
                    cx.notify();
                }
            } else if cursor != this.last_ghost_cursor {
                this.refresh_ghost_on_cursor_move(cx);
            }
        }).detach();

        let _input_sub = cx.subscribe_in(
            &prompt_input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { secondary, shift } => {
                    if !this.enter_starts_new_line {
                        if !*shift {
                            if this.autocomplete.is_some()
                                && this.accept_selected_autocomplete(window, cx)
                            {
                                return;
                            }
                            this.inline_ghost_suggestion = None;
                            this.submit_prompt(false, window, cx);
                        }
                    } else if *secondary {
                        this.inline_ghost_suggestion = None;
                        this.submit_prompt(false, window, cx);
                    }
                }
                InputEvent::Change => this.on_prompt_draft_changed_in(Some(window), cx),
                _ => {}
            },
        );

        // Intercept Tab / Up / Down / Esc BEFORE TextareaState keybindings (`IndentInline`,
        // `MoveUp`, `MoveDown`, `Escape`) consume them, so Tab always completes autocomplete
        // and inline ghost suggestions cleanly without inserting `\t` or shifting focus.
        // Also intercept Cmd+Enter (macOS) / Ctrl+Enter (Windows/Linux) to submit cleanly
        // without inserting a stray newline when `enter_starts_new_line` is enabled.
        let primary_window = window.window_handle().window_id();
        let weak_for_keys = cx.weak_entity();
        let _keystroke_sub = cx.intercept_keystrokes(move |event: &gpui::KeystrokeEvent, window: &mut Window, cx: &mut gpui::App| {
            let ks = &event.keystroke;
            let mods = ks.modifiers;
            let key_low = ks.key.to_ascii_lowercase();
            // A new window can have no focused element yet. Handle F11 before
            // dispatch to the focus tree, scoped to this window, never the pet.
            if key_low == "f11"
                && !mods.control
                && !mods.alt
                && !mods.platform
                && !mods.shift
                && window.window_handle().window_id() == primary_window
            {
                window.toggle_fullscreen();
                cx.stop_propagation();
                return;
            }
            // Global Space switching: Alt+1..9 (direct) & Alt+PageUp/PageDown (cycle).
            // Requires !mods.control so AltGr (Ctrl+Alt on Windows/Linux EU layouts) is never intercepted.
            if mods.alt
                && !mods.control
                && !mods.platform
                && !mods.shift
                && window.window_handle().window_id() == primary_window
            {
                let space_action = match key_low.as_str() {
                    "1" => Some(0isize),
                    "2" => Some(1),
                    "3" => Some(2),
                    "4" => Some(3),
                    "5" => Some(4),
                    "6" => Some(5),
                    "7" => Some(6),
                    "8" => Some(7),
                    "9" => Some(8),
                    "pageup" => Some(-1),
                    "pagedown" => Some(-2),
                    _ => None,
                };
                if let Some(action) = space_action {
                    let mut consumed = false;
                    let _ = weak_for_keys.update(cx, |this, cx| {
                        if this.renaming_thread.is_some() {
                            return;
                        }
                        consumed = match action {
                            -1 => this.cycle_space(-1, window, cx),
                            -2 => this.cycle_space(1, window, cx),
                            idx => this.switch_space_by_index(idx as usize, window, cx),
                        };
                    });
                    if consumed {
                        cx.stop_propagation();
                        return;
                    }
                }
            }
            let is_primary_send = !mods.alt
                && !mods.shift
                && key_low == "enter"
                && if cfg!(target_os = "macos") {
                    mods.platform && !mods.control
                } else {
                    mods.control && !mods.platform
                };
            if is_primary_send {
                let mut consumed = false;
                let _ = weak_for_keys.update(cx, |this, cx| {
                    let prompt_focused = this.active_modal.is_none()
                        && this.renaming_thread.is_none()
                        && this.prompt_input.read(cx).focus_handle(cx).is_focused(window);
                    if prompt_focused {
                        this.inline_ghost_suggestion = None;
                        this.submit_prompt(false, window, cx);
                        consumed = true;
                    }
                });
                if consumed {
                    cx.stop_propagation();
                }
                return;
            }
            if mods.platform {
                return;
            }
            let is_right_arrow = matches!(key_low.as_str(), "right" | "arrowright");
            // Windows/Linux: Ctrl+Right; macOS: Option+Right (Ctrl+Right is Mission Control).
            let is_word_accept = if cfg!(target_os = "macos") {
                mods.alt && !mods.control && !mods.shift && is_right_arrow
            } else {
                mods.control && !mods.alt && !mods.shift && is_right_arrow
            };
            if mods.alt && !is_word_accept {
                return;
            }
            if mods.control && !is_word_accept {
                return;
            }
            let is_plain_enter = !mods.control && !mods.alt && !mods.shift && key_low == "enter";
            let is_plain_backspace =
                !mods.control && !mods.alt && !mods.shift && key_low == "backspace";
            if !is_word_accept
                && !is_plain_enter
                && !is_plain_backspace
                && !matches!(
                    key_low.as_str(),
                    "tab" | "up" | "arrowup" | "down" | "arrowdown" | "escape"
                )
            {
                return;
            }
            let mut consumed = false;
            let _ = weak_for_keys.update(cx, |this, cx| {
                use crate::app::thread_manage::GhostTarget;
                let check_eligible = |val: &str, cur_raw: usize, sel_empty: bool| -> bool {
                    let mut cur = cur_raw.min(val.len());
                    while cur > 0 && !val.is_char_boundary(cur) {
                        cur -= 1;
                    }
                    let tail = &val[cur..];
                    let at_line_end = tail.is_empty() || tail.starts_with('\n');
                    sel_empty && at_line_end && !val.trim().is_empty()
                };
                let (active_target, ghost_cursor_eligible) = if this.active_modal.is_none()
                    && this.renaming_thread.is_none()
                {
                    let main_st = this.prompt_input.read(cx);
                    if main_st.focus_handle(cx).is_focused(window) {
                        let val = main_st.value();
                        let elig = check_eligible(&val, main_st.cursor(), main_st.selected_range().is_empty());
                        (Some(GhostTarget::Main), elig)
                    } else if this.project_hub_dir.is_some() {
                        let hub_st = this.project_hub_prompt_input.read(cx);
                        if hub_st.focus_handle(cx).is_focused(window) {
                            let val = hub_st.value();
                            let elig = check_eligible(&val, hub_st.cursor(), hub_st.selected_range().is_empty());
                            (Some(GhostTarget::ProjectHub), elig)
                        } else {
                            (None, false)
                        }
                    } else {
                        (None, false)
                    }
                } else if this.active_modal == Some(ActiveModal::RemotePairing)
                    && matches!(this.peers.tab, remote_view::EquiposTab::Peer(_))
                {
                    let peer_st = this.peers.prompt_input.read(cx);
                    if peer_st.focus_handle(cx).is_focused(window) {
                        let val = peer_st.value();
                        let elig = check_eligible(&val, peer_st.cursor(), peer_st.selected_range().is_empty());
                        (Some(GhostTarget::Peer), elig)
                    } else {
                        (None, false)
                    }
                } else {
                    (None, false)
                };
                let Some(target) = active_target else {
                    return;
                };
                if target == GhostTarget::Main && this.autocomplete.is_some() {
                    let has_items = match this.autocomplete.as_ref() {
                        Some(AutocompleteKind::AtFiles { items, .. }) => !items.is_empty(),
                        Some(AutocompleteKind::SlashSkills { items, .. }) => !items.is_empty(),
                        None => false,
                    };
                    if has_items && !mods.shift && matches!(key_low.as_str(), "down" | "arrowdown") {
                        consumed = this.move_autocomplete_selection(1, cx);
                    } else if has_items && !mods.shift && matches!(key_low.as_str(), "up" | "arrowup") {
                        consumed = this.move_autocomplete_selection(-1, cx);
                    } else if has_items && (key_low == "tab" || is_plain_enter) && !mods.shift {
                        consumed = this.accept_selected_autocomplete(window, cx);
                    } else if key_low == "escape" {
                        this.autocomplete = None;
                        this.inline_ghost_suggestion = None;
                        cx.notify();
                        consumed = true;
                    }
                } else if is_plain_enter {
                    return;
                } else if key_low == "tab"
                    && !mods.shift
                    && ghost_cursor_eligible
                    && this.inline_ghost_suggestion.is_some()
                {
                    consumed = this.accept_inline_ghost_for(target, window, cx);
                } else if is_word_accept
                    && ghost_cursor_eligible
                    && this.inline_ghost_suggestion.is_some()
                {
                    consumed = this.accept_inline_ghost_word_for(target, window, cx);
                } else if target == GhostTarget::Main
                    && is_plain_backspace
                    && this.last_autocorrect.is_some()
                {
                    consumed = this.revert_last_autocorrect(true, window, cx);
                } else if key_low == "escape"
                    && ghost_cursor_eligible
                    && this.inline_ghost_suggestion.is_some()
                {
                    this.dismiss_inline_ghost_suggestion(cx);
                    consumed = true;
                } else if target == GhostTarget::Main
                    && key_low == "escape"
                    && this.editing_queue_item().is_some()
                {
                    this.finish_queue_edit(true, window, cx);
                    consumed = true;
                }
            });
            if consumed {
                cx.stop_propagation();
            }
        });

        let (_event_bridge_task, _auto_resume_task) = spawn_app_background_tasks(&orchestrator, cx);

        let initial_usage: HashMap<String, UsageTotals> = accounts::load_usage_stats()
            .into_iter()
            .map(|(k, v)| {
                (
                    k,
                    UsageTotals {
                        input: v.input,
                        output: v.output,
                        cache: v.cache,
                        thinking: v.thinking,
                        cost: v.cost,
                        has_cost: v.has_cost,
                        turns: v.turns,
                    },
                )
            })
            .collect();
        let mut saved_ws = saved_ws;
        let consumed_pending_relinks = saved_ws
            .as_mut()
            .is_some_and(|ws| apply_pending_relinks_in(ws, &skills::app_data_dir()));
        let spaces = saved_ws.as_ref().map(|ws| ws.spaces.clone()).unwrap_or_default().restore();
        let space_name = cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::t("Space name","Nombre del espacio")));
        let space_icon = cx.new(|cx| InputState::new(window, cx).placeholder("◈"));
        let space_rules = cx.new(|cx| TextareaState::new(window, cx).placeholder(crate::i18n::t("Instructions for chats in this space","Reglas para los chats de este espacio")));
        let has_saved_ws = saved_ws.is_some();
        let new_chat_model = saved_ws.as_ref().and_then(|ws| ws.new_chat_model.clone());
        let saved_account_choice = saved_ws
            .as_ref()
            .map(|ws| ws.account_choice.clone())
            .unwrap_or([None, None, None, None]);
        let default_dir = default_working_dir();

        let RestoredWorkspace {
            working_dir,
            open_projects,
            project_sections,
            collapsed_folders,
            new_chat_draft,
            selected_model_ix,
            auto_mode,
            coordinator_mode,
            auto_include_go,
            simple_mode,
            simple_fast_mode,
            enter_starts_new_line,
            theme_preset,
            theme_monochrome_accent,
            theme_high_contrast,
            theme_glass,
            theme_glass_opacity_pct,
            theme_warm_filter,
            theme_warm_filter_pct,
            sound_enabled,
            sound_pack,
            sound_volume_pct,
            sound_only_unfocused,
            sound_micro_ui,
            sound_nav_ui,
            sound_pet_sfx,
            theme_gpu_blur,
            theme_wallpaper_path,
            ui_language,
            todos,
            trashed_projects,
            mut restored_threads,
            restored_active_thread,
            next_turn_uid,
            sidebar_width,
            sidebar_open,
            recents_collapsed,
            sidebar_more_open,
            sidebar_archived_open,
            right_panel_open,
            right_panel_width,
        } = restore_saved_workspace(saved_ws, default_dir, cx);
        crate::i18n::set_current(ui_language);
        orchestrator_runtime::ui_sounds::configure(orchestrator_runtime::ui_sounds::SoundConfig {
            enabled: sound_enabled,
            pack: sound_pack,
            volume_pct: sound_volume_pct,
            only_unfocused: sound_only_unfocused,
            micro_ui: sound_micro_ui,
            nav_ui: sound_nav_ui,
            pet_sfx: sound_pet_sfx,
        });
        #[cfg(target_os = "windows")]
        crate::windows_shell::set_gpu_blur_enabled(theme_gpu_blur);
        let initial_game_mode = orchestrator_runtime::offload::is_game_mode();
        let initial_game_mode_routing = orchestrator_runtime::offload::load_game_mode_routing();
        let initial_eff_glass = theme_glass && !initial_game_mode && !theme_high_contrast;
        crate::theme::apply_theme_preset_full(
            theme_preset,
            theme_monochrome_accent,
            theme_high_contrast,
            initial_eff_glass,
            theme_glass_opacity_pct,
            Some(window),
            cx,
        );

        let mut composers = drafts::Composers::load(
            &mut restored_threads, restored_active_thread, &working_dir, new_chat_draft,
        );
        let restored_materials = composers.take_initial_materials(&mut restored_threads);
        let restored_input_text = composers.text(&restored_threads).to_owned();
        if !restored_input_text.is_empty() {
            prompt_input.update(cx, |input, cx| {
                input.set_value(&restored_input_text, window, cx);
            });
        }

        let workspace_entries = vec![WorkspaceEntry {
            rel_path: "./".to_string(),
            is_dir: true,
        }];
        let skills_list = Vec::new();
        let roblox_explorer =
            roblox_explorer_view::RobloxExplorerState::new(&working_dir, window, cx);

        let terminal_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Interactive terminal command…",
                "Comando en terminal interactiva…",
            ))
        });
        let _terminal_input_sub = cx.subscribe_in(
            &terminal_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.send_terminal_input(window, cx);
                }
            },
        );
        let browser_url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "https://... or search the web",
                "https://... o buscar en la web",
            ))
        });
        let browser_allowlist_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "github.com, canva.com, localhost",
                "github.com, canva.com, localhost",
            ))
        });
        let _browser_url_sub = cx.subscribe_in(
            &browser_url_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.browser_navigate_from_input(window, cx);
                }
            },
        );
        let browser_type_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::t(
                "Type into focused element + Enter…",
                "Escribir texto en el elemento enfocado + Enter…",
            ))
        });
        let _browser_type_sub = cx.subscribe_in(
            &browser_type_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.cdp_type_from_input(window, cx);
                }
            },
        );

        let saved_settings = orchestrator_runtime::app_settings::load_snapshot();
        let saved_access = match saved_settings.permission_profile.as_str() {
            "read_only" => PermissionProfile::SafeReadOnly,
            "full_access" => PermissionProfile::FullAutoBypass,
            _ => PermissionProfile::AcceptEdits,
        };
        let mut pinned_project_candidates: Vec<PathBuf> = Vec::new();
        for p in open_projects
            .iter()
            .chain(std::iter::once(&working_dir))
            .chain(restored_threads.iter().map(|t| &t.working_dir))
        {
            if !is_general_chat_dir(p) && !pinned_project_candidates.contains(p) {
                pinned_project_candidates.push(p.clone());
            }
        }
        let initial_pinned_projects: HashSet<PathBuf> = HashSet::new();
        let timeline_focus = cx.focus_handle().tab_stop(true);
        cx.on_focus_out(&timeline_focus, window, |this, _, _, cx| {
            if !this.timeline_hovered && !this.timeline_menu_hovered && this.timeline_hover_slot.is_some() {
                this.reset_timeline_hover();
                cx.notify();
            }
        }).detach();

        let mut app = Self {
            orchestrator,
            threads: restored_threads,
            active_thread: restored_active_thread,
            run_to_thread: HashMap::new(),
            dismissed_threads: HashSet::new(),
            next_turn_uid,
            sidebar_open,
            titlebar_drag_armed: false,
            right_panel_open,
            right_panel_media_open: false,
            right_panel_changes_open: false,
            right_panel_roblox_open: false,
            right_panel_terminal_open: false,
            right_panel_preview_open: false,
            embedded_terminal: None,
            terminal_input,
            _terminal_input_sub,
            terminal_scroll: ScrollHandle::new(),
            terminal_poll_task: None,
            cli_picker: Default::default(),
            cli_active: None,
            terminal_sessions: Default::default(),
            terminal_drafts: Default::default(),
            terminal_notice: None,
            terminal_agent_expanded: true,
            process_log: None,
            process_log_task: None,
            terminal_history: Vec::new(),
            terminal_history_idx: None,
            preview_targets: Vec::new(),
            preview_snapshot_path: None,
            preview_selected_label: None,
            preview_busy: false,
            preview_notice: None,
            preview_tab: if native_browser::NativeBrowserHost::is_supported() {
                PreviewTab::NativeBrowser
            } else {
                PreviewTab::ChromeCdp
            },
            right_panel_menu_open: right_panel_open,
            native_browser: native_browser::BrowserSessions::default(),
            native_browser_bounds: std::sync::Arc::new(std::sync::Mutex::new(None)),
            native_browser_poll_task: None,
            #[cfg(target_os = "linux")]
            cdp_pending_navigation: None,
            browser_url_input,
            _browser_url_sub,
            browser_type_input,
            _browser_type_sub,
            cdp_viewport_focus: cx.focus_handle(),
            cdp_pages: Vec::new(),
            cdp_session: None,
            cdp_frame_image: None,
            cdp_last_seq: 0,
            cdp_canvas_bounds: std::sync::Arc::new(std::sync::Mutex::new(None)),
            cdp_poll_task: None,
            media_view: None,
            favorite_images: attachments::load_favorite_images(),
            media_visible_limit: media_panel::MEDIA_PAGE_SIZE,
            media_favorites_only: false,
            media_indexed_threads: HashSet::new(),
            media_indexing_threads: HashSet::new(),
            selected_change_file: None,
            chat_timeline_open: true,
            pinned_projects: initial_pinned_projects,
            open_projects,
            project_sections,
            collapsed_folders,
            composers,
            pin_editor_owner: None,
            pin_rule_input,
            _pin_rule_sub,
            pin_rule_notice: None,
            project_modal_selected: None,
            project_verify_input,
            _project_verify_sub,
            project_instr_input,
            spaces, space_name, space_icon, space_rules,
            persistent_runs: HashMap::new(),
            _project_instr_sub,
            project_hub_dir: None,
            project_hub_desc_expanded: false,
            project_hub_editing_desc: false,
            project_hub_desc_input,
            project_hub_editing_instr: false,
            project_hub_instr_input,
            project_hub_prompt_input,
            _project_hub_prompt_sub,
            project_hub_chat_search,
            _project_hub_chat_search_sub,
            project_hub_context_search,
            _project_hub_context_search_sub,
            project_hub_context_search_open: false,
            project_hub_context_source: 0,
            project_hub_memory_expanded: false,
            project_hub_memory_input,
            _project_hub_memory_sub,
            project_hub_adding_cloud_link: false,
            project_hub_cloud_label_input,
            project_hub_cloud_url_input,
            _project_hub_cloud_url_sub,
            project_hub_cached_files: (None, Vec::new()),
            skip_list_delete_prompt,
            selected_model_ix,
            auto_mode: auto_mode && coordinator_mode,
            coordinator_mode,
            auto_include_go,
            simple_mode,
            simple_fast_mode,
            enter_starts_new_line,
            theme_preset,
            theme_monochrome_accent,
            theme_high_contrast,
            theme_glass,
            theme_glass_opacity_pct,
            theme_warm_filter,
            theme_warm_filter_pct,
            sound_enabled,
            sound_pack,
            sound_volume_pct,
            sound_only_unfocused,
            sound_micro_ui,
            sound_nav_ui,
            sound_pet_sfx,
            theme_gpu_blur,
            theme_wallpaper_path,
            theme_wallpaper_revision: 0,
            glass_slider_track_bounds: std::sync::Arc::new(std::sync::Mutex::new(None)),
            glass_slider_dragging: false,
            applied_window_glass: Some((initial_eff_glass, theme_glass_opacity_pct)),
            applied_glass_fullscreen: None,
            applied_glass_active: None,
            applied_glass_layout: None,
            applied_rounded_region: None,
            window_active: window.is_window_active(),
            _window_activation_sub: Some(cx.observe_window_activation(window, |this, window, cx| {
                this.window_active = window.is_window_active();
                if this.window_active {
                    this.refresh_bot_profiles();
                } else {
                    crate::chat_clipboard::end_text_selection(window, cx);
                }
                cx.notify();
            })),
            ui_language,
            onboarding_notice: None,
            detected_clis: None,
            onboarding_connecting: None,
            custom_models: models::load_custom_models(),
            discovered_models: models::load_discovered_models(),
            pinned_ai_keys: orchestrator_runtime::pinned_ais::load(),
            models_syncing: false,
            benchmarks: router::load_benchmarks(),
            bench_running: false,
            bench_notice: None,
            bench_outcomes: Vec::new(),
            model_value_task: None,
            turn_started_at: HashMap::new(),
            first_delta_at: HashMap::new(),
            last_tool_at: HashMap::new(),
            last_event_at_by_run: HashMap::new(),
            watchdog_killed_runs: HashSet::new(),
            long_run_retry_counts: HashMap::new(),
            toggled_plan_parts: HashSet::new(),
            cached_git_diff_stat: HashMap::new(),
            last_cumulative_usage: HashMap::new(),
            turn_model_ids: HashMap::new(),
            effort_choice: match &new_chat_model {
                Some(model) => saved_effort(model.effort.as_deref()),
                None => saved_effort(Some(&saved_settings.effort)),
            },
            new_chat_model,
            default_access: saved_access,
            access: saved_access,
            browser: saved_settings.browser,
            pc_control: saved_settings.pc_control,
            browser_allowlist_input,
            computer_control_notice: None,
            lean_mcp: saved_settings.lean_mcp,
            cloud_no_mcp: false,
            header_panel_menu_scroll: ScrollHandle::new(),
            caveman_mode: saved_settings.caveman_mode,
            isolate_next_chat_worktree: saved_settings.isolate_next_chat_worktree,
            worktree_diff_open: false,
            worktree_diff_summary: None,
            worktree_status_msg: None,
            attachments: restored_materials.files,
            code_quotes: restored_materials.quotes,
            handoff_preview_open: false,
            handoff_disabled_sections: HashSet::new(),
            diff_viewed_files: HashSet::new(),
            diff_show_all_repo: false,
            diff_split_view: false,
            diff_multibuffer_mode: false,
            diff_multibuffer_hunks: Vec::new(),
            git_publish_entries: Vec::new(),
            git_publish_branch: String::new(),
            git_publish_branches: Vec::new(),
            git_new_branch_input: cx.new(|cx| {
                InputState::new(window, cx).placeholder(crate::i18n::t(
                    "feature/my-branch…",
                    "feature/mi-rama…",
                ))
            }),
            local_history_entries: Vec::new(),
            git_publish_base: "main".into(),
            git_publish_title: cx.new(|cx| {
                InputState::new(window, cx).placeholder(crate::i18n::t(
                    "Commit or Pull Request title…",
                    "Título del commit o Pull Request…",
                ))
            }),
            git_publish_body: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder(crate::i18n::t("PR description…", "Descripción del PR…"))
            }),
            git_publish_draft_pr: false,
            git_publish_busy: false,
            git_publish_notice: None,
            active_preset_id: None,
            active_preset_instructions: None,
            mcp_profile: saved_settings.mcp_profile,
            blind_compare: None,
            blind_compare_prompt: cx.new(|cx| {
                InputState::new(window, cx).placeholder(crate::i18n::t(
                    "Prompt to blind-compare 2 models…",
                    "Prompt para comparar 2 modelos a ciegas…",
                ))
            }),
            diff_line_comments: Vec::new(),
            diff_comment_target: None,
            diff_comment_input: cx.new(|cx| {
                InputState::new(window, cx).placeholder(crate::i18n::t(
                    "Comment on this line…",
                    "Comentario sobre esta línea…",
                ))
            }),
            pending_attachments: 0,
            attach_notice: None,
            remote: if skills::app_data_dir().join("remote_enabled").exists() { orchestrator_runtime::remote_server::Remote::start().ok() } else { None },
            remote_snapshot_fp: None,
            processed_remote_prompt_ids: std::collections::VecDeque::new(),
            remote_address,
            remote_pairing: None,
            remote_notice: None,
            remote_qr_force_4g: false,
            equipos_show_cloud_login: false,
            equipos_show_advanced: false,
            relay_probe_busy: false,
            relay_probe_result: None,
            remote_trusted_code: false,
            remote_profile: None,
            peers,
            copied_turn: None,
            copied_subagent: None,
            turn_checks: HashMap::new(),
            turn_verify_auto_retries: HashMap::new(),
            expanded_user_turns: HashSet::new(),
            expanded_subagent_stacks: HashSet::new(),
            prompt_opt_notice: None,
            delegated: Vec::new(),
            agent_timers: Vec::new(),
            active_processes: Vec::new(),
            pending_approvals: Vec::new(),
            subagent_cache: HashMap::new(),
            subagent_md_cache: HashMap::new(),
            subagent_steers: HashMap::new(),
            subagent_steer_input,
            _subagent_steer_sub,
            subagent_expanded_sections: HashSet::new(),
            subagent_view: None,
            subagent_views: HashMap::new(),
            turn_run_ids: HashMap::new(),
            command_output: String::new(),
            compact_busy: false,
            last_stream_save: std::time::Instant::now(),
            game_mode: initial_game_mode,
            game_mode_routing: initial_game_mode_routing,
            diff_loading: false,
            diff_files: Vec::new(),
            diff_selected_lines: Vec::new(),
            diff_selected_truncated: false,
            diff_selected_limit: 140,
            diff_file_loading: false,
            diff_seq: 0,
            diff_file_seq: 0,
            diff_status_note: None,
            diff_review_running: false,
            diff_review_model: None,
            diff_review_result: None,
            diff_review_error: None,
            working_dir,
            workspace_entries,
            workspace_entity_index: std::sync::Arc::new(
                orchestrator_runtime::predictive::WorkspaceEntityIndex::default(),
            ),
            nested_repos: Vec::new(),
            workspace_repo_commands: Vec::new(),
            workspace_crates: Vec::new(),
            workspace_recent_symbols: Vec::new(),
            autocomplete: None,
            inline_ghost_suggestion: None,
            inline_ghost_from_curated: false,
            inline_ghost_tier: None,
            dismissed_ghost_prefix: None,
            last_autocorrect: None,
            ignored_autocorrects: HashSet::new(),
            last_ghost_text: String::new(),
            last_ghost_cursor: 0,
            ghost_reject_recorded_for_word: false,
            prediction_index_cache: std::sync::Mutex::new(None),
            prompt_input,
            chat_list_state: {
                let state = gpui::ListState::new(0, gpui::ListAlignment::Top, px(280.));
                state.set_follow_mode(gpui::FollowMode::Tail);
                state
            },
            chat_list_key: None,
            rendered_thread: None,
            theme_group: None,
            active_modal: None,
            modal_focus: cx.focus_handle().tab_index(isize::MIN),
            modal_end: cx.focus_handle().tab_index(isize::MAX),
            modal_return_focus: None,
            account_tab: AgentKind::ClaudeCode,
            account_tab_grok: false,
            account_busy: None,
            account_choice: saved_account_choice,
            account_list: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            account_telemetry: [None, None, None, None],
            accounts_refresh_in_flight: false,
            last_accounts_refresh_at: [None, None, None, None],
            quota_dirty: false,
            account_notice: None,
            agy_code_input,
            _agy_code_sub,
            agy_login_status: accounts::agy_login_status(),
            agy_login_handled_gen: 0,
            agy_clipboard_baseline: None,
            agy_last_auto_code: None,
            user_profile: orchestrator_runtime::user_profile::load_user_profile(),
            avatar_revision: 0,
            profile_initial_values: Default::default(),
            profile_login_expanded: false,
            profile_name_input,
            profile_email_input,
            profile_notice: None,
            profile_section: ProfileSection::Identity,
            license_state,
            license_key_input,
            license_busy: false,
            license_notice: None,
            available_update: None,
            update_banner_dismissed: false,
            notice_timers: HashMap::new(),
            vpn_setup_notified: false,
            update_check_status: None,
            checking_update: Default::default(),
            update_installing: false,
            staged_update: None,
            auto_update_enabled: orchestrator_runtime::updater::auto_update_enabled(),
            running_exe_stamp: orchestrator_runtime::updater::capture_running_exe_stamp(),
            disk_binary_pending_confirm: None,
            disk_binary_updated: false,
            workspace_saved_for_exit: false,
            cloud_config,
            cloud_session,
            cloud_busy: false,
            cloud_notice: None,
            cloud_show_config: false,
            cloud_auth_mode: 0,
            cloud_otp_sent: false,
            cloud_email_input,
            cloud_password_input,
            cloud_otp_input,
            cloud_sb_url_input,
            cloud_sb_key_input,
            privacy_config,
            privacy_show_json: false,
            privacy_json_preview: String::new(),
            privacy_notice: None,
            last_cloud_announce: None,
            last_telemetry_check: None,
            sidebar_menu_open: false,
            sidebar_menu_scroll: ScrollHandle::new(),
            modal_menu_scroll: ScrollHandle::new(),
            accessibility_scroll: ScrollHandle::new(),
            sidebar_menu_section: Some("system"),
            sidebar_menu_collapsed_groups: HashSet::from(["inboxes", "help"]),
            welcome_scroll: ScrollHandle::new(),
            composer_dock_anim_seq: 0,
            composer_dock_anim_at: None,
            transitions_seeded: false,
            prev_sidebar_open: sidebar_open,
            sidebar_anim_at: None,
            prev_right_panel_open: right_panel_open,
            right_panel_anim_at: None,
            prev_right_panel_mode: 0,
            right_panel_tab_seq: 0,
            prev_sidebar_menu_open: false,
            sidebar_menu_anim_seq: 0,
            prev_active_modal: None,
            modal_anim_seq: 0,
            modal_standalone: false,
            compact_modal_menu_open: false,
            modal_rail_collapsed: false,
            settings_search_input,
            _settings_search_sub,
            prev_view_key: (None, None),
            view_anim_seq: 0,
            view_anim_at: None,
            github_user: None,
            bridge_state: bridges::load_state(),
            custom_bridges: bridges::load_custom_bridges(),
            bridge_edit: None,
            bridge_input: None,
            bridge_notice: None,
            bridge_category_filter: None,
            bridge_search_input,
            _bridge_search_sub,
            show_new_bridge_form: false,
            new_bridge_name,
            new_bridge_cmd,
            new_bridge_args,
            new_model_engine: AgentKind::OpenCode,
            new_model_id,
            new_model_label,
            new_model_hint,
            model_search_input,
            quick_search_input,
            palette_input,
            model_provider_tab: None,
            model_picker_browse: false,
            model_picker_options: false,
            model_specialty_filter: None,
            model_notice: None,
            skills: skills_list,
            skill_filter_category: None,
            skill_search_input,
            _skill_search_sub,
            autocomplete_usage: orchestrator_runtime::autocomplete_usage::AutocompleteUsage::default(),
            skill_notice: None,
            show_new_skill_form: false,
            new_skill_name,
            new_skill_desc,
            new_skill_body,
            history_items: Vec::new(),
            history_loading: false,
            history_filter: HistoryFilter::All,
            voice_recorder: None,
            voice_base_draft: String::new(),
            voice_target_hub: false,
            voice_busy: false,
            voice_error: None,
            live_voice: live_voice_ui::LiveVoiceUiState::new(window, cx),
            dive_in: dive_in_ui::DiveInUiState::new(),
            bug_logs: Vec::new(),
            bug_copied: false,
            bug_copied_id: None,
            inbox: Default::default(),
            bug_notice: None,
            bug_sending: false,
            bug_sent_ok: false,
            bug_note_input,
            expanded_bug_ids: HashSet::new(),
            bug_filter: None,
            bug_search_input,
            _bug_search_sub,
            bug_group_dupes: true,
            unseen_bug_count: 0,
            expanded_failures: HashSet::new(),
            ui_jank_state: std::cell::RefCell::new((std::time::Instant::now(), 0, 0, 0)),
            ui_jank_breaker: std::cell::RefCell::new(crate::usage_ring::UiJankCircuitBreaker::default()),
            delegation_logged: HashSet::new(),
            pair_check: PairCheck::Idle,
            pair_origin: None,
            usage_per_model: initial_usage,
            pending_usage: HashMap::new(),
            usage_events: Vec::new(),
            usage_period: accounts::UsagePeriod::Day,
            usage_tab: UsageModalTab::Quotas,
            bridges_category_filter: BridgesCategoryFilter::All,
            models_modal_tab: ModelsModalTab::Discovered,
            dive_in_modal_tab: DiveInModalTab::CursorVoice,
            projects_modal_tab: ProjectsModalTab::GeneralModel,
            benchmarks_modal_tab: BenchmarksModalTab::RankingRouter,
            bugs_modal_tab: BugsModalTab::Incidents,
            spaces_modal_tab: SpacesModalTab::Modes,
            session_started_utc: chrono::Utc::now().timestamp(),
            usage_breakdown_scope: BreakdownScope::CurrentSession,
            right_panel_breakdown_scope: BreakdownScope::CurrentSession,
            peer_stats: Vec::new(),
            telemetry_events: Vec::new(),
            eval_cases: Vec::new(),
            split_thread: None,
            vpn_info: VpnTunnelInfo::default(),
            vpn_policy: VpnGuardPolicy::Disabled,
            vpn_routing: orchestrator_runtime::proton_vpn::vpn_routing_config(),
            vpn_banner: None,
            vpn_banner_task: None,
            _event_bridge_task,
            _auto_resume_task,
            _remote_action_task: None,
            draft_save_task: None,
            draft_was_empty: restored_input_text.trim().is_empty(),
            copy_parts_cache: std::cell::RefCell::new(HashMap::new()),
            folder_usable_cache: std::cell::RefCell::new(HashMap::new()),
            folder_usable_probing: std::cell::RefCell::new(HashSet::new()),
            sidebar_cache: sidebar_cache::SidebarProjectionCache::new(),
            steps_scroll_handles: std::cell::RefCell::new(HashMap::new()),
            _input_sub,
            _keystroke_sub,
            _model_search_sub,
            renaming_thread: None,
            hovered_sidebar_row: None,
            hovered_folder_ix: None,
            hovered_section_ix: None,
            hovered_user_turn: None,
            hovered_queue_item: None,
            timeline_selection: Default::default(),
            timeline_hovered: false,
            timeline_hover_slot: None,
            timeline_focus,
            timeline_keyboard_turn: None,
            timeline_menu_hovered: false,
            timeline_close_task: None,
            timeline_ux: Default::default(),
            failover_attempted_turns: HashSet::new(),
            engine_fail_cooldowns: [None, None, None, None],
            expanded_folder_all: HashSet::new(),
            show_all_recents: false,
            recents_collapsed,
            sidebar_more_open,
            sidebar_archived_open,
            todos,
            trashed_projects,
            todo_title_input,
            _todo_title_sub,
            todo_selected_project: None,
            todo_selected_chat: None,
            todo_link_picker_for: None,
            todo_undo: None,
            project_hub_todo_input,
            _project_hub_todo_sub,
            project_hub_todo_target_chat: None,
            chat_todo_input,
            _chat_todo_sub,
            chat_tasks_collapsed: HashSet::new(),
            chat_tasks_force_open: HashSet::new(),
            sidebar_width,
            sidebar_drag_preview: None,
            sidebar_auto_collapsed: false,
            last_viewport_w: 0.0,
            right_panel_width,
            right_panel_drag_preview: None,
            tasks_jsonl_mtimes: HashMap::new(),
            cockpit_repo_root: None,
            pending_md_break: HashSet::new(),
            pending_steer_attachments: HashMap::new(),
            rename_thread_input,
            _rename_thread_sub,
            renaming_section: None,
            rename_section_input,
            _rename_section_sub,
            adding_section: false,
            new_section_input,
            _new_section_sub,
            assistant_bots,
            bot_name_input,
            bot_tagline_input,
            bot_persona_input,
            bot_notice: None,
            bot_form_scroll: Default::default(),
            pixel_pets_open: false,
            creating_bot: false,
            bot_links_open: false,
            bot_original_links: Default::default(),
            bot_draft: Default::default(),
            #[cfg(target_os = "linux")]
            embedded_pet: None,
            #[cfg(target_os = "linux")]
            embedded_profiles: HashSet::new(),
            desktop_pets: HashMap::new(),
            roblox_explorer,
            colab_status: orchestrator_runtime::colab_runner::cached_status_snapshot(),
            colab_busy: false,
            colab_notice: None,
            colab_guide_open: false,
            active_relays: Vec::new(),
            view_islands: view_islands::ViewIslands::new(cx),
        };
        app.load_space_fields(window, cx);
        if app.spaces.current().mode.is_simple()
            && app.active_thread.is_none()
            && (!is_general_chat_dir(&app.working_dir) || !usable_working_dir(&app.working_dir))
        {
            app.working_dir = app.space_chat_dir();
        }
        app.restore_bot_threads();
        app.restore_companions(window, cx);
        if consumed_pending_relinks {
            app.save_workspace_snapshot();
        }
        let onboarding_done = orchestrator_runtime::skills::app_data_dir().join("onboarding_done.json");
        if !onboarding_done.exists() && app.threads.is_empty() {
            if !has_saved_ws {
                // First run starts calm & distraction-free (no empty sidebar/dev chrome)
                // and checks installed CLIs asynchronously off the UI thread.
                app.simple_mode = true;
                app.auto_mode = app.coordinator_mode;
                app.sidebar_open = false;

            }
            app.active_modal = Some(ActiveModal::Onboarding);
            orchestrator_runtime::updater::mark_current_version_seen();
        } else if !crate::showcase_mode() && orchestrator_runtime::updater::should_show_whats_new() {
            orchestrator_runtime::updater::mark_current_version_seen();
            app.active_modal = Some(ActiveModal::WhatsNew);
        }
        if let Some(active_tid) = app.active_thread {
            app.ensure_thread_images_indexed_async(active_tid, cx);
        }
        // Hydrate heavy disk/JSONL/directory state off the UI thread right after the first frame
        // paints so startup never freezes on Windows, macOS, or Linux.
        let hydrate_dir = app.working_dir.clone();
        cx.spawn(async move |weak_self, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(60))
                .await;
            let bg_dir = hydrate_dir.clone();
            let (
                entries,
                skills_list,
                nested_repos,
                workspace_crates,
                workspace_repo_commands,
                pinned,
                timers,
                claude_profiles,
                codex_profiles,
                bug_logs,
                usage_events,
                telemetry_events,
                eval_cases,
                repo_root,
                autocomplete_usage,
            ) = cx
                .background_executor()
                .spawn(async move {
                    let autocomplete_usage =
                        orchestrator_runtime::autocomplete_usage::AutocompleteUsage::load();
                    // Pre-warm ES/EN lexicons off the UI thread so the first keypress has zero stall.
                    let _ = orchestrator_runtime::predictive::es_lexicon::is_known_spanish_word("hola");
                    let _ = orchestrator_runtime::predictive::en_lexicon::is_known_english_word("hello");
                    let entries = scan_workspace_entries(&bg_dir);
                    let skills_list = skills::discover_skills(&bg_dir);
                    let nested_repos = detect_nested_repos(&bg_dir);
                    let workspace_crates = orchestrator_runtime::predictive::WorkspaceEntityIndex::detect_workspace_crates(&bg_dir);
                    let workspace_repo_commands = orchestrator_runtime::predictive::WorkspaceEntityIndex::detect_repo_commands(&bg_dir);
                    let mut pinned: HashSet<PathBuf> = HashSet::new();
                    for p in pinned_project_candidates {
                        if orchestrator_runtime::project_config::load_project_config(&p).pinned {
                            pinned.insert(p);
                        }
                    }
                    let timers = orchestrator_runtime::timers::list_timers(None);
                    let claude_profiles = accounts::list_profiles(AgentKind::ClaudeCode);
                    let codex_profiles = accounts::list_profiles(AgentKind::CodexCli);
                    let bug_logs: Vec<BugReportEntry> = orchestrator_runtime::diagnostics::load_recent(80)
                        .into_iter()
                        .filter_map(|mut diag| {
                            diag.category = orchestrator_runtime::diagnostics::reclassify(&diag)?;
                            diag.turn_prompt = clip_chars(diag.turn_prompt.trim(), 300);
                            Some(diag)
                        })
                        .rev()
                        .enumerate()
                        .map(|(ix, diag)| BugReportEntry { id: usize::MAX - ix, kind: None, diag })
                        .collect();
                    let usage_events = accounts::load_usage_events();
                    let mut telemetry_events = orchestrator_runtime::telemetry::load_events();
                    if telemetry_events.len() > 500 {
                        let excess = telemetry_events.len() - 500;
                        telemetry_events.drain(..excess);
                    }
                    let eval_cases = orchestrator_runtime::telemetry::load_eval_cases();
                    let repo_root = bridges::detect_cockpit_repo_root();
                    (
                        entries,
                        skills_list,
                        nested_repos,
                        workspace_crates,
                        workspace_repo_commands,
                        pinned,
                        timers,
                        claude_profiles,
                        codex_profiles,
                        bug_logs,
                        usage_events,
                        telemetry_events,
                        eval_cases,
                        repo_root,
                        autocomplete_usage,
                    )
                })
                .await;
            let _ = weak_self.update(cx, |this, cx| {
                if this.autocomplete_usage.phrases.is_empty()
                    && this.autocomplete_usage.lm_stats().0 == 0
                {
                    this.autocomplete_usage = autocomplete_usage;
                }
                if this.working_dir == hydrate_dir {
                    this.workspace_entries = entries;
                    if this.skills.is_empty() {
                        this.skills = skills_list;
                    }
                    this.nested_repos = nested_repos;
                    this.workspace_crates = workspace_crates;
                    this.workspace_repo_commands = workspace_repo_commands;
                }
                this.pinned_projects.extend(pinned);
                this.rebuild_workspace_entity_index();
                if this.agent_timers.is_empty() {
                    this.agent_timers = timers;
                }
                if this.account_list[0].is_empty() {
                    this.account_list[0] = claude_profiles;
                }
                if this.account_list[1].is_empty() {
                    this.account_list[1] = codex_profiles;
                }
                for slot in 0..2 {
                    if let Some(ref chosen) = this.account_choice[slot]
                        && !this.account_list[slot].iter().any(|p| p == chosen)
                    {
                        this.account_choice[slot] = None;
                    }
                }
                if this.bug_logs.is_empty() {
                    this.bug_logs = bug_logs;
                }
                if this.usage_events.is_empty() {
                    this.usage_events = usage_events;
                } else {
                    let mut merged = usage_events;
                    merged.extend(std::mem::take(&mut this.usage_events));
                    this.usage_events = merged;
                }
                if this.telemetry_events.is_empty() {
                    this.telemetry_events = telemetry_events;
                } else {
                    let mut merged = telemetry_events;
                    merged.extend(std::mem::take(&mut this.telemetry_events));
                    if merged.len() > 500 {
                        let excess = merged.len() - 500;
                        merged.drain(..excess);
                    }
                    this.telemetry_events = merged;
                }
                if this.eval_cases.is_empty() {
                    this.eval_cases = eval_cases;
                }
                if this.cockpit_repo_root.is_none() {
                    this.cockpit_repo_root = repo_root;
                }
                cx.notify();
            });
        })
        .detach();
        // Stagger external CLI & network startup probes across Windows, macOS, and Linux so
        // launching Cockpit never spawns a T=0 storm of concurrent CLI/MCP child processes.
        let showcase = crate::showcase_mode();
        cx.spawn(async move |weak_self, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let ok = weak_self
                .update(cx, |this, cx| {
                    if !showcase {
                        this.orchestrator.vpn_refresh();
                    }
                    this.check_for_updates(false, cx);
                })
                .is_ok();
            if !ok || showcase {
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let defer_for_vpn = weak_self
                .read_with(cx, |this, _| {
                    let has_embedded_vpn_profile = !this
                        .vpn_info
                        .service_status
                        .available_profiles
                        .is_empty();
                    this.vpn_info.state != orchestrator_core::VpnConnectionState::Connected
                        && (matches!(
                            this.vpn_info.state,
                            orchestrator_core::VpnConnectionState::Unknown
                                | orchestrator_core::VpnConnectionState::Connecting
                        ) || (has_embedded_vpn_profile
                            && this.vpn_info.state
                                != orchestrator_core::VpnConnectionState::Error))
                })
                .unwrap_or(false);
            if defer_for_vpn {
                // Embedded WireGuard profile is configured for auto-connect (or still settling):
                // avoid racing Claude/network telemetry into `Connecting`; if VPN reaches
                // `Connected`, RuntimeEvent::Vpn(StatusUpdated) fires telemetry immediately.
                cx.background_executor()
                    .timer(Duration::from_millis(4500))
                    .await;
            }
            if weak_self
                .update(cx, |this, cx| {
                    let already_probed = this.accounts_refresh_in_flight
                        || this.last_accounts_refresh_at.iter().any(|ts| ts.is_some());
                    if !already_probed {
                        this.refresh_all_accounts_telemetry(cx);
                    }
                })
                .is_err()
            {
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(2000))
                .await;
            if weak_self
                .update(cx, |this, cx| {
                    this.check_new_clis(cx);
                })
                .is_err()
            {
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(2500))
                .await;
            let _ = weak_self.update(cx, |this, cx| {
                this.sync_discovered_models_async(cx);
            });
            // Note: Do NOT auto-start macOS CoreAudio system-audio tap (`timeline-tap`) at
            // launch — keeping an aggregate HAL tap alive holds `PreventUserIdleSystemSleep`
            // and burns ~6% `coreaudiod` CPU + continuous GPU wakeups on battery.
        })
        .detach();
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        cx.spawn(async move |weak, cx| {
            let mut overlay_visible = false;
            let mut last_inactive_stamp = None;
            let mut last_failed_live_stamp = None;
            loop {
                if weak.upgrade().is_none() {
                    if overlay_visible {
                        cx.update(|_| {
                            orchestrator_runtime::pc_overlay::hide_native_overlay_on_main_thread();
                        });
                    }
                    break;
                }
                if overlay_visible {
                    let active = match weak.update(cx, |_, _| {
                        orchestrator_runtime::pc_overlay::sync_native_overlay_on_main_thread()
                    }) {
                        Ok(active) => active,
                        Err(_) => {
                            cx.update(|_| {
                                orchestrator_runtime::pc_overlay::hide_native_overlay_on_main_thread();
                            });
                            break;
                        }
                    };
                    overlay_visible = active;
                    if !active {
                        last_inactive_stamp = None;
                        last_failed_live_stamp = None;
                    }
                    let sleep_ms = if overlay_visible { 33 } else { 180 };
                    cx.background_executor()
                        .timer(Duration::from_millis(sleep_ms))
                        .await;
                    continue;
                }

                // Keep all idle disk/metadata checks off the GPUI main thread so macOS App Nap
                // and deep CPU C-states remain undisturbed when Dive In Mode is inactive.
                let (is_live, next_inactive, cur_stamp) = cx
                    .background_executor()
                    .spawn(async move {
                        let mut stamp = last_inactive_stamp;
                        let live = orchestrator_runtime::pc_overlay::PcControlState::background_probe_is_live(
                            &mut stamp,
                        );
                        let cur = live
                            .then(orchestrator_runtime::pc_overlay::PcControlState::current_file_stamp)
                            .flatten();
                        (live, stamp, cur)
                    })
                    .await;
                last_inactive_stamp = next_inactive;

                if is_live {
                    if cur_stamp.is_none() || cur_stamp != last_failed_live_stamp {
                        let active = match weak.update(cx, |_, _| {
                            orchestrator_runtime::pc_overlay::sync_native_overlay_on_main_thread()
                        }) {
                            Ok(active) => active,
                            Err(_) => break,
                        };
                        overlay_visible = active;
                        if active {
                            last_failed_live_stamp = None;
                        } else {
                            last_failed_live_stamp = cur_stamp;
                        }
                    }
                    let sleep_ms = if overlay_visible { 33 } else { 180 };
                    cx.background_executor()
                        .timer(Duration::from_millis(sleep_ms))
                        .await;
                } else {
                    last_failed_live_stamp = None;
                    cx.background_executor()
                        .timer(Duration::from_millis(2000))
                        .await;
                }
            }
        })
        .detach();
        if app.remote.is_some() {
            app.ensure_remote_action_wakeup(cx);
            app.publish_remote_snapshot_if_due(cx);
        }
        app.boot_recover_chat_relays(cx);
        app.sync_tray_attention_badge();
        app
    }

}
