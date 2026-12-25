//! Expansión de menciones `/skill-name`, skills fijadas (`pinned_skills`) y auto-activación `$0`
//! con deduplicación por sesión (`--resume`), soporte de silencio (`muted_skills`) y
//! Progressive Disclosure (Tier-1 catálogo compacto + Tier-3 `scripts/`/`references/`/`assets/`).

use std::path::Path;

use super::{SKILL_CATEGORIES, SkillInfo, discover_skills, strip_yaml_frontmatter};

/// Opciones de expansión por turno (deduplicación `--resume`, skills fijadas y silenciadas en el chat).
#[derive(Debug, Default, Clone, Copy)]
pub struct SkillExpandOptions<'a> {
    pub dedup_scope: Option<&'a str>,
    pub pinned_skills: &'a [String],
    pub muted_skills: &'a [String],
}

/// Resultado de expandir skills en un prompt, incluyendo los nombres activados en este turno.
#[derive(Debug, Clone)]
pub struct SkillExpandOutcome {
    pub prompt: String,
    pub activated: Vec<String>,
}

/// Expande cada `/skill-name` mencionado en `prompt` (máximo 3 skills, 12 000 caracteres cada una)
/// para que cualquier CLI siga sus instrucciones sin interpretar `/skill-name` como comando interno.
pub fn expand_skills_in_prompt(prompt: &str, working_dir: &Path) -> String {
    expand_skills_with_options(prompt, working_dir, SkillExpandOptions::default()).prompt
}

/// Igual que [`expand_skills_in_prompt`], pero cuando se pasa `dedup_scope` (por ejemplo, un ID
/// de sesión `--resume`), evita reinyectar el cuerpo completo de una skill ya cargada sin cambios.
pub fn expand_skills_in_prompt_scoped(
    prompt: &str,
    working_dir: &Path,
    dedup_scope: Option<&str>,
) -> String {
    expand_skills_with_options(
        prompt,
        working_dir,
        SkillExpandOptions {
            dedup_scope,
            pinned_skills: &[],
            muted_skills: &[],
        },
    )
    .prompt
}

const AUTO_SKILL_MAX_CHARS: usize = 4_000;

fn trim_auto_skill_body(name: &str, raw: &str) -> String {
    if raw.chars().count() <= AUTO_SKILL_MAX_CHARS {
        return raw.to_string();
    }
    let clipped: String = raw.chars().take(AUTO_SKILL_MAX_CHARS).collect();
    let cut = clipped
        .rfind('\n')
        .filter(|&i| i >= clipped.len() / 2)
        .unwrap_or(clipped.len());
    format!(
        "{}\n\n[Truncated auto-skill; call `cockpit_use_skill(name: \"{name}\")` for the full instructions.]",
        clipped[..cut].trim_end()
    )
}

fn is_muted(muted: &[String], name: &str) -> bool {
    let canonical = super::builtins::canonical_builtin_name(name).unwrap_or(name);
    muted.iter().any(|m| {
        let mc = super::builtins::canonical_builtin_name(m).unwrap_or(m);
        m.eq_ignore_ascii_case(name) || mc.eq_ignore_ascii_case(canonical)
    })
}

/// Lista recursos Tier-3 (`scripts/`, `references/`, `assets/`) junto a un `SKILL.md` sin volcar su contenido.
fn tier3_resources_hint(skill_path: &Path) -> String {
    let Some(base) = skill_path.parent() else {
        return String::new();
    };
    let mut found: Vec<String> = Vec::new();
    for sub in ["scripts", "references", "assets"] {
        let dir = base.join(sub);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        names.sort();
        for fname in names {
            found.push(format!("{sub}/{fname}"));
            if found.len() >= 8 {
                break;
            }
        }
        if found.len() >= 8 {
            break;
        }
    }
    if found.is_empty() {
        String::new()
    } else {
        format!(
            "\n\n[Tier-3 resources in `{}` (read on demand): {}]",
            base.display(),
            found.join(", ")
        )
    }
}

fn file_meta_sig(path: &Path) -> Option<(u64, u64)> {
    let m = std::fs::metadata(path).ok()?;
    let mtime = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some((mtime, m.len()))
}

fn dedup_check_and_mark(scope_key: Option<&str>, cache_key: String, sig: (u64, u64)) -> bool {
    static SKILL_DEDUP: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<(String, String), (u64, u64)>>,
    > = std::sync::OnceLock::new();
    let Some(sc) = scope_key else {
        return false;
    };
    let cache = SKILL_DEDUP.get_or_init(Default::default);
    let mut map = cache.lock().unwrap_or_else(|e| e.into_inner());
    let key = (sc.to_string(), cache_key);
    if map.get(&key) == Some(&sig) {
        true
    } else {
        if map.len() > 256 {
            map.clear();
        }
        map.insert(key, sig);
        false
    }
}

