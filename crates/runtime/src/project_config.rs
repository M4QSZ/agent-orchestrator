//! Configuración persistente por proyecto (`<proyecto>/.cockpit/project.json`).
//!
//! Permite que cada carpeta/proyecto tenga sus propios defaults (modelo, esfuerzo,
//! permisos, ahorro Caveman/Lean MCP), puentes MCP activos, comando de verificación
//! Stop-Gate e instrucciones breves, sin contaminar otros proyectos.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app_settings::{normalize_effort, normalize_permission_profile};
use crate::bridges::normalize_bridge_id;
use crate::workspace_state::atomic_write_bytes;

const MAX_VERIFY_CMD_CHARS: usize = 300;
const MAX_CUSTOM_INSTRUCTIONS_CHARS: usize = 4_000;
const MAX_DESCRIPTION_CHARS: usize = 2_000;
const MAX_BRIDGES: usize = 24;
const MAX_CLOUD_LINKS: usize = 32;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectCloudLink {
    pub label: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provider: String,
}

impl ProjectCloudLink {
    pub fn inferred_provider(url: &str) -> &'static str {
        let lower = url.replace('\\', "/").to_ascii_lowercase();
        if lower.contains("drive.google.com")
            || lower.contains("docs.google.com")
            || lower.contains("googledrive")
            || lower.contains("google drive")
        {
            "Google Drive"
        } else if lower.contains("icloud.com")
            || lower.contains("mobile documents/com~apple~clouddocs")
            || lower.contains("/icloud")
        {
            "iCloud"
        } else if lower.contains("github.com") {
            "GitHub"
        } else if lower.contains("notion.so") || lower.contains("notion.site") {
            "Notion"
        } else if lower.contains("figma.com") {
            "Figma"
        } else if lower.contains("dropbox.com") || lower.contains("/dropbox") {
            "Dropbox"
        } else if lower.contains("onedrive.live.com")
            || lower.contains("sharepoint.com")
            || lower.contains("onedrive")
        {
            "OneDrive"
        } else if lower.contains("canva.com") {
            "Canva"
        } else {
            "Cloud"
        }
    }
}

fn percent_decode_path(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_string())
}

/// Resolves a linked local or cloud-synced folder path (`file://`, `~/`, or a relocated
/// `Library/CloudStorage/GoogleDrive-*` mount) to a live local `PathBuf`.
pub fn resolve_linked_resource_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    let stripped = if let Some(rest) = trimmed.strip_prefix("file://localhost") {
        percent_decode_path(rest)
    } else if let Some(rest) = trimmed.strip_prefix("file://") {
        percent_decode_path(rest)
    } else {
        trimmed.to_string()
    };
    let expanded = if let Some(rest) = stripped
        .strip_prefix("~/")
        .or_else(|| stripped.strip_prefix("~\\"))
        && let Some(home) = std::env::home_dir()
    {
        home.join(rest)
    } else {
        PathBuf::from(&stripped)
    };
    if expanded.exists() {
        return expanded;
    }
    // Recover stale macOS Google Drive mount paths if the account folder suffix changed.
    let norm = expanded.to_string_lossy().replace('\\', "/");
    if let Some((_, after_cs)) = norm.split_once("Library/CloudStorage/")
        && let Some((drive_dir, tail)) = after_cs.split_once('/')
        && drive_dir.to_ascii_lowercase().starts_with("googledrive")
        && let Some(home) = std::env::home_dir()
    {
        let cs_root = home.join("Library").join("CloudStorage");
        if let Ok(entries) = std::fs::read_dir(&cs_root) {
            for ent in entries.flatten() {
                let name = ent.file_name().to_string_lossy().to_ascii_lowercase();
                if name.starts_with("googledrive") {
                    let candidate = ent.path().join(tail);
                    if candidate.exists() {
                        return candidate;
                    }
                }
            }
        }
    }
    expanded
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectConfig {
    /// Descripción visible en el menú interno del proyecto (categoría, tono, objetivos, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Marca el proyecto como fijado/destacado en su menú interno.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// Enlaces/recursos en la nube vinculados al proyecto (Google Drive, iCloud, Notion, GitHub, etc.).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cloud_links: Vec<ProjectCloudLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
    /// `"read_only" | "accept_edits" | "full_access"`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caveman_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lean_mcp: Option<bool>,
    /// Lista opcional de puentes MCP recomendados/habilitados para este proyecto.
    /// Si está vacía, hereda los puentes globales de Cockpit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enabled_bridges: Vec<String>,
    /// Comando personalizado de verificación Stop-Gate (ej. `cargo test -p app`, `npm run check`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verify_command: Option<String>,
    /// Instrucciones breves del proyecto aplicadas en cada turno.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_instructions: Option<String>,
}

