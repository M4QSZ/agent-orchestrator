//! Minería e instanciación de plantillas parametrizadas con slots (`{FILE}`, `{CMD}`, `{SYM}`,
//! `{ERR}`, `{REPO}`, `{SKILL}`, `{BRANCH}`, `{BRIDGE}`, `{MODEL}`).
//! Permite generalizar hábitos repetidos como:
//!   `"arregla ota.rs y corre cargo test"` + `"arregla sidebar.rs y corre cargo test"`
//! -> `"arregla {FILE} y corre {CMD}"`

use std::collections::HashMap;

use crate::autocomplete_usage::{PhraseEntry, fold_spanish, frecency_score, is_stopword_pub};
use crate::predictive::TurnPredictionIndex;

pub const MAX_TEMPLATE_ENTRIES: usize = 160;
const MAX_SLOT_CANDIDATES: usize = 8;
const MAX_SLOT_EXPANSIONS: usize = 32;

const KNOWN_COMMANDS: &[&str] = &[
    "npm run build",
    "npm run test",
    "docker compose",
    "cargo clippy",
    "cargo check",
    "cargo build",
    "cargo test",
    "cargo run",
    "cargo fmt",
    "pnpm build",
    "pnpm test",
    "yarn test",
    "xcodebuild",
    "npm test",
    "bun test",
    "bun run",
    "uv run",
    "pytest",
    "gradle",
    "git status",
    "git commit",
    "git push",
    "git diff",
    "gh pr",
    "rojo",
    "lune",
];

const PYTHON_EXCEPTIONS: &[&str] = &[
    "TypeError",
    "NameError",
    "AttributeError",
    "ImportError",
    "KeyError",
    "ValueError",
];

const FILE_EXTS: &[&str] = &[
    ".rs", ".ts", ".tsx", ".js", ".jsx", ".py", ".go", ".lua", ".luau", ".toml", ".json",
    ".jsonc", ".yaml", ".yml", ".md", ".kt", ".swift", ".sql", ".css", ".html",
];

const ALL_SLOTS: &[&str] = &[
    "{FILE}", "{CMD}", "{SYM}", "{ERR}", "{REPO}", "{SKILL}", "{BRANCH}", "{BRIDGE}", "{MODEL}",
];

fn is_file_token(raw: &str) -> bool {
    let clean = raw
        .trim_start_matches('@')
        .trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '(' | ')' | '`' | '"' | '\''));
    if clean.len() < 4 || clean.contains("://") {
        return false;
    }
    let low = clean.to_ascii_lowercase();
    FILE_EXTS.iter().any(|ext| low.ends_with(ext))
}

fn is_error_code_token(raw: &str) -> bool {
    let clean = raw.trim_matches(|c: char| {
        matches!(c, ',' | '.' | ';' | ':' | '(' | ')' | '[' | ']' | '`' | '"' | '\'')
    });
    let b = clean.as_bytes();
    if b.len() == 5 && b[0] == b'E' && b[1..].iter().all(u8::is_ascii_digit) {
        return true;
    }
    if (b.len() == 6 || b.len() == 7)
        && b[0] == b'T'
        && b[1] == b'S'
        && b[2..].iter().all(u8::is_ascii_digit)
    {
        return true;
    }
    if b.len() == 6 && b[0] == b'C' && b[1] == b'S' && b[2..].iter().all(u8::is_ascii_digit) {
        return true;
    }
    PYTHON_EXCEPTIONS.contains(&clean)
}

fn is_code_symbol_token(raw: &str) -> bool {
    let clean = raw
        .trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '(' | ')' | '`' | '"' | '\''));
    if clean.len() < 6 || clean.len() > 48 || is_error_code_token(clean) {
        return false;
    }
    if clean.contains('/') || clean.contains('\\') || clean.contains('.') {
        return false;
    }
    let has_underscore = clean.contains('_');
    let has_internal_upper =
        clean.chars().skip(1).any(char::is_uppercase) && clean.chars().any(char::is_lowercase);
    (has_underscore || has_internal_upper)
        && clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn matches_known_list(core: &str, known: &[String]) -> bool {
    if known.is_empty() || core.chars().count() < 3 {
        return false;
    }
    let core_folded = fold_spanish(core);
    if is_stopword_pub(&core_folded) {
        return false;
    }
    known.iter().any(|k| {
        let kt = k.trim();
        kt.chars().count() >= 3 && fold_spanish(kt) == core_folded
    })
}

