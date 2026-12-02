//! Acciones de `AgentCockpitApp` para controlar el Roblox Studio Explorer en vivo.

use super::super::*;
use super::state::{ExplorerMode, collect_fs_index, read_fs_dir};
use orchestrator_runtime::roblox_explorer::{self, WatchItem, WatchKind};

impl AgentCockpitApp {
    /// Devuelve el directorio de trabajo activo para el Explorador de archivos.
    pub(in crate::app) fn explorer_active_workspace(&self) -> PathBuf {
        self.active_thread_ref()
            .map(|t| t.working_dir.clone())
            .unwrap_or_else(|| self.working_dir.clone())
    }

    /// Alterna la apertura del panel derecho de Explorador (Archivos + Roblox Studio).
    pub(in crate::app) fn toggle_roblox_explorer_panel(&mut self, cx: &mut Context<Self>) {
        if self.right_panel_open && self.right_panel_roblox_open {
            self.right_panel_roblox_open = false;
            self.right_panel_open = false;
            cx.notify();
            return;
        }
        self.subagent_view = None;
        self.right_panel_changes_open = false;
        self.right_panel_media_open = false;
        self.right_panel_terminal_open = false;
        self.right_panel_preview_open = false;
        self.right_panel_roblox_open = true;
        self.right_panel_open = true;

        let active_ws = self.explorer_active_workspace();
        let needs_fs = self.roblox_explorer.fs_root != active_ws
            || !self.roblox_explorer.fs_children.contains_key(&active_ws)
            || self.roblox_explorer.fs_all_entries.is_empty();
        if needs_fs {
            self.explorer_refresh_fs(cx);
        }
        if self.roblox_explorer.mode == ExplorerMode::Roblox
            && self.roblox_explorer.root_nodes.is_empty()
            && !self.roblox_explorer.loading_paths.contains("")
        {
            self.roblox_explorer_refresh_all(cx);
        } else {
            cx.notify();
        }
    }

    /// Cambia el modo del panel Explorer entre `Archivos` y `Roblox`.
    pub(super) fn explorer_set_mode(&mut self, mode: ExplorerMode, cx: &mut Context<Self>) {
        if self.roblox_explorer.mode == mode {
            return;
        }
        self.roblox_explorer.mode = mode;
        match mode {
            ExplorerMode::Files => {
                let active_ws = self.explorer_active_workspace();
                if self.roblox_explorer.fs_root != active_ws
                    || self.roblox_explorer.fs_all_entries.is_empty()
                {
                    self.explorer_refresh_fs(cx);
                } else {
                    cx.notify();
                }
            }
            ExplorerMode::Roblox => {
                if self.roblox_explorer.root_nodes.is_empty()
                    && !self.roblox_explorer.loading_paths.contains("")
                {
                    self.roblox_explorer_refresh_all(cx);
                } else {
                    cx.notify();
                }
            }
        }
    }

