//! Reglas fijas persistentes por chat (`/pin`) y reglas aprendidas por proyecto (`/learn`).
//!
//! Se almacenan de forma ligera en disco (`<app_data_dir>/pinned_rules/<thread_id>.json`
//! y `<proyecto>/.cockpit/rules/learned.md`) para inyectarse al final de CADA turno
//! (sesión nueva, `native_resume` y subagentes delegados vía `COCKPIT_THREAD_ID`).

use std::path::{Path, PathBuf};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const MAX_RULES_PER_SCOPE: usize = 12;
const MAX_RULE_CHARS: usize = 240;
const MAX_BLOCK_CHARS: usize = 1_200;

fn sanitize_thread_id(thread_id: &str) -> String {
    thread_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(96)
        .collect()
}

pub fn thread_rules_path_in(base_dir: &Path, thread_id: &str) -> Option<PathBuf> {
    let clean = sanitize_thread_id(thread_id);
    if clean.is_empty() {
        return None;
    }
    Some(base_dir.join("pinned_rules").join(format!("{clean}.json")))
}

/// Normaliza una regla a una sola línea limpia (máx. 240 caracteres).
pub fn normalize_rule(raw: &str) -> Option<String> {
    let collapsed = raw
        .replace(['\r', '\n', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed
        .trim()
        .trim_start_matches(['-', '•', '·', '*'])
        .trim();
    if trimmed.is_empty() {
        return None;
    }
    let clipped: String = trimmed.chars().take(MAX_RULE_CHARS).collect();
    Some(clipped.trim().to_string())
}

/// Deduplica y limita una lista de reglas conservando orden.
pub fn sanitize_rule_list(rules: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in rules {
        let Some(clean) = normalize_rule(raw) else {
            continue;
        };
        if !out
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&clean))
        {
            out.push(clean);
            if out.len() >= MAX_RULES_PER_SCOPE {
                break;
            }
        }
    }
    out
}

pub fn load_thread_rules_in(base_dir: &Path, thread_id: &str) -> Vec<String> {
    let Some(path) = thread_rules_path_in(base_dir, thread_id) else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .map(|v| sanitize_rule_list(&v))
        .unwrap_or_default()
}

pub fn save_thread_rules_in(base_dir: &Path, thread_id: &str, rules: &[String]) {
    let Some(path) = thread_rules_path_in(base_dir, thread_id) else {
        return;
    };
    let clean = sanitize_rule_list(rules);
    if clean.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    if let Ok(bytes) = serde_json::to_vec(&clean) {
        let _ = atomic_write_bytes(&path, &bytes);
    }
}

pub fn load_thread_rules(thread_id: &str) -> Vec<String> {
    load_thread_rules_in(&app_data_dir(), thread_id)
}

pub fn save_thread_rules(thread_id: &str, rules: &[String]) {
    save_thread_rules_in(&app_data_dir(), thread_id, rules);
}

pub fn remove_thread_rules(thread_id: &str) {
    if let Some(path) = thread_rules_path_in(&app_data_dir(), thread_id) {
        let _ = std::fs::remove_file(path);
    }
}

/// Agrega una regla al chat (`pinned_rules/<thread_id>.json`). Devuelve `Ok(true)` si se agregó.
pub fn add_thread_rule_in(base_dir: &Path, thread_id: &str, rule: &str) -> Result<bool, String> {
    let Some(clean) = normalize_rule(rule) else {
        return Err("La regla está vacía.".into());
    };
    if sanitize_thread_id(thread_id).is_empty() {
        return Err("No hay thread_id activo para guardar regla de chat.".into());
    }
    let mut existing = load_thread_rules_in(base_dir, thread_id);
    if existing.iter().any(|r| r.eq_ignore_ascii_case(&clean)) {
        return Ok(false);
    }
    existing.push(clean);
    save_thread_rules_in(base_dir, thread_id, &existing);
    Ok(true)
}

pub fn add_thread_rule(thread_id: &str, rule: &str) -> Result<bool, String> {
    add_thread_rule_in(&app_data_dir(), thread_id, rule)
}