/// Convierte un prompt limpio en una plantilla con slots si contiene >= 1 entidad reemplazable.
/// Mantiene 100% compatibilidad con llamadores existentes (delega a `extract_template_pattern_with_known`).
pub fn extract_template_pattern(clean_phrase: &str) -> Option<String> {
    extract_template_pattern_with_known(clean_phrase, &[], &[], &[], &[])
}

/// Versión enriquecida que además abstrae entidades conocidas del workspace (`{REPO}`, `{SKILL}`,
/// `{BRIDGE}`, `{BRANCH}`, `{MODEL}`) y menciones prefijadas (`@repo:`, `@skill:`, `@mcp:`,
/// `@branch:`, `@model:`).
pub fn extract_template_pattern_with_known(
    clean_phrase: &str,
    known_repos: &[String],
    known_skills: &[String],
    known_bridges: &[String],
    known_branches: &[String],
) -> Option<String> {
    let trimmed = clean_phrase.trim();
    if trimmed.chars().count() < 10 || trimmed.starts_with('/') {
        return None;
    }

    // 1. Reemplazar comandos compuestos conocidos con límites de palabra (`cargo test` -> `{CMD}`).
    let mut working = trimmed.to_string();
    let mut replaced_any = false;
    for &cmd in KNOWN_COMMANDS {
        let low = working.to_ascii_lowercase();
        let bytes = low.as_bytes();
        let mut search_from = 0usize;
        while let Some(rel_pos) = low[search_from..].find(cmd) {
            let pos = search_from + rel_pos;
            let end = pos + cmd.len();
            let prev_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric();
            let next_ok = end == bytes.len()
                || !(bytes[end].is_ascii_alphanumeric()
                    || bytes[end] == b'-'
                    || bytes[end] == b'_');
            if prev_ok && next_ok && working.is_char_boundary(pos) && working.is_char_boundary(end)
            {
                working.replace_range(pos..end, "{CMD}");
                replaced_any = true;
                break;
            }
            search_from = end;
        }
    }

    // 2. Reemplazar tokens individuales preservando puntuación inicial y final.
    let mut out_tokens: Vec<String> = Vec::new();
    for tok in working.split_whitespace() {
        if tok == "{CMD}" || tok.contains("{CMD}") {
            out_tokens.push(tok.to_string());
            continue;
        }
        let leading_len: usize = tok
            .chars()
            .take_while(|c| matches!(c, '`' | '(' | '[' | '"' | '\'' | '@'))
            .map(char::len_utf8)
            .sum();
        let leading = &tok[..leading_len];
        let after_lead = &tok[leading_len..];
        let trailing: String = after_lead
            .chars()
            .rev()
            .take_while(|c| {
                matches!(
                    c,
                    ',' | '.' | ';' | ':' | '?' | '!' | ')' | ']' | '`' | '"' | '\''
                )
            })
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        let core = &after_lead[..after_lead.len() - trailing.len()];

        // Menciones estructuradas explícitas (`@repo:foo`, `@skill:bar`, etc.)
        if leading.ends_with('@')
            && let Some((prefix, val)) = core.split_once(':')
            && val.chars().count() >= 2
        {
            let slot = match prefix.to_ascii_lowercase().as_str() {
                "repo" | "proj" | "proyecto" => Some("{REPO}"),
                "skill" => Some("{SKILL}"),
                "branch" | "rama" => Some("{BRANCH}"),
                "mcp" | "bridge" => Some("{BRIDGE}"),
                "model" | "modelo" => Some("{MODEL}"),
                _ => None,
            };
            if let Some(s) = slot {
                out_tokens.push(format!("{leading}{prefix}:{s}{trailing}"));
                replaced_any = true;
                continue;
            }
        }

        if is_file_token(core) {
            out_tokens.push(format!("{leading}{{FILE}}{trailing}"));
            replaced_any = true;
        } else if is_error_code_token(core) {
            out_tokens.push(format!("{leading}{{ERR}}{trailing}"));
            replaced_any = true;
        } else if matches_known_list(core, known_repos) {
            out_tokens.push(format!("{leading}{{REPO}}{trailing}"));
            replaced_any = true;
        } else if matches_known_list(core, known_skills) {
            out_tokens.push(format!("{leading}{{SKILL}}{trailing}"));
            replaced_any = true;
        } else if matches_known_list(core, known_bridges) {
            out_tokens.push(format!("{leading}{{BRIDGE}}{trailing}"));
            replaced_any = true;
        } else if matches_known_list(core, known_branches) {
            out_tokens.push(format!("{leading}{{BRANCH}}{trailing}"));
            replaced_any = true;
        } else if is_code_symbol_token(core) {
            out_tokens.push(format!("{leading}{{SYM}}{trailing}"));
            replaced_any = true;
        } else {
            out_tokens.push(tok.to_string());
        }
    }

    if !replaced_any {
        return None;
    }
    let pattern = out_tokens.join(" ");
    let mut stripped = pattern.clone();
    for slot in ALL_SLOTS {
        stripped = stripped.replace(slot, "");
    }
    let non_slot_chars = stripped.trim().chars().count();
    (non_slot_chars >= 6).then_some(pattern)
}

