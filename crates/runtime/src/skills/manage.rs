//! Gestión de skills del usuario: importación de carpetas o Markdown, creación de skills
//! personalizadas y apertura del directorio en el explorador nativo (Windows, macOS, Linux).

use std::path::Path;

use super::{skills_dir, strip_yaml_frontmatter};

/// Copia recursivamente un directorio de skill omitiendo subdirectorios `.git`.
fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        let ty = entry.file_type()?;
        if ty.is_dir() {
            if entry.file_name() == ".git" {
                continue;
            }
            copy_dir(&entry.path(), &to)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

/// Copia una o varias carpetas de skills al directorio local de la aplicación.
/// Acepta una carpeta de skill, su `SKILL.md` o una carpeta padre con múltiples skills.
pub fn import_skill(src: &Path) -> Result<Vec<String>, String> {
    let folder = if src.is_file() {
        src.parent().unwrap_or(src).to_path_buf()
    } else {
        src.to_path_buf()
    };
    let mut sources = Vec::new();
    if folder.join("SKILL.md").is_file() {
        sources.push(folder.clone());
    } else if let Ok(rd) = std::fs::read_dir(&folder) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && p.join("SKILL.md").is_file() {
                sources.push(p);
            }
        }
    }
    if sources.is_empty() {
        return Err(format!("No SKILL.md found in `{}`", folder.display()));
    }
    let mut names = Vec::new();
    for s in sources {
        let name = s
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| "Invalid skill folder".to_string())?;
        copy_dir(&s, &skills_dir().join(&name)).map_err(|e| format!("Copy failed: {e}"))?;
        names.push(name);
    }
    Ok(names)
}

/// Crea o actualiza una skill reutilizable `/name` dentro de [`skills_dir`].
pub fn create_custom_skill(
    name: &str,
    description: &str,
    instructions: &str,
) -> Result<String, String> {
    let slug: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    if slug.is_empty() {
        return Err("Escribe un nombre válido para la skill".into());
    }
    let dir = skills_dir().join(&slug);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let desc_clean = description.replace('"', "'");
    let body = format!(
        "---\nname: {slug}\ndescription: \"{desc_clean}\"\n---\n\n{}\n",
        instructions.trim()
    );
    std::fs::write(dir.join("SKILL.md"), body).map_err(|e| e.to_string())?;
    Ok(slug)
}

/// Importa una cadena Markdown de `SKILL.md` (con o sin frontmatter YAML) desde portapapeles/archivo.
pub fn import_skill_markdown(raw_md: &str, fallback_name: &str) -> Result<String, String> {
    let trimmed = raw_md.trim();
    if trimmed.is_empty() {
        return Err(
            "El portapapeles está vacío; copia primero el contenido de un SKILL.md.".into(),
        );
    }
    let mut name: Option<String> = None;
    let mut desc = String::new();
    let mut lines = trimmed.lines();
    if lines.next().map(str::trim) == Some("---") {
        for line in lines {
            let t = line.trim();
            if t == "---" {
                break;
            }
            if let Some(rest) = t.strip_prefix("name:") {
                let v = rest.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() {
                    name = Some(v.to_string());
                }
            } else if let Some(rest) = t.strip_prefix("description:") {
                desc = rest.trim().trim_matches('"').trim_matches('\'').to_string();
            }
        }
    } else if let Some(h1) = trimmed.lines().find_map(|l| l.trim().strip_prefix("# ")) {
        name = Some(h1.trim().to_string());
    }
    let chosen = name.unwrap_or_else(|| fallback_name.to_string());
    let body = strip_yaml_frontmatter(trimmed);
    create_custom_skill(
        &chosen,
        if desc.is_empty() {
            "Skill importada desde Markdown"
        } else {
            &desc
        },
        if body.trim().is_empty() {
            trimmed
        } else {
            body
        },
    )
}

/// Abre la carpeta de skills en el gestor de archivos del sistema operativo (creándola si no existe).
pub fn open_skills_folder() {
    let dir = skills_dir();
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(dir).spawn();
}