    /// Recarga el árbol del workspace actual y su índice de búsqueda en segundo plano.
    pub(in crate::app) fn explorer_refresh_fs(&mut self, cx: &mut Context<Self>) {
        let root = self.explorer_active_workspace();
        let root_changed = self.roblox_explorer.fs_root != root;
        if root_changed {
            self.roblox_explorer.fs_root = root.clone();
            self.roblox_explorer.fs_expanded.clear();
            self.roblox_explorer.fs_children.clear();
            self.roblox_explorer.fs_all_entries.clear();
            self.roblox_explorer.fs_preview = None;
        }
        let show_hidden = self.roblox_explorer.fs_show_hidden;
        let expanded_dirs: Vec<PathBuf> = self.roblox_explorer.fs_expanded.iter().cloned().collect();
        self.roblox_explorer.fs_loading = true;
        cx.notify();

        let root_bg = root.clone();
        let task = cx.background_spawn(async move {
            let mut map = HashMap::new();
            let root_list = read_fs_dir(&root_bg, &root_bg, show_hidden);
            map.insert(root_bg.clone(), root_list);
            for dir in expanded_dirs {
                if dir.starts_with(&root_bg) && dir.is_dir() {
                    let list = read_fs_dir(&root_bg, &dir, show_hidden);
                    map.insert(dir, list);
                }
            }
            let all = collect_fs_index(&root_bg, show_hidden);
            (map, all)
        });

        cx.spawn(async move |weak_self, cx| {
            let (map, all) = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.fs_loading = false;
                if this.roblox_explorer.fs_root == root {
                    this.roblox_explorer.fs_children = map;
                    this.roblox_explorer.fs_all_entries = all;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Expande o contrae una carpeta del workspace cargando sus hijos bajo demanda.
    pub(super) fn explorer_toggle_fs_dir(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.roblox_explorer.fs_expanded.contains(&path) {
            self.roblox_explorer.fs_expanded.remove(&path);
            cx.notify();
            return;
        }
        self.roblox_explorer.fs_expanded.insert(path.clone());
        if self.roblox_explorer.fs_children.contains_key(&path) {
            cx.notify();
            return;
        }
        let root = self.roblox_explorer.fs_root.clone();
        let show_hidden = self.roblox_explorer.fs_show_hidden;
        let dir_bg = path.clone();
        let task = cx.background_spawn(async move { read_fs_dir(&root, &dir_bg, show_hidden) });
        cx.spawn(async move |weak_self, cx| {
            let list = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.fs_children.insert(path, list);
                cx.notify();
            });
        })
        .detach();
    }

    /// Carga una vista previa ligera (primeros 8 KB UTF-8) de un archivo del workspace.
    pub(super) fn explorer_preview_file(
        &mut self,
        path: PathBuf,
        rel_path: String,
        cx: &mut Context<Self>,
    ) {
        if self
            .roblox_explorer
            .fs_preview
            .as_ref()
            .is_some_and(|(p, _, _)| p == &path)
        {
            self.roblox_explorer.fs_preview = None;
            cx.notify();
            return;
        }
        let path_bg = path.clone();
        let task = cx.background_spawn(async move {
            use std::io::Read as _;
            let Ok(mut f) = std::fs::File::open(&path_bg) else {
                return "No se pudo leer este archivo.".to_string();
            };
            let mut buf = vec![0u8; 8192];
            let Ok(n) = f.read(&mut buf) else {
                return "Error al leer el contenido.".to_string();
            };
            buf.truncate(n);
            if buf.iter().take(512).any(|&b| b == 0) {
                return format!("Archivo binario ({n} bytes leídos). Usa «Abrir» para verlo en su app.");
            }
            let text = String::from_utf8_lossy(&buf).replace("\r\n", "\n");
            let mut clipped: String = text.lines().take(60).collect::<Vec<_>>().join("\n");
            if n == 8192 || text.lines().count() > 60 {
                clipped.push_str("\n… (vista previa recortada)");
            }
            clipped
        });
        cx.spawn(async move |weak_self, cx| {
            let snippet = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.fs_preview = Some((path, rel_path, snippet));
                cx.notify();
            });
        })
        .detach();
    }