fn slot_candidates<'a>(slot: &str, index: &'a TurnPredictionIndex) -> Vec<&'a str> {
    match slot {
        "{FILE}" => index.candidate_file_labels(MAX_SLOT_CANDIDATES),
        "{CMD}" => index.candidate_commands(MAX_SLOT_CANDIDATES),
        "{SYM}" => index.candidate_symbols(MAX_SLOT_CANDIDATES),
        "{ERR}" => index.last_error_code.as_deref().into_iter().collect(),
        "{REPO}" => index
            .repo_names
            .iter()
            .map(String::as_str)
            .take(MAX_SLOT_CANDIDATES)
            .collect(),
        "{SKILL}" => index
            .skill_names
            .iter()
            .map(String::as_str)
            .take(MAX_SLOT_CANDIDATES)
            .collect(),
        "{BRANCH}" => index
            .branch_names
            .iter()
            .map(String::as_str)
            .take(MAX_SLOT_CANDIDATES)
            .collect(),
        "{BRIDGE}" => index
            .bridge_names
            .iter()
            .map(String::as_str)
            .take(MAX_SLOT_CANDIDATES)
            .collect(),
        "{MODEL}" => index
            .model_names
            .iter()
            .map(String::as_str)
            .take(MAX_SLOT_CANDIDATES)
            .collect(),
        _ => Vec::new(),
    }
}

/// Orden de aparición de los slots distintos presentes en `pattern`.
fn ordered_slots_in_pattern(pattern: &str) -> Vec<&'static str> {
    let mut found: Vec<(usize, &'static str)> = Vec::new();
    for &slot in ALL_SLOTS {
        if let Some(pos) = pattern.find(slot) {
            found.push((pos, slot));
        }
    }
    found.sort_by_key(|(pos, _)| *pos);
    found.into_iter().map(|(_, s)| s).collect()
}

fn passes_no_repeat_in_suffix(out: &str, draft: &str, used_entities: &[&str]) -> bool {
    if out.contains('{') && out.contains('}') {
        return false;
    }
    let draft_chars = draft.chars().count();
    if !draft.is_empty() && out.chars().count() > draft_chars {
        let draft_low = draft.to_ascii_lowercase();
        let suffix_low: String = out
            .chars()
            .skip(draft_chars)
            .collect::<String>()
            .to_ascii_lowercase();
        if used_entities.iter().any(|ent| {
            let e = ent.to_ascii_lowercase();
            draft_low.contains(&e) && suffix_low.contains(&e)
        }) {
            return false;
        }
    }
    true
}

