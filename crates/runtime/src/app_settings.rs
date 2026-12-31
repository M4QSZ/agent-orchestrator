//! Sincronización bidireccional de ajustes de Cockpit entre el servidor MCP y la UI GPUI.
// cockpit-size: Unified bidirectional settings snapshot, patch schema, and IPC loader keep all field mappings atomic in one module.
//!
//! Permite que cualquier IA (Claude, Codex, Antigravity, OpenCode) consulte y cambie ajustes
//! de Cockpit a petición del usuario (Modo Simple, Modo Auto, Coordinador, Tema, Permisos,
//! Esfuerzo, Modelo, Preset, Modo Juego, Control PC, Caveman, Lean MCP, etc.) sin que el
//! usuario tenga que navegar menús manualmente.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const SNAPSHOT_FILE: &str = "ui_settings_snapshot.json";
const IPC_DIR: &str = "settings_ipc";

/// Catálogo estable de las 23 paletas visuales de Cockpit `(id, nombre, categoría)`.
pub const THEME_PRESETS: &[(&str, &str, &str)] = &[
    ("suite-cockpit", "Cockpit", "Suite"),
    ("suite-cluster", "Cluster", "Suite"),
    ("suite-kepler", "Kepler", "Suite"),
    ("suite-tess", "Tess", "Suite"),
    ("suite-obliterate", "Obliterate", "Suite"),
    ("cockpit-graphite", "Cockpit Graphite", "Neutral"),
    ("obsidian-oled", "Obsidian OLED", "Neutral"),
    ("github-dimmed", "GitHub Dark Dimmed", "Neutral"),
    ("tokyo-night", "Tokyo Night", "Classic"),
    ("tokyo-storm", "Tokyo Night Storm", "Classic"),
    ("catppuccin-mocha", "Catppuccin Mocha", "Classic"),
    ("one-dark-pro", "One Dark Pro", "Classic"),
    ("dracula", "Dracula", "Classic"),
    ("nord", "Nord", "Classic"),
    ("gruvbox-dark", "Gruvbox Dark", "Warm"),
    ("kanagawa-wave", "Kanagawa Wave", "Warm"),
    ("rose-pine", "Rosé Pine", "Warm"),
    ("everforest-dark", "Everforest Dark", "Warm"),
    ("ayu-mirage", "Ayu Mirage", "Warm"),
    ("monokai-pro", "Monokai Pro", "Warm"),
    ("paper-light", "Paper Light", "Light"),
    ("tokyo-day", "Tokyo Night Day", "Light"),
    ("catppuccin-latte", "Catppuccin Latte", "Light"),
];

/// Resuelve un id, nombre o alias humano en español/inglés a un id canónico de tema.
pub fn resolve_theme_id(raw: &str) -> Option<&'static str> {
    let key = raw.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    let alias = match key.as_str() {
        "default" | "base" | "predeterminado" => Some("suite-cockpit"),
        "oscuro" | "dark" | "graphite" | "grafito" => Some("cockpit-graphite"),
        "oled" | "negro" | "black" | "obsidian" => Some("obsidian-oled"),
        "github" | "github-dark" | "dimmed" => Some("github-dimmed"),
        "tokyo" => Some("tokyo-night"),
        "storm" | "tokyo-night-storm" => Some("tokyo-storm"),
        "catppuccin" | "mocha" => Some("catppuccin-mocha"),
        "onedark" | "one-dark" => Some("one-dark-pro"),
        "gruvbox" => Some("gruvbox-dark"),
        "kanagawa" => Some("kanagawa-wave"),
        "rose" | "rosé" | "rosepine" => Some("rose-pine"),
        "everforest" => Some("everforest-dark"),
        "ayu" | "mirage" => Some("ayu-mirage"),
        "monokai" => Some("monokai-pro"),
        "claro" | "light" | "blanco" | "white" | "dia" | "día" | "paper" => Some("paper-light"),
        "tokyo-night-day" => Some("tokyo-day"),
        "latte" => Some("catppuccin-latte"),
        _ => None,
    };
    if let Some(hit) = alias {
        return Some(hit);
    }
    THEME_PRESETS
        .iter()
        .find(|(id, name, _)| {
            id.eq_ignore_ascii_case(&key)
                || name.eq_ignore_ascii_case(&key)
                || id.replace('-', " ") == key
        })
        .map(|(id, _, _)| *id)
}

