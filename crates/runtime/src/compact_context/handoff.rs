//! Handoffs estructurados de 5 líneas y handoff silencioso de alta continuidad para rebases.

use std::collections::HashSet;
use std::path::Path;

use super::HEADING;
use super::anchor::CompactionAnchor;
use super::profile::{CompactionProfile, ModelFamily};
use super::text::{
    Capsule, HistoryTurn, append_structured_within, append_within, excerpt,
    is_transient_provider_error, join_files_within, relativize_path, strip_attachment_noise,
    structural_micro_diff, structural_micro_diff_with_base,
};

/// Señales adicionales deterministas + ancla semántica precomputada para rebases de alta fidelidad.
#[derive(Default)]
pub struct HandoffSignals<'a> {
    /// Comandos de verificación/test ejecutados por herramientas (`cargo test`, `tsc`, etc.).
    pub verified_commands: &'a [String],
    /// Tareas abiertas conocidas (por ejemplo pasos pendientes de `action_plan`).
    pub open_tasks: &'a [String],
    /// Caminos muertos / intentos descartados recopilados por el hilo.
    pub dead_ends: &'a [String],
    /// Ancla incremental semántica precomputada en background (Nivel B), si existe.
    pub anchor: Option<&'a CompactionAnchor>,
    /// SHA de Git al inicio de la sesión/época para capturar commits intermedios en `DIFF:`.
    pub epoch_base_sha: Option<&'a str>,
}

/// Handoff ultra-compacto de 5 líneas (`GOAL | DONE | FILES | ERROR | NEXT`, ~120 tokens).
pub fn build_handoff_5_lines(
    goal: &str,
    done: &str,
    files: &[&str],
    error: Option<&str>,
    next: &str,
) -> String {
    build_handoff_5_lines_with_cwd(goal, done, files, error, next, None)
}

/// Variante de `build_handoff_5_lines` con rutas relativas y micro-diff si se proporciona `cwd`.
pub fn build_handoff_5_lines_with_cwd(
    goal: &str,
    done: &str,
    files: &[&str],
    error: Option<&str>,
    next: &str,
    cwd: Option<&Path>,
) -> String {
    let rel_files: Vec<String> = files
        .iter()
        .take(6)
        .map(|f| relativize_path(f, cwd))
        .collect();
    let files_str = if rel_files.is_empty() {
        "none".to_string()
    } else {
        join_files_within(&rel_files, 240)
    };
    let err_str = error
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("none");
    let mut out = format!(
        "GOAL: {}\nDONE: {}\nFILES: {}\nERROR: {}\nNEXT: {}",
        excerpt(goal, 180),
        excerpt(done, 180),
        files_str,
        excerpt(err_str, 180),
        excerpt(next, 180),
    );
    if let Some(dir) = cwd
        && !files.is_empty()
    {
        let micro = structural_micro_diff(dir, files, 400);
        if !micro.is_empty() {
            out.push_str("\nDIFF:\n");
            out.push_str(&micro);
        }
    }
    out
}