fn resolve_skill<'a>(skills: &'a [SkillInfo], raw_name: &str) -> Option<&'a SkillInfo> {
    let clean = raw_name.trim().trim_start_matches('/');
    if clean.is_empty() || clean.contains('/') || clean.contains('\\') {
        return None;
    }
    if let Some(exact) = skills.iter().find(|s| s.name.eq_ignore_ascii_case(clean)) {
        return Some(exact);
    }
    let canonical = super::builtins::canonical_builtin_name(clean)?;
    skills.iter().find(|s| s.name.eq_ignore_ascii_case(canonical))
}

/// Expande menciones `/skill`, skills fijadas en el chat y auto-detección `$0` (respetando `muted_skills`
/// y deduplicación por sesión `--resume`). Devuelve tanto el prompt expandido como la lista de skills activadas.
pub fn expand_skills_with_options(
    prompt: &str,
    working_dir: &Path,
    opts: SkillExpandOptions<'_>,
) -> SkillExpandOutcome {
    let has_slash = prompt.contains('/');
    let auto_matches = super::builtins::auto_detect_builtin_skills(prompt);
    let skills = discover_skills(working_dir);
    let has_custom_triggers = skills.iter().any(|s| !s.triggers.is_empty());
    if !has_slash && auto_matches.is_empty() && !has_custom_triggers && opts.pinned_skills.is_empty()
    {
        return SkillExpandOutcome {
            prompt: prompt.to_string(),
            activated: Vec::new(),
        };
    }

    let scope_key = opts.dedup_scope.map(str::trim).filter(|s| !s.is_empty());
    let mut blocks = Vec::new();
    let mut activated: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut rewritten = if has_slash {
        String::with_capacity(prompt.len())
    } else {
        prompt.to_string()
    };
    let mut fenced = false;

    // 1) Menciones explícitas `/skill-name` (también resuelve alias como `/chat-up` -> `catch-up`).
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
                    if let Some(skill) = resolve_skill(&skills, trimmed) {
                        if seen.insert(skill.name.to_ascii_lowercase()) && blocks.len() < 4 {
                            activated.push(skill.name.clone());
                            let (cache_key, sig) = if let Some(sig) = file_meta_sig(&skill.path) {
                                (skill.path.to_string_lossy().to_string(), sig)
                            } else {
                                (format!("builtin:{}", skill.name), (0, 1))
                            };
                            if dedup_check_and_mark(scope_key, cache_key, sig) {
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
                                let tier3 = tier3_resources_hint(&skill.path);
                                blocks.push(format!(
                                    "### Skill: {} (folder: `{base}`)\n{body}{tier3}",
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

    // 2) Skills fijadas en el chat (`pinned_skills`, inyectadas 1 vez por sesión `--resume`).
    for pin_name in opts.pinned_skills {
        if blocks.len() >= 4 {
            break;
        }
        let Some(skill) = resolve_skill(&skills, pin_name) else {
            continue;
        };
        if !seen.insert(skill.name.to_ascii_lowercase()) {
            continue;
        }
        activated.push(skill.name.clone());
        let (cache_key, sig) = if let Some(sig) = file_meta_sig(&skill.path) {
            (skill.path.to_string_lossy().to_string(), sig)
        } else {
            (format!("builtin:{}", skill.name), (0, 1))
        };
        if dedup_check_and_mark(scope_key, cache_key, sig) {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&skill.path) {
            let body: String = strip_yaml_frontmatter(&text).chars().take(6_000).collect();
            let base = skill
                .path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let tier3 = tier3_resources_hint(&skill.path);
            blocks.push(format!(
                "### Skill: {} (pinned · folder: `{base}`)\n{body}{tier3}",
                skill.name
            ));
        } else if let Some(body) = super::builtins::builtin_skill_body(&skill.name) {
            blocks.push(format!(
                "### Skill: {} (pinned · Cockpit)\n{body}",
                skill.name
            ));
        }
    }

    // 3) Auto-activación `$0` por dominio (respetando `muted_skills` y dedup `--resume`, máx 3 auto).
    for auto_name in auto_matches {
        if blocks.len() >= 3 {
            break;
        }
        if is_muted(opts.muted_skills, auto_name) {
            continue;
        }
        if !seen.insert(auto_name.to_string()) {
            continue;
        }
        activated.push(auto_name.to_string());
        let skill_opt = skills
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(auto_name));
        let (cache_key, sig) = skill_opt
            .and_then(|s| file_meta_sig(&s.path).map(|sig| (s.path.to_string_lossy().to_string(), sig)))
            .unwrap_or_else(|| (format!("builtin:{auto_name}"), (0, 1)));
        if dedup_check_and_mark(scope_key, cache_key, sig) {
            continue;
        }
        if let Some(skill) = skill_opt
            && let Ok(text) = std::fs::read_to_string(&skill.path)
        {
            let body = trim_auto_skill_body(&skill.name, strip_yaml_frontmatter(&text));
            let base = skill
                .path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let tier3 = tier3_resources_hint(&skill.path);
            blocks.push(format!(
                "### Skill: {} (auto-activated · folder: `{base}`)\n{body}{tier3}",
                skill.name
            ));
        } else if let Some(body) = super::builtins::builtin_skill_body(auto_name) {
            let body = trim_auto_skill_body(auto_name, body);
            blocks.push(format!(
                "### Skill: {auto_name} (Cockpit auto-skill)\n{body}"
            ));
        }
    }

    // 4) Auto-activación `$0` para skills custom con `triggers: [...]` en su frontmatter YAML.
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
            if skill.triggers.is_empty()
                || skill.path.as_os_str().is_empty()
                || is_muted(opts.muted_skills, &skill.name)
            {
                continue;
            }
            let matched = skill
                .triggers
                .iter()
                .any(|t| !t.is_empty() && lower_prose.contains(t.as_str()));
            if !matched || !seen.insert(skill.name.to_ascii_lowercase()) {
                continue;
            }
            activated.push(skill.name.clone());
            let (cache_key, sig) = file_meta_sig(&skill.path)
                .map(|sig| (skill.path.to_string_lossy().to_string(), sig))
                .unwrap_or_else(|| (format!("custom:{}", skill.name), (0, 1)));
            if dedup_check_and_mark(scope_key, cache_key, sig) {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&skill.path) {
                let body = trim_auto_skill_body(&skill.name, strip_yaml_frontmatter(&text));
                let base = skill
                    .path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let tier3 = tier3_resources_hint(&skill.path);
                blocks.push(format!(
                    "### Skill: {} (auto-activated · folder: `{base}`)\n{body}{tier3}",
                    skill.name
                ));
            }
        }
    }

    let prompt_out = if blocks.is_empty() {
        if has_slash && rewritten != prompt {
            rewritten
        } else {
            prompt.to_string()
        }
    } else {
        format!(
            "{rewritten}\n\n---\nFollow these skill instructions where relevant:\n\n{}",
            blocks.join("\n\n")
        )
    };

    SkillExpandOutcome {
        prompt: prompt_out,
        activated,
    }
}

/// Genera un índice Tier-1 ultracompacto (agrupado por categoría) para Progressive Disclosure:
/// permite a cualquier modelo descubrir y cargar cualquier skill bajo demanda vía `cockpit_use_skill(name)`.
pub fn skills_tier1_catalog(working_dir: &Path, muted: &[String]) -> String {
    skills_tier1_catalog_filtered(working_dir, muted, false)
}

fn skills_tier1_catalog_filtered(
    working_dir: &Path,
    muted: &[String],
    omit_antigravity_native: bool,
) -> String {
    let skills = discover_skills(working_dir);
    let keep = |s: &SkillInfo| {
        !is_muted(muted, &s.name) && !(omit_antigravity_native && s.source == "Antigravity")
    };
    let mut lines: Vec<String> = Vec::new();
    for &cat in SKILL_CATEGORIES {
        let names: Vec<&str> = skills
            .iter()
            .filter(|s| s.category == cat && keep(s))
            .map(|s| s.name.as_str())
            .collect();
        if !names.is_empty() {
            lines.push(format!("{cat}: {}", names.join(", ")));
        }
    }
    let others: Vec<&str> = skills
        .iter()
        .filter(|s| !SKILL_CATEGORIES.contains(&s.category) && keep(s))
        .map(|s| s.name.as_str())
        .collect();
    if !others.is_empty() {
        lines.push(format!("Otras: {}", others.join(", ")));
    }
    lines.join(" | ")
}

/// Formatea el bloque `[Skills]` adaptado al motor y al modo MCP (`codemode` vs `full`/`lazy`)
/// para que Claude, Codex, Antigravity y OpenCode sepan exactamente cómo invocar `cockpit_use_skill`.
/// En Antigravity omite las skills de origen `"Antigravity"` que ya se inyectan nativamente en `<skills>`.
pub fn skills_tier1_prompt_hint(
    kind: orchestrator_core::AgentKind,
    working_dir: &Path,
    muted: &[String],
    codemode: bool,
) -> Option<String> {
    let omit_agy_native = kind == orchestrator_core::AgentKind::Antigravity;
    let tier1 = skills_tier1_catalog_filtered(working_dir, muted, omit_agy_native);
    if tier1.is_empty() {
        return None;
    }
    let how = if codemode {
        match kind {
            orchestrator_core::AgentKind::Antigravity => {
                "call_mcp_tool(ServerName:\"cockpit\", ToolName:\"cockpit_execute\", Arguments:{tool:\"cockpit_use_skill\", args:{name:\"<skill>\"}})"
            }
            _ => "cockpit_execute(tool:\"cockpit_use_skill\", args:{name:\"<skill>\"})",
        }
    } else {
        "cockpit_use_skill(name)"
    };
    Some(format!("[Skills] Load any skill on demand via `{how}` ({tier1})"))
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
        let tier3 = tier3_resources_hint(&skill.path);
        return Some(format!(
            "### Active Skill: {} (folder: `{base}`)\n{body}{tier3}",
            skill.name
        ));
    }
    let body = super::builtins::builtin_skill_body(&skill.name)?;
    Some(format!(
        "### Active Skill: {} (Cockpit builtin)\n{body}",
        skill.name
    ))
}
