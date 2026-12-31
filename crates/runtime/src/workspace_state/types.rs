//! Estructuras serializables del estado persistido del espacio de trabajo y sus reportes.
// cockpit-size: Shared serde workspace schema keeps all SavedWorkspaceState fields and defaults colocated in one canonical definition.

use std::path::PathBuf;

use orchestrator_core::AgentKind;
use serde::{Deserialize, Serialize};

use crate::attachments::AttachmentItem;

/// Acumulados de uso de tokens, costo y turnos guardados por turno o hilo.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SavedUsageTotals {
    pub input: u64,
    pub output: u64,
    pub cache: u64,
    pub thinking: u64,
    pub cost: f64,
    pub has_cost: bool,
    pub turns: u32,
}

/// Registro persistido de un archivo modificado junto con su fragmento de diff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedModifiedFile {
    pub path: String,
    pub snippet: Option<String>,
}

/// Turno individual (usuario o asistente) almacenado en disco.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTurn {
    pub id: usize,
    pub is_user: bool,
    pub user_text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<SavedAttachment>,
    pub markdown_text: String,
    pub kind: AgentKind,
    pub model_label: String,
    pub working_dir: String,
    #[serde(default)]
    pub was_active: bool,
    #[serde(default)]
    pub thinking_text: String,
    #[serde(default)]
    pub analyzed_files: Vec<String>,
    #[serde(default)]
    pub modified_files: Vec<SavedModifiedFile>,
    #[serde(default)]
    pub tools: Vec<(String, String)>,
    #[serde(default)]
    pub usage: SavedUsageTotals,
    #[serde(default)]
    pub error_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_plan: Option<orchestrator_core::TaskPlan>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starred: bool,
}

/// Archivo o imagen adjunta serializada dentro de un turno o prompt en cola.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedAttachment {
    pub path: String,
    pub name: String,
    pub is_image: bool,
    pub size_bytes: u64,
    pub compressed: bool,
}

impl From<&AttachmentItem> for SavedAttachment {
    fn from(item: &AttachmentItem) -> Self {
        Self {
            path: item.path.to_string_lossy().into_owned(),
            name: item.name.clone(),
            is_image: item.is_image,
            size_bytes: item.size_bytes,
            compressed: item.compressed,
        }
    }
}

impl From<SavedAttachment> for AttachmentItem {
    fn from(saved: SavedAttachment) -> Self {
        Self {
            path: PathBuf::from(saved.path),
            name: saved.name,
            is_image: saved.is_image,
            size_bytes: saved.size_bytes,
            compressed: saved.compressed,
        }
    }
}

/// Prompt en cola pendiente de ejecutarse automáticamente en un hilo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedQueuedPrompt {
    pub text: String,
    #[serde(default)]
    pub attachments: Vec<SavedAttachment>,
    pub model_kind: AgentKind,
    #[serde(default)]
    pub model_id: String,
    #[serde(default)]
    pub model_label: String,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub routing_reason: Option<String>,
}

/// Selección de motor, modelo y nivel de esfuerzo asociada a un hilo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedModelSelection {
    pub kind: AgentKind,
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub automatic: bool,
    #[serde(default)]
    pub coordinator: bool,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_tier: Option<String>,
}

/// Estado persistido del **Modo Maratón** (ejecución continua autónoma con auto-rebase de contexto).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedMarathonState {
    pub goal: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub step_count: u32,
    #[serde(default = "default_marathon_max_steps")]
    pub max_steps: u32,
    #[serde(default = "default_marathon_rebase_every")]
    pub rebase_every_steps: u32,
    #[serde(default)]
    pub started_at_epoch: i64,
}

fn default_marathon_max_steps() -> u32 {
    240
}

fn default_marathon_rebase_every() -> u32 {
    8
}

/// Conversación completa (metadatos, sesiones CLI, cola y turnos) guardada por proyecto.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedThread {
    pub id: String,
    pub title: String,
    pub working_dir: String,
    pub last_kind: AgentKind,
    pub last_model_label: String,
    #[serde(default)]
    pub model_selection: Option<SavedModelSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_profile: Option<orchestrator_core::PermissionProfile>,
    #[serde(default)]
    pub cli_sessions: [Option<String>; 4],
    #[serde(default)]
    pub cli_synced_turns: [usize; 4],
    #[serde(default)]
    pub cli_epoch_start: [usize; 4],
    #[serde(default)]
    pub cli_epoch_lean: [bool; 4],
    #[serde(default)]
    pub compact_pending: bool,
    #[serde(default)]
    pub draft_text: String,
    #[serde(default)]
    pub queue_paused: bool,
    #[serde(default)]
    pub queued_prompts: Vec<SavedQueuedPrompt>,
    #[serde(default)]
    pub auto_resume_at: Option<i64>,
    #[serde(default)]
    pub auto_resume_prompt: Option<String>,
    #[serde(default)]
    pub usage: SavedUsageTotals,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trashed_at: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_assistant_bot: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant_context: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_rules: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_skills: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub muted_skills: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<crate::worktree::WorktreeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_plan: Option<orchestrator_core::TaskPlan>,
    #[serde(default)]
    pub action_plan_collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub persistent_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marathon: Option<SavedMarathonState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction_anchor: Option<crate::compact_context::CompactionAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch_base_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_attention: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attention_dismissed_turns: Option<usize>,
    #[serde(default)]
    pub turns: Vec<SavedTurn>,
}

