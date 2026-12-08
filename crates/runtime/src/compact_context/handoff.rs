//! Handoffs estructurados de 5 líneas y handoff silencioso de alta continuidad para rebases.

use super::HEADING;
use super::profile::{CompactionProfile, ModelFamily};
use super::text::{
    Capsule, HistoryTurn, append_within, excerpt, is_transient_provider_error, join_files_within,
    relativize_path, strip_attachment_noise, structural_micro_diff,
};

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
    cwd: Option<&std::path::Path>,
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
    cwd: Option<&std::path::Path>,
) -> Capsule {
    build_rebase_handoff_with_profile(
        turns,
        edited_files,
        request,
        cwd,
        CompactionProfile::default(),
        None,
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
                max_diff: 800,
            },
        }
    }
}

/// Handoff silencioso calibrado por `CompactionProfile` y con soporte de compactación reversible
/// (referencia al snapshot completo en disco si se proporciona `transcript_path`).
pub fn build_rebase_handoff_with_profile(
    turns: &[HistoryTurn<'_>],
    edited_files: &[&str],
    request: &str,
    cwd: Option<&std::path::Path>,
    profile: CompactionProfile,
    transcript_path: Option<&std::path::Path>,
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
            "TRANSCRIPT: {} (full pre-compaction log; read only if exact detail needed)\n",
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

    if let Some(ix) = first_user_ix {
        append_within(&mut out, "GOAL", turns[ix].text, budget.goal, body_budget);
    }
    for (_, turn) in recent_users.iter().rev() {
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
        append_within(
            &mut out,
            "PREV_DONE",
            turns[prev_ix].text,
            budget.prev_done,
            body_budget,
        );
    }
    if let Some(ix) = last_completed_assistant_ix {
        append_within(&mut out, "DONE", turns[ix].text, budget.done, body_budget);
    } else if let Some(turn) = turns
        .iter()
        .rev()
        .find(|t| !t.user && !t.text.trim().is_empty())
    {
        append_within(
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
        .collect::<std::collections::HashSet<_>>();
    let mut scored_constraints: Vec<(usize, usize, &str)> = turns
        .iter()
        .enumerate()
        .rev()
        .take(96)
        .filter(|(ix, t)| {
            t.user
                && Some(*ix) != first_user_ix
                && !recent_users.iter().any(|(rix, _)| ix == rix)
        })
        .map(|(ix, t)| {
            let sample = &t.text[..t.text.floor_char_boundary(t.text.len().min(800))];
            let lower = sample.to_lowercase();
            let matching = lower
                .split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '.')
                .filter(|w| terms.contains(*w))
                .collect::<std::collections::HashSet<_>>()
                .len();
            let constraint = [
                "no ",
                "nunca ",
                "siempre ",
                "solo ",
                "requisito",
                "restricción",
                "never ",
                "always ",
                "do not ",
                "don't ",
            ]
            .iter()
            .any(|p| lower.lines().any(|l| l.trim_start().starts_with(p)));
            (matching + usize::from(constraint) * 3, ix, t.text)
        })
        .filter(|(score, _, _)| *score > 0)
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
        let micro = structural_micro_diff(dir, &raw_for_diff, diff_budget);
        if !micro.is_empty() {
            out.push_str("DIFF:\n");
            out.push_str(&micro);
            out.push('\n');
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
