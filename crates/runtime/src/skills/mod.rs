//! Descubrimiento, importación y expansión de *skills* compartidas entre todos los agentes
//! (Claude Code, Codex CLI, Antigravity y OpenCode) en Windows, macOS y Linux.
//!
//! Estructura del módulo:
//! - [`mod.rs`]: resolución de directorios de datos (`app_data_dir`, `skills_dir`),
//!   descubrimiento de carpetas `SKILL.md` y parsing de frontmatter YAML.
//! - [`expand`]: expansión de `/skill-name` en prompts con deduplicación por sesión.
//! - [`manage`]: creación, importación (carpeta o Markdown) y apertura en el explorador del SO.
//! - [`scoped_rules`]: reglas de proyecto condicionadas por globs (`.cockpit/rules`, `.cursor/rules`).

mod builtins;
mod expand;
mod manage;
mod scoped_rules;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

pub use expand::{
    SkillExpandOptions, SkillExpandOutcome, expand_named_skill, expand_skills_in_prompt,
    expand_skills_in_prompt_scoped, expand_skills_with_options, skills_tier1_catalog,
    skills_tier1_prompt_hint,
};
pub use manage::{
    create_custom_skill, import_skill, import_skill_markdown, open_skills_folder,
    sync_skill_to_all_engines, sync_user_skills_across_engines,
};
pub use scoped_rules::{ScopedRule, collect_scoped_rules};

/// Categorías estándar para organizar skills en el chat (Windows, macOS y Linux).
pub const SKILL_CATEGORIES: &[&str] = &["Equipo", "Negocio", "Creativo", "Código", "Personal"];

/// Metadatos de una skill descubierta en el equipo o proyecto.
#[derive(Debug, Clone)]
pub struct SkillInfo {
    /// Nombre identificador (usado como `/nombre` en el chat).
    pub name: String,
    /// Descripción corta extraída del frontmatter YAML.
    pub description: String,
    /// Ruta absoluta al archivo `SKILL.md`.
    pub path: PathBuf,
    /// Origen de descubrimiento (`App`, `Project`, `Claude`, `Codex`, `Antigravity`, `Agents`, `OpenCode`, `Cockpit`).
    pub source: &'static str,
    /// Categoría de dominio (`Equipo`, `Negocio`, `Creativo`, `Código`, `Personal`, `Comando`).
    pub category: &'static str,
    /// Palabras/frases clave opcionales (`triggers: [...]` en frontmatter) para auto-activar a `$0`.
    pub triggers: Vec<String>,
}

// Runtime tests exercise real persistence (including pairing and logout). Never
// resolve a user's directory in a test, including tests run outside Cargo.
#[cfg(test)]
pub fn app_data_dir() -> PathBuf {
    thread_local! {
        static ROOT: tempfile::TempDir = tempfile::Builder::new()
            .prefix("cockpit-runtime-test-")
            .tempdir()
            .expect("isolated Cockpit test data");
    }
    ROOT.with(|root| root.path().to_path_buf())
}

#[cfg(not(test))]
/// Devuelve el directorio persistente de datos de Cockpit respetando las convenciones
/// de cada sistema operativo:
/// - **Windows**: `%LOCALAPPDATA%\agent-orchestrator`
/// - **macOS**: `~/Library/Application Support/agent-orchestrator`
/// - **Linux / BSD**: `$XDG_STATE_HOME/agent-orchestrator` o `~/.local/state/agent-orchestrator`
pub fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("agent-orchestrator");
    }

    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("agent-orchestrator");
    }

    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("agent-orchestrator");
    }
    if let Some(base) = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
    {
        return base.join("agent-orchestrator");
    }
    PathBuf::from(".agent-orchestrator")
}

/// Directorio local donde Cockpit guarda las skills instaladas o creadas por el usuario.
pub fn skills_dir() -> PathBuf {
    app_data_dir().join("skills")
}

