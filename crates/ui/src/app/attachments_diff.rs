//! Gestión de adjuntos, modelos/habilidades personalizados y carga de diffs Git.

use super::*;

impl AgentCockpitApp {
    pub(in crate::app) fn attach_files_dialog(&mut self, cx: &mut Context<Self>) {
        let owner = self.composers.owner.clone();
        self.pending_attachments += 1;
        cx.notify();
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Adjuntar imágenes o archivos".into()),
        });
        cx.spawn(async move |weak, cx| {
            let selection = rx.await;
            let _ = weak.update(cx, |this, cx| {
                this.pending_attachments -= 1;
                if let Ok(Ok(Some(paths))) = selection {
                    this.stage_for_owner(owner, paths.into_iter().map(AttachmentSource::Path).collect(), cx);
                }
                cx.notify();
            });
        }).detach();
    }

    #[allow(dead_code)]
    pub(in crate::app) fn paste_clipboard_attachments(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(item) = cx.read_from_clipboard() else {
            return false;
        };
        self.stage_clipboard_attachments(&item, cx)
    }

    pub(in crate::app) fn stage_clipboard_attachments(&mut self, item: &gpui::ClipboardItem, cx: &mut Context<Self>) -> bool {
        const LONG_PASTE_BYTES: usize = 4_000;
        const LONG_PASTE_LINES: usize = 80;
        let mut sources = Vec::new();
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(img) => sources.push(AttachmentSource::ClipboardImage(img.bytes.clone())),
                ClipboardEntry::ExternalPaths(ext) => sources.extend(ext.0.iter().cloned().map(AttachmentSource::Path)),
                ClipboardEntry::String(s) => {
                    let txt = s.text();
                    if txt.len() >= LONG_PASTE_BYTES
                        || txt.as_bytes().iter().filter(|&&b| b == b'\n').count() >= LONG_PASTE_LINES
                    {
                        sources.push(AttachmentSource::ClipboardText(txt.to_string()));
                    }
                }
            }
        }
        if sources.is_empty() {
            return false;
        }
        self.stage_attachments(sources, cx);
        true
    }

    pub(in crate::app) fn drop_external_paths(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        self.stage_attachments(paths.0.iter().cloned().map(AttachmentSource::Path).collect(), cx);
    }

    pub(in crate::app) fn stage_attachments(&mut self, sources: Vec<AttachmentSource>, cx: &mut Context<Self>) {
        self.stage_for_owner(self.composers.owner.clone(), sources, cx);
    }

    fn stage_for_owner(&mut self, owner: drafts::Owner, sources: Vec<AttachmentSource>, cx: &mut Context<Self>) {
        if sources.is_empty() {
            return;
        }
        self.pending_attachments += 1;
        if owner == self.composers.owner {
            self.attach_notice = None;
        }
        cx.notify();
        let work = cx.background_executor().spawn(async move {
            sources.into_iter().map(|source| match source {
                AttachmentSource::Path(path) => attachments::stage_file_path(&path),
                AttachmentSource::ClipboardImage(bytes) => attachments::stage_image_bytes(&bytes, "captura"),
                AttachmentSource::ClipboardText(text) => attachments::stage_text_bytes(&text, "texto-pegado"),
            }).collect::<Vec<_>>()
        });
        cx.spawn(async move |weak, cx| {
            let results = work.await;
            let _ = weak.update(cx, |this, cx| {
                this.pending_attachments -= 1;
                if let Some(files) = owner.files_mut(
                    &this.composers.owner, &mut this.attachments, &mut this.threads, &mut this.composers.files,
                ) {
                    for result in results {
                        match result {
                            Ok(item) => files.push(item),
                            Err(error) if owner == this.composers.owner => this.attach_notice = Some(error),
                            Err(_) => {}
                        }
                    }
                }
                this.schedule_draft_write(false, cx);
                cx.notify();
            });
        }).detach();
    }

    pub(in crate::app) fn reduce_attachment(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(item) = self.attachments.iter().find(|item| item.path == path).cloned() else {
            return;
        };
        let owner = self.composers.owner.clone();
        self.pending_attachments += 1;
        self.attach_notice = None;
        cx.notify();
        let work = cx.background_executor().spawn(async move {
            (attachments::reduce_image(&item), item.path)
        });
        cx.spawn(async move |weak, cx| {
            let (result, original) = work.await;
            let _ = weak.update(cx, |this, cx| {
                this.pending_attachments -= 1;
                match result {
                    Ok(Some(copy)) => {
                        if let Some(files) = owner.files_mut(
                            &this.composers.owner, &mut this.attachments, &mut this.threads, &mut this.composers.files,
                        ) && let Some(item) = files.iter_mut().find(|item| item.path == original) {
                            *item = copy;
                            this.schedule_draft_write(false, cx);
                        }
                    }
                    _ if owner != this.composers.owner => {}
                    Ok(None) => this.attach_notice = Some(crate::i18n::t("The image is already 1600 px or smaller.", "La imagen ya tiene 1600 px o menos.").into()),
                    Err(error) => this.attach_notice = Some(error),
                }
                cx.notify();
            });
        }).detach();
    }

    pub(in crate::app) fn save_new_custom_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.new_model_id.read(cx).value().trim().to_string();
        let raw_label = self.new_model_label.read(cx).value().trim().to_string();
        let hint = self.new_model_hint.read(cx).value().trim().to_string();
        if id.is_empty() {
            self.model_notice = Some(crate::i18n::t("Enter the exact model ID", "Escribe el ID exacto del modelo").into());
            cx.notify();
            return;
        }
        let label = if raw_label.is_empty() {
            id.clone()
        } else {
            raw_label
        };
        match models::upsert_custom_model(CustomModel {
            id: id.clone(),
            label: label.clone(),
            kind: self.new_model_engine,
            hint: if hint.is_empty() {
                "Personalizado".into()
            } else {
                hint
            },
        }) {
            Ok(()) => {
                self.custom_models = models::load_custom_models();
                self.new_model_id.update(cx, |i, cx| i.set_value("", window, cx));
                self.new_model_label.update(cx, |i, cx| i.set_value("", window, cx));
                self.new_model_hint.update(cx, |i, cx| i.set_value("", window, cx));
                let all = self.available_models();
                if let Some(ix) = all
                    .iter()
                    .position(|m| m.kind == self.new_model_engine && m.id == id)
                {
                    self.set_model_selection(Some(ix), false, None);
                }
                self.model_notice = Some(crate::i18n::format_text!("Model `{label}` added and selected.", "Modelo `{label}` añadido y seleccionado."));
            }
            Err(e) => self.model_notice = Some(e),
        }
        cx.notify();
    }

    pub(in crate::app) fn remove_custom_model_action(&mut self, kind: AgentKind, id: String, cx: &mut Context<Self>) {
        match models::remove_custom_model(kind, &id) {
            Ok(_) => {
                self.custom_models = models::load_custom_models();
                self.model_notice = Some(crate::i18n::format_text!("Model `{id}` removed.", "Modelo `{id}` eliminado."));
            }
            Err(e) => self.model_notice = Some(e),
        }
        cx.notify();
    }

    pub(in crate::app) fn save_new_custom_skill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.new_skill_name.read(cx).value().trim().to_string();
        let desc = self.new_skill_desc.read(cx).value().trim().to_string();
        let body = self.new_skill_body.read(cx).value().trim().to_string();
        if name.is_empty() || body.is_empty() {
            self.skill_notice = Some(crate::i18n::t("Enter a name and instructions for the skill", "Escribe un nombre y las instrucciones de la skill").into());
            cx.notify();
            return;
        }
        match skills::create_custom_skill(&name, &desc, &body) {
            Ok(slug) => {
                self.skills = skills::discover_skills(&self.working_dir);
                self.show_new_skill_form = false;
                self.new_skill_name.update(cx, |i, cx| i.set_value("", window, cx));
                self.new_skill_desc.update(cx, |i, cx| i.set_value("", window, cx));
                self.new_skill_body.update(cx, |i, cx| i.set_value("", window, cx));
                self.skill_notice = Some(crate::i18n::format_text!("Skill `/{slug}` created and ready to use.", "Skill `/{slug}` creada y lista para usar."));
            }
            Err(e) => self.skill_notice = Some(e),
        }
        cx.notify();
    }

    pub(in crate::app) fn open_changes_diff(&mut self, cx: &mut Context<Self>) {
        if self.right_panel_open && !self.right_panel_menu_open && self.right_panel_changes_open {
            self.right_panel_changes_open = false;
            self.right_panel_open = false;
            cx.notify();
            return;
        }
        self.subagent_view = None;
        self.right_panel_menu_open = false;
        self.right_panel_media_open = false;
        self.right_panel_roblox_open = false;
        self.right_panel_terminal_open = false;
        self.right_panel_preview_open = false;
        self.right_panel_changes_open = true;
        self.right_panel_open = true;
        self.right_panel_tab_seq = self.right_panel_tab_seq.wrapping_add(1);
        self.refresh_changes_diff(cx);
    }

    pub(in crate::app) fn open_file_in_changes_panel(&mut self, file_path: Option<String>, cx: &mut Context<Self>) {
        if let Some(raw) = file_path {
            let root = self
                .active_thread_ref()
                .map(|t| {
                    t.working_dir
                        .to_string_lossy()
                        .replace('\\', "/")
                        .trim_start_matches("//?/")
                        .trim_end_matches('/')
                        .to_string()
                })
                .unwrap_or_default();
            let rel = super::subagent_panel::normalize_subagent_rel_path(&raw, &root);
            self.selected_change_file = Some(rel);
        }
        self.subagent_view = None;
        self.right_panel_menu_open = false;
        self.right_panel_media_open = false;
        self.right_panel_roblox_open = false;
        self.right_panel_terminal_open = false;
        self.right_panel_preview_open = false;
        self.right_panel_changes_open = true;
        self.right_panel_open = true;
        self.right_panel_tab_seq = self.right_panel_tab_seq.wrapping_add(1);
        self.refresh_changes_diff(cx);
    }

    pub(in crate::app) fn refresh_changes_diff(&mut self, cx: &mut Context<Self>) {
        self.diff_loading = true;
        self.diff_seq = self.diff_seq.wrapping_add(1);
        let seq = self.diff_seq;
        let dir = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        cx.notify();
        let task = cx.background_spawn(async move { load_git_changed_files(&dir) });
        cx.spawn(async move |weak_self, cx| {
            let (files, note) = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                if this.diff_seq != seq {
                    return;
                }
                this.diff_files = files;
                this.diff_status_note = note;
                this.diff_loading = false;
                let pick = this
                    .selected_change_file
                    .as_ref()
                    .and_then(|wanted| {
                        let norm = wanted.replace('\\', "/");
                        this.diff_files
                            .iter()
                            .find(|f| {
                                f.path == norm
                                    || f.path.ends_with(&norm)
                                    || norm.ends_with(f.path.as_str())
                            })
                            .map(|f| f.path.clone())
                    })
                    .or_else(|| this.diff_files.first().map(|f| f.path.clone()));
                this.selected_change_file = pick.clone();
                if let Some(path) = pick {
                    this.diff_selected_limit = 140;
                    this.load_selected_change_file_diff(path, cx);
                } else {
                    this.diff_selected_lines.clear();
                    this.diff_selected_truncated = false;
                    this.diff_file_loading = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::app) fn load_selected_change_file_diff(&mut self, file_path: String, cx: &mut Context<Self>) {
        self.diff_file_loading = true;
        self.diff_file_seq = self.diff_file_seq.wrapping_add(1);
        let seq = self.diff_file_seq;
        let limit = self.diff_selected_limit;
        let dir = self
            .active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone());
        cx.notify();
        let task = cx.background_spawn(async move { load_git_file_diff(&dir, &file_path, limit) });
        cx.spawn(async move |weak_self, cx| {
            let (lines, truncated) = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                if this.diff_file_seq != seq {
                    return;
                }
                this.diff_selected_lines = lines;
                this.diff_selected_truncated = truncated;
                this.diff_file_loading = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::app) fn toggle_bridge(&mut self, b: &'static Bridge, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = self.bridge_state.get(b.id).is_some_and(|s| s.enabled);
        if !enabled {
            if let Some(why) = bridges::missing_requirement(b) {
                self.bridge_notice = Some(format!("{}: {why}", b.name));
                cx.notify();
                return;
            }
            let has_value = self
                .bridge_state
                .get(b.id)
                .is_some_and(|s| !s.value.trim().is_empty());
            if bridges::needs_input(b) && !has_value {
                self.open_bridge_edit(b, window, cx);
                return;
            }
        }
        self.bridge_state.entry(b.id.to_string()).or_default().enabled = !enabled;
        self.persist_bridges();
        if !enabled
            && bridges::is_oauth_remote_bridge(b, &self.bridge_state)
            && !bridges::has_oauth_token(b.id)
            && let Some(oauth_url) = bridges::oauth_bridge_url(b)
        {
            self.connect_bridge_oauth_action(b.id, b.name, oauth_url, cx);
            return;
        }
        if self.bridge_notice.is_none() {
            self.bridge_notice = Some(format!(
                "{} {}",
                b.name,
                if enabled { "desactivado" } else { "activado" }
            ));
        }
        cx.notify();
    }

    pub(in crate::app) fn open_bridge_edit(&mut self, b: &'static Bridge, window: &mut Window, cx: &mut Context<Self>) {
        let label = match b.input {
            bridges::Input::Env { label, .. }
            | bridges::Input::OptionalEnv { label, .. }
            | bridges::Input::BearerHeader { label }
            | bridges::Input::Arg { label, .. } => label,
            bridges::Input::None => return,
        };
        let existing = self
            .bridge_state
            .get(b.id)
            .map(|s| s.value.clone())
            .unwrap_or_default();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(label));
        if !existing.is_empty() {
            input.update(cx, |i, cx| i.set_value(existing, window, cx));
        }
        input.update(cx, |i, cx| i.focus(window, cx));
        self.bridge_input = Some(input);
        self.bridge_edit = Some(b.id);
        cx.notify();
    }

    pub(in crate::app) fn save_bridge_edit(&mut self, cx: &mut Context<Self>) {
        if let (Some(id), Some(input)) = (self.bridge_edit, self.bridge_input.as_ref()) {
            let value = input.read(cx).value().to_string();
            let required = bridges::CATALOG
                .iter()
                .find(|b| b.id == id)
                .is_some_and(bridges::needs_input);
            if required && value.trim().is_empty() {
                self.bridge_notice = Some(crate::i18n::t("Enter a value first", "Introduce un valor primero").into());
            } else {
                let s = self.bridge_state.entry(id.to_string()).or_default();
                s.value = value.trim().to_string();
                s.enabled = true;
                self.persist_bridges();
                self.bridge_edit = None;
                self.bridge_input = None;
                if self.bridge_notice.is_none() {
                    self.bridge_notice = Some(crate::i18n::t("Saved and enabled", "Guardado y activado").into());
                }
            }
        }
        cx.notify();
    }

    // =========================================================================
    // Rendering: Integrated Desktop TitleBar + Logo + Controls
    // =========================================================================
}