/// Elimina una regla del chat por índice 1-based o texto exacto/subcadena.
pub fn remove_thread_rule_in(
    base_dir: &Path,
    thread_id: &str,
    selector: &str,
) -> Result<Option<String>, String> {
    let clean_sel = selector.trim();
    if clean_sel.is_empty() || sanitize_thread_id(thread_id).is_empty() {
        return Ok(None);
    }
    let mut existing = load_thread_rules_in(base_dir, thread_id);
    let removed = if let Ok(one_based) = clean_sel.parse::<usize>()
        && one_based >= 1
        && one_based <= existing.len()
    {
        Some(existing.remove(one_based - 1))
    } else {
        let low = clean_sel.to_lowercase();
        let pos = existing
            .iter()
            .position(|r| r.eq_ignore_ascii_case(clean_sel))
            .or_else(|| existing.iter().position(|r| r.to_lowercase().contains(&low)));
        pos.map(|ix| existing.remove(ix))
    };
    if removed.is_some() {
        save_thread_rules_in(base_dir, thread_id, &existing);
    }
    Ok(removed)
}

pub fn remove_thread_rule(thread_id: &str, selector: &str) -> Result<Option<String>, String> {
    remove_thread_rule_in(&app_data_dir(), thread_id, selector)
}

pub fn learned_rules_path(working_dir: &Path) -> PathBuf {
    working_dir.join(".cockpit").join("rules").join("learned.md")
}

