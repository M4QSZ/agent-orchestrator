//! Menú interno por proyecto (`Project Hub`): vista panorámica estilo Claude Projects
//! con descripción editable, compositor rápido, todos los chats del proyecto,
//! instrucciones personalizadas, memoria persistente y acceso a contexto local y cloud.

use crate::readability::ui_px;
use super::*;
use orchestrator_runtime::memory_db;
use crate::i18n::{UiLanguage, tr};

pub(super) fn memory_hint(lang: UiLanguage) -> &'static str {
    tr(lang, "Add a note…", "Añadir una nota…")
}

fn memory_counts(lang: UiLanguage, notes: usize) -> String {
    let note = if notes == 1 {
        tr(lang, "memory note", "nota de memoria")
    } else {
        tr(lang, "memory notes", "notas de memoria")
    };
    format!("{notes} {note}")
}

fn rule_counts(lang: UiLanguage, rules: usize) -> String {
    let rule = if rules == 1 {
        tr(lang, "rule", "regla")
    } else {
        tr(lang, "rules", "reglas")
    };
    format!("{rules} {rule}")
}

#[test]
fn project_memory_counts_agree_in_each_language() {
    assert_eq!(memory_counts(UiLanguage::En, 1), "1 memory note");
    assert_eq!(memory_counts(UiLanguage::Es, 1), "1 nota de memoria");
    assert_eq!(memory_counts(UiLanguage::En, 2), "2 memory notes");
    assert_eq!(memory_counts(UiLanguage::Es, 2), "2 notas de memoria");
    assert_eq!(rule_counts(UiLanguage::En, 1), "1 rule");
    assert_eq!(rule_counts(UiLanguage::Es, 2), "2 reglas");
}

use orchestrator_runtime::project_config::{
    ProjectCloudLink, ProjectConfig, load_project_config, save_project_config,
};

const PROJECT_UI_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(4);
const PROJECT_UI_CACHE_MAX_ENTRIES: usize = 64;

#[derive(Default)]
struct ProjectUiCache {
    configs: HashMap<PathBuf, (std::time::Instant, ProjectConfig)>,
    learned_rules: HashMap<PathBuf, (std::time::Instant, Vec<String>)>,
    memories: HashMap<String, (std::time::Instant, Vec<memory_db::MemoryEntry>)>,
    hooks_state: HashMap<PathBuf, (std::time::Instant, orchestrator_runtime::hooks::TrustStatus, bool)>,
}

thread_local! {
    static PROJECT_UI_CACHE: std::cell::RefCell<ProjectUiCache> =
        std::cell::RefCell::new(ProjectUiCache::default());
}

pub(super) fn cached_project_config(dir: &Path) -> ProjectConfig {
    let now = std::time::Instant::now();
    if let Some(hit) = PROJECT_UI_CACHE.with(|cell| {
        cell.borrow()
            .configs
            .get(dir)
            .filter(|(ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL)
            .map(|(_, cfg)| cfg.clone())
    }) {
        return hit;
    }
    let fresh = load_project_config(dir);
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.configs.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
            cache.configs.retain(|_, (ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL);
            if cache.configs.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
                cache.configs.clear();
            }
        }
        cache.configs.insert(dir.to_path_buf(), (now, fresh.clone()));
    });
    fresh
}

pub(super) fn invalidate_project_config_cache(dir: &Path) {
    PROJECT_UI_CACHE.with(|cell| {
        cell.borrow_mut().configs.remove(dir);
    });
}

pub(super) fn cached_project_learned_rules(dir: &Path) -> Vec<String> {
    let now = std::time::Instant::now();
    if let Some(hit) = PROJECT_UI_CACHE.with(|cell| {
        cell.borrow()
            .learned_rules
            .get(dir)
            .filter(|(ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL)
            .map(|(_, rules)| rules.clone())
    }) {
        return hit;
    }
    let fresh = orchestrator_runtime::pinned_rules::load_project_learned_rules(dir);
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.learned_rules.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
            cache
                .learned_rules
                .retain(|_, (ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL);
            if cache.learned_rules.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
                cache.learned_rules.clear();
            }
        }
        cache.learned_rules.insert(dir.to_path_buf(), (now, fresh.clone()));
    });
    fresh
}

pub(super) fn invalidate_project_learned_rules_cache(dir: &Path) {
    PROJECT_UI_CACHE.with(|cell| {
        cell.borrow_mut().learned_rules.remove(dir);
    });
}

pub(super) fn cached_project_memories(scope: &str) -> Vec<memory_db::MemoryEntry> {
    let now = std::time::Instant::now();
    if let Some(hit) = PROJECT_UI_CACHE.with(|cell| {
        cell.borrow()
            .memories
            .get(scope)
            .filter(|(ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL)
            .map(|(_, mems)| mems.clone())
    }) {
        return hit;
    }
    let fresh: Vec<memory_db::MemoryEntry> = memory_db::list_memories(Some(scope), 30)
        .unwrap_or_default()
        .into_iter()
        .filter(|m| {
            m.scope == scope
                && !m.category.eq_ignore_ascii_case("rule")
                && !m.category.eq_ignore_ascii_case("rules")
                && !m.category.eq_ignore_ascii_case("pinned_rule")
        })
        .collect();
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.memories.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
            cache
                .memories
                .retain(|_, (ts, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL);
            if cache.memories.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
                cache.memories.clear();
            }
        }
        cache.memories.insert(scope.to_string(), (now, fresh.clone()));
    });
    fresh
}

pub(super) fn invalidate_project_memories_cache(scope: Option<&str>) {
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        match scope {
            Some(s) => {
                cache.memories.remove(s);
            }
            None => cache.memories.clear(),
        }
    });
}

pub(super) fn cached_workspace_hooks_state(
    dir: &Path,
) -> (orchestrator_runtime::hooks::TrustStatus, bool) {
    let now = std::time::Instant::now();
    if let Some(hit) = PROJECT_UI_CACHE.with(|cell| {
        cell.borrow()
            .hooks_state
            .get(dir)
            .filter(|(ts, _, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL)
            .map(|(_, trust, has_hooks)| (trust.clone(), *has_hooks))
    }) {
        return hit;
    }
    let trust = orchestrator_runtime::hooks::check_workspace_trust(dir);
    let has_hooks = orchestrator_runtime::hooks::workspace_has_executable_hooks(dir);
    PROJECT_UI_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.hooks_state.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
            cache
                .hooks_state
                .retain(|_, (ts, _, _)| now.duration_since(*ts) < PROJECT_UI_CACHE_TTL);
            if cache.hooks_state.len() >= PROJECT_UI_CACHE_MAX_ENTRIES {
                cache.hooks_state.clear();
            }
        }
        cache
            .hooks_state
            .insert(dir.to_path_buf(), (now, trust.clone(), has_hooks));
    });
    (trust, has_hooks)
}

pub(super) fn invalidate_workspace_hooks_cache(dir: &Path) {
    PROJECT_UI_CACHE.with(|cell| {
        cell.borrow_mut().hooks_state.remove(dir);
    });
}

#[derive(Debug, Clone)]
pub(in crate::app) struct ProjectFileItem {
    pub(in crate::app) name: String,
    pub(in crate::app) path: PathBuf,
    pub(in crate::app) is_dir: bool,
    pub(in crate::app) is_image: bool,
    pub(in crate::app) child_count: usize,
    pub(in crate::app) size_bytes: u64,
    pub(in crate::app) ext: String,
}

const MAX_HUB_SCAN_ITEMS: usize = 60;

fn is_image_ext(ext: &str) -> bool {
    matches!(
        ext,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "svg"
    )
}

fn should_skip_entry(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | ".DS_Store"
            | "node_modules"
            | "target"
            | ".next"
            | ".turbo"
            | "__pycache__"
            | ".venv"
            | "dist"
            | "build"
    )
}

fn scan_project_files(dir: &Path) -> Vec<ProjectFileItem> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Some(name) = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if should_skip_entry(&name) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let is_dir = meta.is_dir();
        let child_count = if is_dir {
            std::fs::read_dir(&path)
                .map(|rd| rd.flatten().take(999).count())
                .unwrap_or(0)
        } else {
            0
        };
        let ext = if is_dir {
            String::new()
        } else {
            path.extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default()
        };
        let is_image = !is_dir && is_image_ext(&ext);
        let size_bytes = if is_dir { 0 } else { meta.len() };
        items.push(ProjectFileItem {
            name,
            path,
            is_dir,
            is_image,
            child_count,
            size_bytes,
            ext,
        });
        if items.len() >= MAX_HUB_SCAN_ITEMS {
            break;
        }
    }
    // Order: folders first, then images, then other files (alphabetical within each group).
    items.sort_by(|a, b| {
        let rank = |it: &ProjectFileItem| -> u8 {
            if it.is_dir {
                0
            } else if it.is_image {
                1
            } else {
                2
            }
        };
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    items
}

fn detect_cloud_drive_provider(dir: &Path) -> Option<&'static str> {
    let lower = dir.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    if lower.contains("mobile documents/com~apple~clouddocs") || lower.contains("icloud") {
        Some("iCloud Drive")
    } else if lower.contains("googledrive") || lower.contains("google drive") {
        Some("Google Drive")
    } else if lower.contains("onedrive") {
        Some("OneDrive")
    } else if lower.contains("dropbox") {
        Some("Dropbox")
    } else if lower.contains("/cloudstorage/") {
        Some("CloudStorage")
    } else {
        None
    }
}

fn format_human_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn thread_preview_snippet(thread: &ChatThread) -> String {
    for turn in thread.turns.iter().rev() {
        let raw = if !turn.is_user && !turn.markdown_text.trim().is_empty() {
            turn.markdown_text.as_str()
        } else if turn.is_user && !turn.user_text.trim().is_empty() {
            turn.user_text.as_str()
        } else {
            continue;
        };
        let clean = raw
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("```"))
            .unwrap_or("")
            .trim_start_matches(['#', '-', '*', '>', ' ']);
        if !clean.is_empty() {
            let truncated: String = clean.chars().take(120).collect();
            return if clean.chars().count() > 120 {
                format!("{truncated}…")
            } else {
                truncated
            };
        }
    }
    String::new()
}