/// Devuelve las raíces de búsqueda ordenadas por prioridad multiplataforma (Windows, macOS y Linux):
/// `App > Project > Claude > Codex > Antigravity > Agents > OpenCode`.
fn roots(working_dir: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut v = vec![
        ("App", skills_dir()),
        ("Project", working_dir.join(".cockpit").join("skills")),
        ("Project", working_dir.join(".claude").join("skills")),
        ("Project", working_dir.join(".codex").join("skills")),
        ("Project", working_dir.join(".gemini").join("skills")),
        ("Project", working_dir.join(".opencode").join("skills")),
        ("Project", working_dir.join(".agents").join("skills")),
    ];
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let home = PathBuf::from(home);
        v.push(("Claude", home.join(".claude").join("skills")));
        v.push(("Codex", home.join(".codex").join("skills")));
        v.push((
            "Antigravity",
            home.join(".gemini").join("antigravity").join("skills"),
        ));
        v.push((
            "Antigravity",
            home.join(".gemini").join("config").join("skills"),
        ));
        v.push(("Agents", home.join(".agents").join("skills")));
        let xdg_cfg = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        v.push(("OpenCode", xdg_cfg.join("opencode").join("skills")));
    }
    v
}

/// Directorios nativos de skills de cada CLI (Claude, Codex, Antigravity, Agents y OpenCode)
/// usados para espejar skills del usuario y que funcionen en todas las IAs.
pub(crate) fn user_engine_skill_dirs() -> Vec<PathBuf> {
    #[cfg(test)]
    {
        return Vec::new();
    }
    #[cfg(not(test))]
    {
        let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        else {
            return Vec::new();
        };
        let home = PathBuf::from(home);
        let xdg_cfg = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        let mut dirs = vec![
            home.join(".claude").join("skills"),
            home.join(".codex").join("skills"),
            home.join(".gemini").join("config").join("skills"),
            home.join(".agents").join("skills"),
            xdg_cfg.join("opencode").join("skills"),
        ];
        let agy_dir = home.join(".gemini").join("antigravity");
        if agy_dir.is_dir() {
            dirs.push(agy_dir.join("skills"));
        }
        dirs
    }
}

/// Normaliza o infiere una categoría limpia para skills personalizadas/externas.
pub fn infer_skill_category(name: &str, desc: &str, explicit: Option<&str>) -> &'static str {
    if let Some(raw) = explicit {
        let low = raw.trim().to_ascii_lowercase();
        if low.contains("equip") || low.contains("team") || low.contains("git") || low.contains("pr") {
            return "Equipo";
        }
        if low.contains("negoc") || low.contains("busin") || low.contains("finan") || low.contains("venta") || low.contains("sales") || low.contains("oficin") {
            return "Negocio";
        }
        if low.contains("creat") || low.contains("dise") || low.contains("design") || low.contains("3d") || low.contains("video") || low.contains("media") || low.contains("ui") {
            return "Creativo";
        }
        if low.contains("person") || low.contains("productiv") || low.contains("estud") || low.contains("daily") {
            return "Personal";
        }
        if low.contains("cod") || low.contains("cód") || low.contains("dev") || low.contains("eng") {
            return "Código";
        }
    }
    let hay = format!("{} {}", name.to_ascii_lowercase(), desc.to_ascii_lowercase());
    if hay.contains("pr ") || hay.contains("pull request") || hay.contains("review") || hay.contains("council") || hay.contains("takeover") || hay.contains("catch-up") || hay.contains("rebase") {
        "Equipo"
    } else if hay.contains("sales") || hay.contains("venta") || hay.contains("financ") || hay.contains("excel") || hay.contains("whatsapp") || hay.contains("contract") || hay.contains("pitch") || hay.contains("crm") {
        "Negocio"
    } else if hay.contains("design") || hay.contains("diseñ") || hay.contains("frontend") || hay.contains("canva") || hay.contains("video") || hay.contains("blender") || hay.contains("roblox") || hay.contains("image") || hay.contains("sprite") || hay.contains("content") {
        "Creativo"
    } else if hay.contains("brief") || hay.contains("meeting") || hay.contains("study") || hay.contains("humaniz") || hay.contains("agenda") || hay.contains("browser") {
        "Personal"
    } else {
        "Código"
    }
}

