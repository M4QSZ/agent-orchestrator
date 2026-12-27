//! Escaneo de archivos locales, detección de nube y utilidades de presentación
//! para el Project Hub.

use std::path::{Path, PathBuf};

use crate::app::ChatThread;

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

pub(super) fn scan_project_files(dir: &Path) -> Vec<ProjectFileItem> {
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

pub(super) fn detect_cloud_drive_provider(dir: &Path) -> Option<&'static str> {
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

pub(super) fn format_human_bytes(bytes: u64) -> String {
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

pub(super) fn thread_preview_snippet(thread: &ChatThread) -> String {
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