impl ProjectConfig {
    pub fn is_empty(&self) -> bool {
        self.description.is_none()
            && !self.pinned
            && self.cloud_links.is_empty()
            && self.default_model.is_none()
            && self.default_effort.is_none()
            && self.permission_profile.is_none()
            && self.caveman_mode.is_none()
            && self.lean_mcp.is_none()
            && self.enabled_bridges.is_empty()
            && self.verify_command.is_none()
            && self.custom_instructions.is_none()
    }

    pub fn sanitize(&mut self) {
        self.description = self
            .description
            .take()
            .map(|s| {
                s.trim()
                    .chars()
                    .take(MAX_DESCRIPTION_CHARS)
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty());
        let mut clean_links = Vec::new();
        for mut link in std::mem::take(&mut self.cloud_links) {
            link.url = link.url.trim().chars().take(500).collect();
            if link.url.is_empty() {
                continue;
            }
            link.label = link.label.trim().chars().take(120).collect();
            if link.label.is_empty() {
                link.label = link.url.clone();
            }
            link.provider = link.provider.trim().chars().take(40).collect();
            if link.provider.is_empty() {
                link.provider = ProjectCloudLink::inferred_provider(&link.url).to_string();
            }
            if !clean_links
                .iter()
                .any(|existing: &ProjectCloudLink| existing.url.eq_ignore_ascii_case(&link.url))
            {
                clean_links.push(link);
                if clean_links.len() >= MAX_CLOUD_LINKS {
                    break;
                }
            }
        }
        self.cloud_links = clean_links;
        self.default_model = self
            .default_model
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        self.default_effort = self
            .default_effort
            .take()
            .and_then(|s| normalize_effort(&s).map(str::to_string));
        self.permission_profile = self
            .permission_profile
            .take()
            .and_then(|s| normalize_permission_profile(&s).map(str::to_string));
        self.verify_command = self
            .verify_command
            .take()
            .map(|s| {
                s.replace(['\r', '\n'], " ")
                    .trim()
                    .chars()
                    .take(MAX_VERIFY_CMD_CHARS)
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty());
        self.custom_instructions = self
            .custom_instructions
            .take()
            .map(|s| {
                s.trim()
                    .chars()
                    .take(MAX_CUSTOM_INSTRUCTIONS_CHARS)
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty());

        let mut dedup = Vec::new();
        for raw in std::mem::take(&mut self.enabled_bridges) {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let norm = normalize_bridge_id(trimmed);
            let id = if norm.is_empty() {
                trimmed.to_string()
            } else {
                norm
            };
            if !dedup.iter().any(|b: &String| b.eq_ignore_ascii_case(&id)) {
                dedup.push(id);
                if dedup.len() >= MAX_BRIDGES {
                    break;
                }
            }
        }
        self.enabled_bridges = dedup;
    }
}

pub fn project_config_path(working_dir: &Path) -> PathBuf {
    working_dir.join(".cockpit").join("project.json")
}

pub fn load_project_config(working_dir: &Path) -> ProjectConfig {
    let path = project_config_path(working_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return ProjectConfig::default();
    };
    let mut cfg = serde_json::from_str::<ProjectConfig>(&raw).unwrap_or_default();
    cfg.sanitize();
    cfg
}

pub fn save_project_config(working_dir: &Path, cfg: &ProjectConfig) -> Result<(), String> {
    let mut clean = cfg.clone();
    clean.sanitize();
    let path = project_config_path(working_dir);
    if clean.is_empty() {
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear `.cockpit`: {e}"))?;
    }
    let bytes = serde_json::to_vec_pretty(&clean)
        .map_err(|e| format!("Error serializando project.json: {e}"))?;
    atomic_write_bytes(&path, &bytes).map_err(|e| format!("Error guardando project.json: {e}"))
}

/// Bloque compacto de configuración de proyecto inyectado en el harness cuando hay
/// instrucciones personalizadas o comando de verificación configurado.
pub fn format_project_harness_block(cfg: &ProjectConfig) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(desc) = cfg.description.as_deref()
        && !desc.trim().is_empty()
    {
        parts.push(format!("Description: {}", desc.trim()));
    }
    if let Some(instr) = cfg.custom_instructions.as_deref()
        && !instr.trim().is_empty()
    {
        parts.push(instr.trim().to_string());
    }
    if let Some(cmd) = cfg.verify_command.as_deref()
        && !cmd.trim().is_empty()
    {
        parts.push(format!("Verification command: `{}`", cmd.trim()));
    }
    if parts.is_empty() {
        return None;
    }
    Some(format!("[Project Config]\n{}", parts.join("\n")))
}

/// Resumen legible para MCP (`cockpit_settings` action `project_get`).
pub fn format_project_summary(
    working_dir: &Path,
    cfg: &ProjectConfig,
    project_rules: &[String],
    thread_rules: &[String],
) -> String {
    let mut lines = vec![format!("project: {}", working_dir.display())];
    lines.push(format!(
        "default_model: {}",
        cfg.default_model.as_deref().unwrap_or("(inherit)")
    ));
    lines.push(format!(
        "default_effort: {}",
        cfg.default_effort.as_deref().unwrap_or("(inherit)")
    ));
    lines.push(format!(
        "permission_profile: {}",
        cfg.permission_profile.as_deref().unwrap_or("(inherit)")
    ));
    if let Some(v) = cfg.caveman_mode {
        lines.push(format!("caveman_mode: {v}"));
    }
    if let Some(v) = cfg.lean_mcp {
        lines.push(format!("lean_mcp: {v}"));
    }
    lines.push(format!(
        "enabled_bridges: {}",
        if cfg.enabled_bridges.is_empty() {
            "(inherit global)".to_string()
        } else {
            cfg.enabled_bridges.join(", ")
        }
    ));
    if let Some(cmd) = cfg.verify_command.as_deref() {
        lines.push(format!("verify_command: {cmd}"));
    }
    if let Some(instr) = cfg.custom_instructions.as_deref() {
        lines.push(format!("custom_instructions: {instr}"));
    }
    if project_rules.is_empty() {
        lines.push("project_rules: (none)".into());
    } else {
        lines.push(format!("project_rules ({}):", project_rules.len()));
        for (i, r) in project_rules.iter().enumerate() {
            lines.push(format!("  {}. {}", i + 1, r));
        }
    }
    if thread_rules.is_empty() {
        lines.push("chat_rules: (none)".into());
    } else {
        lines.push(format!("chat_rules ({}):", thread_rules.len()));
        for (i, r) in thread_rules.iter().enumerate() {
            lines.push(format!("  {}. {}", i + 1, r));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!(
            "cockpit_proj_cfg_{tag}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn roundtrip_and_cleanup_when_empty() {
        let dir = temp_dir("rt");
        assert!(load_project_config(&dir).is_empty());

        let cfg = ProjectConfig {
            description: Some("  Asian fusion brand hub  ".into()),
            pinned: true,
            cloud_links: vec![ProjectCloudLink {
                label: "Assets Drive".into(),
                url: "https://drive.google.com/drive/folders/abc".into(),
                provider: String::new(),
            }],
            default_model: Some("  gpt-6.2-sol ".into()),
            default_effort: Some("alto".into()),
            permission_profile: Some("turbo".into()),
            caveman_mode: Some(true),
            lean_mcp: Some(false),
            enabled_bridges: vec!["Roblox".into(), "blender".into(), "roblox-studio".into()],
            verify_command: Some("cargo test -p orchestrator-runtime --lib\n".into()),
            custom_instructions: Some("  Usa Rust puro sin unwrap  ".into()),
        };
        save_project_config(&dir, &cfg).unwrap();
        let loaded = load_project_config(&dir);
        assert_eq!(loaded.description.as_deref(), Some("Asian fusion brand hub"));
        assert!(loaded.pinned);
        assert_eq!(loaded.cloud_links.len(), 1);
        assert_eq!(loaded.cloud_links[0].provider, "Google Drive");
        assert_eq!(loaded.default_model.as_deref(), Some("gpt-6.2-sol"));
        assert_eq!(loaded.default_effort.as_deref(), Some("high"));
        assert_eq!(loaded.permission_profile.as_deref(), Some("full_access"));
        assert_eq!(loaded.caveman_mode, Some(true));
        assert_eq!(loaded.lean_mcp, Some(false));
        assert_eq!(loaded.enabled_bridges, vec!["roblox-studio", "blender"]);
        assert_eq!(
            loaded.verify_command.as_deref(),
            Some("cargo test -p orchestrator-runtime --lib")
        );
        assert_eq!(
            loaded.custom_instructions.as_deref(),
            Some("Usa Rust puro sin unwrap")
        );

        let block = format_project_harness_block(&loaded).unwrap();
        assert!(block.contains("[Project Config]"));
        assert!(block.contains("cargo test -p orchestrator-runtime --lib"));

        save_project_config(&dir, &ProjectConfig::default()).unwrap();
        assert!(!project_config_path(&dir).exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn infers_local_cloud_drive_providers_and_resolves_file_urls() {
        assert_eq!(
            ProjectCloudLink::inferred_provider("/Users/me/Library/CloudStorage/GoogleDrive-a@b.com/My Drive/Work"),
            "Google Drive"
        );
        assert_eq!(
            ProjectCloudLink::inferred_provider("/Users/me/Library/Mobile Documents/com~apple~CloudDocs/Notes"),
            "iCloud"
        );
        let decoded = resolve_linked_resource_path("file:///tmp/My%20Drive/Folder");
        assert_eq!(decoded, PathBuf::from("/tmp/My Drive/Folder"));
    }
}