/// Handoff silencioso de alta continuidad (~200–450 tokens) usado en auto-compactación y `/compact`.
pub fn build_rebase_handoff(
    turns: &[HistoryTurn<'_>],
    edited_files: &[&str],
    request: &str,
    cwd: Option<&Path>,
) -> Capsule {
    build_rebase_handoff_with_signals(
        turns,
        edited_files,
        request,
        cwd,
        CompactionProfile::default(),
        None,
        HandoffSignals::default(),
    )
}

/// Handoff silencioso calibrado por `CompactionProfile` y con soporte de compactación reversible
/// (referencia al snapshot completo en disco si se proporciona `transcript_path`).
pub fn build_rebase_handoff_with_profile(
    turns: &[HistoryTurn<'_>],
    edited_files: &[&str],
    request: &str,
    cwd: Option<&Path>,
    profile: CompactionProfile,
    transcript_path: Option<&Path>,
) -> Capsule {
    build_rebase_handoff_with_signals(
        turns,
        edited_files,
        request,
        cwd,
        profile,
        transcript_path,
        HandoffSignals::default(),
    )
}

struct HandoffFieldBudget {
    goal: usize,
    recent_count: usize,
    recent: usize,
    prev_done: usize,
    done: usize,
    error: usize,
    max_files: usize,
    files_bytes: usize,
    max_constraints: usize,
    constraint: usize,
    signals_bytes: usize,
    max_diff: usize,
}

impl HandoffFieldBudget {
    const fn for_profile(profile: CompactionProfile) -> Self {
        match profile.family {
            ModelFamily::FrontierOpenWeight => Self {
                goal: 380,
                recent_count: 3,
                recent: 440,
                prev_done: 640,
                done: 1_050,
                error: 420,
                max_files: 10,
                files_bytes: 520,
                max_constraints: 4,
                constraint: 320,
                signals_bytes: 520,
                max_diff: 1_000,
            },
            ModelFamily::OpenWeightLocal => Self {
                goal: 480,
                recent_count: 3,
                recent: 560,
                prev_done: 840,
                done: 1_350,
                error: 520,
                max_files: 12,
                files_bytes: 680,
                max_constraints: 5,
                constraint: 380,
                signals_bytes: 640,
                max_diff: 1_300,
            },
            ModelFamily::Claude | ModelFamily::GptCodex | ModelFamily::Gemini => Self {
                goal: 260,
                recent_count: 2,
                recent: 320,
                prev_done: 420,
                done: 760,
                error: 320,
                max_files: 8,
                files_bytes: 360,
                max_constraints: 3,
                constraint: 240,
                signals_bytes: 420,
                max_diff: 800,
            },
        }
    }
}

fn content_tokens(text: &str) -> HashSet<String> {
    const STOP: &[&str] = &[
        "para", "como", "esto", "esta", "este", "pero", "porque", "donde", "cuando", "sobre",
        "desde", "hasta", "entre", "todo", "toda", "todos", "todas", "tiene", "tengo", "puede",
        "puedo", "hacer", "hace", "mira", "ahora", "aqui", "aquí", "tambien", "también", "mejor",
        "solo", "quiero", "puedes", "this", "that", "with", "from", "have", "what", "when",
        "where", "which", "about", "there", "their", "would", "could", "should", "please",
    ];
    let clean = strip_attachment_noise(text);
    clean
        .split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '.')
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 4 && !STOP.contains(&w.as_str()))
        .collect()
}

fn has_goal_pivot_marker(text: &str) -> bool {
    let clean = strip_attachment_noise(text);
    let low = clean.trim_start().to_lowercase();
    [
        "ahora ",
        "cambiemos ",
        "siguiente tarea",
        "nuevo tema",
        "otro tema",
        "aparte ",
        "cambiando de tema",
        "switch to ",
        "next task",
        "now let's ",
        "moving on",
    ]
    .iter()
    .any(|m| low.starts_with(m) || low.contains(&format!("\n{m}")))
}