/// Normaliza un perfil de permisos a `"read_only" | "accept_edits" | "full_access"`.
pub fn normalize_permission_profile(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "read_only" | "readonly" | "read-only" | "safe" | "safe_read_only" | "plan"
        | "solo lectura" | "lectura" => Some("read_only"),
        "accept_edits" | "accept-edits" | "edit" | "edits" | "editar" | "editar archivos"
        | "normal" => Some("accept_edits"),
        "full_access" | "full-access" | "full" | "bypass" | "full_auto_bypass"
        | "acceso completo" | "completo" | "turbo" => Some("full_access"),
        _ => None,
    }
}

/// Normaliza el nivel de esfuerzo a `"auto" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra"`.
pub fn normalize_effort(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "auto" | "automatic" | "automático" | "automatico" | "default" | "none" => Some("auto"),
        "low" | "bajo" | "rapido" | "rápido" => Some("low"),
        "medium" | "med" | "medio" | "normal" => Some("medium"),
        "high" | "alto" => Some("high"),
        "xhigh" | "extra" | "muy alto" => Some("xhigh"),
        "max" | "máximo" | "maximo" => Some("max"),
        "ultra" => Some("ultra"),
        _ => None,
    }
}

/// Normaliza la política de esfuerzo de subagentes a `"auto" | "inherit" | "low" | "medium" | "high" | "xhigh" | "max" | "ultra"`.
pub fn normalize_subagent_effort_policy(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "inherit" | "heredar" | "parent" | "coordinator" => Some("inherit"),
        _ => normalize_effort(raw),
    }
}

/// Normaliza el idioma de la interfaz a `"en" | "es"`.
pub fn normalize_ui_language(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "en" | "en-us" | "en-gb" | "english" | "ingles" | "inglés" => Some("en"),
        "es" | "es-es" | "es-419" | "spanish" | "espanol" | "español" => Some("es"),
        _ => None,
    }
}

/// Normaliza el perfil MCP a `"codemode" | "full" | "lazy" | "code"`.
pub fn normalize_mcp_profile(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "codemode" | "code_mode" | "code-mode" | "2tool" | "2-tool" | "cloudflare" => {
            Some("codemode")
        }
        "full" | "default" | "normal" | "none" | "off" => Some("full"),
        "lazy" => Some("lazy"),
        "code" => Some("code"),
        _ => None,
    }
}

/// Snapshot vivo de los ajustes de Cockpit escrito por la UI para lectura inmediata vía MCP.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppSettingsSnapshot {
    #[serde(default)]
    pub simple_mode: bool,
    #[serde(default)]
    pub simple_fast_mode: bool,
    #[serde(default)]
    pub auto_mode: bool,
    #[serde(default)]
    pub coordinator_mode: bool,
    #[serde(default)]
    pub auto_include_go: bool,
    #[serde(default)]
    pub game_mode: bool,
    #[serde(default)]
    pub caveman_mode: bool,
    #[serde(default)]
    pub lean_mcp: bool,
    #[serde(default)]
    pub browser: bool,
    #[serde(default)]
    pub pc_control: bool,
    #[serde(default = "default_true")]
    pub sidebar_open: bool,
    #[serde(default)]
    pub right_panel_open: bool,
    #[serde(default)]
    pub isolate_next_chat_worktree: bool,
    #[serde(default = "default_theme")]
    pub theme_preset: String,
    #[serde(default)]
    pub theme_monochrome_accent: bool,
    #[serde(default)]
    pub theme_high_contrast: bool,
    #[serde(default = "default_true")]
    pub theme_glass: bool,
    #[serde(default = "default_glass_opacity_pct")]
    pub theme_glass_opacity_pct: u8,
    #[serde(default)]
    pub theme_warm_filter: bool,
    #[serde(default = "default_warm_filter_pct")]
    pub theme_warm_filter_pct: u8,
    #[serde(default = "default_true")]
    pub sound_enabled: bool,
    #[serde(default = "default_sound_pack")]
    pub sound_pack: String,
    #[serde(default = "crate::ui_sounds::clamp_default_volume")]
    pub sound_volume_pct: u8,
    #[serde(default)]
    pub sound_only_unfocused: bool,
    #[serde(default = "default_true")]
    pub sound_micro_ui: bool,
    #[serde(default = "default_true")]
    pub sound_nav_ui: bool,
    #[serde(default = "default_true")]
    pub sound_pet_sfx: bool,
    #[serde(default = "default_ui_language")]
    pub ui_language: String,
    #[serde(default = "default_profile")]
    pub permission_profile: String,
    #[serde(default = "default_effort")]
    pub effort: String,
    #[serde(default = "default_subagent_effort_policy")]
    pub subagent_effort_policy: String,
    #[serde(default)]
    pub model_id: String,
    #[serde(default)]
    pub model_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_preset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_profile: Option<String>,
}