/// Poda rápida guiada por prefijo: busca la combinación de candidatos de mejor ranking
/// cuyo texto instanciado comience por `folded_draft` (insensible a tildes/mayúsculas).
/// Devuelve `(penalizacion_ranking_candidato, texto_instanciado)`.
fn instantiate_best_matching_draft(
    pattern: &str,
    index: &TurnPredictionIndex,
    draft: &str,
    folded_draft: &str,
) -> Option<(i32, String)> {
    // Poda O(1) sobre el prefijo literal antes del primer `{`.
    if !folded_draft.is_empty() {
        let lit_prefix = pattern.split('{').next().unwrap_or(pattern);
        let folded_lit = fold_spanish(lit_prefix);
        if !folded_draft.starts_with(&folded_lit) && !folded_lit.starts_with(folded_draft) {
            return None;
        }
    }

    let slots = ordered_slots_in_pattern(pattern);
    if slots.is_empty() {
        let out = pattern.to_string();
        if (folded_draft.is_empty() || fold_spanish(&out).starts_with(folded_draft))
            && passes_no_repeat_in_suffix(&out, draft, &[])
        {
            return Some((0, out));
        }
        return None;
    }

    let mut per_slot: Vec<(&'static str, Vec<&str>)> = Vec::with_capacity(slots.len());
    for slot in slots {
        let cands = slot_candidates(slot, index);
        if cands.is_empty() {
            return None;
        }
        per_slot.push((slot, cands));
    }

    struct SearchState<'a> {
        draft: &'a str,
        folded_draft: &'a str,
        expansions: usize,
        best: Option<(i32, String)>,
    }

    fn dfs<'a>(
        current: &str,
        slot_idx: usize,
        per_slot: &[(&'static str, Vec<&'a str>)],
        used: &mut Vec<&'a str>,
        rank_penalty: i32,
        state: &mut SearchState<'a>,
    ) {
        if state.expansions >= MAX_SLOT_EXPANSIONS {
            return;
        }
        if slot_idx == per_slot.len() {
            state.expansions += 1;
            if !state.folded_draft.is_empty()
                && !fold_spanish(current).starts_with(state.folded_draft)
            {
                return;
            }
            if !passes_no_repeat_in_suffix(current, state.draft, used) {
                return;
            }
            if state
                .best
                .as_ref()
                .is_none_or(|(best_pen, _)| rank_penalty < *best_pen)
            {
                state.best = Some((rank_penalty, current.to_string()));
            }
            return;
        }

        let (slot, cands) = &per_slot[slot_idx];
        for (cand_idx, &val) in cands.iter().enumerate() {
            if state.expansions >= MAX_SLOT_EXPANSIONS {
                break;
            }
            // Si ya tenemos un match con menor penalización, no hace falta explorar ramas peores.
            let next_penalty = rank_penalty + (cand_idx as i32 * 2);
            if state
                .best
                .as_ref()
                .is_some_and(|(best_pen, _)| next_penalty >= *best_pen)
            {
                break;
            }
            let next = current.replace(slot, val);
            // Poda incremental sobre el prefijo ya resuelto hasta el próximo `{`.
            if !state.folded_draft.is_empty() {
                let resolved_prefix = next.split('{').next().unwrap_or(&next);
                let folded_res = fold_spanish(resolved_prefix);
                if !state.folded_draft.starts_with(&folded_res)
                    && !folded_res.starts_with(state.folded_draft)
                {
                    continue;
                }
            }
            used.push(val);
            dfs(&next, slot_idx + 1, per_slot, used, next_penalty, state);
            used.pop();
        }
    }

    let mut used = Vec::with_capacity(per_slot.len());
    let mut state = SearchState {
        draft,
        folded_draft,
        expansions: 0,
        best: None,
    };
    dfs(pattern, 0, &per_slot, &mut used, 0, &mut state);
    state.best
}

