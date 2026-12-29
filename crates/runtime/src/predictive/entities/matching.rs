use super::*;

/// Detecta si la palabra previa (normalizada con `fold_spanish`) introduce una entidad concreta
/// del workspace en español o inglés.
pub fn detect_entity_cue(prev_word_folded: &str, draft_folded: &str) -> Option<EntityKind> {
    let w = prev_word_folded.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-');
    if w.is_empty() {
        return None;
    }
    match w {
        "repo" | "repositorio" | "workspace" | "crate" | "paquete" | "submodulo" | "worktree" => {
            Some(EntityKind::Repo)
        }
        "proyecto" | "project" => Some(EntityKind::Project),
        "skill" | "skills" | "habilidad" | "habilidades" => Some(EntityKind::Skill),
        "usa" | "aplica" | "activa"
            if draft_folded.contains("skill") || draft_folded.contains("habilidad") =>
        {
            Some(EntityKind::Skill)
        }
        "rama" | "branch" | "checkout" | "merge" | "rebase" => Some(EntityKind::Branch),
        "mcp" | "bridge" | "bridges" | "puente" | "puentes" | "conexion" | "integracion" => {
            Some(EntityKind::Bridge)
        }
        "modelo" | "model" | "modelos" | "delega" | "compara" => Some(EntityKind::Model),
        "preset" | "presets" | "perfil" => Some(EntityKind::Preset),
        "chat" | "hilo" | "thread" | "conversacion" => Some(EntityKind::Thread),
        "equipo" | "peer" | "pc" | "offload" | "remoto" => Some(EntityKind::Peer),
        "carpeta" | "directorio" | "folder" | "modulo" | "module" => Some(EntityKind::Directory),
        "corre" | "ejecuta" | "lanza" | "comando" | "comandos" | "run" | "exec" | "execute"
        | "command" | "commands" | "cmd" | "script" | "terminal" => Some(EntityKind::Command),
        _ => None,
    }
}

pub(super) fn is_connector_word(folded: &str) -> bool {
    matches!(
        folded,
        "a" | "al"
            | "el"
            | "la"
            | "los"
            | "las"
            | "de"
            | "del"
            | "en"
            | "con"
            | "por"
            | "para"
            | "to"
            | "in"
            | "on"
            | "at"
            | "the"
            | "with"
            | "for"
            | "from"
    )
}

pub(super) fn is_generic_freeform_word(folded: &str) -> bool {
    matches!(
        folded,
        "main"
            | "test"
            | "tests"
            | "code"
            | "file"
            | "files"
            | "data"
            | "info"
            | "list"
            | "edit"
            | "read"
            | "open"
            | "save"
            | "load"
            | "init"
            | "show"
            | "help"
            | "make"
            | "build"
            | "check"
            | "start"
            | "stop"
            | "view"
            | "user"
            | "name"
            | "type"
            | "item"
            | "node"
            | "core"
            | "base"
            | "util"
            | "utils"
            | "index"
            | "state"
            | "crear"
            | "hacer"
            | "poner"
            | "quitar"
            | "mover"
            | "abrir"
            | "ver"
            | "usar"
            | "nuevo"
            | "nueva"
            | "archivo"
            | "codigo"
            | "cambio"
            | "cambios"
            | "error"
            | "lista"
            | "panel"
            | "boton"
            | "texto"
    )
}

#[inline]
fn fold_char_fast(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' => 'a',
        'é' | 'è' | 'ë' => 'e',
        'í' | 'ì' | 'ï' => 'i',
        'ó' | 'ò' | 'ö' => 'o',
        'ú' | 'ù' | 'ü' => 'u',
        'ñ' => 'n',
        other => other,
    }
}

#[inline]
pub(super) fn starts_with_folded(candidate: &str, prefix_folded: &str) -> bool {
    if candidate.is_ascii() {
        return candidate.as_bytes().get(..prefix_folded.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(prefix_folded.as_bytes()));
    }
    let mut c_it = candidate.chars();
    for p in prefix_folded.chars() {
        let Some(c) = c_it.next() else {
            return false;
        };
        if fold_char_fast(c) != p {
            return false;
        }
    }
    true
}

#[inline]
fn equals_folded(candidate: &str, target_folded: &str) -> bool {
    let mut c_it = candidate.chars();
    if candidate.is_ascii() {
        return candidate.eq_ignore_ascii_case(target_folded);
    }
    let mut t_it = target_folded.chars();
    loop {
        match (c_it.next(), t_it.next()) {
            (Some(c), Some(t)) => {
                if fold_char_fast(c) != t {
                    return false;
                }
            }
            (None, None) => return true,
            _ => return false,
        }
    }
}