/// Detecta si el hilo cambió de tema respecto al turno 0 (`GOAL`).
fn detect_goal_pivot(
    turns: &[HistoryTurn<'_>],
    first_user_ix: usize,
    recent_users: &[(usize, &HistoryTurn<'_>)],
) -> Option<usize> {
    let user_indices: Vec<usize> = turns
        .iter()
        .enumerate()
        .filter(|(_, t)| t.user && !strip_attachment_noise(t.text).is_empty())
        .map(|(ix, _)| ix)
        .collect();
    if user_indices.len() < 4 || recent_users.is_empty() {
        return None;
    }
    let goal_tokens = content_tokens(turns[first_user_ix].text);
    if goal_tokens.is_empty() {
        return None;
    }

    // 1) Buscar marcador explícito de cambio de tema más reciente con 0 solapamiento léxico con GOAL.
    for &ix in user_indices.iter().rev() {
        if ix == first_user_ix {
            continue;
        }
        let text = turns[ix].text;
        if has_goal_pivot_marker(text) {
            let toks = content_tokens(text);
            if !toks.is_empty() && toks.is_disjoint(&goal_tokens) {
                return Some(ix);
            }
        }
    }

    // 2) Si los últimos >=2 turnos de usuario no comparten ningún término significativo con GOAL.
    if recent_users.len() >= 2 {
        let mut recent_has_tokens = false;
        let all_disjoint = recent_users.iter().all(|(_, t)| {
            let toks = content_tokens(t.text);
            if !toks.is_empty() {
                recent_has_tokens = true;
            }
            toks.is_disjoint(&goal_tokens)
        });
        if recent_has_tokens && all_disjoint {
            // Tomar el turno reciente más antiguo como objetivo activo del bloque actual.
            let earliest_recent = recent_users.last().map(|(ix, _)| *ix)?;
            if earliest_recent != first_user_ix {
                return Some(earliest_recent);
            }
        }
    }
    None
}

fn is_question_or_paste_line(trimmed: &str, low: &str) -> bool {
    if trimmed.is_empty() {
        return true;
    }
    // Encabezados markdown pegados de respuestas previas o logs.
    if trimmed.starts_with('#') || trimmed.starts_with("```") || trimmed.starts_with('>') {
        return true;
    }
    // Preguntas puras (terminan en '?' o empiezan por interrogación / consulta).
    if trimmed.ends_with('?')
        || trimmed.starts_with('¿')
        || low.starts_with("pregunta ")
        || low.starts_with("pregunta:")
        || low.starts_with("que opinas")
        || low.starts_with("qué opinas")
        || low.starts_with("y esto ")
        || low.starts_with("no te parece")
    {
        return true;
    }
    false
}

/// Filtra restricciones reales del usuario y descarta falsos positivos (preguntas puras y texto pegado).
pub(super) fn is_real_constraint(text: &str) -> bool {
    let clean = strip_attachment_noise(text);
    if clean.is_empty() {
        return false;
    }
    let sample = &clean[..clean.floor_char_boundary(clean.len().min(800))];
    // Si el mensaje contiene encabezados markdown pegados (`### `) y empieza con una pregunta, es un paste.
    let first_line = sample.lines().next().map(str::trim).unwrap_or("");
    if (sample.contains("\n### ") || sample.contains("### 1)"))
        && (first_line.ends_with('?') || first_line.starts_with('¿'))
    {
        return false;
    }

    const LINE_PREFIX_DIRECTIVES: &[&str] = &[
        "no ",
        "nunca ",
        "siempre ",
        "solo ",
        "never ",
        "always ",
        "do not ",
        "don't ",
    ];
    const INLINE_DIRECTIVES: &[&str] = &[
        "nunca ",
        "siempre ",
        "no uses ",
        "no utilices ",
        "no hagas ",
        "no pongas ",
        "no quiero ",
        "no vuelvas a ",
        "no rompas ",
        "no borres ",
        "evita ",
        "en vez de ",
        "en lugar de ",
        " y no ",
        "de ahora en adelante",
        "a partir de ahora",
        "requisito",
        "restricción",
        "restriccion",
        "never ",
        "always ",
        "do not ",
        "don't ",
        "avoid ",
        "instead of ",
        "from now on",
    ];

    for line in sample.lines() {
        let trimmed = line.trim();
        let low = trimmed.to_lowercase();
        if is_question_or_paste_line(trimmed, &low) {
            continue;
        }
        // Si la línea contiene '?' en una pregunta retórica corta sin imperativo fuerte, ignorar.
        if trimmed.contains('?') {
            let has_strong_rule = [
                "nunca ",
                "siempre ",
                "de ahora en adelante",
                "a partir de ahora",
                "requisito",
                "restricción",
                "restriccion",
                "never ",
                "always ",
                "do not ",
                "from now on",
            ]
            .iter()
            .any(|p| low.contains(p));
            if !has_strong_rule {
                continue;
            }
        }
        if LINE_PREFIX_DIRECTIVES.iter().any(|p| low.starts_with(p))
            || INLINE_DIRECTIVES.iter().any(|p| low.contains(p))
        {
            return true;
        }
    }
    false
}

fn push_unique_item(dest: &mut Vec<String>, seen: &mut HashSet<String>, raw: &str, cap: usize) {
    let single: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = single.trim().trim_start_matches(['-', '*', '•']).trim();
    if trimmed.len() < 4 {
        return;
    }
    let clipped: String = if trimmed.chars().count() > 110 {
        let mut s: String = trimmed.chars().take(109).collect();
        s.push('…');
        s
    } else {
        trimmed.to_owned()
    };
    let key = clipped.to_lowercase();
    if seen.insert(key) && dest.len() < cap {
        dest.push(clipped);
    }
}

fn extract_open_tasks(
    turns: &[HistoryTurn<'_>],
    last_completed_ix: Option<usize>,
    signals: &HandoffSignals<'_>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let Some(anchor) = signals.anchor {
        for item in &anchor.open_tasks {
            push_unique_item(&mut out, &mut seen, item, 5);
        }
    }
    for item in signals.open_tasks {
        push_unique_item(&mut out, &mut seen, item, 5);
    }

    // Extraer deterministamente `- [ ]`, `* [ ]`, `TODO:`, `Pendiente:`, `Siguiente:` del último DONE.
    if let Some(ix) = last_completed_ix {
        for line in turns[ix].text.lines() {
            let trimmed = line.trim();
            let low = trimmed.to_lowercase();
            let extracted = if let Some(rest) = trimmed
                .strip_prefix("- [ ]")
                .or_else(|| trimmed.strip_prefix("* [ ]"))
            {
                Some(rest.trim())
            } else if let Some(rest) = low
                .strip_prefix("todo:")
                .or_else(|| low.strip_prefix("pendiente:"))
                .or_else(|| low.strip_prefix("siguiente:"))
                .or_else(|| low.strip_prefix("next:"))
            {
                let offset = trimmed.len().saturating_sub(rest.len());
                Some(trimmed[offset..].trim())
            } else {
                None
            };
            if let Some(task) = extracted {
                push_unique_item(&mut out, &mut seen, task, 5);
            }
        }
    }
    out
}

fn extract_verified(
    turns: &[HistoryTurn<'_>],
    completed_assistants: &[usize],
    signals: &HandoffSignals<'_>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for cmd in signals.verified_commands {
        push_unique_item(&mut out, &mut seen, cmd, 3);
    }

    const VERIFY_NEEDLES: &[&str] = &[
        "cargo test",
        "cargo check",
        "cargo build",
        "cargo clippy",
        "npm test",
        "pnpm test",
        "yarn test",
        "pytest",
        "go test",
        "tsc ",
        "vitest",
        "jest",
    ];
    for &ix in completed_assistants {
        for line in turns[ix].text.lines() {
            let trimmed = line.trim();
            if trimmed.len() < 8 || trimmed.len() > 160 {
                continue;
            }
            let low = trimmed.to_lowercase();
            let has_cmd = VERIFY_NEEDLES.iter().any(|n| low.contains(n));
            let has_verdict = low.contains("pass")
                || low.contains("ok")
                || low.contains("pasó")
                || low.contains("pasaron")
                || low.contains("exit 0")
                || low.contains("fail")
                || low.contains("falló")
                || low.contains("error")
                || low.contains("compil");
            if has_cmd && has_verdict {
                push_unique_item(&mut out, &mut seen, trimmed, 3);
            }
        }
    }
    out
}

fn extract_dead_ends(
    turns: &[HistoryTurn<'_>],
    last_completed_ix: Option<usize>,
    cwd: Option<&Path>,
    signals: &HandoffSignals<'_>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let Some(anchor) = signals.anchor {
        for item in &anchor.dead_ends {
            push_unique_item(&mut out, &mut seen, item, 4);
        }
    }
    for item in signals.dead_ends {
        push_unique_item(&mut out, &mut seen, item, 4);
    }

    // Turnos previos al último turno completado que fallaron con error real (no transitorio).
    let scan_end = last_completed_ix.unwrap_or(0);
    for turn in turns[..scan_end].iter().rev() {
        if out.len() >= 4 {
            break;
        }
        let Some(err) = turn
            .error
            .map(str::trim)
            .filter(|e| !e.is_empty() && !is_transient_provider_error(e))
        else {
            continue;
        };
        let first_err = err.lines().next().unwrap_or(err).trim();
        let entry = if let Some(file) = turn.edited_file.filter(|f| !f.trim().is_empty()) {
            format!("[{}] {}", relativize_path(file, cwd), first_err)
        } else {
            first_err.to_owned()
        };
        push_unique_item(&mut out, &mut seen, &entry, 4);
    }
    out
}

fn append_list_section(
    out: &mut String,
    label: &str,
    items: &[String],
    section_limit: usize,
    max_total_bytes: usize,
) {
    if items.is_empty() {
        return;
    }
    let joined = items.join(" | ");
    append_within(out, label, &joined, section_limit, max_total_bytes);
}

/// Handoff silencioso calibrado por `CompactionProfile`, señales deterministas (Nivel A),
/// ancla semántica incremental precomputada (Nivel B), hook `PreCompact` y snapshot reversible.
pub fn build_rebase_handoff_with_signals(
    turns: &[HistoryTurn<'_>],
    edited_files: &[&str],
    request: &str,
    cwd: Option<&Path>,
    profile: CompactionProfile,
    transcript_path: Option<&Path>,
    signals: HandoffSignals<'_>,
) -> Capsule {
    let original_bytes = turns.iter().fold(0usize, |sum, t| {
        sum.saturating_add(t.text.trim().len())
            .saturating_add(t.error.map_or(0, str::len))
            .saturating_add(t.edited_file.map_or(0, str::len))
    });
    if original_bytes == 0 {
        return Capsule::default();
    }

    let budget = HandoffFieldBudget::for_profile(profile);
    let transcript_line = transcript_path.map(|p| {
        format!(
            "TRANSCRIPT: {} (full pre-compaction log with TOC; read only if exact detail needed)\n",
            p.to_string_lossy().replace('\\', "/")
        )
    });
    let total_budget = profile.handoff_bytes.max(1_600);
    let body_budget = total_budget.saturating_sub(transcript_line.as_ref().map_or(0, String::len));

    let mut out = String::from(HEADING);

    let first_user_ix = turns
        .iter()
        .position(|t| t.user && !strip_attachment_noise(t.text).is_empty());
    let recent_users: Vec<(usize, &HistoryTurn<'_>)> = turns
        .iter()
        .enumerate()
        .rev()
        .filter(|(ix, t)| {
            t.user
                && Some(*ix) != first_user_ix
                && !strip_attachment_noise(t.text).is_empty()
        })
        .take(budget.recent_count)
        .collect();

    let pivot_ix =
        first_user_ix.and_then(|first| detect_goal_pivot(turns, first, &recent_users));

    if let Some(ix) = first_user_ix {
        if let Some(piv) = pivot_ix {
            append_within(
                &mut out,
                "INITIAL_GOAL",
                turns[ix].text,
                (budget.goal / 2).max(90),
                body_budget,
            );
            append_within(
                &mut out,
                "ACTIVE_GOAL",
                turns[piv].text,
                budget.goal,
                body_budget,
            );
        } else {
            append_within(&mut out, "GOAL", turns[ix].text, budget.goal, body_budget);
        }
    }
    for &(ix, turn) in recent_users.iter().rev() {
        if Some(ix) == pivot_ix {
            continue;
        }
        append_within(&mut out, "RECENT", turn.text, budget.recent, body_budget);
    }

    let completed_assistants: Vec<usize> = turns
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, t)| !t.user && t.error.is_none() && !t.text.trim().is_empty())
        .map(|(ix, _)| ix)
        .take(2)
        .collect();
    let last_completed_assistant_ix = completed_assistants.first().copied();
    if let Some(&prev_ix) = completed_assistants.get(1) {
        append_structured_within(
            &mut out,
            "PREV_DONE",
            turns[prev_ix].text,
            budget.prev_done,
            body_budget,
        );
    }
    if let Some(ix) = last_completed_assistant_ix {
        append_structured_within(
            &mut out,
            "DONE",
            turns[ix].text,
            budget.done,
            body_budget,
        );
    } else if let Some(turn) = turns
        .iter()
        .rev()
        .find(|t| !t.user && !t.text.trim().is_empty())
    {
        append_structured_within(
            &mut out,
            "DONE",
            turn.text,
            budget.done.min(640),
            body_budget,
        );
    }

    let err_start = last_completed_assistant_ix.map_or(0, |ix| ix + 1);
    if let Some(err) = turns[err_start..]
        .iter()
        .rev()
        .filter_map(|t| t.error)
        .map(str::trim)
        .find(|e| !e.is_empty() && !is_transient_provider_error(e))
    {
        append_within(&mut out, "ERROR", err, budget.error, body_budget);
    }

    // Secciones de estado anclado + señales deterministas (Nivel A + Nivel B).
    let sig_cap = budget.signals_bytes;
    if let Some(anchor) = signals.anchor
        && !anchor.decisions.is_empty()
    {
        append_list_section(&mut out, "DECISIONS", &anchor.decisions, sig_cap, body_budget);
    }
    let dead_ends = extract_dead_ends(turns, last_completed_assistant_ix, cwd, &signals);
    append_list_section(&mut out, "DEAD_ENDS", &dead_ends, sig_cap, body_budget);

    let verified = extract_verified(turns, &completed_assistants, &signals);
    append_list_section(&mut out, "VERIFIED", &verified, sig_cap, body_budget);

    let open_tasks = extract_open_tasks(turns, last_completed_assistant_ix, &signals);
    append_list_section(&mut out, "OPEN_TASKS", &open_tasks, sig_cap, body_budget);

    let mut unique_rel: Vec<String> = Vec::new();
    let mut raw_for_diff: Vec<&str> = Vec::new();
    for f in edited_files
        .iter()
        .copied()
        .chain(turns.iter().rev().filter_map(|t| t.edited_file))
    {
        let rel = relativize_path(f, cwd);
        if !rel.is_empty() && !unique_rel.contains(&rel) {
            unique_rel.push(rel);
            raw_for_diff.push(f);
            if unique_rel.len() >= budget.max_files {
                break;
            }
        }
    }
    if !unique_rel.is_empty() {
        let avail_files = body_budget
            .saturating_sub(out.len() + 8)
            .min(budget.files_bytes);
        let joined = join_files_within(&unique_rel, avail_files);
        if !joined.is_empty() {
            out.push_str("FILES: ");
            out.push_str(&joined);
            out.push('\n');
        }
    }

    let terms = request
        .split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '.')
        .filter(|term| term.len() >= 3)
        .take(16)
        .map(str::to_lowercase)
        .collect::<HashSet<_>>();
    let mut scored_constraints: Vec<(usize, usize, &str)> = turns
        .iter()
        .enumerate()
        .rev()
        .take(96)
        .filter(|(ix, t)| {
            t.user
                && Some(*ix) != first_user_ix
                && Some(*ix) != pivot_ix
                && !recent_users.iter().any(|(rix, _)| ix == rix)
                && is_real_constraint(t.text)
        })
        .map(|(ix, t)| {
            let sample = &t.text[..t.text.floor_char_boundary(t.text.len().min(800))];
            let lower = sample.to_lowercase();
            let matching = lower
                .split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '.')
                .filter(|w| terms.contains(*w))
                .collect::<HashSet<_>>()
                .len();
            (matching + 6, ix, t.text)
        })
        .collect();
    scored_constraints.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut picked_constraints: Vec<(usize, &str)> = scored_constraints
        .into_iter()
        .take(budget.max_constraints)
        .map(|(_, ix, text)| (ix, text))
        .collect();
    picked_constraints.sort_by_key(|(ix, _)| *ix);
    for (_, text) in picked_constraints {
        append_within(&mut out, "CONSTRAINT", text, budget.constraint, body_budget);
    }

    if let Some(dir) = cwd
        && !raw_for_diff.is_empty()
    {
        let diff_budget = body_budget
            .saturating_sub(out.len() + 8)
            .min(budget.max_diff);
        let micro =
            structural_micro_diff_with_base(dir, &raw_for_diff, signals.epoch_base_sha, diff_budget);
        if !micro.is_empty() {
            out.push_str("DIFF:\n");
            out.push_str(&micro);
            out.push('\n');
        }
    }

    if let Some(dir) = cwd
        && dir.join(".cockpit").join("hooks.json").is_file()
    {
        let out_hook = crate::hooks::run_lifecycle_hooks(
            dir,
            crate::hooks::HookEvent::PreCompact,
            "compact_context",
            &serde_json::json!({
                "mode": "rebase_handoff",
                "turns": turns.len(),
                "original_bytes": original_bytes,
            }),
        );
        if let Some(note) = out_hook.format_notes() {
            append_within(&mut out, "HOOK_PRECOMPACT", &note, 360, body_budget);
        }
    }

    if out == HEADING {
        out.clear();
    } else if let Some(line) = transcript_line {
        out.push_str(&line);
    }
    Capsule {
        text: out,
        original_bytes,
    }
}