/// Instancia los slots (`{FILE}`, `{CMD}`, `{SYM}`, `{ERR}`, `{REPO}`, `{SKILL}`, `{BRANCH}`,
/// `{BRIDGE}`, `{MODEL}`) usando múltiples candidatos del `TurnPredictionIndex`.
/// Si `draft` desambigua hacia un archivo/símbolo/entidad secundario (ej. 2.º archivo reciente),
/// lo selecciona automáticamente; si falta alguna entidad requerida, devuelve `None`.
pub fn instantiate_template(
    pattern: &str,
    index: &TurnPredictionIndex,
    draft: &str,
) -> Option<String> {
    let folded_draft = fold_spanish(draft);
    if !folded_draft.is_empty()
        && let Some((_, matched)) =
            instantiate_best_matching_draft(pattern, index, draft, &folded_draft)
    {
        return Some(matched);
    }

    // Fallback determinista al candidato primario de cada slot (p.ej. `draft == ""` o invocación directa).
    let slots = ordered_slots_in_pattern(pattern);
    let mut out = pattern.to_string();
    let mut used: Vec<&str> = Vec::with_capacity(slots.len());
    for slot in slots {
        let cands = slot_candidates(slot, index);
        let first = *cands.first()?;
        out = out.replace(slot, first);
        used.push(first);
    }
    passes_no_repeat_in_suffix(&out, draft, &used).then_some(out)
}