impl AgentCockpitApp {
    pub(in crate::app) fn open_project_hub(
        &mut self,
        dir: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if is_general_chat_dir(&dir) {
            self.open_projects_modal(None, window, cx);
            return;
        }
        self.active_modal = None;
        self.ensure_project_open(&dir);
        if self.working_dir != dir {
            self.working_dir = dir.clone();
            self.reveal_project_in_sidebar(&dir);
            self.refresh_workspace_entries(cx);
        } else {
            self.reveal_project_in_sidebar(&dir);
        }
        invalidate_project_config_cache(&dir);
        invalidate_project_learned_rules_cache(&dir);
        let mem_scope_open = memory_db::normalize_project_scope(&dir);
        invalidate_project_memories_cache(Some(&mem_scope_open));
        let cfg = cached_project_config(&dir);
        if cfg.pinned {
            self.pinned_projects.insert(dir.clone());
        } else {
            self.pinned_projects.remove(&dir);
        }
        let desc = cfg.description.clone().unwrap_or_default();
        let instr = cfg.custom_instructions.clone().unwrap_or_default();
        self.project_hub_desc_input
            .update(cx, |i, cx| i.set_value(desc, window, cx));
        self.project_hub_instr_input
            .update(cx, |i, cx| i.set_value(instr, window, cx));
        self.project_hub_editing_desc = false;
        self.project_hub_editing_instr = false;
        self.project_hub_desc_expanded = false;
        self.project_hub_adding_cloud_link = false;
        self.project_hub_todo_target_chat = None;
        self.project_hub_todo_input
            .update(cx, |i, cx| i.set_value("", window, cx));
        if let Some(prev) = self.active_thread
            && let Some(prev_th) = self.threads.iter_mut().find(|x| x.id == prev)
            && prev_th.active_run_id.is_none()
        {
            for turn in &mut prev_th.turns {
                turn.evict_heavy_ui_state();
            }
        }
        self.store_current_draft_before_switch(cx);
        self.project_hub_dir = Some(dir.clone());
        self.restore_draft_into_input(window, cx);
        self.refresh_project_hub_files(&dir, cx);
        self.save_workspace_snapshot();
        cx.notify();
    }