/// Extrae `name`, `description`, `category` y `triggers` del bloque YAML frontmatter (`--- ... ---`) de un `SKILL.md`.
fn parse_frontmatter(text: &str) -> (Option<String>, Option<String>, Option<String>, Vec<String>) {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (None, None, None, Vec::new());
    }
    let (mut name, mut desc, mut cat) = (None, None, None);
    let mut triggers = Vec::<String>::new();
    let mut collecting_desc = false;
    let mut collecting_triggers = false;
    let mut desc_buf = Vec::<String>::new();

    for raw in lines {
        let trimmed = raw.trim();
        if trimmed == "---" {
            break;
        }
        if collecting_desc {
            if raw.starts_with(' ') || raw.starts_with('\t') || trimmed.is_empty() {
                if !trimmed.is_empty() {
                    desc_buf.push(trimmed.to_string());
                }
                continue;
            }
            collecting_desc = false;
        }
        if collecting_triggers {
            if let Some(item) = trimmed.strip_prefix('-') {
                let cleaned = item.trim().trim_matches(['"', '\'']).trim().to_ascii_lowercase();
                if cleaned.len() >= 2 {
                    triggers.push(cleaned);
                }
                continue;
            }
            if trimmed.is_empty() {
                continue;
            }
            collecting_triggers = false;
        }
        let clean = |v: &str| v.trim().trim_matches(['"', '\'']).to_string();
        if let Some(v) = trimmed.strip_prefix("name:") {
            name = Some(clean(v));
        } else if let Some(v) = trimmed.strip_prefix("category:") {
            cat = Some(clean(v));
        } else if let Some(v) = trimmed.strip_prefix("description:") {
            let val = v.trim();
            if val == ">" || val == "|" || val == ">-" || val == "|-" || val.is_empty() {
                collecting_desc = true;
            } else {
                desc = Some(clean(val));
            }
        } else if let Some(v) = trimmed.strip_prefix("triggers:") {
            let val = v.trim();
            if val.is_empty() {
                collecting_triggers = true;
            } else {
                let inner = val.trim_start_matches('[').trim_end_matches(']');
                for part in inner.split(',') {
                    let cleaned = part.trim().trim_matches(['"', '\'']).trim().to_ascii_lowercase();
                    if cleaned.len() >= 2 {
                        triggers.push(cleaned);
                    }
                }
            }
        }
    }
    if desc.is_none() && !desc_buf.is_empty() {
        desc = Some(desc_buf.join(" "));
    }
    (name, desc, cat, triggers)
}

/// Elimina el bloque YAML frontmatter inicial (`--- ... ---`) de un `SKILL.md` para ahorrar tokens.
pub(super) fn strip_yaml_frontmatter(text: &str) -> &str {
    let trimmed = text.trim_start_matches('\u{feff}');
    if let Some(rest) = trimmed
        .strip_prefix("---\n")
        .or_else(|| trimmed.strip_prefix("---\r\n"))
    {
        if let Some(end_idx) = rest.find("\n---") {
            let after = &rest[end_idx + 4..];
            let after = after
                .strip_prefix("\r\n")
                .or_else(|| after.strip_prefix('\n'))
                .unwrap_or(after);
            return after.trim_start_matches(['\r', '\n']);
        }
    }
    trimmed
}

/// Descubre skills disponibles en la app, el proyecto y las carpetas propias de los CLIs.
/// Gana la primera coincidencia por nombre (`App > Project > Claude > Codex > Antigravity`).
pub fn discover_skills(working_dir: &Path) -> Vec<SkillInfo> {
    let mut out: Vec<SkillInfo> = Vec::new();
    for (source, root) in roots(working_dir) {
        let Ok(rd) = std::fs::read_dir(&root) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let folder = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if folder.starts_with('.') {
                continue;
            }
            let md = dir.join("SKILL.md");
            let Ok(text) = std::fs::read_to_string(&md) else {
                continue;
            };
            let (fm_name, fm_desc, fm_cat, fm_triggers) = parse_frontmatter(&text);
            let name = fm_name.filter(|n| !n.is_empty()).unwrap_or(folder);
            if out.iter().any(|s| s.name.eq_ignore_ascii_case(&name)) {
                continue;
            }
            let description = fm_desc.unwrap_or_default();
            let category = infer_skill_category(&name, &description, fm_cat.as_deref());
            out.push(SkillInfo {
                name,
                description,
                path: md,
                source,
                category,
                triggers: fm_triggers,
            });
        }
    }
    for builtin in builtins::builtin_skills() {
        if !out.iter().any(|s| s.name.eq_ignore_ascii_case(&builtin.name)) {
            out.push(builtin);
        }
    }
    out
}