/// Lee las reglas con viñeta (`- ...`) desde `.cockpit/rules/learned.md`.
pub fn load_project_learned_rules(working_dir: &Path) -> Vec<String> {
    let path = learned_rules_path(working_dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    parse_learned_markdown(&raw)
}

fn parse_learned_markdown(raw: &str) -> Vec<String> {
    let mut in_frontmatter = false;
    let mut rules = Vec::new();
    for (ix, line) in raw.lines().enumerate() {
        let t = line.trim();
        if ix == 0 && t == "---" {
            in_frontmatter = true;
            continue;
        }
        if in_frontmatter {
            if t == "---" {
                in_frontmatter = false;
            }
            continue;
        }
        if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* "))
            && let Some(clean) = normalize_rule(rest)
        {
            rules.push(clean);
        }
    }
    sanitize_rule_list(&rules)
}

fn write_learned_markdown(working_dir: &Path, rules: &[String]) -> Result<(), String> {
    let path = learned_rules_path(working_dir);
    if rules.is_empty() {
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear `.cockpit/rules`: {e}"))?;
    }
    let mut out = String::from(
        "---\nalwaysApply: true\ndescription: Reglas aprendidas con /learn\n---\n\n# Reglas aprendidas del proyecto\n\n",
    );
    for rule in sanitize_rule_list(rules) {
        out.push_str("- ");
        out.push_str(&rule);
        out.push('\n');
    }
    atomic_write_bytes(&path, out.as_bytes()).map_err(|e| format!("Error guardando regla: {e}"))
}

/// Agrega una regla a `.cockpit/rules/learned.md`. Devuelve `Ok(true)` si se agregó, `Ok(false)` si ya existía.
pub fn add_project_learned_rule(working_dir: &Path, rule: &str) -> Result<bool, String> {
    let Some(clean) = normalize_rule(rule) else {
        return Err("La regla está vacía.".into());
    };
    let mut existing = load_project_learned_rules(working_dir);
    if existing.iter().any(|r| r.eq_ignore_ascii_case(&clean)) {
        return Ok(false);
    }
    existing.push(clean);
    write_learned_markdown(working_dir, &existing)?;
    Ok(true)
}

/// Elimina una regla de `.cockpit/rules/learned.md` por índice 1-based o texto exacto/subcadena.
pub fn remove_project_learned_rule(working_dir: &Path, selector: &str) -> Result<Option<String>, String> {
    let clean_sel = selector.trim();
    if clean_sel.is_empty() {
        return Ok(None);
    }
    let mut existing = load_project_learned_rules(working_dir);
    let removed = if let Ok(one_based) = clean_sel.parse::<usize>()
        && one_based >= 1
        && one_based <= existing.len()
    {
        Some(existing.remove(one_based - 1))
    } else {
        let low = clean_sel.to_lowercase();
        let pos = existing
            .iter()
            .position(|r| r.eq_ignore_ascii_case(clean_sel))
            .or_else(|| existing.iter().position(|r| r.to_lowercase().contains(&low)));
        pos.map(|ix| existing.remove(ix))
    };
    if removed.is_some() {
        write_learned_markdown(working_dir, &existing)?;
    }
    Ok(removed)
}

/// Formatea el bloque compacto de reglas activas para inyectar al FINAL de cada turno
/// (zona de máxima atención, inmune a deriva de contexto, compactación y delegación).
pub fn format_active_rules_block(
    thread_rules: &[String],
    project_rules: &[String],
) -> Option<String> {
    let chat = sanitize_rule_list(thread_rules);
    let proj: Vec<String> = sanitize_rule_list(project_rules)
        .into_iter()
        .filter(|p| !chat.iter().any(|c| c.eq_ignore_ascii_case(p)))
        .collect();
    if chat.is_empty() && proj.is_empty() {
        return None;
    }
    let both = !chat.is_empty() && !proj.is_empty();
    let mut out = String::from(
        "[Reglas fijas activas — OBLIGATORIAS; gestionables vía `cockpit_settings(action:\"rule_add\"|\"rule_remove\")`]\n",
    );
    let mut count = 0usize;
    for r in &chat {
        let line = if both {
            format!("- [chat] {r}\n")
        } else {
            format!("- {r}\n")
        };
        if out.len() + line.len() > MAX_BLOCK_CHARS || count >= 14 {
            break;
        }
        out.push_str(&line);
        count += 1;
    }
    for r in &proj {
        let line = if both {
            format!("- [proyecto] {r}\n")
        } else {
            format!("- {r}\n")
        };
        if out.len() + line.len() > MAX_BLOCK_CHARS || count >= 14 {
            break;
        }
        out.push_str(&line);
        count += 1;
    }
    while out.ends_with('\n') {
        out.pop();
    }
    Some(out)
}

/// Detecta de forma determinista (`$0`) si el usuario expresó una instrucción persistente
/// que conviene sugerir fijar con 1 clic (sirve para cualquier dominio: código, 3D, diseño, tono).
pub fn detect_rule_candidate(prompt: &str, existing_rules: &[String]) -> Option<String> {
    let trimmed = prompt.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains("```")
        || trimmed.chars().count() > 420
    {
        return None;
    }

    let strong_triggers = [
        "de ahora en adelante",
        "a partir de ahora",
        "hasta que te diga",
        "hasta que yo diga",
        "hasta que lo cambie",
        "recuerda siempre",
        "siempre usa ",
        "siempre utiliza ",
        "siempre haz ",
        "siempre responde ",
        "siempre escribe ",
        "siempre mantén ",
        "siempre manten ",
        "nunca uses ",
        "nunca utilices ",
        "nunca hagas ",
        "nunca pongas ",
        "nunca cambies ",
        "no vuelvas a ",
        "from now on",
        "going forward",
        "always use ",
        "never use ",
        "stop using ",
    ];
    let contrast_negations = [
        "no uses ",
        "no utilices ",
        "no pongas ",
        "no hagas ",
        "do not use ",
        "don't use ",
    ];
    let preference_anchors = [
        "usa ",
        "utiliza ",
        "prefiero ",
        "quiero ",
        "solo ",
        "únicamente ",
        "unicamente ",
        "use ",
        "prefer ",
    ];

    for raw_sentence in trimmed.split(['\n', '.', ';']) {
        let sentence = raw_sentence.trim();
        let char_len = sentence.chars().count();
        if !(12..=180).contains(&char_len) {
            continue;
        }
        let lower = sentence.to_lowercase();
        let has_strong = strong_triggers.iter().any(|t| lower.contains(t));
        let is_question = sentence.ends_with('?');
        if is_question && !has_strong {
            continue;
        }
        let has_contrast = contrast_negations.iter().any(|t| lower.contains(t))
            || ((lower.contains(" y no ") || lower.contains(", no ") || lower.contains(" en vez de ") || lower.contains(" en lugar de ") || lower.contains(" instead of "))
                && preference_anchors.iter().any(|a| lower.contains(a)));
        if !has_strong && !has_contrast {
            continue;
        }

        let cleaned = strip_conversational_prefix(sentence);
        let Some(candidate) = normalize_rule(cleaned) else {
            continue;
        };
        if candidate.chars().count() < 10 {
            continue;
        }
        let cand_low = candidate.to_lowercase();
        let already_present = existing_rules.iter().any(|r| {
            let rl = r.to_lowercase();
            rl == cand_low || rl.contains(&cand_low) || cand_low.contains(&rl)
        });
        if !already_present {
            return Some(candidate);
        }
    }
    None
}

fn strip_conversational_prefix(s: &str) -> &str {
    let mut cur = s.trim();
    let prefixes = [
        "por favor ",
        "por favor, ",
        "porfa ",
        "porfa, ",
        "oye ",
        "oye, ",
        "mira ",
        "mira, ",
        "te dije que ",
        "please ",
        "please, ",
        "hey ",
        "hey, ",
    ];
    loop {
        let low = cur.to_lowercase();
        let mut matched = false;
        for p in prefixes {
            if low.starts_with(p) {
                cur = cur[p.len()..].trim();
                matched = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }
    cur
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_thread_rules_and_removes_file_when_empty() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_pinned_rules_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let tid = "thread-abc-123";
        save_thread_rules_in(
            &dir,
            tid,
            &[
                "  - Usar materiales realistas, nunca low poly  ".into(),
                "usar materiales realistas, nunca low poly".into(),
                "Responder en español técnico".into(),
            ],
        );
        let loaded = load_thread_rules_in(&dir, tid);
        assert_eq!(
            loaded,
            vec![
                "Usar materiales realistas, nunca low poly".to_string(),
                "Responder en español técnico".to_string()
            ]
        );
        save_thread_rules_in(&dir, tid, &[]);
        assert!(load_thread_rules_in(&dir, tid).is_empty());
        assert!(!thread_rules_path_in(&dir, tid).unwrap().exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn formats_compact_block_and_deduplicates_scopes() {
        let block = format_active_rules_block(
            &["Usar materiales realistas, nunca low poly".into()],
            &[
                "usar materiales realistas, nunca low poly".into(),
                "Mantener UI monocroma".into(),
            ],
        )
        .unwrap();
        assert!(block.contains("[Reglas fijas activas"));
        assert!(block.contains("- [chat] Usar materiales realistas, nunca low poly"));
        assert!(block.contains("- [proyecto] Mantener UI monocroma"));
        assert_eq!(block.matches("realistas").count(), 1);
    }

    #[test]
    fn detects_natural_rule_candidates_and_skips_noise() {
        assert_eq!(
            detect_rule_candidate("por favor usa materiales realistas y no low poly", &[]),
            Some("usa materiales realistas y no low poly".into())
        );
        assert_eq!(
            detect_rule_candidate("Always use TypeScript strict mode", &[]),
            Some("Always use TypeScript strict mode".into())
        );
        assert_eq!(
            detect_rule_candidate(
                "usa materiales realistas y no low poly",
                &["usa materiales realistas y no low poly".into()]
            ),
            None
        );
        assert_eq!(detect_rule_candidate("/pin no low poly", &[]), None);
        assert_eq!(detect_rule_candidate("¿Cómo va el parque?", &[]), None);
    }

    #[test]
    fn project_learned_rules_add_load_remove() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_learned_rules_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(add_project_learned_rule(&dir, "Usar materiales PBR").unwrap());
        assert!(!add_project_learned_rule(&dir, "usar materiales pbr").unwrap());
        assert!(add_project_learned_rule(&dir, "Nunca usar low poly").unwrap());
        assert_eq!(load_project_learned_rules(&dir).len(), 2);
        let rm = remove_project_learned_rule(&dir, "1").unwrap();
        assert_eq!(rm.as_deref(), Some("Usar materiales PBR"));
        assert_eq!(
            load_project_learned_rules(&dir),
            vec!["Nunca usar low poly".to_string()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