    /// Abre un archivo o carpeta en el explorador / editor nativo del sistema operativo.
    pub(super) fn explorer_open_path_in_os(&self, path: &Path) {
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(path).spawn();
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("xdg-open").arg(path).spawn();
        }
    }

    /// Recarga la lista de instancias de Roblox Studio, DataModels y nodos raíz.
    pub(in crate::app) fn roblox_explorer_refresh_all(&mut self, cx: &mut Context<Self>) {
        if self.roblox_explorer.loading_paths.contains("") {
            return;
        }
        self.roblox_explorer.loading_paths.insert(String::new());
        self.roblox_explorer.error = None;
        let preferred_id = self.roblox_explorer.selected_studio_id.clone();
        let preferred_dm = self.roblox_explorer.datamodel_type.clone();
        let include_hidden = self.roblox_explorer.include_hidden_services;
        cx.notify();

        let task = cx.background_spawn(async move {
            let studios = roblox_explorer::list_studios()?;
            if studios.is_empty() {
                return Ok::<_, String>((studios, None, "Edit".to_string(), Vec::new()));
            }
            let chosen = preferred_id
                .as_deref()
                .and_then(|id| studios.iter().find(|s| s.id == id))
                .unwrap_or(&studios[0])
                .clone();
            let (focused, available) = roblox_explorer::get_studio_state(&chosen.id)
                .unwrap_or_else(|_| {
                    (
                        chosen.focused_datamodel.clone(),
                        chosen.available_datamodels.clone(),
                    )
                });
            let dm = if available.iter().any(|a| a == &preferred_dm) {
                preferred_dm
            } else {
                focused
            };
            let roots = roblox_explorer::fetch_children(&chosen.id, &dm, None, include_hidden)?;
            let mut updated_studios = studios;
            if let Some(slot) = updated_studios.iter_mut().find(|s| s.id == chosen.id) {
                slot.available_datamodels = available;
                slot.focused_datamodel = dm.clone();
            }
            Ok((updated_studios, Some(chosen.id), dm, roots))
        });

        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.loading_paths.remove("");
                match res {
                    Ok((studios, chosen_id, dm, roots)) => {
                        this.roblox_explorer.studio_online = !studios.is_empty();
                        this.roblox_explorer.studios = studios;
                        this.roblox_explorer.selected_studio_id = chosen_id;
                        this.roblox_explorer.datamodel_type = dm;
                        this.roblox_explorer.root_nodes = roots;
                        this.roblox_explorer.children_cache.clear();
                        this.roblox_explorer.expanded.clear();
                        this.roblox_explorer.remote_query = None;
                        this.roblox_explorer.remote_results.clear();
                        this.roblox_explorer.error = None;
                    }
                    Err(e) => {
                        this.roblox_explorer.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Cambia el DataModel activo (`Edit`, `Client` o `Server`) y recarga el árbol.
    pub(in crate::app) fn roblox_explorer_switch_datamodel(
        &mut self,
        dm: String,
        cx: &mut Context<Self>,
    ) {
        if self.roblox_explorer.datamodel_type == dm {
            return;
        }
        self.roblox_explorer.datamodel_type = dm;
        self.roblox_explorer.children_cache.clear();
        self.roblox_explorer.expanded.clear();
        self.roblox_explorer_refresh_all(cx);
    }

    /// Rota entre múltiples ventanas abiertas de Roblox Studio.
    pub(in crate::app) fn roblox_explorer_cycle_studio(&mut self, cx: &mut Context<Self>) {
        if self.roblox_explorer.studios.len() <= 1 {
            self.roblox_explorer_refresh_all(cx);
            return;
        }
        let cur = self.roblox_explorer.selected_studio_id.as_deref();
        let ix = cur
            .and_then(|id| self.roblox_explorer.studios.iter().position(|s| s.id == id))
            .unwrap_or(0);
        let next_ix = (ix + 1) % self.roblox_explorer.studios.len();
        self.roblox_explorer.selected_studio_id =
            Some(self.roblox_explorer.studios[next_ix].id.clone());
        self.roblox_explorer_refresh_all(cx);
    }

    /// Expande o contrae un nodo cargando sus hijos bajo demanda desde Studio.
    pub(in crate::app) fn roblox_explorer_toggle_node(
        &mut self,
        full_path: String,
        cx: &mut Context<Self>,
    ) {
        if self.roblox_explorer.expanded.contains(&full_path) {
            self.roblox_explorer.expanded.remove(&full_path);
            cx.notify();
            return;
        }
        self.roblox_explorer.expanded.insert(full_path.clone());
        if self.roblox_explorer.children_cache.contains_key(&full_path)
            || self.roblox_explorer.loading_paths.contains(&full_path)
        {
            cx.notify();
            return;
        }
        let Some(studio_id) = self.roblox_explorer.active_studio().map(|s| s.id.clone()) else {
            cx.notify();
            return;
        };
        let dm = self.roblox_explorer.datamodel_type.clone();
        self.roblox_explorer.loading_paths.insert(full_path.clone());
        self.roblox_explorer.error = None;
        cx.notify();

        let path_req = full_path.clone();
        let task = cx.background_spawn(async move {
            roblox_explorer::fetch_children(&studio_id, &dm, Some(&path_req), false)
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.loading_paths.remove(&full_path);
                match res {
                    Ok(kids) => {
                        this.roblox_explorer.children_cache.insert(full_path, kids);
                    }
                    Err(e) => {
                        this.roblox_explorer.expanded.remove(&full_path);
                        this.roblox_explorer.error = Some(e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Ejecuta una búsqueda profunda en todo el árbol del DataModel activo en Studio.
    pub(in crate::app) fn roblox_explorer_run_remote_search(&mut self, cx: &mut Context<Self>) {
        let query = self.roblox_explorer.filter_input.read(cx).value().trim().to_string();
        if query.is_empty() {
            self.roblox_explorer.remote_query = None;
            self.roblox_explorer.remote_results.clear();
            cx.notify();
            return;
        }
        let Some(studio_id) = self.roblox_explorer.active_studio().map(|s| s.id.clone()) else {
            self.roblox_explorer.error = Some("Conecta Roblox Studio antes de buscar.".into());
            cx.notify();
            return;
        };
        let dm = self.roblox_explorer.datamodel_type.clone();
        self.roblox_explorer.remote_searching = true;
        self.roblox_explorer.remote_query = Some(query.clone());
        self.roblox_explorer.error = None;
        cx.notify();

        let q_clone = query.clone();
        let task = cx.background_spawn(async move {
            roblox_explorer::search_nodes(&studio_id, &dm, &q_clone, None)
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.remote_searching = false;
                if this.roblox_explorer.remote_query.as_deref() == Some(query.as_str()) {
                    match res {
                        Ok(list) => this.roblox_explorer.remote_results = list,
                        Err(e) => this.roblox_explorer.error = Some(e),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Solicita a Studio las propiedades, atributos y tags de una instancia concreta.
    pub(in crate::app) fn roblox_explorer_inspect(
        &mut self,
        full_path: String,
        cx: &mut Context<Self>,
    ) {
        let Some(studio_id) = self.roblox_explorer.active_studio().map(|s| s.id.clone()) else {
            return;
        };
        let dm = self.roblox_explorer.datamodel_type.clone();
        self.roblox_explorer.inspecting_path = Some(full_path.clone());
        self.roblox_explorer.error = None;
        cx.notify();

        let p_req = full_path.clone();
        let task = cx.background_spawn(async move {
            roblox_explorer::inspect_node_with_tags(&studio_id, &dm, &p_req)
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                if this.roblox_explorer.inspecting_path.as_deref() == Some(full_path.as_str()) {
                    this.roblox_explorer.inspecting_path = None;
                }
                match res {
                    Ok(info) => this.roblox_explorer.inspected = Some(info),
                    Err(e) => this.roblox_explorer.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn roblox_explorer_apply_property(
        &mut self,
        path: String,
        prop: String,
        value_raw: String,
        cx: &mut Context<Self>,
    ) {
        if self.roblox_explorer.edit_busy {
            return;
        }
        let Some(studio_id) = self.roblox_explorer.active_studio().map(|s| s.id.clone()) else {
            return;
        };
        let dm = self.roblox_explorer.datamodel_type.clone();
        self.roblox_explorer.edit_busy = true;
        self.roblox_explorer.error = None;
        cx.notify();

        let prop_c = prop.clone();
        let val_c = value_raw.clone();
        let path_c = path.clone();
        let task = cx.background_spawn(async move {
            roblox_explorer::set_property(&studio_id, &dm, &path_c, &prop_c, &val_c)
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.edit_busy = false;
                match res {
                    Ok(info) => {
                        this.roblox_explorer.notice =
                            Some(format!("Editado ($0): {prop} = {}", value_raw.trim()));
                        this.roblox_explorer.inspected = Some(info);
                        if prop == "Name" {
                            this.roblox_explorer.children_cache.clear();
                        }
                    }
                    Err(e) => this.roblox_explorer.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn roblox_explorer_apply_attribute(
        &mut self,
        path: String,
        key: String,
        value_raw: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.roblox_explorer.edit_busy {
            return;
        }
        let Some(studio_id) = self.roblox_explorer.active_studio().map(|s| s.id.clone()) else {
            return;
        };
        let dm = self.roblox_explorer.datamodel_type.clone();
        self.roblox_explorer.edit_busy = true;
        self.roblox_explorer.error = None;
        cx.notify();

        let key_c = key.clone();
        let val_c = value_raw.clone();
        let path_c = path.clone();
        let task = cx.background_spawn(async move {
            roblox_explorer::set_attribute(&studio_id, &dm, &path_c, &key_c, val_c.as_deref())
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.edit_busy = false;
                match res {
                    Ok(info) => {
                        this.roblox_explorer.notice = Some(match value_raw.as_deref() {
                            Some(v) => format!("Atributo ($0): @{key} = {}", v.trim()),
                            None => format!("Atributo eliminado ($0): @{key}"),
                        });
                        this.roblox_explorer.inspected = Some(info);
                    }
                    Err(e) => this.roblox_explorer.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn roblox_explorer_apply_tag(
        &mut self,
        path: String,
        tag: String,
        add: bool,
        cx: &mut Context<Self>,
    ) {
        if self.roblox_explorer.edit_busy {
            return;
        }
        let Some(studio_id) = self.roblox_explorer.active_studio().map(|s| s.id.clone()) else {
            return;
        };
        let dm = self.roblox_explorer.datamodel_type.clone();
        self.roblox_explorer.edit_busy = true;
        self.roblox_explorer.error = None;
        cx.notify();

        let tag_c = tag.clone();
        let path_c = path.clone();
        let task = cx.background_spawn(async move {
            roblox_explorer::set_tag(&studio_id, &dm, &path_c, &tag_c, add)
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.edit_busy = false;
                match res {
                    Ok(info) => {
                        this.roblox_explorer.notice = Some(if add {
                            format!("Tag añadido ($0): #{tag}")
                        } else {
                            format!("Tag eliminado ($0): #{tag}")
                        });
                        this.roblox_explorer.inspected = Some(info);
                    }
                    Err(e) => this.roblox_explorer.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn roblox_explorer_run_ui_audit(
        &mut self,
        target_path: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if self.roblox_explorer.ui_audit_busy {
            return;
        }
        let Some(studio_id) = self.roblox_explorer.active_studio().map(|s| s.id.clone()) else {
            self.roblox_explorer.error = Some("Conecta Roblox Studio antes de ejecutar UI Audit.".into());
            cx.notify();
            return;
        };
        let dm = self.roblox_explorer.datamodel_type.clone();
        self.roblox_explorer.ui_audit_busy = true;
        self.roblox_explorer.error = None;
        cx.notify();

        let task = cx.background_spawn(async move {
            roblox_explorer::run_live_ui_audit(
                Some(&studio_id),
                Some(&dm),
                target_path.as_deref(),
                44,
            )
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.ui_audit_busy = false;
                match res {
                    Ok(rep) => {
                        let errs = rep.issues.iter().filter(|i| i.severity == "error").count();
                        let warns = rep.issues.len().saturating_sub(errs);
                        this.roblox_explorer.notice = Some(format!(
                            "UI Audit ($0 · {}): {} err, {} warn en {} GuiObjects",
                            rep.datamodel, errs, warns, rep.elements_scanned
                        ));
                        this.roblox_explorer.ui_audit_report = Some(rep);
                    }
                    Err(e) => this.roblox_explorer.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn roblox_explorer_pin_watch(
        &mut self,
        path: String,
        kind: WatchKind,
        initial_value: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let dm = self.roblox_explorer.datamodel_type.clone();
        let already = self
            .roblox_explorer
            .watchlist
            .iter()
            .any(|w| w.path == path && w.kind == kind && w.datamodel == dm);
        if !already {
            let item = WatchItem {
                path,
                kind,
                datamodel: dm.clone(),
                last_value: initial_value,
                value_type: None,
                error: None,
            };
            let label = item.short_label();
            self.roblox_explorer.watchlist.push(item);
            self.roblox_explorer.notice = Some(format!("Fijado en Watchlist [{dm}]: {label}"));
        }
        self.roblox_explorer.watchlist_open = true;
        self.roblox_explorer_refresh_watchlist(cx);
    }

    pub(super) fn roblox_explorer_unpin_watch(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix < self.roblox_explorer.watchlist.len() {
            self.roblox_explorer.watchlist.remove(ix);
            if self.roblox_explorer.watch_edit_ix == Some(ix) {
                self.roblox_explorer.watch_edit_ix = None;
            } else if let Some(cur) = self.roblox_explorer.watch_edit_ix
                && cur > ix
            {
                self.roblox_explorer.watch_edit_ix = Some(cur - 1);
            }
            if self.roblox_explorer.watchlist.is_empty() {
                self.roblox_explorer.watchlist_auto = false;
                self.roblox_explorer.watchlist_auto_task = None;
            }
            cx.notify();
        }
    }

    pub(super) fn roblox_explorer_toggle_watch_auto(&mut self, cx: &mut Context<Self>) {
        self.roblox_explorer.watchlist_auto = !self.roblox_explorer.watchlist_auto;
        if !self.roblox_explorer.watchlist_auto {
            self.roblox_explorer.watchlist_auto_task = None;
            cx.notify();
            return;
        }
        self.roblox_explorer_refresh_watchlist(cx);
        let task = cx.spawn(async move |weak_self, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(2))
                    .await;
                let keep_going = weak_self
                    .update(cx, |this, cx| {
                        let active = this.right_panel_open
                            && this.right_panel_roblox_open
                            && this.roblox_explorer.watchlist_open
                            && this.roblox_explorer.watchlist_auto
                            && !this.roblox_explorer.watchlist.is_empty();
                        if active && !this.roblox_explorer.watchlist_busy {
                            this.roblox_explorer_refresh_watchlist(cx);
                        }
                        this.roblox_explorer.watchlist_auto
                            && !this.roblox_explorer.watchlist.is_empty()
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        });
        self.roblox_explorer.watchlist_auto_task = Some(task);
        cx.notify();
    }

    pub(super) fn roblox_explorer_refresh_watchlist(&mut self, cx: &mut Context<Self>) {
        if self.roblox_explorer.watchlist_busy || self.roblox_explorer.watchlist.is_empty() {
            cx.notify();
            return;
        }
        let Some(studio_id) = self.roblox_explorer.active_studio().map(|s| s.id.clone()) else {
            self.roblox_explorer.error = Some("Conecta Roblox Studio para refrescar Watchlist.".into());
            cx.notify();
            return;
        };
        let mut by_dm: std::collections::BTreeMap<String, Vec<(String, WatchKind)>> =
            std::collections::BTreeMap::new();
        for item in &self.roblox_explorer.watchlist {
            by_dm
                .entry(item.datamodel.clone())
                .or_default()
                .push((item.path.clone(), item.kind.clone()));
        }
        self.roblox_explorer.watchlist_busy = true;
        cx.notify();

        let task = cx.background_spawn(async move {
            let mut updates: Vec<(String, String, WatchKind, roblox_explorer::WatchReadResult)> =
                Vec::new();
            let mut first_err: Option<String> = None;
            for (dm, entries) in by_dm {
                match roblox_explorer::refresh_watchlist_batch(&studio_id, &dm, &entries) {
                    Ok(results) => {
                        for ((path, kind), res) in entries.into_iter().zip(results.into_iter()) {
                            updates.push((dm.clone(), path, kind, res));
                        }
                    }
                    Err(e) => {
                        if first_err.is_none() {
                            first_err = Some(format!("[{dm}] {e}"));
                        }
                        for (path, kind) in entries {
                            updates.push((
                                dm.clone(),
                                path,
                                kind,
                                roblox_explorer::WatchReadResult {
                                    ok: false,
                                    value: None,
                                    value_type: None,
                                    error: Some(e.clone()),
                                },
                            ));
                        }
                    }
                }
            }
            (updates, first_err)
        });
        cx.spawn(async move |weak_self, cx| {
            let (updates, first_err) = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.watchlist_busy = false;
                for (dm, path, kind, res) in updates {
                    if let Some(slot) = this
                        .roblox_explorer
                        .watchlist
                        .iter_mut()
                        .find(|w| w.datamodel == dm && w.path == path && w.kind == kind)
                    {
                        if res.ok {
                            slot.last_value = res.value;
                            slot.value_type = res.value_type;
                            slot.error = None;
                        } else {
                            slot.error = res.error.or_else(|| Some("No disponible".into()));
                        }
                    }
                }
                if let Some(err) = first_err {
                    this.roblox_explorer.error = Some(err);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn roblox_explorer_write_watch(
        &mut self,
        ix: usize,
        value_raw: String,
        cx: &mut Context<Self>,
    ) {
        if self.roblox_explorer.watchlist_busy {
            return;
        }
        let Some(item) = self.roblox_explorer.watchlist.get(ix).cloned() else {
            return;
        };
        let Some(studio_id) = self.roblox_explorer.active_studio().map(|s| s.id.clone()) else {
            return;
        };
        self.roblox_explorer.watchlist_busy = true;
        self.roblox_explorer.error = None;
        cx.notify();

        let dm = item.datamodel.clone();
        let path = item.path.clone();
        let kind = item.kind.clone();
        let label = item.short_label();
        let task = cx.background_spawn(async move {
            roblox_explorer::write_watchlist_item(&studio_id, &dm, &path, &kind, &value_raw)
        });
        cx.spawn(async move |weak_self, cx| {
            let res = task.await;
            let _ = weak_self.update(cx, |this, cx| {
                this.roblox_explorer.watchlist_busy = false;
                match res {
                    Ok(wr) => {
                        if let Some(slot) = this.roblox_explorer.watchlist.get_mut(ix) {
                            slot.last_value = wr.value.clone();
                            slot.value_type = wr.value_type;
                            slot.error = None;
                        }
                        this.roblox_explorer.watch_edit_ix = None;
                        this.roblox_explorer.notice = Some(format!(
                            "Watch [{}] {} = {}",
                            item.datamodel,
                            label,
                            wr.value.as_deref().unwrap_or("OK")
                        ));
                    }
                    Err(e) => this.roblox_explorer.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Inserta una referencia o bloque `[Studio Ref: ...]` dentro del composer activo.
    pub(in crate::app) fn insert_roblox_ref_into_composer(
        &mut self,
        snippet: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clean = snippet.trim();
        if clean.is_empty() {
            return;
        }
        let current = self.prompt_input.read(cx).value().to_string();
        let next = if current.trim().is_empty() {
            format!("{clean} ")
        } else if clean.contains('\n') {
            if current.ends_with('\n') {
                format!("{current}{clean}\n")
            } else {
                format!("{current}\n{clean}\n")
            }
        } else if current.ends_with(char::is_whitespace) {
            format!("{current}{clean} ")
        } else {
            format!("{current} {clean} ")
        };
        self.prompt_input.update(cx, |input, cx| {
            input.replace_all(next, window, cx);
            input.focus(window, cx);
        });
        let short_label: String = clean.lines().next().unwrap_or(clean).chars().take(58).collect();
        self.roblox_explorer.notice = Some(format!("Insertado: {short_label}"));
        self.on_prompt_draft_changed(cx);
        cx.notify();
    }
}
