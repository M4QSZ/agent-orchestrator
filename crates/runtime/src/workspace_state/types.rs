//! Estructuras serializables del estado persistido del espacio de trabajo y sus reportes.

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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_assistant_bot: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned_rules: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree: Option<crate::worktree::WorktreeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_plan: Option<orchestrator_core::TaskPlan>,
    #[serde(default)]
    pub action_plan_collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marathon: Option<SavedMarathonState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compaction_anchor: Option<crate::compact_context::CompactionAnchor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch_base_sha: Option<String>,
    #[serde(default)]
    pub turns: Vec<SavedTurn>,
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

/// Estado global persistido de Cockpit: proyectos abiertos, preferencias y todos los hilos.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SavedWorkspaceState {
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
    #[serde(default)]
    pub theme_preset: String,
    #[serde(default)]
    pub theme_monochrome_accent: bool,
    #[serde(default)]
    pub theme_high_contrast: bool,
    #[serde(default)]
    pub theme_glass: bool,
    #[serde(default)]
    pub theme_glass_opacity_pct: u8,
    #[serde(default)]
    pub ui_language: String,
    #[serde(default)]
    pub threads: Vec<SavedThread>,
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