fn default_true() -> bool {
    true
}

fn default_theme() -> String {
    "suite-cockpit".into()
}

fn default_sound_pack() -> String {
    "subtle".into()
}

fn default_ui_language() -> String {
    "es".into()
}

fn default_profile() -> String {
    "full_access".into()
}

fn default_effort() -> String {
    "auto".into()
}

fn default_subagent_effort_policy() -> String {
    "auto".into()
}

pub const MIN_GLASS_OPACITY_PCT: u8 = 20;
pub const MAX_GLASS_OPACITY_PCT: u8 = 95;
pub const DEFAULT_GLASS_OPACITY_PCT: u8 = 55;

pub fn default_glass_opacity_pct() -> u8 {
    DEFAULT_GLASS_OPACITY_PCT
}

pub fn clamp_glass_opacity_pct(raw: u8) -> u8 {
    if raw == 0 {
        default_glass_opacity_pct()
    } else {
        raw.clamp(MIN_GLASS_OPACITY_PCT, MAX_GLASS_OPACITY_PCT)
    }
}

pub const MIN_WARM_FILTER_PCT: u8 = 10;
pub const MAX_WARM_FILTER_PCT: u8 = 100;
pub const DEFAULT_WARM_FILTER_PCT: u8 = 40;

pub fn default_warm_filter_pct() -> u8 {
    DEFAULT_WARM_FILTER_PCT
}

pub fn clamp_warm_filter_pct(raw: u8) -> u8 {
    if raw == 0 {
        default_warm_filter_pct()
    } else {
        raw.clamp(MIN_WARM_FILTER_PCT, MAX_WARM_FILTER_PCT)
    }
}

impl Default for AppSettingsSnapshot {
    fn default() -> Self {
        Self {
            simple_mode: false,
            simple_fast_mode: false,
            auto_mode: false,
            coordinator_mode: false,
            auto_include_go: false,
            game_mode: false,
            caveman_mode: false,
            lean_mcp: false,
            browser: false,
            pc_control: false,
            sidebar_open: true,
            right_panel_open: false,
            isolate_next_chat_worktree: false,
            theme_preset: default_theme(),
            theme_monochrome_accent: false,
            theme_high_contrast: false,
            theme_glass: true,
            theme_glass_opacity_pct: default_glass_opacity_pct(),
            theme_warm_filter: false,
            theme_warm_filter_pct: default_warm_filter_pct(),
            sound_enabled: true,
            sound_pack: default_sound_pack(),
            sound_volume_pct: crate::ui_sounds::DEFAULT_SOUND_VOLUME_PCT,
            sound_only_unfocused: false,
            sound_micro_ui: true,
            sound_nav_ui: true,
            sound_pet_sfx: true,
            ui_language: default_ui_language(),
            permission_profile: default_profile(),
            effort: default_effort(),
            subagent_effort_policy: default_subagent_effort_policy(),
            model_id: String::new(),
            model_label: String::new(),
            active_preset_id: None,
            mcp_profile: None,
        }
    }
}

/// Cambio parcial encolado por el servidor MCP y drenado por la UI en su bucle de 1 s.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct AppSettingsPatch {
    /// Destination for model controls. Focus can change before the UI drains IPC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_thread_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simple_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simple_fast_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinator_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_include_go: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caveman_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lean_mcp: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pc_control: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_open: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right_panel_open: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolate_next_chat_worktree: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_monochrome_accent: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_high_contrast: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_glass: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_glass_opacity_pct: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_warm_filter: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_warm_filter_pct: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_pack: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_volume_pct: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_only_unfocused: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_micro_ui: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_nav_ui: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_pet_sfx: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent_effort_policy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reload_bridges: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reload_rules: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_profile: Option<String>,
}

