use super::matching::{strip_prefix_case_insensitive, strip_prefix_case_insensitive_suffix};

pub(super) struct SlashGhostContext<'a> {
    pub(super) skill_names: &'a [&'a str],
    pub(super) preset_ids: &'a [&'a str],
    pub(super) recent_files: &'a [&'a str],
    pub(super) peer_names: &'a [&'a str],
    pub(super) model_ids: &'a [&'a str],
    pub(super) commands: &'a [&'a str],
    pub(super) learned_match: Option<String>,
    pub(super) prefer_spanish: bool,
}

const DEFAULT_RUN_COMMANDS: &[&str] = &[
    "cargo test",
    "cargo check",
    "cargo build --release",
    "cargo clippy",
    "git status",
    "git diff",
    "npm run build",
    "npm test",
    "pytest",
];

fn match_file_path_suffix(rel: &str, rest: &str) -> Option<String> {
    let base = rel.rsplit('/').next().unwrap_or(rel);
    if let Some(sfx) = strip_prefix_case_insensitive_suffix(base, rest) {
        return Some(sfx);
    }
    if let Some(sfx) = strip_prefix_case_insensitive_suffix(rel, rest) {
        return Some(sfx);
    }
    // Segment-boundary path match (e.g. `thread_manage/pip` -> `eline.rs`).
    if rest.contains('/') {
        let rest_low = rest.to_ascii_lowercase();
        let rel_low = rel.to_ascii_lowercase();
        for (idx, ch) in rel_low.char_indices() {
            if ch == '/' && rel_low[idx + 1..].starts_with(&rest_low) {
                let tail_start = idx + 1 + rest.len();
                if let Some(sfx) = rel.get(tail_start..)
                    && !sfx.is_empty()
                {
                    return Some(sfx.to_string());
                }
            }
        }
    }
    None
}

