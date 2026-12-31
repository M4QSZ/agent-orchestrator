//! Detector de bucles sobre ventana deslizante de llamadas a herramientas y antipatrones de coste.

use std::collections::{HashSet, VecDeque};

use super::normalize::{
    extract_failed_hunk, extract_read_path, extract_test_command_signature, fnv1a64,
    is_async_queue_or_poll_call, is_queue_poll_only_action, jaccard_similarity,
    normalize_error_signature, tokenize_code_words,
};

/// Veredicto devuelto por `LoopGuard` tras registrar una llamada o turno.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardVerdict {
    Ok,
    Degraded(String),
    Tripped(String),
}

#[derive(Debug, Clone)]
struct CallFingerprint {
    tool: String,
    args_hash: u64,
    err_hash: Option<u64>,
    read_path: Option<String>,
    async_queue_or_poll: bool,
}

/// Detector de bucles sobre las últimas 12 llamadas a herramientas, turnos de alto consumo sin avance
/// y los 3 antipatrones en vivo de coste (lectura subsumida, script duplicado y re-ejecución de tests).
#[derive(Debug, Default)]
pub struct LoopGuard {
    window: VecDeque<CallFingerprint>,
    high_velocity_turns_without_progress: u8,
    last_stderr: Option<String>,
    last_tool: Option<String>,
    last_failed_hunk: Option<String>,
    green_verifications: u8,
    edits_since_green: u8,
    write_epoch: u64,
    read_ranges: Vec<(String, usize, usize, u64)>,
    last_test_sig: Option<(u64, u64)>,
    recent_script_tokens: VecDeque<(String, HashSet<String>)>,
}