impl AppSettingsPatch {
    pub fn is_empty(&self) -> bool {
        self.simple_mode.is_none()
            && self.simple_fast_mode.is_none()
            && self.auto_mode.is_none()
            && self.coordinator_mode.is_none()
            && self.auto_include_go.is_none()
            && self.game_mode.is_none()
            && self.caveman_mode.is_none()
            && self.lean_mcp.is_none()
            && self.browser.is_none()
            && self.pc_control.is_none()
            && self.sidebar_open.is_none()
            && self.right_panel_open.is_none()
            && self.isolate_next_chat_worktree.is_none()
            && self.theme_preset.is_none()
            && self.theme_monochrome_accent.is_none()
            && self.theme_high_contrast.is_none()
            && self.theme_glass.is_none()
            && self.theme_glass_opacity_pct.is_none()
            && self.theme_warm_filter.is_none()
            && self.theme_warm_filter_pct.is_none()
            && self.sound_enabled.is_none()
            && self.sound_pack.is_none()
            && self.sound_volume_pct.is_none()
            && self.sound_only_unfocused.is_none()
            && self.sound_micro_ui.is_none()
            && self.sound_nav_ui.is_none()
            && self.sound_pet_sfx.is_none()
            && self.ui_language.is_none()
            && self.permission_profile.is_none()
            && self.effort.is_none()
            && self.subagent_effort_policy.is_none()
            && self.model.is_none()
            && self.preset.is_none()
            && self.reload_bridges.is_none()
            && self.reload_rules.is_none()
            && self.mcp_profile.is_none()
    }

    /// Aplica optimistamente el patch sobre un snapshot en disco para consultas inmediatas.
    pub fn apply_to_snapshot(&self, snap: &mut AppSettingsSnapshot) {
        if let Some(v) = self.simple_mode {
            snap.simple_mode = v;
        }
        if let Some(v) = self.simple_fast_mode {
            snap.simple_fast_mode = v;
        }
        if let Some(v) = self.auto_mode {
            snap.auto_mode = v;
        }
        if let Some(v) = self.coordinator_mode {
            snap.coordinator_mode = v;
        }
        if let Some(v) = self.auto_include_go {
            snap.auto_include_go = v;
        }
        if let Some(v) = self.game_mode {
            snap.game_mode = v;
        }
        if let Some(v) = self.caveman_mode {
            snap.caveman_mode = v;
        }
        if let Some(v) = self.lean_mcp {
            snap.lean_mcp = v;
        }
        if let Some(v) = self.browser {
            snap.browser = v;
        }
        if let Some(v) = self.pc_control {
            snap.pc_control = v;
        }
        if let Some(v) = self.sidebar_open {
            snap.sidebar_open = v;
        }
        if let Some(v) = self.right_panel_open {
            snap.right_panel_open = v;
        }
        if let Some(v) = self.isolate_next_chat_worktree {
            snap.isolate_next_chat_worktree = v;
        }
        if let Some(ref v) = self.theme_preset {
            snap.theme_preset = v.clone();
        }
        if let Some(v) = self.theme_monochrome_accent {
            snap.theme_monochrome_accent = v;
        }
        if let Some(v) = self.theme_high_contrast {
            snap.theme_high_contrast = v;
        }
        if let Some(v) = self.theme_glass {
            snap.theme_glass = v;
        }
        if let Some(v) = self.theme_glass_opacity_pct {
            snap.theme_glass_opacity_pct = clamp_glass_opacity_pct(v);
        }
        if let Some(v) = self.theme_warm_filter {
            snap.theme_warm_filter = v;
        }
        if let Some(v) = self.theme_warm_filter_pct {
            snap.theme_warm_filter_pct = clamp_warm_filter_pct(v);
        }
        if let Some(v) = self.sound_enabled {
            snap.sound_enabled = v;
        }
        if let Some(ref v) = self.sound_pack {
            snap.sound_pack = crate::ui_sounds::SoundPack::from_id(v).id().to_string();
        }
        if let Some(v) = self.sound_volume_pct {
            snap.sound_volume_pct = crate::ui_sounds::clamp_volume_pct(v);
        }
        if let Some(v) = self.sound_only_unfocused {
            snap.sound_only_unfocused = v;
        }
        if let Some(v) = self.sound_micro_ui {
            snap.sound_micro_ui = v;
        }
        if let Some(v) = self.sound_nav_ui {
            snap.sound_nav_ui = v;
        }
        if let Some(v) = self.sound_pet_sfx {
            snap.sound_pet_sfx = v;
        }
        if let Some(ref v) = self.ui_language {
            snap.ui_language = v.clone();
        }
        if let Some(ref v) = self.permission_profile {
            snap.permission_profile = v.clone();
        }
        if let Some(ref v) = self.effort {
            snap.effort = v.clone();
        }
        if let Some(ref v) = self.subagent_effort_policy {
            snap.subagent_effort_policy = v.clone();
        }
        if let Some(ref v) = self.model {
            if v.eq_ignore_ascii_case("auto") {
                snap.auto_mode = true;
            } else {
                snap.auto_mode = false;
                snap.model_id = v.clone();
                snap.model_label = v.clone();
            }
        }
        snap.auto_mode &= snap.coordinator_mode;
        if let Some(ref v) = self.preset {
            let clean = v.trim();
            if clean.is_empty() || clean.eq_ignore_ascii_case("none") || clean.eq_ignore_ascii_case("off") {
                snap.active_preset_id = None;
            } else {
                snap.active_preset_id = Some(clean.to_string());
            }
        }
        if let Some(ref v) = self.mcp_profile {
            let clean = v.trim();
            if clean.is_empty() || clean.eq_ignore_ascii_case("default") || clean.eq_ignore_ascii_case("none") || clean.eq_ignore_ascii_case("off") {
                snap.mcp_profile = None;
            } else {
                snap.mcp_profile = Some(clean.to_string());
            }
        }
    }
}