pub(super) fn complete_slash_ghost_arg_rich(
    trimmed: &str,
    ctx: &SlashGhostContext<'_>,
) -> Option<String> {
    // 0. Learned repeated `/slash <args>` habit wins when the user already typed a space after the command.
    if let Some(learned) = ctx.learned_match.as_deref()
        && !learned.is_empty()
    {
        return Some(learned.to_string());
    }

    // 1. Dynamic subcommand completions.
    for prefix in [
        "/skill pin ",
        "/skill unpin ",
        "/skill mute ",
        "/skill unmute ",
        "/skills pin ",
        "/skills unpin ",
    ] {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            for &name in ctx.skill_names {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(name, rest) {
                    return Some(suffix);
                }
            }
            return None;
        }
    }

    for prefix in ["/preset ", "/presets ", "/modo ", "/perfil "] {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            for &pid in ctx.preset_ids {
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
    }

    for prefix in ["/citar ", "/quote "] {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            if !rest.is_empty() && !rest.contains(':') {
                let exact_file = ctx.recent_files.iter().any(|&rel| {
                    let base = rel.rsplit('/').next().unwrap_or(rel);
                    base.eq_ignore_ascii_case(rest) || rel.eq_ignore_ascii_case(rest)
                });
                if exact_file {
                    return Some(":L1-L50".to_string());
                }
            }
            for &rel in ctx.recent_files {
                if let Some(suffix) = match_file_path_suffix(rel, rest) {
                    return Some(suffix);
                }
            }
            return None;
        }
    }

    for prefix in ["/run ", "/terminal "] {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            for &cmd in ctx.commands.iter().chain(DEFAULT_RUN_COMMANDS.iter()) {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(cmd, rest) {
                    return Some(suffix);
                }
            }
            return None;
        }
    }

    for prefix in ["/offload ", "/derivar "] {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            for &peer in ctx.peer_names {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(peer, rest) {
                    return Some(suffix);
                }
            }
            for &cmd in ctx
                .commands
                .iter()
                .chain(["cargo test", "cargo build --release", "status"].iter())
            {
                if let Some(suffix) = strip_prefix_case_insensitive_suffix(cmd, rest) {
                    return Some(suffix);
                }
            }
            return None;
        }
    }

    if let Some(rest) = strip_prefix_case_insensitive(trimmed, "/model ")
        .or_else(|| strip_prefix_case_insensitive(trimmed, "/modelo "))
    {
        for &cand in ctx.model_ids {
            if let Some(suffix) = strip_prefix_case_insensitive_suffix(cand, rest) {
                return Some(suffix);
            }
            if !rest.is_empty()
                && let Some((_, short)) = cand.rsplit_once('/')
                && let Some(suffix) = strip_prefix_case_insensitive_suffix(short, rest)
            {
                return Some(suffix);
            }
        }
        return None;
    }

    // 2. Static table of frequent `/slash` arguments & ES/EN aliases.
    const SLASH_ARGS: &[(&str, &[&str], &[&str])] = &[
        ("/effort ", &["medium", "high", "low", "xhigh", "max", "auto"], &["medium", "high", "low", "xhigh", "max", "auto"]),
        ("/goal ", &["--no-ask ", "--verify \"cargo test\" ", "--max 20 ", "status", "stop"], &["--no-ask ", "--verify \"cargo test\" ", "--max 20 ", "status", "stop"]),
        ("/largo ", &["--no-ask ", "--verify \"cargo test\" ", "--max 20 ", "status", "stop"], &["--no-ask ", "--verify \"cargo test\" ", "--max 20 ", "status", "stop"]),
        ("/mision ", &["--no-ask ", "--verify \"cargo test\" ", "--max 20 ", "status", "stop"], &["--no-ask ", "--verify \"cargo test\" ", "--max 20 ", "status", "stop"]),
        ("/compact ", &["nuevo", "ia", "new", "ai"], &["new", "ai", "nuevo", "ia"]),
        ("/juego ", &["on", "off"], &["on", "off"]),
        ("/game ", &["on", "off"], &["on", "off"]),
        ("/memoria ", &["guardar ", "buscar ", "listar", "borrar "], &["save ", "search ", "list", "delete "]),
        ("/memory ", &["save ", "search ", "list", "delete "], &["save ", "search ", "list", "delete "]),
        ("/nota ", &["listar", "leer ", "titulo :: "], &["list", "read ", "title :: "]),
        ("/note ", &["list", "read ", "title :: "], &["list", "read ", "title :: "]),
        ("/recordar ", &["15 ", "30 ", "60 ", "listar", "hecho "], &["15 ", "30 ", "60 ", "list", "done "]),
        ("/remind ", &["15 ", "30 ", "60 ", "list", "done "], &["15 ", "30 ", "60 ", "list", "done "]),
        ("/agenda ", &["7", "agregar ", "hoy", "add ", "today"], &["7", "add ", "today", "agregar ", "hoy"]),
        ("/calendar ", &["7", "add ", "today"], &["7", "add ", "today"]),
        ("/undo ", &["confirmar", "editar", "confirm", "edit"], &["confirm", "edit", "confirmar", "editar"]),
        ("/volver ", &["confirmar", "editar"], &["confirm", "edit"]),
        ("/sync-skills ", &["push", "pull", "status"], &["push", "pull", "status"]),
        ("/sync ", &["push", "pull", "status"], &["push", "pull", "status"]),
        ("/recover ", &["24", "72", "168"], &["24", "72", "168"]),
        ("/recuperar ", &["24", "72", "168"], &["24", "72", "168"]),
        ("/verify-play ", &["UI y consola sin errores", "perf y memoria", "UI and console zero errors"], &["UI and console zero errors", "perf and memory", "UI y consola sin errores"]),
        ("/plan ", &["arquitectura y pasos", "step-by-step architecture"], &["step-by-step architecture", "arquitectura y pasos"]),
        ("/review ", &["diff, riesgos y pruebas", "diff, risks and tests"], &["diff, risks and tests", "diff, riesgos y pruebas"]),
        ("/skill ", &["pin ", "unpin ", "mute ", "unmute ", "list", "crear ", "create "], &["pin ", "unpin ", "mute ", "unmute ", "list", "create ", "crear "]),
        ("/pin ", &["regla: ", "siempre ", "nunca ", "list", "clear"], &["rule: ", "always ", "never ", "list", "clear"]),
        ("/fijar ", &["regla: ", "siempre ", "nunca ", "list", "clear"], &["rule: ", "always ", "never ", "list", "clear"]),
        ("/unpin ", &["all", "todo"], &["all", "todo"]),
        ("/desfijar ", &["all", "todo"], &["all", "todo"]),
        ("/learn ", &["siempre ", "nunca ", "usa ", "list", "rm "], &["always ", "never ", "use ", "list", "rm "]),
        ("/aprender ", &["siempre ", "nunca ", "usa ", "list", "rm "], &["always ", "never ", "use ", "list", "rm "]),
        ("/fork ", &["2", "3", "en paralelo"], &["2", "3", "in parallel"]),
        ("/ramificar ", &["2", "3", "en paralelo"], &["2", "3", "in parallel"]),
        ("/sound ", &["on", "off", "subtle", "tactile", "synth", "nav on", "nav off", "pets on", "pets off", "test ui", "test pet"], &["on", "off", "subtle", "tactile", "synth", "nav on", "nav off", "pets on", "pets off", "test ui", "test pet"]),
        ("/sonido ", &["on", "off", "subtle", "tactile", "synth", "nav on", "nav off", "mascotas on", "mascotas off", "test ui", "test pet"], &["on", "off", "subtle", "tactile", "synth", "nav on", "nav off", "pets on", "pets off", "test ui", "test pet"]),
        ("/trust ", &["on", "off", "status", "list"], &["on", "off", "status", "list"]),
        ("/confiar ", &["on", "off", "status", "list"], &["on", "off", "status", "list"]),
        ("/colab ", &["status", "start ", "run 3d ", "run audio ", "stop", "idle 30", "help"], &["status", "start ", "run 3d ", "run audio ", "stop", "idle 30", "help"]),
        ("/gpu ", &["status", "start ", "run 3d ", "run audio ", "stop", "idle 30"], &["status", "start ", "run 3d ", "run audio ", "stop", "idle 30"]),
        ("/vocab ", &["add ", "rm ", "list", "stats", "agregar ", "quitar "], &["add ", "rm ", "list", "stats"]),
        ("/diccionario ", &["agregar ", "quitar ", "listar", "stats"], &["add ", "rm ", "list", "stats"]),
        ("/dictionary ", &["add ", "rm ", "list", "stats"], &["add ", "rm ", "list", "stats"]),
        ("/canva ", &["presets", "scaffold ", "audit", "resize ", "rebrand ", "sales-kit"], &["presets", "scaffold ", "audit", "resize ", "rebrand ", "sales-kit"]),
        ("/plantilla ", &["presets", "scaffold ", "audit", "resize ", "rebrand "], &["presets", "scaffold ", "audit", "resize ", "rebrand "]),
        ("/whatsapp ", &["status", "send ", "connect", "qr"], &["status", "send ", "connect", "qr"]),
        ("/wa ", &["status", "send ", "connect", "qr"], &["status", "send ", "connect", "qr"]),
        ("/spec ", &["arquitectura y criterios de aceptación", "architecture and acceptance criteria"], &["architecture and acceptance criteria", "arquitectura y criterios de aceptación"]),
        ("/research ", &["profundo sobre ", "comparativa de ", "deep dive into "], &["deep dive into ", "comparison of ", "profundo sobre "]),
        ("/investigar ", &["profundo sobre ", "comparativa de "], &["deep dive into ", "comparison of "]),
        ("/cli ", &["list", "run ", "install "], &["list", "run ", "install "]),
        ("/preview ", &["open", "refresh", "close", "cdp"], &["open", "refresh", "close", "cdp"]),
        ("/navegador ", &["open", "refresh", "close", "http://localhost:"], &["open", "refresh", "close", "http://localhost:"]),
        ("/browser ", &["open", "refresh", "close", "http://localhost:"], &["open", "refresh", "close", "http://localhost:"]),
        ("/publish ", &["draft", "pr", "push", "status"], &["draft", "pr", "push", "status"]),
        ("/publicar ", &["draft", "pr", "push", "status"], &["draft", "pr", "push", "status"]),
        ("/diff ", &["review", "split", "all", "staged"], &["review", "split", "all", "staged"]),
        ("/cambios ", &["review", "split", "all", "staged"], &["review", "split", "all", "staged"]),
        ("/radar ", &["diff", "risk", "all"], &["diff", "risk", "all"]),
        ("/riesgo ", &["diff", "risk", "all"], &["diff", "risk", "all"]),
        ("/compare ", &["blind ", "models ", "A vs B"], &["blind ", "models ", "A vs B"]),
        ("/comparar ", &["blind ", "models ", "A vs B"], &["blind ", "models ", "A vs B"]),
        ("/make-tool ", &["cli-anything ", "mcp "], &["cli-anything ", "mcp "]),
        ("/gemini ", &["plan compacto para ", "compact plan for "], &["compact plan for ", "plan compacto para "]),
    ];
    for &(prefix, es_opts, en_opts) in SLASH_ARGS {
        if let Some(rest) = strip_prefix_case_insensitive(trimmed, prefix) {
            let options = if ctx.prefer_spanish { es_opts } else { en_opts };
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

#[cfg(test)]
pub(super) fn complete_slash_ghost_arg(
    trimmed: &str,
    skill_names: &[&str],
    preset_ids: &[&str],
    recent_files: &[&str],
    peer_names: &[&str],
    model_ids: &[&str],
) -> Option<String> {
    complete_slash_ghost_arg_rich(
        trimmed,
        &SlashGhostContext {
            skill_names,
            preset_ids,
            recent_files,
            peer_names,
            model_ids,
            commands: &[],
            learned_match: None,
            prefer_spanish: true,
        },
    )
}
