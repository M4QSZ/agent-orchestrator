/// Strips `prefix` from `text` using Unicode case-insensitive matching, always slicing on
/// verified UTF-8 character boundaries of `text` (never panics on uppercase/Unicode length changes).
pub(in crate::app) fn strip_prefix_case_insensitive<'a>(
    text: &'a str,
    prefix: &str,
) -> Option<&'a str> {
    let p_folded: Vec<char> = prefix.chars().flat_map(char::to_lowercase).collect();
    if p_folded.is_empty() {
        return Some(text);
    }
    let mut matched = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            if matched >= p_folded.len() || p_folded[matched] != lc {
                return None;
            }
            matched += 1;
        }
        if matched == p_folded.len() {
            return text.get(byte_idx + ch.len_utf8()..);
        }
    }
    None
}

/// Returns the non-empty suffix of `candidate` after stripping `prefix` case-insensitively.
pub(in crate::app) fn strip_prefix_case_insensitive_suffix(
    candidate: &str,
    prefix: &str,
) -> Option<String> {
    strip_prefix_case_insensitive(candidate, prefix)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Puntuación fuzzy en Rust puro (`<0.2ms` sobre 1200 archivos): prefijo exacto > nombre base >
/// iniciales de segmento (`dh` -> `delegate_handler.rs`) > subcadena > subsecuencia ordenada.
pub(in crate::app) fn fuzzy_match_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(10);
    }
    let cand = candidate.to_lowercase();
    if cand == q {
        return Some(240);
    }
    if cand.starts_with(&q) {
        return Some(190 - (cand.chars().count().min(60) as i32) / 4);
    }
    let basename = cand.rsplit(['/', '\\']).next().unwrap_or(&cand);
    if basename.starts_with(&q) {
        return Some(170 - (basename.chars().count().min(50) as i32) / 4);
    }
    if let Some(pos) = basename.find(&q) {
        return Some(135 - pos.min(40) as i32);
    }
    if let Some(pos) = cand.find(&q) {
        return Some(105 - (pos.min(60) as i32) / 2);
    }

    let q_chars: Vec<char> = q.chars().collect();
    let c_chars: Vec<char> = cand.chars().collect();
    let mut qi = 0usize;
    let mut score: i32 = 40;
    let mut prev_match: Option<usize> = None;
    for (ci, &cc) in c_chars.iter().enumerate() {
        if qi < q_chars.len() && cc == q_chars[qi] {
            let is_boundary = ci == 0
                || matches!(c_chars[ci - 1], '/' | '\\' | '_' | '-' | '.' | ' ');
            if is_boundary {
                score += 18;
            }
            if prev_match == Some(ci.saturating_sub(1)) {
                score += 10;
            }
            prev_match = Some(ci);
            qi += 1;
        }
    }
    (qi == q_chars.len()).then_some(score - (c_chars.len().min(80) as i32) / 5)
}

pub(super) fn is_prefixed_at_entity_query(query: &str) -> bool {
    let q = query.trim();
    if q.starts_with('#') {
        return true;
    }
    let Some((prefix, _)) = q.split_once(':') else {
        return false;
    };
    let folded = orchestrator_runtime::autocomplete_usage::fold_spanish(prefix);
    matches!(
        folded.as_str(),
        "repo"
            | "proj"
            | "proyecto"
            | "skill"
            | "branch"
            | "rama"
            | "mcp"
            | "bridge"
            | "chat"
            | "hilo"
            | "model"
            | "modelo"
            | "preset"
            | "peer"
            | "equipo"
            | "dir"
            | "cmd"
            | "sym"
    )
}