pub fn snapshot_path_in(base: &Path) -> PathBuf {
    base.join(SNAPSHOT_FILE)
}

pub fn ipc_dir_in(base: &Path) -> PathBuf {
    base.join(IPC_DIR)
}

pub fn save_snapshot(snap: &AppSettingsSnapshot) -> Result<(), String> {
    save_snapshot_in(&app_data_dir(), snap)
}

pub fn save_snapshot_in(base: &Path, snap: &AppSettingsSnapshot) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(snap).map_err(|e| e.to_string())?;
    atomic_write_bytes(&snapshot_path_in(base), &bytes)
}

pub fn load_snapshot() -> AppSettingsSnapshot {
    load_snapshot_in(&app_data_dir()).unwrap_or_else(|| {
        let ws = crate::workspace_state::load_workspace_state().unwrap_or_default();
        AppSettingsSnapshot {
            simple_mode: ws.simple_mode,
            simple_fast_mode: ws.simple_fast_mode,
            auto_mode: ws.auto_mode && ws.coordinator_mode,
            coordinator_mode: ws.coordinator_mode,
            auto_include_go: ws.auto_include_go,
            game_mode: crate::offload::is_game_mode(),
            caveman_mode: true,
            pc_control: true,
            theme_preset: if ws.theme_preset.trim().is_empty() {
                default_theme()
            } else {
                ws.theme_preset
            },
            theme_monochrome_accent: ws.theme_monochrome_accent,
            theme_high_contrast: ws.theme_high_contrast,
            theme_glass: ws.theme_glass,
            theme_glass_opacity_pct: clamp_glass_opacity_pct(ws.theme_glass_opacity_pct),
            sound_enabled: ws.sound_enabled,
            sound_pack: crate::ui_sounds::SoundPack::from_id(&ws.sound_pack).id().to_string(),
            sound_volume_pct: crate::ui_sounds::clamp_volume_pct(ws.sound_volume_pct),
            sound_only_unfocused: ws.sound_only_unfocused,
            sound_micro_ui: ws.sound_micro_ui,
            sound_nav_ui: ws.sound_nav_ui,
            sound_pet_sfx: ws.sound_pet_sfx,
            ui_language: if ws.ui_language.trim().is_empty() {
                default_ui_language()
            } else {
                ws.ui_language
            },
            ..Default::default()
        }
    })
}

pub fn load_snapshot_in(base: &Path) -> Option<AppSettingsSnapshot> {
    let raw = std::fs::read(snapshot_path_in(base)).ok()?;
    serde_json::from_slice(&raw).ok()
}