/// Días antes de purgar automáticamente chats archivados.
pub const ARCHIVE_RETENTION_DAYS: i64 = 60;
/// Días antes de purgar automáticamente chats y proyectos en la papelera.
pub const TRASH_RETENTION_DAYS: i64 = 15;

/// Calcula días restantes antes de expirar un elemento archivado o en papelera.
pub fn retention_days_remaining(timestamp_unix: i64, retention_days: i64, now_unix: i64) -> i64 {
    let elapsed_secs = (now_unix - timestamp_unix).max(0);
    let total_secs = retention_days.max(1) * 86_400;
    let remaining_secs = total_secs.saturating_sub(elapsed_secs);
    (remaining_secs + 86_399) / 86_400
}

/// Purga hilos archivados (>= 60 días), hilos en papelera (>= 15 días) y proyectos en papelera (>= 15 días).
/// Retorna `(archivados_purgados, chats_papelera_purgados, proyectos_papelera_purgados)`.
pub fn purge_expired_workspace_items(
    state: &mut SavedWorkspaceState,
    now_unix: i64,
) -> (usize, usize, usize) {
    let archive_ttl = ARCHIVE_RETENTION_DAYS * 86_400;
    let trash_ttl = TRASH_RETENTION_DAYS * 86_400;
    let mut purged_archived = 0usize;
    let mut purged_trashed_threads = 0usize;

    state.threads.retain_mut(|t| {
        if let Some(trashed_at) = t.trashed_at {
            if now_unix.saturating_sub(trashed_at) >= trash_ttl {
                purged_trashed_threads += 1;
                return false;
            }
            return true;
        }
        if t.archived {
            let archived_at = *t.archived_at.get_or_insert(now_unix);
            if now_unix.saturating_sub(archived_at) >= archive_ttl {
                purged_archived += 1;
                return false;
            }
        }
        true
    });

    let before_proj = state.trashed_projects.len();
    state
        .trashed_projects
        .retain(|p| now_unix.saturating_sub(p.trashed_at) < trash_ttl);
    let purged_trashed_projects = before_proj.saturating_sub(state.trashed_projects.len());

    (
        purged_archived,
        purged_trashed_threads,
        purged_trashed_projects,
    )
}

/// Tarea de la lista To-Do opcionalmente vinculada a un proyecto y a un chat específico.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TodoItem {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<i64>,
}

/// Proyecto enviado a la papelera (recuperable durante 15 días antes de purgarse).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrashedProject {
    pub path: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_id: Option<String>,
    pub trashed_at: i64,
}

/// Sección personalizable de proyectos en la barra lateral (estilo ChatGPT / Slack).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectSection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub projects: Vec<String>,
    #[serde(default)]
    pub collapsed: bool,
}

/// Persisted window geometry (logical pixels) for exact session restore.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct SavedWindowBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

fn default_theme_glass() -> bool {
    true
}

fn default_sound_pack() -> String {
    "subtle".into()
}