pub(super) fn complete_slash_ghost_arg(
    trimmed: &str,
    skill_names: &[&str],
    preset_ids: &[&str],
    recent_files: &[&str],
    peer_names: &[&str],
    model_ids: &[&str],
) -> Option<String> {
    // 1. Dynamic subcommand completions (checked before static table so `/skill pin ` wins over `/skill `).
    for prefix in [
        "/skill pin ",
        "/skill unpin ",
        "/skill mute ",
        "/skill unmute ",
    ] {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            for &name in skill_names {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(name, rest) {
                    return Some(suffix);
                }
            }
            return None;
        }
    }

    if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/preset ") {
        for &pid in preset_ids {
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(pid, rest) {
                return Some(suffix);
            }
        }
        for &opt in &["list", "clear"] {
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(opt, rest) {
                return Some(suffix);
            }
        }
        return None;
    }

    if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/citar ") {
        for &rel in recent_files {
            let base = rel.rsplit('/').next().unwrap_or(rel);
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(base, rest) {
                return Some(suffix);
            }
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(rel, rest) {
                return Some(suffix);
            }
        }
        return None;
    }

    if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/offload ") {
        for &peer in peer_names {
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(peer, rest) {
                return Some(suffix);
            }
        }
        for &opt in &["cargo test", "cargo build --release", "status"] {
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(opt, rest) {
                return Some(suffix);
            }
        }
        return None;
    }

    if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/model ")
        .or_else(|| strip_prefix_case_insensitive(trimmed, "/modelo "))
    {
        if !rest.is_empty() {
            for &cand in model_ids {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(cand, rest) {
                    return Some(suffix);
                }
                if let Some((_, short)) = cand.rsplit_once('/')
                    && let Some(suffix) = strip_prefix_case_insensitive_suffix(short, rest)
                {
                    return Some(suffix);
                }
            }
        }
        return None;
    }

    // 2. Static table of frequent `/slash` arguments (ES + EN).
    const SLASH_ARGS: &[(&str, &[&str])] = &[
        ("/effort ", &["low", "medium", "high", "xhigh", "max", "auto"]),
        ("/goal ", &["--no-ask ", "--verify \"cargo test\" ", "--max 20 ", "status", "stop"]),
        ("/compact ", &["nuevo", "new", "ia", "ai"]),
        ("/juego ", &["on", "off"]),
        ("/game ", &["on", "off"]),
        ("/memoria ", &["guardar ", "buscar ", "listar", "borrar "]),
        ("/memory ", &["save ", "search ", "list", "delete "]),
        ("/nota ", &["listar", "leer ", "titulo :: "]),
        ("/note ", &["list", "read ", "title :: "]),
        ("/recordar ", &["15 ", "30 ", "60 ", "listar", "hecho "]),
        ("/remind ", &["15 ", "30 ", "60 ", "list", "done "]),
        ("/agenda ", &["7", "agregar ", "hoy", "add ", "today"]),
        ("/undo ", &["confirmar", "confirm", "editar", "edit"]),
        ("/sync-skills ", &["push", "pull", "status"]),
        ("/recover ", &["24", "72", "168"]),
        ("/verify-play ", &["UI y consola sin errores", "UI and console zero errors", "perf y memoria"]),
        ("/plan ", &["arquitectura y pasos", "step-by-step architecture"]),
        ("/skill ", &["pin ", "unpin ", "mute ", "unmute ", "list", "crear ", "create "]),
        ("/pin ", &["regla: ", "siempre ", "nunca ", "rule: ", "always ", "never "]),
        ("/unpin ", &["all", "todo"]),
        ("/learn ", &["siempre ", "nunca ", "usa ", "always ", "never ", "use "]),
        ("/fork ", &["2", "3", "en paralelo"]),
        ("/sound ", &["on", "off", "pack ", "volume ", "test"]),
        ("/trust ", &["on", "off", "status"]),
        ("/colab ", &["status", "connect", "gpu", "run ", "disconnect"]),
        ("/canva ", &["presets", "scaffold ", "audit", "resize ", "rebrand ", "sales-kit"]),
        ("/whatsapp ", &["status", "send ", "connect", "qr"]),
        ("/spec ", &["arquitectura y criterios de aceptación", "architecture and acceptance criteria"]),
        ("/research ", &["profundo sobre ", "deep dive into ", "comparativa de "]),
        ("/cli ", &["list", "run ", "install "]),
        ("/preview ", &["open", "refresh", "close", "cdp"]),
        ("/publish ", &["draft", "pr", "push", "status"]),
        ("/diff ", &["review", "split", "all", "staged"]),
        ("/radar ", &["diff", "risk", "all"]),
        ("/compare ", &["blind ", "models ", "A vs B"]),
    ];
    for &(prefix, options) in SLASH_ARGS {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            for &opt in options {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(opt, rest) {
                    return Some(suffix);
                }
            }
            return None;
        }
    }
    None
}