pub fn enqueue_patch(patch: &AppSettingsPatch) -> Result<(), String> {
    if let Some(gm) = patch.game_mode {
        let _ = crate::offload::set_game_mode(gm);
    }
    enqueue_patch_in(&app_data_dir(), patch)
}

pub fn enqueue_patch_in(base: &Path, patch: &AppSettingsPatch) -> Result<(), String> {
    if patch.is_empty() {
        return Ok(());
    }
    let dir = ipc_dir_in(base);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let ts = chrono::Utc::now().timestamp_millis();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file = dir.join(format!("patch-{ts:016}-{pid}-{seq:04}.json"));
    let bytes = serde_json::to_vec_pretty(patch).map_err(|e| e.to_string())?;
    atomic_write_bytes(&file, &bytes)?;

    // The desktop publishes the focused chat snapshot after applying a scoped change.
    if patch.model_thread_id.is_some() {
        return Ok(());
    }
    let mut snap = load_snapshot_in(base).unwrap_or_default();
    patch.apply_to_snapshot(&mut snap);
    let _ = save_snapshot_in(base, &snap);
    Ok(())
}

pub fn drain_patches(max_items: usize) -> Vec<AppSettingsPatch> {
    drain_patches_in(&app_data_dir(), max_items)
}

pub fn drain_patches_in(base: &Path, max_items: usize) -> Vec<AppSettingsPatch> {
    let dir = ipc_dir_in(base);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files.into_iter().take(max_items.max(1)) {
        if let Ok(raw) = std::fs::read(&path) {
            if let Ok(patch) = serde_json::from_slice::<AppSettingsPatch>(&raw) {
                out.push(patch);
            }
        }
        let _ = std::fs::remove_file(&path);
    }
    out
}