/// Estado global persistido de Cockpit: proyectos abiertos, preferencias y todos los hilos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedWorkspaceState {
    #[serde(default)]
    pub spaces: super::spaces::Spaces,
    #[serde(default)]
    pub open_projects: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project_sections: Vec<ProjectSection>,
    #[serde(default)]
    pub active_working_dir: String,
    #[serde(default)]
    pub active_thread_id: Option<String>,
    #[serde(default)]
    pub collapsed_folders: Vec<String>,
    #[serde(default)]
    pub new_chat_draft: String,
    #[serde(default)]
    pub selected_model_ix: usize,
    // Stable even if providers reorder, temporarily disappear or rename entries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_chat_model: Option<SavedModelSelection>,
    #[serde(default)]
    pub auto_mode: bool,
    #[serde(default)]
    pub coordinator_mode: bool,
    #[serde(default)]
    pub auto_include_go: bool,
    #[serde(default)]
    pub simple_mode: bool,
    #[serde(default)]
    pub simple_fast_mode: bool,
    /// When `false` (default), `Enter` sends the message and `Shift+Enter` inserts a newline.
    /// When `true`, `Enter` inserts a newline and `Cmd+Enter` (macOS) / `Ctrl+Enter` (Win/Linux) sends.
    #[serde(default)]
    pub enter_starts_new_line: bool,
    /// Only applies to tasks and sections. Chat history and projects always require a decision.
    #[serde(default)]
    pub skip_list_delete_prompt: bool,
    #[serde(default)]
    pub theme_preset: String,
    #[serde(default)]
    pub theme_monochrome_accent: bool,
    #[serde(default)]
    pub theme_high_contrast: bool,
    #[serde(default = "default_theme_glass")]
    pub theme_glass: bool,
    #[serde(default = "crate::app_settings::default_glass_opacity_pct")]
    pub theme_glass_opacity_pct: u8,
    #[serde(default)]
    pub theme_warm_filter: bool,
    #[serde(default = "crate::app_settings::default_warm_filter_pct")]
    pub theme_warm_filter_pct: u8,
    #[serde(default)]
    pub theme_gpu_blur: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_wallpaper_path: Option<String>,
    #[serde(default = "default_theme_glass")]
    pub sound_enabled: bool,
    #[serde(default = "default_sound_pack")]
    pub sound_pack: String,
    #[serde(default = "crate::ui_sounds::clamp_default_volume")]
    pub sound_volume_pct: u8,
    #[serde(default)]
    pub sound_only_unfocused: bool,
    #[serde(default = "default_theme_glass")]
    pub sound_micro_ui: bool,
    #[serde(default = "default_theme_glass")]
    pub sound_nav_ui: bool,
    #[serde(default = "default_theme_glass")]
    pub sound_pet_sfx: bool,
    #[serde(default)]
    pub ui_language: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub todos: Vec<TodoItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trashed_projects: Vec<TrashedProject>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_open: Option<bool>,
    #[serde(default)]
    pub recents_collapsed: bool,
    #[serde(default)]
    pub sidebar_more_open: bool,
    #[serde(default)]
    pub sidebar_archived_open: bool,
    #[serde(default)]
    pub right_panel_open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right_panel_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_bounds: Option<SavedWindowBounds>,
    /// Perfil de cuenta activo seleccionado por motor `[Claude, Codex, AGY, OpenCode]`.
    #[serde(default)]
    pub account_choice: [Option<String>; 4],
    #[serde(default)]
    pub threads: Vec<SavedThread>,
}

impl Default for SavedWorkspaceState {
    fn default() -> Self {
        Self {
            spaces: Default::default(),
            open_projects: Vec::new(),
            project_sections: Vec::new(),
            active_working_dir: String::new(),
            active_thread_id: None,
            collapsed_folders: Vec::new(),
            new_chat_draft: String::new(),
            selected_model_ix: 0,
            new_chat_model: None,
            auto_mode: false,
            coordinator_mode: false,
            auto_include_go: false,
            simple_mode: false,
            simple_fast_mode: false,
            enter_starts_new_line: false,
            skip_list_delete_prompt: false,
            theme_preset: String::new(),
            theme_monochrome_accent: false,
            theme_high_contrast: false,
            theme_glass: true,
            theme_glass_opacity_pct: crate::app_settings::DEFAULT_GLASS_OPACITY_PCT,
            theme_warm_filter: false,
            theme_warm_filter_pct: crate::app_settings::DEFAULT_WARM_FILTER_PCT,
            theme_gpu_blur: false,
            theme_wallpaper_path: None,
            sound_enabled: true,
            sound_pack: default_sound_pack(),
            sound_volume_pct: crate::ui_sounds::DEFAULT_SOUND_VOLUME_PCT,
            sound_only_unfocused: false,
            sound_micro_ui: true,
            sound_nav_ui: true,
            sound_pet_sfx: true,
            ui_language: String::new(),
            todos: Vec::new(),
            trashed_projects: Vec::new(),
            sidebar_width: None,
            sidebar_open: None,
            recents_collapsed: false,
            sidebar_more_open: false,
            sidebar_archived_open: false,
            right_panel_open: false,
            right_panel_width: None,
            window_bounds: None,
            account_choice: [None, None, None, None],
            threads: Vec::new(),
        }
    }
}

/// Resultado de fusionar hilos entrantes (espejos o equipos remotos) con los locales.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MergeReport {
    pub added_threads: usize,
    pub updated_threads: usize,
    pub added_turns: usize,
}

/// Resumen de archivos limpiados durante el mantenimiento periódico de `app_data_dir()`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AppDataCleanupReport {
    pub removed_tmp_files: usize,
    pub pruned_checkpoints: usize,
    pub pruned_jobs: usize,
    pub pruned_attachments: usize,
    pub pruned_expired_images: usize,
    pub truncated_logs: usize,
}

/// Resumen de chats recuperados desde `sessions/trash` e historiales locales de CLIs.
#[derive(Debug, Default, Clone)]
pub struct CliRecoveryResult {
    pub threads: Vec<SavedThread>,
    pub from_trash: usize,
    pub from_agy: usize,
    pub from_codex: usize,
    pub from_claude: usize,
}