impl LoopGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registra una llamada a herramienta y evalúa repetición, ciclos periódicos y thrashing.
    pub fn record_call(&mut self, tool: &str, normalized_args: &str, stderr: Option<&str>) -> GuardVerdict {
        let read_path = if tool == "fs_read_range" {
            extract_read_path(normalized_args)
        } else {
            None
        };
        if let Some(err) = stderr.filter(|s| !s.trim().is_empty()) {
            let one_line: String = err.split_whitespace().collect::<Vec<_>>().join(" ");
            self.last_stderr = Some(one_line.chars().take(180).collect());
            if matches!(tool, "fs_patch" | "edit_file" | "write_file") {
                self.last_failed_hunk = extract_failed_hunk(normalized_args);
            }
        }
        self.last_tool = Some(tool.to_string());
        if tool == "fs_patch" {
            self.write_epoch = self.write_epoch.saturating_add(1);
            if let Some(script_warn) = self.check_similar_script_generation(normalized_args) {
                return GuardVerdict::Degraded(script_warn);
            }
            if self.green_verifications > 0 {
                self.edits_since_green = self.edits_since_green.saturating_add(1);
                if self.edits_since_green >= 2 {
                    return GuardVerdict::Degraded(
                        "Optimal-Stop: tests already passed in green; avoid extra cosmetic edits that risk breaking working code.".into(),
                    );
                }
            }
        }
        if tool == "fs_read_range"
            && let Some(subsumed_msg) = self.check_subsumed_retrieval(normalized_args)
        {
            return GuardVerdict::Degraded(subsumed_msg);
        }
        let has_err = stderr.is_some_and(|s| !s.trim().is_empty());
        if !has_err
            && let Some(test_sig) = extract_test_command_signature(tool, normalized_args)
        {
            if let Some((prev_sig, prev_epoch)) = self.last_test_sig
                && prev_sig == test_sig
                && prev_epoch == self.write_epoch
            {
                return GuardVerdict::Degraded(
                    "Cost Anti-Pattern (Test re-execution): identical test command already ran with zero file edits since last run; inspect existing output or edit code first.".into(),
                );
            }
            self.last_test_sig = Some((test_sig, self.write_epoch));
        }
        let async_queue_or_poll = is_async_queue_or_poll_call(tool, normalized_args);
        let poll_only = is_queue_poll_only_action(tool, normalized_args);
        let fp = CallFingerprint {
            tool: tool.to_string(),
            args_hash: fnv1a64(normalized_args.as_bytes()),
            err_hash: stderr
                .filter(|s| !s.trim().is_empty())
                .map(|s| fnv1a64(normalize_error_signature(s).as_bytes())),
            read_path: read_path.clone(),
            async_queue_or_poll,
        };
        if self.window.len() >= 12 {
            self.window.pop_front();
        }
        self.window.push_back(fp);

        let n = self.window.len();
        if n >= 3 {
            let a = &self.window[n - 1];
            let b = &self.window[n - 2];
            let c = &self.window[n - 3];
            if a.tool == b.tool
                && b.tool == c.tool
                && a.args_hash == b.args_hash
                && b.args_hash == c.args_hash
            {
                let healthy_poll = poll_only
                    && a.err_hash.is_none()
                    && b.err_hash.is_none()
                    && c.err_hash.is_none();
                let repeated_failed_queue = a.async_queue_or_poll
                    && a.err_hash.is_some()
                    && b.err_hash.is_some()
                    && c.err_hash.is_some();
                if repeated_failed_queue {
                    return GuardVerdict::Tripped(format!(
                        "`{}` falló 3 veces seguidas con los mismos argumentos; cambia de estrategia.",
                        a.tool
                    ));
                }
                if !healthy_poll && !(a.async_queue_or_poll && a.err_hash.is_none()) {
                    return GuardVerdict::Degraded(format!(
                        "Ya ejecutaste `{}` con los mismos argumentos 3 veces seguidas; cambia de enfoque o usa otra herramienta.",
                        a.tool
                    ));
                }
            }
            if let (Some(ea), Some(eb), Some(ec)) = (a.err_hash, b.err_hash, c.err_hash)
                && ea == eb
                && eb == ec
            {
                return GuardVerdict::Tripped(
                    "Mismo error repetido 3 veces seguidas sin avance; ejecución pausada.".into(),
                );
            }
        }

        for period in 2..=4usize {
            if n >= period * 2 {
                let repeated = (0..period).all(|i| {
                    let prev = &self.window[n - 2 * period + i];
                    let curr = &self.window[n - period + i];
                    prev.tool == curr.tool && prev.args_hash == curr.args_hash
                });
                if repeated {
                    let all_healthy_async = (0..period * 2).all(|i| {
                        let item = &self.window[n - 2 * period + i];
                        item.async_queue_or_poll && item.err_hash.is_none()
                    });
                    if all_healthy_async {
                        continue;
                    }
                    let first = &self.window[n - period];
                    let has_variation = (1..period).any(|i| {
                        let item = &self.window[n - period + i];
                        item.tool != first.tool || item.args_hash != first.args_hash
                    });
                    if has_variation {
                        let seq: Vec<&str> = (0..period)
                            .map(|i| self.window[n - period + i].tool.as_str())
                            .collect();
                        let all_healthy_readonly = (0..period * 2).all(|i| {
                            let item = &self.window[n - 2 * period + i];
                            item.err_hash.is_none()
                                && matches!(
                                    item.tool.as_str(),
                                    "fs_tree"
                                        | "fs_read_range"
                                        | "fs_search"
                                        | "fs_skeleton"
                                        | "fs_fast_context"
                                        | "pc_list_windows"
                                        | "pc_ui_tree"
                                        | "cockpit_app_status"
                                )
                        });
                        if all_healthy_readonly {
                            return GuardVerdict::Degraded(format!(
                                "Inspección repetida (periodo {period}: {}); reutiliza los resultados ya obtenidos antes de volver a consultar.",
                                seq.join(" -> ")
                            ));
                        }
                        return GuardVerdict::Tripped(format!(
                            "Bucle periódico (periodo {period}) detectado ({}); cambia de estrategia.",
                            seq.join(" -> ")
                        ));
                    }
                }
            }
        }

        if let Some(ref target_path) = read_path {
            let mut same_reads = 0usize;
            let mut checked = 0usize;
            for item in self.window.iter().rev().take(6) {
                if item.tool == "fs_patch" {
                    break;
                }
                checked += 1;
                if item.read_path.as_deref() == Some(target_path.as_str()) {
                    same_reads += 1;
                }
            }
            if same_reads >= 4 {
                return GuardVerdict::Degraded(format!(
                    "Read-thrashing en `{target_path}` ({same_reads} lecturas en las últimas {checked} llamadas sin editar); usa `fs_skeleton` o `fs_search`/`focus_query` en lugar de seguir escaneando rangos."
                ));
            }
        }

        GuardVerdict::Ok
    }

    /// Detecta turnos consecutivos de alto consumo de tokens sin avance verificable.
    pub fn record_turn_velocity(&mut self, tokens_used: u64, threshold: u64, had_progress: bool) -> GuardVerdict {
        if had_progress || tokens_used < threshold {
            self.high_velocity_turns_without_progress = 0;
            return GuardVerdict::Ok;
        }
        self.high_velocity_turns_without_progress =
            self.high_velocity_turns_without_progress.saturating_add(1);
        if self.high_velocity_turns_without_progress >= 2 {
            GuardVerdict::Tripped(format!(
                "Consumo alto ({tokens_used} tokens) durante {} turnos sin archivos modificados ni avance verificable.",
                self.high_velocity_turns_without_progress
            ))
        } else {
            GuardVerdict::Ok
        }
    }

    /// Marca una verificación verde (compilación/tests OK) para activar Optimal-Stop.
    pub fn record_green_verification(&mut self) {
        self.green_verifications = self.green_verifications.saturating_add(1);
        self.edits_since_green = 0;
        self.high_velocity_turns_without_progress = 0;
    }

    /// Genera una tarjeta compacta de 5 líneas (PDR) para reintentos limpios o failover de motor.
    pub fn distill_pdr_card(&self, goal_hint: &str) -> String {
        let goal: String = goal_hint.trim().chars().take(140).collect();
        let stuck = self.last_tool.as_deref().unwrap_or("unknown");
        let err = self
            .last_stderr
            .as_deref()
            .unwrap_or("repeated calls without progress");
        let repeated_files: Vec<String> = self
            .window
            .iter()
            .filter_map(|w| w.read_path.clone())
            .fold(Vec::new(), |mut acc, p| {
                if !acc.contains(&p) && acc.len() < 3 {
                    acc.push(p);
                }
                acc
            });
        let dead_end = if let Some(ref hunk) = self.last_failed_hunk {
            format!("Avoid repeating failed `{stuck}` hunk `{hunk}`.")
        } else if repeated_files.is_empty() {
            format!("Avoid repeating `{stuck}` with the same arguments.")
        } else {
            format!("Avoid re-reading/looping on: {}.", repeated_files.join(", "))
        };
        format!(
            "GOAL: {goal}\nSTUCK_TOOL: {stuck}\nLAST_ERROR: {err}\nDEAD_END: {dead_end}\nNEXT_ACTION: Inspect exact symbol via `fs_skeleton`/`fs_blast_radius` and apply minimal verified fix."
        )
    }

    fn check_subsumed_retrieval(&mut self, normalized_args: &str) -> Option<String> {
        let v: serde_json::Value = serde_json::from_str(normalized_args).ok()?;
        if v.get("force").and_then(|x| x.as_bool()) == Some(true)
            || v.get("focus_query")
                .and_then(|x| x.as_str())
                .is_some_and(|s| !s.trim().is_empty())
        {
            return None;
        }
        let path = v
            .get("path")?
            .as_str()?
            .trim()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let start = v.get("start_line").and_then(|x| x.as_u64()).unwrap_or(1) as usize;
        let end = v
            .get("end_line")
            .and_then(|x| x.as_u64())
            .unwrap_or(start as u64 + 120) as usize;
        if end < start {
            return None;
        }
        let epoch = self.write_epoch;
        if let Some((_, ps, pe, _)) = self.read_ranges.iter().find(|(p, ps, pe, ep)| {
            *p == path && *ep == epoch && *ps <= start && *pe >= end && !(*ps == start && *pe == end)
        }) {
            return Some(format!(
                "Cost Anti-Pattern (Subsumed retrieval): `{path}` L{start}-{end} is already covered by prior unmodified read L{ps}-{pe}; reuse it instead of re-reading."
            ));
        }
        if self.read_ranges.len() >= 24 {
            self.read_ranges.remove(0);
        }
        self.read_ranges.push((path, start, end, epoch));
        None
    }

    fn check_similar_script_generation(&mut self, normalized_args: &str) -> Option<String> {
        let v: serde_json::Value = serde_json::from_str(normalized_args).ok()?;
        let path = v
            .get("path")?
            .as_str()?
            .trim()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let is_script = [".py", ".ps1", ".sh", ".js", ".ts"]
            .iter()
            .any(|ext| path.ends_with(ext));
        if !is_script {
            return None;
        }
        let body = v
            .get("replacement")
            .and_then(|x| x.as_str())
            .or_else(|| v.get("content").and_then(|x| x.as_str()))?;
        if body.len() < 120 {
            return None;
        }
        let tokens = tokenize_code_words(body);
        if tokens.len() < 12 {
            return None;
        }
        let warn = self
            .recent_script_tokens
            .iter()
            .find_map(|(prev_path, prev_toks)| {
                if prev_path == &path {
                    return None;
                }
                let sim = jaccard_similarity(&tokens, prev_toks);
                (sim >= 0.82).then(|| {
                    format!(
                        "Cost Anti-Pattern (Similar script generation): `{path}` is {:.0}% identical to recently written `{prev_path}`; parameterize/reuse the existing script instead of duplicating it.",
                        sim * 100.0
                    )
                })
            });
        if self.recent_script_tokens.len() >= 8 {
            self.recent_script_tokens.pop_front();
        }
        self.recent_script_tokens.push_back((path, tokens));
        warn
    }
}