    pub(in crate::app) fn refresh_project_hub_files(&mut self, dir: &Path, cx: &mut Context<Self>) {
        let dir_bg = dir.to_path_buf();
        if self.project_hub_cached_files.0.as_deref() != Some(dir) {
            self.project_hub_cached_files = (Some(dir_bg.clone()), Vec::new());
        }
        cx.spawn(async move |weak, cx| {
            let (dir_done, items) = cx
                .background_executor()
                .spawn(async move {
                    let items = scan_project_files(&dir_bg);
                    (dir_bg, items)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.project_hub_dir.as_deref() == Some(dir_done.as_path()) {
                    this.project_hub_cached_files = (Some(dir_done), items);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn update_hub_project_config(
        &mut self,
        dir: &Path,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ProjectConfig),
    ) {
        if is_general_chat_dir(dir) {
            return;
        }
        let mut cfg = load_project_config(dir);
        f(&mut cfg);
        match save_project_config(dir, &cfg) {
            Ok(()) => {
                invalidate_project_config_cache(dir);
                if cfg.pinned {
                    self.pinned_projects.insert(dir.to_path_buf());
                } else {
                    self.pinned_projects.remove(dir);
                }
                self.attach_notice = None;
            }
            Err(e) => {
                self.attach_notice = Some(e);
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn toggle_pin_project(&mut self, dir: &Path, cx: &mut Context<Self>) {
        self.update_hub_project_config(dir, cx, |c| {
            c.pinned = !c.pinned;
        });
    }

    pub(in crate::app) fn save_project_hub_description(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let val = self.project_hub_desc_input.read(cx).value().trim().to_string();
        self.update_hub_project_config(&dir, cx, |cfg| {
            cfg.description = if val.is_empty() { None } else { Some(val) };
        });
        self.project_hub_editing_desc = false;
        cx.notify();
    }

    pub(in crate::app) fn save_project_hub_instructions(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let val = self.project_hub_instr_input.read(cx).value().trim().to_string();
        self.update_hub_project_config(&dir, cx, |cfg| {
            cfg.custom_instructions = if val.is_empty() { None } else { Some(val) };
        });
        self.project_hub_editing_instr = false;
        cx.notify();
    }

    pub(in crate::app) fn submit_project_hub_prompt(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let text = self
            .project_hub_prompt_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if self.pending_attachments != 0 || self.composers.owner != drafts::Owner::New(dir.clone())
            || (text.is_empty() && self.attachments.is_empty() && self.code_quotes.is_empty())
        {
            return;
        }
        self.prompt_input.update(cx, |i, cx| i.set_value(text, window, cx));
        self.new_chat_in_folder(dir, window, cx);
        // The compact hub does not display code excerpts. Show them in the
        // full composer for review instead of silently sending hidden content.
        if self.code_quotes.is_empty() {
            self.submit_prompt(false, window, cx);
        }
    }

    pub(in crate::app) fn submit_project_hub_memory(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let raw = self
            .project_hub_memory_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if raw.is_empty() {
            return;
        }
        let scope = memory_db::normalize_project_scope(&dir);
        let title: String = raw.chars().take(64).collect();
        match memory_db::remember(&scope, "project", &title, &raw, "project-hub") {
            Ok(_) => {
                invalidate_project_memories_cache(Some(&scope));
                self.project_hub_memory_input
                    .update(cx, |i, cx| i.set_value(String::new(), window, cx));
                self.attach_notice = None;
            }
            Err(e) => {
                self.attach_notice = Some(e);
            }
        }
        cx.notify();
    }

    pub(in crate::app) fn submit_project_hub_cloud_link(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dir) = self.project_hub_dir.clone() else {
            return;
        };
        let label = self
            .project_hub_cloud_label_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let url = self
            .project_hub_cloud_url_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if url.is_empty() {
            return;
        }
        let provider = ProjectCloudLink::inferred_provider(&url).to_string();
        let final_label = if label.is_empty() {
            provider.clone()
        } else {
            label
        };
        self.update_hub_project_config(&dir, cx, |cfg| {
            cfg.cloud_links.push(ProjectCloudLink {
                label: final_label,
                url,
                provider,
            });
        });
        self.project_hub_cloud_label_input
            .update(cx, |i, cx| i.set_value(String::new(), window, cx));
        self.project_hub_cloud_url_input
            .update(cx, |i, cx| i.set_value(String::new(), window, cx));
        self.project_hub_adding_cloud_link = false;
        cx.notify();
    }

    pub(in crate::app) fn render_project_hub(
        &self,
        dir: PathBuf,
        chat_area_width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let is_dark = cx.theme().is_dark();
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let card_bg = gpui::rgb_to_hsla(pal.glass_hub_card_bg());
        let card_border = pal.glass_border();
        let row_hover = pal.row_hover;
        let pill_bg = pal.pill_active_bg;
        let ok_col = gpui::rgb_to_hsla(pal.ok);
        let accent_blue = gpui::rgb_to_hsla(pal.sel);

        let project_name = dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| dir.display().to_string());
        let cfg = cached_project_config(&dir);
        let cloud_drive_provider = detect_cloud_drive_provider(&dir);

        // Threads belonging to this project (pinned first, then recent).
        let chat_filter = self
            .project_hub_chat_search
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let mut project_threads: Vec<&ChatThread> = self
            .threads
            .iter()
            .filter(|t| !t.is_assistant_bot && !t.archived && !t.is_trashed() && t.working_dir == dir)
            .filter(|t| {
                if chat_filter.is_empty() {
                    true
                } else {
                    t.title.to_ascii_lowercase().contains(&chat_filter)
                        || thread_preview_snippet(t)
                            .to_ascii_lowercase()
                            .contains(&chat_filter)
                }
            })
            .collect();
        project_threads.sort_by_key(|t| std::cmp::Reverse(t.pinned));
        let total_project_chats = self
            .threads
            .iter()
            .filter(|t| !t.is_assistant_bot && !t.archived && !t.is_trashed() && t.working_dir == dir)
            .count();

        // Memory & learned rules for this project (strictly separated: never mix rules into Memory).
        let mem_scope = memory_db::normalize_project_scope(&dir);
        let project_memories = cached_project_memories(&mem_scope);
        let learned_rules = cached_project_learned_rules(&dir);

        // Cached local files for this project.
        let cached_files: &[ProjectFileItem] = if self.project_hub_cached_files.0.as_ref() == Some(&dir) {
            &self.project_hub_cached_files.1
        } else {
            &[]
        };
        let ctx_query = self
            .project_hub_context_search
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let filtered_files: Vec<&ProjectFileItem> = cached_files
            .iter()
            .filter(|f| ctx_query.is_empty() || f.name.to_ascii_lowercase().contains(&ctx_query))
            .collect();
        let filtered_links: Vec<(usize, &ProjectCloudLink)> = cfg
            .cloud_links
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                ctx_query.is_empty()
                    || l.label.to_ascii_lowercase().contains(&ctx_query)
                    || l.provider.to_ascii_lowercase().contains(&ctx_query)
                    || l.url.to_ascii_lowercase().contains(&ctx_query)
            })
            .collect();

        let total_local_bytes: u64 = cached_files.iter().map(|f| f.size_bytes).sum();
        let capacity_pct = (((cached_files.len() + cfg.cloud_links.len()) as f32 / 60.0) * 100.0)
            .clamp(if cached_files.is_empty() && cfg.cloud_links.is_empty() { 0.0 } else { 6.0 }, 100.0);

        let is_wide = chat_area_width >= 840.0;
        let outer_w = chat_area_width.min(1160.0);
        let side_pad = if chat_area_width < 640.0 { 40.0 } else { 48.0 };
        let left_col_w = if is_wide {
            (outer_w - side_pad - 340.0 - 24.0).max(260.0)
        } else {
            (outer_w - side_pad).max(260.0)
        };
        let current_model = self.current_model();
        let dot = kind_accent(current_model.kind, is_dark);
        let floating_pal = floating_palette(is_dark);
        let recording = self.voice_recorder.is_some();
        let preparing_attachments = self.pending_attachments != 0;
        let hub_prompt_has_draft = !self
            .project_hub_prompt_input
            .read(cx)
            .value()
            .trim()
            .is_empty()
            || !self.attachments.is_empty()
            || !self.code_quotes.is_empty();
        // Size composer responsiveness against the actual left column width so Spanish labels
        // (`Editar` + `Habilidades` + Pin) stay aligned on a single row without an orphan icon.
        let hub_compact = left_col_w < 580.0;
        let hub_tight = left_col_w < if lang == crate::i18n::UiLanguage::Es { 540.0 } else { 490.0 };
        let hub_composer_bg = pal.glass_composer_bg();
        let hub_composer_border: gpui::Hsla = if recording {
            cx.theme().danger
        } else {
            gpui::rgb_to_hsla(pal.glass_composer_border())
        };
        let has_active_chat = self.active_thread.is_some();

        let dir_for_modal = dir.clone();
        let dir_for_pin = dir.clone();
        let dir_for_open_folder = dir.clone();
        let dir_for_refresh = dir.clone();
        let dir_for_projects_crumb = dir.clone();
        let is_pinned = cfg.pinned;

        // Description display state
        let desc_text = cfg.description.clone().unwrap_or_default();
        let desc_is_long = desc_text.chars().count() > 220 || desc_text.lines().count() > 3;
        let desc_preview = if !self.project_hub_desc_expanded && desc_is_long {
            let cut: String = desc_text.chars().take(220).collect();
            format!("{cut}…")
        } else {
            desc_text.clone()
        };

        // ---- LEFT COLUMN ----
        let left_column = v_flex()
            .flex_1()
            .min_w_0()
            .gap_5()
            // 1. Title + Description block
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_size(ui_px(26.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .truncate()
                                            .child(project_name.clone()),
                                    )
                                    .when_some(cloud_drive_provider, |row, prov| {
                                        row.child(
                                            div()
                                                .px_2()
                                                .py(ui_px(2.))
                                                .rounded_full()
                                                .bg(accent_blue.opacity(0.14))
                                                .text_size(ui_px(10.5))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(accent_blue)
                                                .child(prov),
                                        )
                                    }),
                            )
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("hub-pin-project")
                                            .small()
                                            .rounded_full()
                                            .when(is_pinned, |b| b.primary())
                                            .when(!is_pinned, |b| b.ghost())
                                            .icon(LucideIconName::Pin)
                                            .tooltip(if is_pinned {
                                                crate::i18n::tr(lang, "Unpin project", "Desfijar proyecto")
                                            } else {
                                                crate::i18n::tr(lang, "Pin project", "Fijar proyecto")
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                let d = dir_for_pin.clone();
                                                this.toggle_pin_project(&d, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("hub-edit-desc-icon")
                                            .small()
                                            .rounded_full()
                                            .ghost()
                                            .icon(LucideIconName::Pencil)
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Edit project description",
                                                "Editar descripción del proyecto",
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.project_hub_editing_desc = !this.project_hub_editing_desc;
                                                if this.project_hub_editing_desc {
                                                    this.project_hub_desc_input
                                                        .update(cx, |i, cx| i.focus(window, cx));
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("hub-advanced-settings")
                                            .small()
                                            .rounded_full()
                                            .ghost()
                                            .icon(LucideIconName::SlidersHorizontal)
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Advanced project settings (model, bridges, hooks)",
                                                "Ajustes avanzados del proyecto (modelo, puentes, hooks)",
                                            ))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_project_settings_modal(
                                                    dir_for_modal.clone(),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    ),
                            ),
                    )
                    // Project path subtitle
                    .child(
                        div()
                            .text_size(ui_px(11.))
                            .text_color(gpui::Hsla { alpha: 0.58, ..muted })
                            .truncate()
                            .child(dir.display().to_string()),
                    )
                    // Description display or inline editor
                    .child(if self.project_hub_editing_desc {
                        v_flex()
                            .mt_1()
                            .gap_2()
                            .p_3()
                            .rounded(crate::theme::radius::control())
                            .bg(card_bg)
                            .border_1()
                            .border_color(primary.opacity(0.45))
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .h(ui_px(88.))
                                    .overflow_hidden()
                                    .rounded(crate::theme::radius::control())
                                    .child(Textarea::new(&self.project_hub_desc_input).w_full().h_full()),
                            )
                            .child(
                                h_flex()
                                    .justify_end()
                                    .gap_2()
                                    .child(
                                        Button::new("hub-desc-cancel")
                                            .small()
                                            .rounded_full()
                                            .ghost()
                                            .label(crate::i18n::tr(lang, "Cancel", "Cancelar"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.project_hub_editing_desc = false;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("hub-desc-save")
                                            .small()
                                            .rounded_full()
                                            .primary()
                                            .label(crate::i18n::tr(lang, "Save", "Guardar"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.save_project_hub_description(cx);
                                            })),
                                    ),
                            )
                            .into_any_element()
                    } else if !desc_text.is_empty() {
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(ui_px(13.))
                                    .line_height(ui_px(19.))
                                    .text_color(gpui::Hsla { alpha: 0.84, ..fg })
                                    .child(desc_preview),
                            )
                            .when(desc_is_long, |col| {
                                col.child(
                                    div()
                                        .id("hub-desc-toggle")
                                        .w_auto()
                                        .cursor_pointer()
                                        .text_size(ui_px(12.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.project_hub_desc_expanded = !this.project_hub_desc_expanded;
                                            cx.notify();
                                        }))
                                        .child(if self.project_hub_desc_expanded {
                                            crate::i18n::tr(lang, "Show less", "Mostrar menos")
                                        } else {
                                            crate::i18n::tr(lang, "Show more", "Mostrar más")
                                        }),
                                )
                            })
                            .into_any_element()
                    } else {
                        div()
                            .id("hub-desc-empty-cta")
                            .cursor_pointer()
                            .text_size(ui_px(12.5))
                            .text_color(gpui::Hsla { alpha: 0.65, ..muted })
                            .hover(|s| s.text_color(fg))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.project_hub_editing_desc = true;
                                this.project_hub_desc_input
                                    .update(cx, |i, cx| i.focus(window, cx));
                                cx.notify();
                            }))
                            .child(crate::i18n::tr(
                                lang,
                                "+ Add project description (category, tone, goals…)",
                                "+ Añadir descripción del proyecto (categoría, tono, objetivos…)",
                            ))
                            .into_any_element()
                    }),
            )
            // 2. Quick-start Composer card (100% visual parity with main chat Gemini composer)
            .child(
                v_flex()
                    .id("hub-composer-drop-zone")
                    .relative()
                    .px(ui_px(if hub_compact { 12. } else { 18. }))
                    .pt(ui_px(if hub_compact { 9. } else { 12. }))
                    .pb(ui_px(if hub_compact { 8. } else { 10. }))
                    .gap(ui_px(if hub_compact { 7. } else { 10. }))
                    .rounded(crate::theme::radius::panel())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(hub_composer_bg)
                    .border_1()
                    .border_color(hub_composer_border)
                    .drag_over::<ExternalPaths>(|style, _, _, cx| style.border_color(cx.theme().primary))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                        this.drop_external_paths(paths, cx);
                    }))
                    .when(!self.attachments.is_empty(), |col| {
                        let chip_bg = floating_pal.pill_bg;
                        col.child(
                            h_flex()
                                .flex_wrap()
                                .gap_1p5()
                                .children(self.attachments.iter().enumerate().map(|(ix, att)| {
                                    h_flex()
                                        .items_center()
                                        .gap_1()
                                        .px_2()
                                        .py(ui_px(3.))
                                        .rounded_full()
                                        .bg(chip_bg)
                                        .text_size(ui_px(11.))
                                        .text_color(fg)
                                        .child(
                                            Icon::new(LucideIconName::Paperclip)
                                                .size(ui_px(11.))
                                                .text_color(muted),
                                        )
                                        .child(att.name.clone())
                                        .child(
                                            div()
                                                .id(("hub-rm-att", ix))
                                                .cursor_pointer()
                                                .text_color(muted)
                                                .hover(move |s| s.text_color(fg))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    if ix < this.attachments.len() {
                                                        this.attachments.remove(ix);
                                                        this.schedule_draft_write(false, cx);
                                                        cx.notify();
                                                    }
                                                }))
                                                .child("×"),
                                        )
                                })),
                        )
                    })
                    .child(
                        Input::new(&self.project_hub_prompt_input)
                            .appearance(false),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .when(!hub_compact, |r| r.flex_wrap())
                            .pt_1()
                            .items_center()
                            .justify_between()
                            .gap_x(if hub_compact { ui_px(4.) } else { ui_px(8.) })
                            .gap_y_1p5()
                            .child({
                                let disp = self.space_display();
                                h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .when(!hub_tight, |r| r.flex_wrap())
                                    .items_center()
                                    .gap(if hub_compact { ui_px(2.) } else { ui_px(6.) })
                                    .child(
                                        h_flex()
                                            .min_w_0()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(ui_px(2.))
                                            .child(self.render_chat_actions(cx))
                                            .child(if disp.advanced_model_picker {
                                                self.render_model_popover(
                                                    &current_model,
                                                    dot,
                                                    hub_compact,
                                                    hub_tight,
                                                    cx,
                                                )
                                            } else {
                                                self.render_simple_model_popover(
                                                    &current_model,
                                                    dot,
                                                    hub_compact,
                                                    hub_tight,
                                                    cx,
                                                )
                                                .into_any_element()
                                            }),
                                    )
                                    .when(disp.permissions_and_skills, |row| {
                                        row.child(self.render_permissions_popover(hub_tight, cx))
                                    })
                                    .into_any_element()
                            })
                            .child(
                                h_flex()
                                    .flex_shrink_0()
                                    .ml_auto()
                                    .items_center()
                                    .gap_1p5()
                                    .child({
                                        let hover_bg = floating_pal.row_hover;
                                        let voice_tip: String = if recording {
                                            crate::i18n::tr(
                                                lang,
                                                "Stop dictation\nClick to transcribe your voice note with Whisper",
                                                "Detener dictado\nClic para transcribir tu nota de voz con Whisper",
                                            )
                                            .into()
                                        } else {
                                            crate::i18n::tr(
                                                lang,
                                                "Dictate voice note\nClick to record and transcribe into the text box",
                                                "Dictar nota de voz\nClic para grabar y transcribir al campo de texto",
                                            )
                                            .into()
                                        };
                                        if recording || self.voice_busy {
                                            Button::new("hub-comp-voice-btn")
                                                .xsmall()
                                                .rounded_full()
                                                .when(recording, |b| b.danger())
                                                .when(!recording, |b| b.ghost())
                                                .icon(if recording {
                                                    LucideIconName::MicOff
                                                } else {
                                                    LucideIconName::Mic
                                                })
                                                .label(if self.voice_busy {
                                                    "…"
                                                } else {
                                                    crate::i18n::tr(lang, "Stop", "Parar")
                                                })
                                                .tooltip(voice_tip)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.toggle_voice_recording(window, cx);
                                                }))
                                                .into_any_element()
                                        } else {
                                            div()
                                                .id("hub-comp-voice-btn")
                                                .flex_shrink_0()
                                                .size(ui_px(26.))
                                                .rounded_full()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .text_color(muted)
                                                .hover(move |s| s.bg(hover_bg).text_color(fg))
                                                .tooltip(move |w, cx| make_wrapped_tooltip(voice_tip.clone(), w, cx))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.toggle_voice_recording(window, cx);
                                                }))
                                                .child(Icon::new(LucideIconName::Mic).size(ui_px(14.)))
                                                .into_any_element()
                                        }
                                    })
                                    .child({
                                        if hub_prompt_has_draft {
                                            let primary_bg = cx.theme().button_primary;
                                            let primary_hover = cx.theme().button_primary_hover;
                                            let primary_fg = cx.theme().button_primary_foreground;
                                            let send_tip: String = crate::i18n::tr(
                                                lang,
                                                "Start chat in this project (Enter)",
                                                "Iniciar chat en este proyecto (Enter)",
                                            )
                                            .into();
                                            div()
                                                .id("hub-send-prompt")
                                                .flex_shrink_0()
                                                .size(ui_px(26.))
                                                .rounded_full()
                                                .bg(primary_bg)
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .when(preparing_attachments, |d| d.opacity(0.45))
                                                .when(!preparing_attachments, |d| {
                                                    d.cursor_pointer()
                                                        .hover(move |s| s.bg(primary_hover))
                                                        .on_click(cx.listener(|this, _, window, cx| {
                                                            this.submit_project_hub_prompt(window, cx);
                                                        }))
                                                })
                                                .tooltip(move |w, cx| make_wrapped_tooltip(send_tip.clone(), w, cx))
                                                .child(
                                                    Icon::new(LucideIconName::ArrowUp)
                                                        .size(ui_px(14.))
                                                        .text_color(primary_fg),
                                                )
                                                .into_any_element()
                                        } else {
                                            self.render_unified_voice_action_button(cx).into_any_element()
                                        }
                                    }),
                            ),
                    ),
            )
            // 3. Project Tasks (grouped by chat subtasks + unlinked project tasks)
            .child(self.render_project_hub_tasks_card(&dir, cx))
            // 4. Recents / All chats in this project
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_size(ui_px(12.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(muted)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Recents",
                                                "Chats recientes",
                                            )),
                                    )
                                    .child(
                                        div()
                                            .px_1p5()
                                            .py(ui_px(1.))
                                            .rounded_full()
                                            .bg(pill_bg)
                                            .text_size(ui_px(10.5))
                                            .text_color(muted)
                                            .child(total_project_chats.to_string()),
                                    ),
                            )
                            .child(
                                div()
                                    .w(ui_px(210.))
                                    .child(
                                        Input::new(&self.project_hub_chat_search)
                                            .small()
                                            .bg(gpui::transparent_black()),
                                    ),
                            ),
                    )
                    .child(if project_threads.is_empty() {
                        div()
                            .p_5()
                            .rounded(crate::theme::radius::surface())
                            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                            .border_1()
                            .border_color(card_border)
                            .text_size(ui_px(12.5))
                            .text_color(muted)
                            .child(if chat_filter.is_empty() {
                                crate::i18n::tr(
                                    lang,
                                    "No chats in this project yet. Type above to start one.",
                                    "Todavía no hay chats en este proyecto. Escribe arriba para iniciar uno.",
                                )
                            } else {
                                crate::i18n::tr(
                                    lang,
                                    "No chats match your filter.",
                                    "Ningún chat coincide con el filtro.",
                                )
                            })
                            .into_any_element()
                    } else {
                        v_flex()
                            .children(project_threads.into_iter().enumerate().map(|(ix, t)| {
                                let tid = t.id;
                                let title = strip_recovered_project_prefix(&t.title, &t.working_dir);
                                let snippet = thread_preview_snippet(t);
                                let turn_count = t.turns.len();
                                let model_lbl = t.last_model_label.clone();
                                let pinned = t.pinned;
                                let running = t.is_running();
                                let (t_done, t_total) = self.chat_todo_counts(tid);
                                let t_all_done = t_total > 0 && t_done == t_total;
                                let tid_s = tid.to_string();
                                let pending_subtasks: Vec<String> = self
                                    .todos
                                    .iter()
                                    .filter(|item| {
                                        !item.completed && item.thread_id.as_deref() == Some(tid_s.as_str())
                                    })
                                    .map(|item| item.title.clone())
                                    .collect();
                                div()
                                    .id(("hub-chat-row", ix))
                                    .px_2p5()
                                    .py_2p5()
                                    .rounded(crate::theme::radius::control())
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.switch_to_thread(tid, window, cx);
                                    }))
                                    .child(
                                        h_flex()
                                            .items_start()
                                            .justify_between()
                                            .gap_3()
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap(ui_px(2.))
                                                    .child(
                                                        h_flex()
                                                            .items_center()
                                                            .gap_1p5()
                                                            .when(pinned, |r| {
                                                                r.child(
                                                                    Icon::new(LucideIconName::Pin)
                                                                        .size(ui_px(11.))
                                                                        .text_color(primary),
                                                                )
                                                            })
                                                            .child(
                                                                div()
                                                                    .text_size(ui_px(13.))
                                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                                    .text_color(fg)
                                                                    .truncate()
                                                                    .child(title),
                                                            )
                                                            .when(t_total > 0, |r| {
                                                                r.child(
                                                                    h_flex()
                                                                        .flex_shrink_0()
                                                                        .items_center()
                                                                        .gap_1()
                                                                        .px_1p5()
                                                                        .py(ui_px(0.5))
                                                                        .rounded_full()
                                                                        .bg(if t_all_done {
                                                                            ok_col.opacity(0.16)
                                                                        } else {
                                                                            gpui::rgb_to_hsla(pill_bg)
                                                                        })
                                                                        .text_size(ui_px(9.5))
                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                        .text_color(if t_all_done { ok_col } else { muted })
                                                                        .child(
                                                                            Icon::empty()
                                                                                .data(todo_trash_modals::TODO_CHECK_ICON_SVG)
                                                                                .size(ui_px(9.5))
                                                                                .text_color(if t_all_done { ok_col } else { muted }),
                                                                        )
                                                                        .child(format!("{t_done}/{t_total}")),
                                                                )
                                                            })
                                                            .when(t_all_done, |r| {
                                                                r.child(
                                                                    div()
                                                                        .id(("hub-chat-complete-btn", ix))
                                                                        .flex_shrink_0()
                                                                        .px_2()
                                                                        .py(ui_px(1.))
                                                                        .rounded_full()
                                                                        .bg(ok_col.opacity(0.20))
                                                                        .border_1()
                                                                        .border_color(ok_col.opacity(0.45))
                                                                        .text_size(ui_px(9.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(ok_col)
                                                                        .cursor_pointer()
                                                                        .hover(move |s| s.bg(ok_col.opacity(0.30)))
                                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                                            cx.stop_propagation();
                                                                            this.complete_chat_from_todos(tid, window, cx);
                                                                        }))
                                                                        .child(crate::i18n::tr(
                                                                            lang,
                                                                            "Complete chat",
                                                                            "Completar chat",
                                                                        )),
                                                                )
                                                            })
                                                            .when(running, |r| {
                                                                r.child(
                                                                    div()
                                                                        .px_1p5()
                                                                        .py(ui_px(0.5))
                                                                        .rounded_full()
                                                                        .bg(primary.opacity(0.16))
                                                                        .text_size(ui_px(9.5))
                                                                        .text_color(primary)
                                                                        .child(crate::i18n::tr(lang, "Running", "En curso")),
                                                                )
                                                            }),
                                                    )
                                                    .when(!pending_subtasks.is_empty(), |col| {
                                                        let shown: Vec<String> =
                                                            pending_subtasks.iter().take(3).cloned().collect();
                                                        let extra = pending_subtasks.len().saturating_sub(3);
                                                        col.child(
                                                            h_flex()
                                                                .flex_wrap()
                                                                .items_center()
                                                                .gap_1()
                                                                .pt(ui_px(2.))
                                                                .children(shown.into_iter().map(|st| {
                                                                    div()
                                                                        .max_w(ui_px(180.))
                                                                        .truncate()
                                                                        .px_1p5()
                                                                        .py(ui_px(1.))
                                                                        .rounded(crate::theme::radius::compact())
                                                                        .bg(pill_bg)
                                                                        .text_size(ui_px(10.))
                                                                        .text_color(muted)
                                                                        .child(format!("○ {st}"))
                                                                }))
                                                                .when(extra > 0, |r| {
                                                                    r.child(
                                                                        div()
                                                                            .text_size(ui_px(10.))
                                                                            .text_color(muted)
                                                                            .child(format!("+{extra}")),
                                                                    )
                                                                }),
                                                        )
                                                    })
                                                    .when(pending_subtasks.is_empty() && !snippet.is_empty(), |col| {
                                                        col.child(
                                                            div()
                                                                .text_size(ui_px(11.5))
                                                                .text_color(gpui::Hsla { alpha: 0.72, ..muted })
                                                                .truncate()
                                                                .child(snippet),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                v_flex()
                                                    .flex_shrink_0()
                                                    .items_end()
                                                    .gap(ui_px(2.))
                                                    .child(
                                                        div()
                                                            .text_size(ui_px(11.))
                                                            .text_color(muted)
                                                            .child(format!("{turn_count} msgs")),
                                                    )
                                                    .when(!model_lbl.is_empty(), |col| {
                                                        col.child(
                                                            div()
                                                                .text_size(ui_px(10.))
                                                                .text_color(gpui::Hsla { alpha: 0.62, ..muted })
                                                                .child(model_lbl),
                                                        )
                                                    }),
                                            ),
                                    )
                            }))
                            .into_any_element()
                    }),
            );

        // ---- RIGHT COLUMN ----
        let instr_text = cfg.custom_instructions.clone().unwrap_or_default();
        let source_tab = self.project_hub_context_source;
        let show_local = source_tab == 0 || source_tab == 1;
        let show_cloud = source_tab == 0 || source_tab == 2;

        let tab_pill = |id: &'static str, label: &'static str, active: bool, target: u8, cx: &mut Context<Self>| {
            div()
                .id(id)
                .h(ui_px(26.))
                .px_2p5()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .text_size(ui_px(11.))
                .font_weight(if active {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::MEDIUM
                })
                .bg(if active { pill_bg } else { rgba(0x00000000) })
                .border_1()
                .border_color(if active { card_border } else { rgba(0x00000000) })
                .text_color(if active { fg } else { muted })
                .hover(move |s| s.bg(row_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.project_hub_context_source = target;
                    cx.notify();
                }))
                .child(label)
        };

        let rules_count = learned_rules.len();
        let mem_count = project_memories.len();
        let right_column = v_flex()
            .min_w_0()
            .when(is_wide, |c| c.w(ui_px(340.)).flex_shrink_0())
            .when(!is_wide, |c| c.w_full())
            .gap_3()
            // Card 1: Project instructions & rules (separate from Memory)
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .p_3p5()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(ui_px(13.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(lang, "Project instructions", "Instrucciones del proyecto")),
                                    )
                                    .when(rules_count > 0, |row| {
                                        row.child(
                                            div()
                                                .flex_shrink_0()
                                                .px_2()
                                                .py(ui_px(1.))
                                                .rounded_full()
                                                .border_1()
                                                .border_color(card_border)
                                                .text_size(ui_px(10.))
                                                .text_color(muted)
                                                .child(rule_counts(lang, rules_count)),
                                        )
                                    }),
                            )
                            .child(
                                Button::new("hub-edit-instr-btn")
                                    .xsmall()
                                    .rounded_full()
                                    .ghost()
                                    .icon(if instr_text.is_empty() {
                                        LucideIconName::Plus
                                    } else {
                                        LucideIconName::Pencil
                                    })
                                    .tooltip(crate::i18n::tr(
                                        lang,
                                        "Edit project instructions",
                                        "Editar instrucciones del proyecto",
                                    ))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.project_hub_editing_instr = !this.project_hub_editing_instr;
                                        if this.project_hub_editing_instr {
                                            this.project_hub_instr_input
                                                .update(cx, |i, cx| i.focus(window, cx));
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(if self.project_hub_editing_instr {
                        v_flex()
                            .w_full()
                            .min_w_0()
                            .gap_2()
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .h(ui_px(104.))
                                    .overflow_hidden()
                                    .rounded(crate::theme::radius::control())
                                    .child(
                                        Textarea::new(&self.project_hub_instr_input)
                                            .w_full()
                                            .h_full(),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .w_full()
                                    .items_center()
                                    .justify_end()
                                    .gap_1p5()
                                    .child(
                                        Button::new("hub-instr-cancel")
                                            .xsmall()
                                            .rounded_full()
                                            .ghost()
                                            .label(crate::i18n::tr(lang, "Cancel", "Cancelar"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.project_hub_editing_instr = false;
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("hub-instr-save")
                                            .xsmall()
                                            .rounded_full()
                                            .primary()
                                            .label(crate::i18n::tr(lang, "Save", "Guardar"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.save_project_hub_instructions(cx);
                                            })),
                                    ),
                            )
                            .into_any_element()
                    } else if !instr_text.is_empty() {
                        div()
                            .w_full()
                            .min_w_0()
                            .whitespace_normal()
                            .text_size(ui_px(12.))
                            .line_height(ui_px(17.5))
                            .text_color(gpui::Hsla { alpha: 0.82, ..fg })
                            .child(instr_text)
                            .into_any_element()
                    } else {
                        div()
                            .w_full()
                            .min_w_0()
                            .text_size(ui_px(12.))
                            .text_color(muted)
                            .child(crate::i18n::tr(
                                lang,
                                "Add instructions and rules to guide responses in this project.",
                                "Añade instrucciones y reglas para guiar las respuestas en este proyecto.",
                            ))
                            .into_any_element()
                    })
                    .when(!learned_rules.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .min_w_0()
                                .pt_1()
                                .gap_1p5()
                                .children(learned_rules.into_iter().enumerate().map(|(ix, rule)| {
                                    h_flex()
                                        .id(("hub-rule-row", ix))
                                        .w_full()
                                        .min_w_0()
                                        .p_2()
                                        .rounded(crate::theme::radius::control())
                                        .bg(row_hover)
                                        .border_1()
                                        .border_color(card_border)
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            Icon::new(LucideIconName::ShieldCheck)
                                                .size(ui_px(12.))
                                                .flex_shrink_0()
                                                .text_color(ok_col),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .whitespace_normal()
                                                .text_size(ui_px(11.))
                                                .text_color(fg)
                                                .child(rule),
                                        )
                                })),
                        )
                    }),
            )
            // Card 2: Memory (purely chat & project context notes, never mixed with rules)
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .p_3p5()
                    .gap_2()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_size(ui_px(13.))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(fg)
                                            .child(crate::i18n::tr(lang, "Memory", "Memoria")),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .px_2()
                                            .py(ui_px(1.))
                                            .rounded_full()
                                            .border_1()
                                            .border_color(card_border)
                                            .text_size(ui_px(10.))
                                            .text_color(muted)
                                            .child(crate::i18n::tr(lang, "Local only", "Solo tú")),
                                    ),
                            )
                            .child(
                                div()
                                    .id("hub-toggle-memory")
                                    .flex_shrink_0()
                                    .px_2()
                                    .py(ui_px(2.))
                                    .rounded_full()
                                    .cursor_pointer()
                                    .text_size(ui_px(11.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(fg)
                                    .hover(move |s| s.bg(row_hover))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.project_hub_memory_expanded = !this.project_hub_memory_expanded;
                                        cx.notify();
                                    }))
                                    .child(if self.project_hub_memory_expanded {
                                        crate::i18n::tr(lang, "Hide", "Ocultar")
                                    } else {
                                        crate::i18n::tr(lang, "View memory", "Ver memoria")
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_size(ui_px(12.))
                            .text_color(muted)
                            .child(if mem_count == 0 {
                                crate::i18n::tr(
                                    lang,
                                    "Chat and project context notes will appear here.",
                                    "Las notas de contexto del chat y del proyecto aparecerán aquí.",
                                )
                                .to_string()
                            } else {
                                memory_counts(lang, mem_count)
                            }),
                    )
                    .when(self.project_hub_memory_expanded, |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .min_w_0()
                                .mt_1()
                                .gap_2()
                                .child(
                                    h_flex()
                                        .w_full()
                                        .min_w_0()
                                        .items_center()
                                        .gap_1p5()
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(
                                                    Input::new(&self.project_hub_memory_input)
                                                        .small()
                                                        .bg(gpui::transparent_black()),
                                                ),
                                        )
                                        .child(
                                            Button::new("hub-add-memory-btn")
                                                .tab_stop(true)
                                                .small()
                                                .rounded_full()
                                                .ghost()
                                                .icon(LucideIconName::Plus)
                                                .tooltip(crate::i18n::tr(
                                                    lang,
                                                    "Save memory",
                                                    "Guardar en memoria",
                                                ))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.submit_project_hub_memory(window, cx);
                                                })),
                                        ),
                                )
                                .children(project_memories.into_iter().enumerate().map(|(ix, mem)| {
                                    let mem_id = mem.id;
                                    h_flex()
                                        .id(("hub-mem-row", ix))
                                        .w_full()
                                        .min_w_0()
                                        .p_2()
                                        .rounded(crate::theme::radius::control())
                                        .bg(row_hover)
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            v_flex()
                                                .flex_1()
                                                .min_w_0()
                                                .gap(ui_px(2.))
                                                .when(!mem.title.trim().is_empty() && mem.title.trim() != mem.content.trim(), |col| {
                                                    col.child(
                                                        div()
                                                            .w_full()
                                                            .min_w_0()
                                                            .text_size(ui_px(11.5))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(fg)
                                                            .truncate()
                                                            .child(mem.title),
                                                    )
                                                })
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .min_w_0()
                                                        .whitespace_normal()
                                                        .text_size(ui_px(11.))
                                                        .text_color(muted)
                                                        .child(mem.content),
                                                ),
                                        )
                                        .child(
                                            Button::new(("hub-mem-del", ix))
                                                .xsmall()
                                                .rounded_full()
                                                .ghost()
                                                .icon(LucideIconName::Close)
                                                .tooltip(crate::i18n::tr(lang, "Forget", "Olvidar"))
                                                .on_click(cx.listener(move |_this, _, _, cx| {
                                                    let _ = memory_db::forget(mem_id);
                                                    invalidate_project_memories_cache(None);
                                                    cx.notify();
                                                })),
                                        )
                                })),
                        )
                    }),
            )
            // Card 3: Context (Local + Cloud storage)
            .child(
                v_flex()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .p_3p5()
                    .gap_2p5()
                    .rounded(crate::theme::radius::surface())
                    .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
                    .bg(card_bg)
                    .border_1()
                    .border_color(card_border)
                    // Header row
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(ui_px(13.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(crate::i18n::tr(lang, "Context", "Contexto")),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_0p5()
                                    .child(
                                        Button::new("hub-ctx-search-toggle")
                                            .xsmall()
                                            .rounded_full()
                                            .ghost()
                                            .icon(LucideIconName::Search)
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Search local & cloud files",
                                                "Buscar archivos locales o cloud",
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.project_hub_context_search_open =
                                                    !this.project_hub_context_search_open;
                                                if this.project_hub_context_search_open {
                                                    this.project_hub_context_search
                                                        .update(cx, |i, cx| i.focus(window, cx));
                                                }
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("hub-ctx-refresh")
                                            .xsmall()
                                            .rounded_full()
                                            .ghost()
                                            .icon(LucideIconName::RefreshCw)
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Refresh files",
                                                "Actualizar archivos",
                                            ))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.refresh_project_hub_files(&dir_for_refresh, cx);
                                                cx.notify();
                                            })),
                                    )
                                    .child(
                                        Button::new("hub-ctx-open-local")
                                            .xsmall()
                                            .rounded_full()
                                            .ghost()
                                            .icon(LucideIconName::FolderOpen)
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Open local folder",
                                                "Abrir carpeta local",
                                            ))
                                            .on_click(cx.listener(move |_, _, _, _| {
                                                open_path_in_system(&dir_for_open_folder);
                                            })),
                                    )
                                    .child(
                                        Button::new("hub-ctx-add-cloud")
                                            .xsmall()
                                            .rounded_full()
                                            .ghost()
                                            .icon(LucideIconName::Plus)
                                            .tooltip(crate::i18n::tr(
                                                lang,
                                                "Link cloud resource (Drive, iCloud, Notion, GitHub…)",
                                                "Vincular recurso cloud (Drive, iCloud, Notion, GitHub…)",
                                            ))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.project_hub_adding_cloud_link =
                                                    !this.project_hub_adding_cloud_link;
                                                if this.project_hub_adding_cloud_link {
                                                    this.project_hub_cloud_url_input
                                                        .update(cx, |i, cx| i.focus(window, cx));
                                                }
                                                cx.notify();
                                            })),
                                    ),
                            ),
                    )
                    // Filter pills: All / Local / Cloud
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(tab_pill("hub-src-all", crate::i18n::tr(lang, "All", "Todo"), source_tab == 0, 0, cx))
                            .child(tab_pill("hub-src-local", "Local", source_tab == 1, 1, cx))
                            .child(tab_pill("hub-src-cloud", "Cloud", source_tab == 2, 2, cx)),
                    )
                    // Capacity progress bar
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .w_full()
                                    .h(ui_px(4.))
                                    .rounded_full()
                                    .bg(card_border)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(capacity_pct / 100.0))
                                            .rounded_full()
                                            .bg(accent_blue),
                                    ),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(ui_px(11.))
                                    .text_color(muted)
                                    .child(format!(
                                        "{} local ({}) · {} cloud",
                                        cached_files.len(),
                                        format_human_bytes(total_local_bytes),
                                        cfg.cloud_links.len()
                                    )),
                            ),
                    )
                    // Optional search bar
                    .when(self.project_hub_context_search_open, |col| {
                        col.child(
                            Input::new(&self.project_hub_context_search)
                                .small()
                                .bg(gpui::transparent_black()),
                        )
                    })
                    // Optional Add Cloud Link form
                    .when(self.project_hub_adding_cloud_link, |col| {
                        col.child(
                            v_flex()
                                .p_2p5()
                                .gap_2()
                                .rounded(crate::theme::radius::control())
                                .border_1()
                                .border_color(primary.opacity(0.45))
                                .child(
                                    Input::new(&self.project_hub_cloud_label_input)
                                        .small()
                                        .bg(gpui::transparent_black()),
                                )
                                .child(
                                    Input::new(&self.project_hub_cloud_url_input)
                                        .small()
                                        .bg(gpui::transparent_black()),
                                )
                                .child(
                                    h_flex()
                                        .justify_end()
                                        .gap_1p5()
                                        .child(
                                            Button::new("hub-cloud-cancel")
                                                .xsmall()
                                                .rounded_full()
                                                .ghost()
                                                .label(crate::i18n::tr(lang, "Cancel", "Cancelar"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.project_hub_adding_cloud_link = false;
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Button::new("hub-cloud-save")
                                                .xsmall()
                                                .rounded_full()
                                                .primary()
                                                .label(crate::i18n::tr(lang, "Add", "Añadir"))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.submit_project_hub_cloud_link(window, cx);
                                                })),
                                        ),
                                ),
                        )
                    })
                    // User-linked cloud/Drive/local resources (Open Source BYOK, zero commercial upsells)
                    .when(show_cloud && (!filtered_links.is_empty() || source_tab == 2), |col| {
                        let dir_for_rm = dir.clone();
                        col.child(
                            v_flex()
                                .gap_1p5()
                                .when(filtered_links.is_empty() && source_tab == 2 && !self.project_hub_adding_cloud_link, |box_v| {
                                    box_v.child(
                                        div()
                                            .py_2()
                                            .whitespace_normal()
                                            .text_size(ui_px(11.5))
                                            .text_color(muted)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "No linked cloud resources yet. Click + to link Google Drive, iCloud, GitHub, or Notion.",
                                                "Sin recursos vinculados aún. Haz clic en + para enlazar Google Drive, iCloud, GitHub o Notion.",
                                            )),
                                    )
                                })
                                .children(filtered_links.into_iter().map(|(link_ix, link)| {
                                    let url_open = link.url.clone();
                                    let url_rm = link.url.clone();
                                    let d_rm = dir_for_rm.clone();
                                    h_flex()
                                        .id(("hub-cloud-link", link_ix))
                                        .px_2p5()
                                        .py_1p5()
                                        .rounded(crate::theme::radius::control())
                                        .bg(row_hover)
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            h_flex()
                                                .id(("hub-cloud-open", link_ix))
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    if url_open.starts_with("http://")
                                                        || url_open.starts_with("https://")
                                                    {
                                                        this.open_url_in_native_browser(
                                                            url_open.clone(),
                                                            window,
                                                            cx,
                                                        );
                                                    } else {
                                                        let resolved = orchestrator_runtime::project_config::resolve_linked_resource_path(&url_open);
                                                        open_path_in_system(&resolved);
                                                    }
                                                }))
                                                .child(
                                                    div()
                                                        .px_1p5()
                                                        .py(ui_px(1.))
                                                        .rounded(crate::theme::radius::compact())
                                                        .bg(accent_blue.opacity(0.15))
                                                        .text_size(ui_px(9.5))
                                                        .text_color(accent_blue)
                                                        .child(link.provider.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(ui_px(11.5))
                                                        .text_color(fg)
                                                        .truncate()
                                                        .child(link.label.clone()),
                                                ),
                                        )
                                        .child(
                                            Button::new(("hub-cloud-del", link_ix))
                                                .xsmall()
                                                .rounded_full()
                                                .ghost()
                                                .icon(LucideIconName::Close)
                                                .tooltip(crate::i18n::tr(lang, "Remove", "Quitar"))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    let d = d_rm.clone();
                                                    let target = url_rm.clone();
                                                    this.update_hub_project_config(&d, cx, |c| {
                                                        c.cloud_links.retain(|l| l.url != target);
                                                    });
                                                })),
                                        )
                                })),
                        )
                    })
                    // Local files 2-column thumbnail/folder grid
                    .when(show_local, |col| {
                        if filtered_files.is_empty() {
                            col.child(
                                div()
                                    .py_3()
                                    .text_size(ui_px(11.5))
                                    .text_color(muted)
                                    .child(crate::i18n::tr(
                                        lang,
                                        "No local files found in this folder.",
                                        "No se encontraron archivos locales en esta carpeta.",
                                    )),
                            )
                        } else {
                            let pairs: Vec<Vec<&ProjectFileItem>> = filtered_files
                                .chunks(2)
                                .take(12)
                                .map(|chunk| chunk.to_vec())
                                .collect();
                            col.child(
                                v_flex()
                                    .w_full()
                                    .min_w_0()
                                    .gap_2()
                                    .children(pairs.into_iter().enumerate().map(|(row_ix, pair)| {
                                        let is_single = pair.len() == 1;
                                        h_flex()
                                            .w_full()
                                            .min_w_0()
                                            .gap_2()
                                            .items_stretch()
                                            .children(pair.into_iter().enumerate().map(|(col_ix, item)| {
                                                let item_id = row_ix * 2 + col_ix;
                                                let p_open = item.path.clone();
                                                let name = item.name.clone();
                                                if item.is_image {
                                                    div()
                                                        .id(("hub-file-card", item_id))
                                                        .relative()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .h(ui_px(88.))
                                                        .rounded(crate::theme::radius::control())
                                                        .overflow_hidden()
                                                        .border_1()
                                                        .border_color(card_border)
                                                        .cursor_pointer()
                                                        .hover(|s| s.opacity(0.9))
                                                        .on_click(cx.listener(move |_, _, _, _| {
                                                            open_path_in_system(&p_open);
                                                        }))
                                                        .child(
                                                            crate::thumb_cache::thumbnail_img(item.path.clone(), 160.0)
                                                                .size_full()
                                                                .object_fit(gpui::ObjectFit::Cover),
                                                        )
                                                        .child(
                                                            div()
                                                                .absolute()
                                                                .left_0()
                                                                .right_0()
                                                                .bottom_0()
                                                                .px_1p5()
                                                                .py(ui_px(2.))
                                                                .bg(rgba(0x00000099))
                                                                .text_size(ui_px(9.5))
                                                                .text_color(gpui::white())
                                                                .truncate()
                                                                .child(name),
                                                        )
                                                        .into_any_element()
                                                } else if item.is_dir {
                                                    let sub_lbl = format!(
                                                        "{} {}",
                                                        item.child_count,
                                                        if item.child_count == 1 {
                                                            crate::i18n::tr(lang, "item", "elemento")
                                                        } else {
                                                            crate::i18n::tr(lang, "items", "elementos")
                                                        }
                                                    );
                                                    v_flex()
                                                        .id(("hub-file-card", item_id))
                                                        .flex_1()
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .h(ui_px(88.))
                                                        .p_2p5()
                                                        .rounded(crate::theme::radius::control())
                                                        .bg(row_hover)
                                                        .border_1()
                                                        .border_color(card_border)
                                                        .justify_between()
                                                        .cursor_pointer()
                                                        .hover(move |s| s.border_color(primary.opacity(0.5)))
                                                        .on_click(cx.listener(move |_, _, _, _| {
                                                            open_path_in_system(&p_open);
                                                        }))
                                                        .child(
                                                            v_flex()
                                                                .w_full()
                                                                .min_w_0()
                                                                .gap(ui_px(2.))
                                                                .child(
                                                                    div()
                                                                        .w_full()
                                                                        .min_w_0()
                                                                        .text_size(ui_px(12.))
                                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                                        .text_color(fg)
                                                                        .truncate()
                                                                        .child(name),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .w_full()
                                                                        .min_w_0()
                                                                        .truncate()
                                                                        .text_size(ui_px(10.5))
                                                                        .text_color(muted)
                                                                        .child(sub_lbl),
                                                                ),
                                                        )
                                                        .child(
                                                            Icon::new(LucideIconName::Folder)
                                                                .size(ui_px(14.))
                                                                .text_color(muted),
                                                        )
                                                        .into_any_element()
                                                } else {
                                                    let ext_lbl = if item.ext.is_empty() {
                                                        "FILE".to_string()
                                                    } else {
                                                        item.ext.to_ascii_uppercase()
                                                    };
                                                    let size_lbl = format_human_bytes(item.size_bytes);
                                                    v_flex()
                                                        .id(("hub-file-card", item_id))
                                                        .flex_1()
                                                        .min_w_0()
                                                        .overflow_hidden()
                                                        .h(ui_px(88.))
                                                        .p_2p5()
                                                        .rounded(crate::theme::radius::control())
                                                        .bg(row_hover)
                                                        .border_1()
                                                        .border_color(card_border)
                                                        .justify_between()
                                                        .cursor_pointer()
                                                        .hover(move |s| s.border_color(primary.opacity(0.5)))
                                                        .on_click(cx.listener(move |_, _, _, _| {
                                                            open_path_in_system(&p_open);
                                                        }))
                                                        .child(
                                                            div()
                                                                .w_full()
                                                                .min_w_0()
                                                                .text_size(ui_px(11.5))
                                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                                .text_color(fg)
                                                                .truncate()
                                                                .child(name),
                                                        )
                                                        .child(
                                                            h_flex()
                                                                .w_full()
                                                                .min_w_0()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap_1()
                                                                .child(
                                                                    h_flex()
                                                                        .min_w_0()
                                                                        .items_center()
                                                                        .gap_1()
                                                                        .child(
                                                                            Icon::new(LucideIconName::FileText)
                                                                                .size(ui_px(12.))
                                                                                .flex_shrink_0()
                                                                                .text_color(muted),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .min_w_0()
                                                                                .truncate()
                                                                                .text_size(ui_px(9.5))
                                                                                .text_color(muted)
                                                                                .child(ext_lbl),
                                                                        ),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .flex_shrink_0()
                                                                        .text_size(ui_px(9.5))
                                                                        .text_color(muted)
                                                                        .child(size_lbl),
                                                                ),
                                                        )
                                                        .into_any_element()
                                                }
                                            }))
                                            .when(is_single, |r| {
                                                r.child(div().flex_1().min_w_0())
                                            })
                                    })),
                            )
                        }
                    }),
            );

        // ---- ROOT CONTAINER ----
        div()
            .id("project-hub-scroll")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .overflow_x_hidden()
            .when(cx.theme().background.alpha >= 0.999 && !self.has_wallpaper(), |d| {
                d.bg(cx.theme().background)
            })
            .child(
                v_flex()
                    .w_full()
                    .max_w(ui_px(1160.))
                    .mx_auto()
                    .pt(ui_px(62.))
                    .pb(ui_px(56.))
                    .px(ui_px(if chat_area_width < 640.0 { 20. } else { 24. }))
                    .gap_5()
                    // Breadcrumb row: Projects / <Name> + Back to chat
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .pb_1()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .text_size(ui_px(12.))
                                    .child(
                                        div()
                                            .id("hub-crumb-projects")
                                            .cursor_pointer()
                                            .text_color(muted)
                                            .hover(|s| s.text_color(fg))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.open_projects_modal(
                                                    Some(dir_for_projects_crumb.clone()),
                                                    window,
                                                    cx,
                                                );
                                            }))
                                            .child(crate::i18n::tr(lang, "Projects", "Proyectos")),
                                    )
                                    .child(div().text_color(gpui::Hsla { alpha: 0.45, ..muted }).child("/"))
                                    .child(
                                        div()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(project_name),
                                    ),
                            )
                            .when(has_active_chat, |row| {
                                row.child(
                                    Button::new("hub-back-to-chat")
                                        .xsmall()
                                        .rounded_full()
                                        .ghost()
                                        .icon(LucideIconName::ChevronLeft)
                                        .label(crate::i18n::tr(lang, "Back to chat", "Volver al chat"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.project_hub_dir = None;
                                            cx.notify();
                                        })),
                                )
                            }),
                    )
                    // Main responsive 2-column body
                    .child(if is_wide {
                        h_flex()
                            .w_full()
                            .items_start()
                            .gap_6()
                            .child(left_column)
                            .child(right_column)
                            .into_any_element()
                    } else {
                        v_flex()
                            .w_full()
                            .gap_5()
                            .child(left_column)
                            .child(right_column)
                            .into_any_element()
                    }),
            )
    }

    /// Tarjeta de tareas del proyecto dentro del Project Hub: agrupa subtareas por chat
    /// (con progreso y botón «Completar chat» al terminar todas) + tareas sueltas del proyecto.
    fn render_project_hub_tasks_card(
        &self,
        dir: &Path,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let lang = self.ui_language;
        let pal = crate::theme::current_palette();
        let fg = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let primary = cx.theme().primary;
        let card_bg = gpui::rgb_to_hsla(pal.glass_hub_card_bg());
        let card_border = pal.glass_border();
        let row_hover = pal.row_hover;
        let pill_bg = pal.pill_active_bg;
        let ok_col = gpui::rgb_to_hsla(pal.ok);

        let proj_todos: Vec<orchestrator_runtime::workspace_state::TodoItem> = self
            .todos
            .iter()
            .filter(|item| thread_manage::todo_belongs_to_project(item, &self.threads, dir))
            .cloned()
            .collect();

        let total_tasks = proj_todos.len();
        let done_tasks = proj_todos.iter().filter(|i| i.completed).count();

        // Agrupar tareas vinculadas por chat (preservando orden y poniendo activos primero).
        let mut chat_groups: Vec<(ThreadId, String, bool, Vec<orchestrator_runtime::workspace_state::TodoItem>)> =
            Vec::new();
        let mut unlinked_tasks: Vec<orchestrator_runtime::workspace_state::TodoItem> = Vec::new();
        for item in proj_todos {
            let linked = item.thread_id.as_deref().and_then(|tid_s| {
                self.threads
                    .iter()
                    .find(|t| !t.is_trashed() && !t.is_assistant_bot && t.id.to_string() == tid_s)
            });
            if let Some(th) = linked {
                if let Some((_, _, _, list)) = chat_groups.iter_mut().find(|(id, _, _, _)| *id == th.id) {
                    list.push(item);
                } else {
                    let title = strip_recovered_project_prefix(&th.title, &th.working_dir);
                    chat_groups.push((th.id, title, th.archived, vec![item]));
                }
            } else {
                unlinked_tasks.push(item);
            }
        }
        chat_groups.sort_by_key(|(_, _, archived, _)| *archived);

        let target_chat_label: Option<(ThreadId, String)> = self
            .project_hub_todo_target_chat
            .and_then(|tid| {
                self.threads
                    .iter()
                    .find(|t| t.id == tid && !t.is_trashed() && !t.is_assistant_bot)
                    .map(|t| (tid, strip_recovered_project_prefix(&t.title, &t.working_dir)))
            });

        v_flex()
            .w_full()
            .p_3p5()
            .gap_2p5()
            .rounded(crate::theme::radius::surface())
            .when(!cfg!(target_os = "windows"), |d| d.rounded_smoothing_ios())
            .bg(card_bg)
            .border_1()
            .border_color(card_border)
            // Header
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Icon::empty()
                                    .data(todo_trash_modals::TODO_CHECK_ICON_SVG)
                                    .size(ui_px(13.5))
                                    .text_color(if total_tasks > 0 && done_tasks == total_tasks {
                                        ok_col
                                    } else {
                                        muted
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(ui_px(13.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(fg)
                                    .child(crate::i18n::tr(lang, "Tasks", "Tareas")),
                            )
                            .when(total_tasks > 0, |row| {
                                let all_done = done_tasks == total_tasks;
                                row.child(
                                    div()
                                        .px_1p5()
                                        .py(ui_px(1.))
                                        .rounded_full()
                                        .bg(if all_done {
                                            ok_col.opacity(0.16)
                                        } else {
                                            gpui::rgb_to_hsla(pill_bg)
                                        })
                                        .text_size(ui_px(10.))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(if all_done { ok_col } else { muted })
                                        .child(format!("{done_tasks}/{total_tasks}")),
                                )
                            }),
                    )
                    .child(
                        Button::new("hub-open-all-todos-btn")
                            .xsmall()
                            .ghost()
                            .rounded_full()
                            .label(crate::i18n::tr(lang, "All tasks", "Todas"))
                            .on_click(cx.listener({
                                let proj_dir = dir.to_path_buf();
                                move |this, _, window, cx| {
                                    this.todo_selected_project = Some(proj_dir.clone());
                                    this.todo_selected_chat = None;
                                    this.todo_link_picker_for = None;
                                    this.modal_standalone = true;
                                    this.active_modal = Some(ActiveModal::TodoList);
                                    this.todo_title_input.update(cx, |s, cx| s.focus(window, cx));
                                    cx.notify();
                                }
                            })),
                    ),
            )
            // Optional active target chat pill when adding subtasks to a specific chat
            .when_some(target_chat_label, |col, (_, chat_title)| {
                col.child(
                    h_flex()
                        .items_center()
                        .gap_1p5()
                        .child(
                            div()
                                .text_size(ui_px(10.5))
                                .text_color(muted)
                                .child(crate::i18n::tr(
                                    lang,
                                    "Adding subtask to:",
                                    "Añadiendo subtarea a:",
                                )),
                        )
                        .child(
                            h_flex()
                                .id("hub-todo-clear-target-chat")
                                .px_2()
                                .py(ui_px(1.5))
                                .rounded_full()
                                .bg(primary.opacity(0.14))
                                .border_1()
                                .border_color(primary.opacity(0.35))
                                .items_center()
                                .gap_1()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.project_hub_todo_target_chat = None;
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .max_w(ui_px(220.))
                                        .truncate()
                                        .text_size(ui_px(10.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(fg)
                                        .child(chat_title),
                                )
                                .child(
                                    Icon::new(LucideIconName::Close)
                                        .size(ui_px(10.))
                                        .text_color(muted),
                                ),
                        ),
                )
            })
            // Inline quick-add bar (sleek pill container — #29)
            .child(
                h_flex()
                    .w_full()
                    .px_2p5()
                    .py_1p5()
                    .rounded_full()
                    .bg(pill_bg)
                    .border_1()
                    .border_color(card_border)
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Input::new(&self.project_hub_todo_input)
                                    .small()
                                    .appearance(false)
                                    .bg(gpui::transparent_black()),
                            ),
                    )
                    .child(
                        Button::new("hub-todo-add-btn")
                            .xsmall()
                            .rounded_full()
                            .outline()
                            .label(if self.project_hub_todo_target_chat.is_some() {
                                crate::i18n::tr(lang, "+ Subtask", "+ Subtarea")
                            } else {
                                crate::i18n::tr(lang, "Add", "Añadir")
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_todo_from_project_hub(false, window, cx);
                            })),
                    )
                    .when(self.project_hub_todo_target_chat.is_none(), |row| {
                        row.child(
                            Button::new("hub-todo-add-chat-btn")
                                .xsmall()
                                .rounded_full()
                                .primary()
                                .label("+ Chat")
                                .tooltip(crate::i18n::tr(
                                    lang,
                                    "Add task and create a linked chat in this project",
                                    "Añadir tarea y crear un chat vinculado en este proyecto",
                                ))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_todo_from_project_hub(true, window, cx);
                                })),
                        )
                    }),
            )
            // Body: empty state OR chat-grouped subtasks + unlinked tasks
            .child(if chat_groups.is_empty() && unlinked_tasks.is_empty() {
                div()
                    .py_1()
                    .text_size(ui_px(11.5))
                    .text_color(muted)
                    .child(crate::i18n::tr(
                        lang,
                        "No tasks in this project yet. Add one above or create subtasks inside any chat.",
                        "Aún no hay tareas en este proyecto. Añade una arriba o crea subtareas dentro de cualquier chat.",
                    ))
                    .into_any_element()
            } else {
                let has_both = !chat_groups.is_empty() && !unlinked_tasks.is_empty();
                v_flex()
                    .w_full()
                    .gap_2p5()
                    .children(chat_groups.into_iter().enumerate().map(
                        |(cg_ix, (tid, chat_title, is_archived, subtasks))| {
                            let done_n = subtasks.iter().filter(|s| s.completed).count();
                            let total_n = subtasks.len();
                            let all_done = total_n > 0 && done_n == total_n;
                            let remaining = total_n.saturating_sub(done_n);

                            v_flex()
                                .id(("hub-todo-chat-grp", cg_ix))
                                .w_full()
                                .gap_1()
                                .p_2()
                                .rounded(crate::theme::radius::control())
                                .bg(pal.pill_bg)
                                .border_1()
                                .border_color(if all_done && !is_archived {
                                    ok_col.opacity(0.45)
                                } else {
                                    gpui::rgb_to_hsla(card_border)
                                })
                                // Chat group header
                                .child(
                                    h_flex()
                                        .w_full()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            h_flex()
                                                .id(("hub-todo-open-chat", cg_ix))
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_1p5()
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.8))
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.switch_to_thread(tid, window, cx);
                                                }))
                                                .child(
                                                    Icon::new(LucideIconName::MessageSquare)
                                                        .size(ui_px(11.5))
                                                        .flex_shrink_0()
                                                        .text_color(if is_archived { muted } else { primary }),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_xs()
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(if is_archived { muted } else { fg })
                                                        .when(is_archived, |d| d.line_through())
                                                        .child(chat_title),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .px_1p5()
                                                        .py(ui_px(0.5))
                                                        .rounded_full()
                                                        .bg(if all_done {
                                                            ok_col.opacity(0.16)
                                                        } else {
                                                            gpui::rgb_to_hsla(pill_bg)
                                                        })
                                                        .text_size(ui_px(10.))
                                                        .font_weight(gpui::FontWeight::MEDIUM)
                                                        .text_color(if all_done { ok_col } else { muted })
                                                        .child(format!("{done_n}/{total_n}")),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new(("hub-todo-add-sub", cg_ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Plus)
                                                        .tooltip(crate::i18n::tr(
                                                            lang,
                                                            "Add subtask to this chat",
                                                            "Añadir subtarea a este chat",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.project_hub_todo_target_chat = Some(tid);
                                                            this.project_hub_todo_input
                                                                .update(cx, |i, cx| i.focus(window, cx));
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(if is_archived {
                                                    Button::new(("hub-todo-reopen-chat", cg_ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .label(crate::i18n::tr(lang, "Reopen", "Reabrir"))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            this.reopen_chat_from_todos(tid, cx);
                                                        }))
                                                        .into_any_element()
                                                } else if all_done {
                                                    div()
                                                        .id(("hub-todo-complete-chat", cg_ix))
                                                        .px_2()
                                                        .py(ui_px(2.5))
                                                        .rounded_full()
                                                        .bg(ok_col.opacity(0.20))
                                                        .border_1()
                                                        .border_color(ok_col.opacity(0.5))
                                                        .text_size(ui_px(10.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(ok_col)
                                                        .cursor_pointer()
                                                        .hover(move |s| s.bg(ok_col.opacity(0.30)))
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.complete_chat_from_todos(tid, window, cx);
                                                        }))
                                                        .child(crate::i18n::tr(
                                                            lang,
                                                            "Complete chat",
                                                            "Completar chat",
                                                        ))
                                                        .into_any_element()
                                                } else {
                                                    let rem_tip = if lang == crate::i18n::UiLanguage::En {
                                                        format!(
                                                            "Complete {remaining} remaining subtask(s) to finish this chat"
                                                        )
                                                    } else {
                                                        format!(
                                                            "Completa las {remaining} subtarea(s) pendientes para cerrar este chat"
                                                        )
                                                    };
                                                    div()
                                                        .id(("hub-todo-pending-hint", cg_ix))
                                                        .px_1p5()
                                                        .py(ui_px(1.5))
                                                        .rounded_full()
                                                        .text_size(ui_px(10.))
                                                        .text_color(muted)
                                                        .tooltip(move |w, cx| {
                                                            make_wrapped_tooltip(rem_tip.clone(), w, cx)
                                                        })
                                                        .child(if lang == crate::i18n::UiLanguage::En {
                                                            format!("{remaining} left")
                                                        } else {
                                                            format!("Faltan {remaining}")
                                                        })
                                                        .into_any_element()
                                                }),
                                        ),
                                )
                                // Subtask checklist rows
                                .children(subtasks.into_iter().enumerate().map(|(s_ix, sub)| {
                                    let id_toggle = sub.id.clone();
                                    let id_del = sub.id.clone();
                                    let completed = sub.completed;
                                    h_flex()
                                        .id(("hub-sub-row", cg_ix * 1000 + s_ix))
                                        .w_full()
                                        .pl_4()
                                        .pr_1()
                                        .py(ui_px(3.))
                                        .rounded(crate::theme::radius::control())
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .hover(move |s| s.bg(row_hover))
                                        .child(
                                            h_flex()
                                                .id(("hub-sub-toggle", cg_ix * 1000 + s_ix))
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.toggle_todo_completed(&id_toggle, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .size(ui_px(15.))
                                                        .rounded_full()
                                                        .border_1()
                                                        .border_color(if completed { ok_col } else { muted })
                                                        .bg(if completed {
                                                            ok_col.opacity(0.22)
                                                        } else {
                                                            gpui::hsla(0.0, 0.0, 0.0, 0.0)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .when(completed, |b| {
                                                            b.child(
                                                                Icon::new(LucideIconName::Check)
                                                                    .size(ui_px(10.))
                                                                    .text_color(ok_col),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_xs()
                                                        .text_color(if completed {
                                                            gpui::Hsla { alpha: 0.55, ..fg }
                                                        } else {
                                                            fg
                                                        })
                                                        .when(completed, |d| d.line_through())
                                                        .child(sub.title),
                                                ),
                                        )
                                        .child(
                                            Button::new(("hub-sub-del", cg_ix * 1000 + s_ix))
                                                .xsmall()
                                                .ghost()
                                                .icon(LucideIconName::Close)
                                                .tooltip(crate::i18n::tr(
                                                    lang,
                                                    "Delete subtask",
                                                    "Eliminar subtarea",
                                                ))
                                                .on_click(cx.listener(move |this, _, window, cx| {
                                                    this.confirm_todo_delete(&id_del, window, cx);
                                                })),
                                        )
                                }))
                        },
                    ))
                    .when(!unlinked_tasks.is_empty(), |col| {
                        col.child(
                            v_flex()
                                .w_full()
                                .gap_1()
                                .when(has_both, |v| {
                                    v.child(
                                        div()
                                            .px_1()
                                            .text_size(ui_px(10.5))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(muted)
                                            .child(crate::i18n::tr(
                                                lang,
                                                "Project tasks",
                                                "Tareas del proyecto",
                                            )),
                                    )
                                })
                                .children(unlinked_tasks.into_iter().enumerate().map(|(u_ix, item)| {
                                    let id_toggle = item.id.clone();
                                    let id_chat = item.id.clone();
                                    let id_del = item.id.clone();
                                    let completed = item.completed;
                                    h_flex()
                                        .id(("hub-unlinked-todo", u_ix))
                                        .w_full()
                                        .px_1p5()
                                        .py(ui_px(3.5))
                                        .rounded(crate::theme::radius::control())
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .hover(move |s| s.bg(row_hover))
                                        .child(
                                            h_flex()
                                                .id(("hub-unlinked-toggle", u_ix))
                                                .flex_1()
                                                .min_w_0()
                                                .items_center()
                                                .gap_2()
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.toggle_todo_completed(&id_toggle, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .size(ui_px(15.5))
                                                        .rounded_full()
                                                        .border_1()
                                                        .border_color(if completed { ok_col } else { muted })
                                                        .bg(if completed {
                                                            ok_col.opacity(0.22)
                                                        } else {
                                                            gpui::hsla(0.0, 0.0, 0.0, 0.0)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .when(completed, |b| {
                                                            b.child(
                                                                Icon::new(LucideIconName::Check)
                                                                    .size(ui_px(10.))
                                                                    .text_color(ok_col),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_xs()
                                                        .text_color(if completed {
                                                            gpui::Hsla { alpha: 0.55, ..fg }
                                                        } else {
                                                            fg
                                                        })
                                                        .when(completed, |d| d.line_through())
                                                        .child(item.title),
                                                ),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    Button::new(("hub-todo-start-chat", u_ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .label("+ Chat")
                                                        .tooltip(crate::i18n::tr(
                                                            lang,
                                                            "Create linked chat for this task",
                                                            "Crear chat vinculado para esta tarea",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.create_chat_for_todo(&id_chat, window, cx);
                                                        })),
                                                )
                                                .child(
                                                    Button::new(("hub-todo-del-unlinked", u_ix))
                                                        .xsmall()
                                                        .ghost()
                                                        .icon(LucideIconName::Close)
                                                        .tooltip(crate::i18n::tr(
                                                            lang,
                                                            "Delete task",
                                                            "Eliminar tarea",
                                                        ))
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.confirm_todo_delete(&id_del, window, cx);
                                                        })),
                                                ),
                                        )
                                })),
                        )
                    })
                    .into_any_element()
            })
    }
}