pub(super) fn collect_draft_tokens(draft_folded: &str) -> Vec<&str> {
    draft_folded
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '_' | '/' | '.' | ':'))
        .filter(|tok| !tok.is_empty())
        .map(|tok| tok.trim_start_matches('@').trim_start_matches('#'))
        .filter(|tok| !tok.is_empty())
        .collect()
}

pub(super) fn entity_already_in_draft_tokens(entity: &MentionEntity, draft_tokens: &[&str]) -> bool {
    draft_tokens.iter().any(|&tok| {
        (!entity.id.is_empty() && equals_folded(&entity.id, tok))
            || (!entity.label.is_empty() && equals_folded(&entity.label, tok))
    })
}

pub(super) fn score_text_match(candidate: &str, query_folded: &str, base_weight: i32) -> Option<i32> {
    if candidate.is_empty() {
        return None;
    }
    if equals_folded(candidate, query_folded) {
        return Some(base_weight + 160);
    }
    if starts_with_folded(candidate, query_folded) {
        return Some(base_weight + 115);
    }
    let normalized;
    let cand_folded = if !candidate.is_ascii() {
        normalized = fold_spanish(candidate);
        normalized.as_str()
    } else if candidate.bytes().any(|c| c.is_ascii_uppercase()) {
        normalized = candidate.to_ascii_lowercase();
        normalized.as_str()
    } else {
        candidate
    };
    if let Some(pos) = cand_folded.find(query_folded) {
        let prev_is_sep = pos == 0
            || cand_folded[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| matches!(c, '-' | '_' | '/' | ' ' | ':' | '.'));
        return Some(base_weight + if prev_is_sep { 82 } else { 58 });
    }
    // Lightweight ordered subsequence fallback for queries >= 3 chars.
    if query_folded.len() >= 3 {
        let mut q_iter = query_folded.chars().peekable();
        for ch in cand_folded.chars() {
            if q_iter.peek() == Some(&ch) {
                q_iter.next();
            }
        }
        if q_iter.peek().is_none() {
            return Some(base_weight + 20);
        }
    }
    None
}

const KNOWN_CLI_HEADS: &[&str] = &[
    "cargo", "git", "npm", "pnpm", "yarn", "bun", "pytest", "docker", "make", "uv", "rojo",
    "lune", "rustc", "rustup", "python", "node", "gh", "kubectl", "gradle", "xcodebuild",
];

/// Completa comandos CLI multi-palabra (ej. `"cargo te"` -> `"st -p orchestrator-runtime"`,
/// `"corre git st"` -> `"atus"`, `"run npm r"` -> `"un build"`) usando entidades `Command`.
pub(super) fn match_cli_command_inline(
    entities: &[MentionEntity],
    current_line: &str,
    ends_with_space: bool,
    cue_kind: Option<EntityKind>,
) -> Option<(i32, String)> {
    let words: Vec<&str> = current_line.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let max_span = words.len().min(4);
    let mut best: Option<(i32, String)> = None;
    for span in (1..=max_span).rev() {
        let slice = &words[words.len() - span..];
        let mut needle = slice.join(" ");
        if ends_with_space {
            needle.push(' ');
        }
        let needle_low = needle.to_ascii_lowercase();
        let first_low = slice[0].to_ascii_lowercase();
        let has_cmd_cue = cue_kind == Some(EntityKind::Command);
        let starts_with_cli = KNOWN_CLI_HEADS.contains(&first_low.as_str())
            || (span == 1 && !ends_with_space && needle_low.len() >= 3 && KNOWN_CLI_HEADS.iter().any(|h| h.starts_with(&needle_low)));
        if !has_cmd_cue && !starts_with_cli {
            continue;
        }
        if needle_low.chars().count() < 2 {
            continue;
        }
        let needle_chars = needle.chars().count();
        for ent in entities {
            if ent.kind != EntityKind::Command {
                continue;
            }
            let cand = ent.preferred_inline_text();
            if cand.chars().count() <= needle_chars {
                continue;
            }
            if !cand.to_ascii_lowercase().starts_with(&needle_low) {
                continue;
            }
            let suffix: String = cand.chars().skip(needle_chars).collect();
            if suffix.is_empty() {
                continue;
            }
            let score = 278 + ent.boost + (span as i32 * 10) + (needle_chars.min(12) as i32);
            if best.as_ref().is_none_or(|(b, _)| score > *b) {
                best = Some((score, suffix));
            }
        }
        if best.is_some() {
            break;
        }
    }
    best
}