/// Busca la mejor plantilla repetida (`count >= 2` o del mismo proyecto reciente) cuyo texto
/// instanciado (probando múltiples candidatos de cada slot) extienda `draft` (insensible a tildes/mayúsculas).
pub fn match_template_for_draft(
    templates: &HashMap<String, PhraseEntry>,
    draft: &str,
    index: &TurnPredictionIndex,
    active_project_dir: &str,
    now_secs: u64,
) -> Option<(i32, String)> {
    let trimmed = draft.trim_start();
    let query_chars = trimmed.chars().count();
    if query_chars < 3 || templates.is_empty() {
        return None;
    }
    let folded_query = fold_spanish(trimmed);
    let mut best: Option<(i32, String)> = None;

    for entry in templates.values() {
        if entry.count < 2 && now_secs.saturating_sub(entry.last_used_secs) > 86_400 {
            continue;
        }
        if !active_project_dir.is_empty()
            && !entry.project_dir.is_empty()
            && entry.project_dir != active_project_dir
            && entry.count < 2
        {
            continue;
        }
        let Some((cand_penalty, instantiated)) =
            instantiate_best_matching_draft(&entry.text, index, trimmed, &folded_query)
        else {
            continue;
        };
        if instantiated.chars().count() <= query_chars + 2 {
            continue;
        }
        let suffix: String = instantiated.chars().skip(query_chars).collect();
        if suffix.is_empty() {
            continue;
        }
        let same_proj = if !active_project_dir.is_empty() && entry.project_dir == active_project_dir
        {
            24
        } else {
            0
        };
        let dismiss_penalty = (entry.dismiss_count as i32).saturating_mul(55);
        let score = frecency_score(entry.count, entry.last_used_secs, now_secs)
            + same_proj
            + (if entry.count >= 2 { 35 } else { 0 })
            - dismiss_penalty
            - cand_penalty;
        if score > 0 && best.as_ref().is_none_or(|(b, _)| score > *b) {
            best = Some((score, suffix));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::predictive::TurnPredictionInput;

    #[test]
    fn mines_and_instantiates_slot_templates_without_leaking_placeholders() {
        assert_eq!(
            extract_template_pattern("arregla ota.rs y corre cargo test").as_deref(),
            Some("arregla {FILE} y corre {CMD}")
        );
        assert_eq!(
            extract_template_pattern("arregla `ota.rs` y corre cargo tests").as_deref(),
            Some("arregla `{FILE}` y corre cargo tests")
        );
        assert_eq!(
            extract_template_pattern("corrige E0425 en render_composer_card").as_deref(),
            Some("corrige {ERR} en {SYM}")
        );
        assert_eq!(
            extract_template_pattern("corrige TS2304 y ejecuta bun test").as_deref(),
            Some("corrige {ERR} y ejecuta {CMD}")
        );
        assert_eq!(
            extract_template_pattern("corrige AttributeError en parse_payload").as_deref(),
            Some("corrige {ERR} en {SYM}")
        );
        assert!(extract_template_pattern("hola mundo").is_none());

        let idx = TurnPredictionIndex::build(&TurnPredictionInput {
            last_ai_markdown: "Revisé `render_composer_card`.".into(),
            modified_files: vec!["crates/ui/src/app/sidebar.rs".into()],
            terminal_tail: "cargo check failed\nerror[E0425]".into(),
            ..Default::default()
        });
        assert_eq!(
            instantiate_template("arregla {FILE} y corre {CMD}", &idx, "arregla ").as_deref(),
            Some("arregla sidebar.rs y corre cargo check")
        );
        // Mid-template continuation after `{FILE}` is already typed should still succeed!
        assert_eq!(
            instantiate_template("arregla {FILE} y corre {CMD}", &idx, "arregla sidebar.rs y ")
                .as_deref(),
            Some("arregla sidebar.rs y corre cargo check")
        );
        // Never suggest repeating `{FILE}` inside the suffix when already present in draft.
        assert!(
            instantiate_template("revisa {FILE} y edita {FILE}", &idx, "revisa sidebar.rs ")
                .is_none()
        );
    }

    #[test]
    fn mines_known_entity_slots_and_matches_secondary_candidates() {
        let pat = extract_template_pattern_with_known(
            "en el repo inertia-engine aplica caveman en roblox-studio",
            &["inertia-engine".into()],
            &["caveman".into()],
            &["roblox-studio".into()],
            &["main".into()],
        );
        assert_eq!(
            pat.as_deref(),
            Some("en el repo {REPO} aplica {SKILL} en {BRIDGE}")
        );

        let now = 1_800_000_000u64;
        let mut templates = HashMap::new();
        templates.insert(
            "arregla {file} y corre {cmd}".to_string(),
            PhraseEntry {
                text: "arregla {FILE} y corre {CMD}".into(),
                count: 3,
                last_used_secs: now - 10,
                project_dir: "/proj/a".into(),
                dismiss_count: 0,
            },
        );
        templates.insert(
            "usa la skill {skill} en {repo}".to_string(),
            PhraseEntry {
                text: "usa la skill {SKILL} en {REPO}".into(),
                count: 2,
                last_used_secs: now - 10,
                project_dir: "/proj/a".into(),
                dismiss_count: 0,
            },
        );

        let idx = TurnPredictionIndex::build(&TurnPredictionInput {
            modified_files: vec![
                "crates/ui/src/app/composer.rs".into(),
                "crates/ui/src/app/state.rs".into(),
            ],
            terminal_tail: "cargo test".into(),
            repo_names: vec!["agent-orchestrator".into(), "inertia-engine".into()],
            skill_names: vec!["caveman".into(), "token-saver".into()],
            ..Default::default()
        });

        // Disambiguates to 2nd modified file (`state.rs`) when user types `"arregla st"`!
        let (_, sfx) =
            match_template_for_draft(&templates, "arregla st", &idx, "/proj/a", now)
                .expect("2nd file template match");
        assert_eq!(sfx, "ate.rs y corre cargo test");

        // Disambiguates to 2nd skill (`token-saver`) and 2nd repo (`inertia-engine`)!
        let (_, skill_sfx) = match_template_for_draft(
            &templates,
            "usa la skill tok",
            &idx,
            "/proj/a",
            now,
        )
        .expect("2nd skill template match");
        assert_eq!(skill_sfx, "en-saver en agent-orchestrator");

        let (_, repo_sfx) = match_template_for_draft(
            &templates,
            "usa la skill caveman en ine",
            &idx,
            "/proj/a",
            now,
        )
        .expect("2nd repo template match");
        assert_eq!(repo_sfx, "rtia-engine");
    }
}
