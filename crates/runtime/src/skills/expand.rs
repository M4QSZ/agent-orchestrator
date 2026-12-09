//! Expansión de menciones `/skill-name` dentro de los prompts del usuario con
//! soporte de deduplicación por sesión (`--resume`) para ahorrar tokens.

use std::path::Path;

use super::{discover_skills, strip_yaml_frontmatter};

/// Expande cada `/skill-name` mencionado en `prompt` (máximo 3 skills, 12 000 caracteres cada una)
/// para que cualquier CLI siga sus instrucciones sin interpretar `/skill-name` como comando interno.
pub fn expand_skills_in_prompt(prompt: &str, working_dir: &Path) -> String {
    expand_skills_in_prompt_scoped(prompt, working_dir, None)
}

/// Igual que [`expand_skills_in_prompt`], pero cuando se pasa `dedup_scope` (por ejemplo, un ID
/// de sesión `--resume`), evita reinyectar el cuerpo completo de una skill ya cargada sin cambios.
pub fn expand_skills_in_prompt_scoped(
    prompt: &str,
    working_dir: &Path,
    dedup_scope: Option<&str>,
) -> String {
    let has_slash = prompt.contains('/');
    let auto_matches = super::builtins::auto_detect_builtin_skills(prompt);
    let skills = discover_skills(working_dir);
    let has_custom_triggers = skills.iter().any(|s| !s.triggers.is_empty());
    if !has_slash && auto_matches.is_empty() && !has_custom_triggers {
        return prompt.to_string();
    }
    static SKILL_DEDUP: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(String, String), (u64, u64)>>,
    > = std::sync::OnceLock::new();
    let scope_key = dedup_scope.map(str::trim).filter(|s| !s.is_empty());

    let mut blocks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut rewritten = if has_slash {
        String::with_capacity(prompt.len())
    } else {
        prompt.to_string()
    };
    let mut fenced = false;

    if has_slash {
        for line in prompt.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            rewritten.push_str(line);
            continue;
        }
        if fenced || !line.contains('/') {
            rewritten.push_str(line);
            continue;
        }
        for part in line.split_inclusive(char::is_whitespace) {
            let token = part.trim_end_matches(char::is_whitespace);
            let spacing = &part[token.len()..];
            if let Some(raw) = token.strip_prefix('/') {
                let trimmed = raw.trim_end_matches([',', '.', ';', ':', ')', '!', '?']);
                let suffix = &raw[trimmed.len()..];
                if let Some(skill) = skills
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(trimmed))
                {
                    if seen.insert(skill.name.to_ascii_lowercase()) && blocks.len() < 3 {
                        let meta_sig = std::fs::metadata(&skill.path).ok().map(|m| {
                            let mtime = m
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map(|d| d.as_secs())
                                .unwrap_or(0);
                            (mtime, m.len())
                        });
                        let already_loaded = scope_key.zip(meta_sig).is_some_and(|(sc, sig)| {
                            let cache = SKILL_DEDUP.get_or_init(Default::default);
                            let mut map = cache.lock().unwrap();
                            let key = (sc.to_string(), skill.path.to_string_lossy().to_string());
                            if map.get(&key) == Some(&sig) {
                                true
                            } else {
                                if map.len() > 256 {
                                    map.clear();
                                }
                                map.insert(key, sig);
                                false
                            }
                        });
                        if already_loaded {
                            blocks.push(format!(
                                "### Skill: {} [Ya cargada sin cambios en esta sesión]",
                                skill.name
                            ));
                        } else if let Ok(text) = std::fs::read_to_string(&skill.path) {
                            let stripped = strip_yaml_frontmatter(&text);
                            let body: String = stripped.chars().take(12_000).collect();
                            let base = skill
                                .path
                                .parent()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default();
                            blocks.push(format!(
                                "### Skill: {} (folder: `{base}`)\n{body}",
                                skill.name
                            ));
                        } else if let Some(body) = super::builtins::builtin_skill_body(&skill.name) {
                            blocks.push(format!(
                                "### Skill: {} (Cockpit builtin)\n{body}",
                                skill.name
                            ));
                        }
                    }
                    rewritten.push_str(&format!("(skill: {}){suffix}", skill.name));
                    rewritten.push_str(spacing);
                    continue;
                }
            }
            rewritten.push_str(part);
        }
        }
    }

    // Auto-activación `$0` por dominio (deduplicada por sesión `--resume`, máx 3 bloques totales).
    for auto_name in auto_matches {
        if blocks.len() >= 3 {
            break;
        }
        if !seen.insert(auto_name.to_string()) {
            continue;
        }
        let already_loaded = scope_key.is_some_and(|sc| {
            let cache = SKILL_DEDUP.get_or_init(Default::default);
            let mut map = cache.lock().unwrap();
            let key = (sc.to_string(), format!("builtin:{auto_name}"));
            if map.contains_key(&key) {
                true
            } else {
                if map.len() > 256 {
                    map.clear();
                }
                map.insert(key, (0, 1));
                false
            }
        });
        if already_loaded {
            continue;
        }
        if let Some(skill) = skills
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(auto_name))
            && let Ok(text) = std::fs::read_to_string(&skill.path)
        {
            let body: String = strip_yaml_frontmatter(&text).chars().take(12_000).collect();
            let base = skill
                .path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            blocks.push(format!(
                "### Skill: {} (auto-activated · folder: `{base}`)\n{body}",
                skill.name
            ));
        } else if let Some(body) = super::builtins::builtin_skill_body(auto_name) {
            blocks.push(format!(
                "### Skill: {auto_name} (Cockpit auto-skill)\n{body}"
            ));
        }
    }

    // Auto-activación `$0` para skills custom con `triggers: [...]` en su frontmatter YAML.
    if has_custom_triggers && blocks.len() < 3 {
        let mut prose = String::with_capacity(prompt.len());
        let mut in_fence = false;
        for line in prompt.lines() {
            if line.trim_start().starts_with("```") {
                in_fence = !in_fence;
                continue;
            }
            if !in_fence {
                prose.push_str(line);
                prose.push('\n');
            }
        }
        let lower_prose = prose.to_ascii_lowercase();
        for skill in &skills {
            if blocks.len() >= 3 {
                break;
            }
            if skill.triggers.is_empty() || skill.path.as_os_str().is_empty() {
                continue;
            }
            let matched = skill
                .triggers
                .iter()
                .any(|t| !t.is_empty() && lower_prose.contains(t.as_str()));
            if !matched || !seen.insert(skill.name.to_ascii_lowercase()) {
                continue;
            }
            let meta_sig = std::fs::metadata(&skill.path).ok().map(|m| {
                let mtime = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                (mtime, m.len())
            });
            let already_loaded = scope_key.zip(meta_sig).is_some_and(|(sc, sig)| {
                let cache = SKILL_DEDUP.get_or_init(Default::default);
                let mut map = cache.lock().unwrap();
                let key = (sc.to_string(), skill.path.to_string_lossy().to_string());
                if map.get(&key) == Some(&sig) {
                    true
                } else {
                    if map.len() > 256 {
                        map.clear();
                    }
                    map.insert(key, sig);
                    false
                }
            });
            if already_loaded {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&skill.path) {
                let body: String = strip_yaml_frontmatter(&text).chars().take(12_000).collect();
                let base = skill
                    .path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                blocks.push(format!(
                    "### Skill: {} (auto-activated · folder: `{base}`)\n{body}",
                    skill.name
                ));
            }
        }
    }

    if blocks.is_empty() {
        prompt.to_string()
    } else {
        format!(
            "{rewritten}\n\n---\nFollow these skill instructions where relevant:\n\n{}",
            blocks.join("\n\n")
        )
    }
}

/// Carga el bloque formateado de instrucciones de una skill por nombre sin emitir comandos `/`.
pub fn expand_named_skill(skill_name: &str, working_dir: &Path) -> Option<String> {
    let resolved = super::builtins::canonical_builtin_name(skill_name).unwrap_or(skill_name);
    let skill = discover_skills(working_dir)
        .into_iter()
        .find(|s| s.name.eq_ignore_ascii_case(skill_name) || s.name.eq_ignore_ascii_case(resolved))?;
    if let Ok(text) = std::fs::read_to_string(&skill.path) {
        let body: String = strip_yaml_frontmatter(&text).chars().take(12_000).collect();
        let base = skill
            .path
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        return Some(format!(
            "### Active Skill: {} (folder: `{base}`)\n{body}",
            skill.name
        ));
    }
    let body = super::builtins::builtin_skill_body(&skill.name)?;
    Some(format!(
        "### Active Skill: {} (Cockpit builtin)\n{body}",
        skill.name
    ))
}