/// Formatea un mapa compacto de puentes activos/inactivos junto al snapshot para respuesta MCP.
pub fn format_settings_summary(snap: &AppSettingsSnapshot, enabled_bridges: &[String]) -> String {
    let mut map = BTreeMap::<&str, serde_json::Value>::new();
    map.insert("simple_mode", snap.simple_mode.into());
    map.insert("simple_fast_mode", snap.simple_fast_mode.into());
    map.insert("auto_mode", snap.auto_mode.into());
    map.insert("coordinator_mode", snap.coordinator_mode.into());
    map.insert("auto_include_go", snap.auto_include_go.into());
    map.insert("game_mode", snap.game_mode.into());
    map.insert("caveman_mode", snap.caveman_mode.into());
    map.insert("lean_mcp", snap.lean_mcp.into());
    map.insert("browser", snap.browser.into());
    map.insert("pc_control", snap.pc_control.into());
    map.insert("sidebar_open", snap.sidebar_open.into());
    map.insert("right_panel_open", snap.right_panel_open.into());
    map.insert("isolate_next_chat_worktree", snap.isolate_next_chat_worktree.into());
    map.insert("theme_preset", snap.theme_preset.clone().into());
    map.insert("theme_monochrome_accent", snap.theme_monochrome_accent.into());
    map.insert("theme_high_contrast", snap.theme_high_contrast.into());
    map.insert("theme_glass", snap.theme_glass.into());
    map.insert(
        "theme_glass_opacity_pct",
        clamp_glass_opacity_pct(snap.theme_glass_opacity_pct).into(),
    );
    map.insert("sound_enabled", snap.sound_enabled.into());
    map.insert("sound_pack", snap.sound_pack.clone().into());
    map.insert(
        "sound_volume_pct",
        crate::ui_sounds::clamp_volume_pct(snap.sound_volume_pct).into(),
    );
    map.insert("sound_only_unfocused", snap.sound_only_unfocused.into());
    map.insert("sound_micro_ui", snap.sound_micro_ui.into());
    map.insert("sound_nav_ui", snap.sound_nav_ui.into());
    map.insert("sound_pet_sfx", snap.sound_pet_sfx.into());
    map.insert("ui_language", snap.ui_language.clone().into());
    map.insert("permission_profile", snap.permission_profile.clone().into());
    map.insert("effort", snap.effort.clone().into());
    map.insert("subagent_effort_policy", snap.subagent_effort_policy.clone().into());
    map.insert("model_id", snap.model_id.clone().into());
    map.insert("model_label", snap.model_label.clone().into());
    map.insert(
        "active_preset_id",
        snap.active_preset_id
            .clone()
            .map(serde_json::Value::String)
            .unwrap_or(serde_json::Value::Null),
    );
    map.insert(
        "mcp_profile",
        snap.mcp_profile
            .clone()
            .map(serde_json::Value::String)
            .unwrap_or(serde_json::Value::Null),
    );
    map.insert("enabled_bridges", serde_json::json!(enabled_bridges));
    serde_json::to_string_pretty(&map).unwrap_or_else(|_| "{}".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_theme_aliases_and_normalizers() {
        assert_eq!(resolve_theme_id("oscuro"), Some("cockpit-graphite"));
        assert_eq!(resolve_theme_id("claro"), Some("paper-light"));
        assert_eq!(resolve_theme_id("Tokyo Night"), Some("tokyo-night"));
        assert_eq!(resolve_theme_id("oled"), Some("obsidian-oled"));
        assert_eq!(resolve_theme_id("no-existe-xyz"), None);

        assert_eq!(normalize_permission_profile("solo lectura"), Some("read_only"));
        assert_eq!(normalize_permission_profile("editar"), Some("accept_edits"));
        assert_eq!(normalize_permission_profile("bypass"), Some("full_access"));
        assert_eq!(normalize_permission_profile("invalid"), None);

        assert_eq!(normalize_effort("automático"), Some("auto"));
        assert_eq!(normalize_effort("alto"), Some("high"));
        assert_eq!(normalize_effort("xhigh"), Some("xhigh"));
        assert_eq!(normalize_effort("invalid"), None);

        assert_eq!(normalize_subagent_effort_policy("auto"), Some("auto"));
        assert_eq!(normalize_subagent_effort_policy("inherit"), Some("inherit"));
        assert_eq!(normalize_subagent_effort_policy("heredar"), Some("inherit"));
        assert_eq!(normalize_subagent_effort_policy("medium"), Some("medium"));
        assert_eq!(normalize_subagent_effort_policy("xhigh"), Some("xhigh"));
        assert_eq!(normalize_subagent_effort_policy("ultra"), Some("ultra"));
        assert_eq!(normalize_subagent_effort_policy("invalid"), None);
        assert_eq!(AppSettingsSnapshot::default().subagent_effort_policy, "auto");

        assert_eq!(normalize_ui_language("en"), Some("en"));
        assert_eq!(normalize_ui_language("English"), Some("en"));
        assert_eq!(normalize_ui_language("es"), Some("es"));
        assert_eq!(normalize_ui_language("fr"), None);

        assert_eq!(clamp_glass_opacity_pct(0), DEFAULT_GLASS_OPACITY_PCT);
        assert_eq!(clamp_glass_opacity_pct(10), MIN_GLASS_OPACITY_PCT);
        assert_eq!(clamp_glass_opacity_pct(20), MIN_GLASS_OPACITY_PCT);
        assert_eq!(clamp_glass_opacity_pct(55), DEFAULT_GLASS_OPACITY_PCT);
        assert_eq!(clamp_glass_opacity_pct(75), 75);
        assert_eq!(clamp_glass_opacity_pct(100), MAX_GLASS_OPACITY_PCT);
    }

    #[test]
    fn enqueues_updates_snapshot_and_drains_ipc_patches_in_order() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_app_settings_test_{}_{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let p1 = AppSettingsPatch {
            simple_mode: Some(true),
            theme_preset: Some("tokyo-night".into()),
            caveman_mode: Some(true),
            ..Default::default()
        };
        let p2 = AppSettingsPatch {
            permission_profile: Some("read_only".into()),
            effort: Some("high".into()),
            ..Default::default()
        };
        enqueue_patch_in(&dir, &p1).unwrap();
        enqueue_patch_in(&dir, &p2).unwrap();

        let snap = load_snapshot_in(&dir).expect("snapshot written");
        assert!(snap.simple_mode);
        assert!(snap.caveman_mode);
        assert_eq!(snap.theme_preset, "tokyo-night");
        assert_eq!(snap.permission_profile, "read_only");
        assert_eq!(snap.effort, "high");

        let drained = drain_patches_in(&dir, 8);
        assert_eq!(drained, vec![p1, p2]);
        assert!(drain_patches_in(&dir, 8).is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
