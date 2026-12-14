//! Herramientas MCP del laboratorio matemático-musical (`cockpit_evolve`), lectura web y documentos.

use super::*;

pub(super) fn handle_evolve(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("best");
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    let domain = args.get("domain").and_then(Value::as_str);
    let extra_packages: Vec<String> = args
        .get("extra_packages")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let auto_log_score = |stdout: &str, default_domain: &str| {
        if let Some(score) = crate::evolve_lab::extract_score_from_output(stdout) {
            let entry = crate::evolve_lab::LabEntry {
                id: format!("exp-{}", chrono::Utc::now().timestamp_millis()),
                timestamp: chrono::Utc::now().timestamp(),
                domain: domain.unwrap_or(default_domain).to_string(),
                hypothesis: args
                    .get("hypothesis")
                    .and_then(Value::as_str)
                    .unwrap_or(action)
                    .to_string(),
                score,
                parent_id: args.get("parent_id").and_then(Value::as_str).map(str::to_string),
                artifact_path: args
                    .get("artifact_path")
                    .or_else(|| args.get("output_path"))
                    .or_else(|| args.get("audio_path"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                notes: format!("auto-logged from {action} SCORE="),
                niche: args.get("niche").and_then(Value::as_str).map(str::to_string),
                island: args.get("island").and_then(Value::as_str).map(str::to_string),
            };
            let _ = crate::evolve_lab::append_lab_entry(&root, &entry);
        }
    };
    let timeout_secs = args.get("timeout_secs").and_then(Value::as_u64);

    match action {
        "playbook" => ok_text(crate::evolve_lab::math_music_playbook()),
        "map_elites" => {
            let out = crate::evolve_lab::read_map_elites(&root, domain);
            ok_text(serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".into()))
        }
        "novelty_radar" => {
            let seq = args.get("sequence").and_then(Value::as_str);
            let query = args.get("query").and_then(Value::as_str);
            match crate::evolve_lab::run_novelty_radar(seq, query) {
                Ok(out) => ok_text(out),
                Err(e) => err_text(e),
            }
        }
        "lean_verify" => {
            let Some(code) = args.get("code").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing Lean 4 `code` for `cockpit_evolve(action:'lean_verify')`.".into());
            };
            let query = args.get("query").and_then(Value::as_str);
            match crate::evolve_lab::run_lean_verify(&root, code, query) {
                Ok(stdout) => {
                    auto_log_score(&stdout, "math");
                    ok_text(stdout)
                }
                Err(e) => err_text(e),
            }
        }
        "music_master" => {
            let Some(audio_path) = args.get("audio_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `audio_path` for `cockpit_evolve(action:'music_master')`.".into());
            };
            let reference_path = args.get("reference_path").and_then(Value::as_str);
            let output_path = args.get("output_path").and_then(Value::as_str);
            let vst3_path = args.get("vst3_path").and_then(Value::as_str);
            let target_lufs = args.get("target_lufs").and_then(Value::as_f64).unwrap_or(-14.0);
            match crate::evolve_lab::run_music_master_ext(&root, audio_path, reference_path, output_path, vst3_path, target_lufs) {
                Ok(stdout) => {
                    auto_log_score(&stdout, "music");
                    ok_text(stdout)
                }
                Err(e) => err_text(e),
            }
        }
        "stem_separate" => {
            let Some(audio_path) = args.get("audio_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `audio_path` for `cockpit_evolve(action:'stem_separate')`.".into());
            };
            let output_path = args.get("output_path").and_then(Value::as_str);
            let use_demucs = args.get("use_demucs").and_then(Value::as_bool).unwrap_or(false);
            match crate::evolve_lab::run_stem_separate_ext(&root, audio_path, output_path, use_demucs) {
                Ok(stdout) => ok_text(stdout),
                Err(e) => err_text(e),
            }
        }
        "midi_humanize" => {
            let Some(midi_path) = args.get("midi_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `midi_path` for `cockpit_evolve(action:'midi_humanize')`.".into());
            };
            let output_path = args.get("output_path").and_then(Value::as_str);
            let swing = args.get("swing").and_then(Value::as_f64).unwrap_or(0.08);
            let jitter_ms = args.get("jitter_ms").and_then(Value::as_f64).unwrap_or(8.0);
            match crate::evolve_lab::run_midi_humanize(&root, midi_path, output_path, swing, jitter_ms) {
                Ok(stdout) => ok_text(stdout),
                Err(e) => err_text(e),
            }
        }
        "audio_preview" => {
            let audio_path = args.get("audio_path").or_else(|| args.get("midi_path")).and_then(Value::as_str);
            let stop = args.get("stop").and_then(Value::as_bool).unwrap_or(false);
            match crate::evolve_lab::run_audio_preview(&root, audio_path, stop) {
                Ok(msg) => ok_text(msg),
                Err(e) => err_text(e),
            }
        }
        "log" => {
            let hypothesis = args.get("hypothesis").and_then(Value::as_str).unwrap_or("").trim();
            let Some(score) = args.get("score").and_then(Value::as_f64) else {
                return err_text("Missing numeric `score` for `cockpit_evolve(action:'log')`.".into());
            };
            let entry = crate::evolve_lab::LabEntry {
                id: format!("exp-{}", chrono::Utc::now().timestamp_millis()),
                timestamp: chrono::Utc::now().timestamp(),
                domain: domain.unwrap_or("math").to_string(),
                hypothesis: hypothesis.to_string(),
                score,
                parent_id: args.get("parent_id").and_then(Value::as_str).map(str::to_string),
                artifact_path: args.get("artifact_path").and_then(Value::as_str).map(str::to_string),
                notes: args.get("notes").and_then(Value::as_str).unwrap_or("").to_string(),
                niche: args.get("niche").and_then(Value::as_str).map(str::to_string),
                island: args.get("island").and_then(Value::as_str).map(str::to_string),
            };
            match crate::evolve_lab::append_lab_entry(&root, &entry) {
                Ok(p) => ok_text(format!("Logged `{}` (score={}) -> `{}`", entry.id, entry.score, p.display())),
                Err(e) => err_text(e),
            }
        }
        "math_solve" | "music_render" => {
            let Some(code) = args.get("code").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text(format!("Missing Python `code` for `cockpit_evolve(action:'{action}')`."));
            };
            let res = if action == "math_solve" {
                let opts = crate::evolve_lab::MathSolverOpts {
                    use_pysr: args.get("use_pysr").and_then(Value::as_bool).unwrap_or(false),
                    use_ortools: args.get("use_ortools").and_then(Value::as_bool).unwrap_or(false),
                    use_flint: args.get("use_flint").and_then(Value::as_bool).unwrap_or(false),
                    use_cvxpy: args.get("use_cvxpy").and_then(Value::as_bool).unwrap_or(false),
                    extra_packages,
                    timeout_secs,
                };
                crate::evolve_lab::run_math_solver_with_opts(&root, code, &opts)
            } else {
                crate::evolve_lab::run_music_lab_with_timeout(&root, code, &extra_packages, timeout_secs.unwrap_or(120))
            };
            match res {
                Ok(stdout) => {
                    auto_log_score(&stdout, if action == "math_solve" { "math" } else { "music" });
                    ok_text(stdout)
                }
                Err(e) => err_text(e),
            }
        }
        "sat_solve" => {
            let Some(code) = args.get("code").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing DIMACS CNF or Python PySAT `code` for `cockpit_evolve(action:'sat_solve')`.".into());
            };
            match crate::evolve_lab::run_sat_solver_with_timeout(&root, code, timeout_secs.unwrap_or(120)) {
                Ok(stdout) => {
                    auto_log_score(&stdout, "math");
                    ok_text(stdout)
                }
                Err(e) => err_text(e),
            }
        }
        "music_analyze" => {
            let Some(audio_path) = args.get("audio_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `audio_path` for `cockpit_evolve(action:'music_analyze')`.".into());
            };
            match crate::evolve_lab::run_music_analyze(&root, audio_path) {
                Ok(stdout) => {
                    auto_log_score(&stdout, "music");
                    ok_text(stdout)
                }
                Err(e) => err_text(e),
            }
        }
        "audio_to_midi" => {
            let Some(audio_path) = args.get("audio_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `audio_path` for `cockpit_evolve(action:'audio_to_midi')`.".into());
            };
            let output_path = args.get("output_path").and_then(Value::as_str);
            let polyphonic = args.get("polyphonic").and_then(Value::as_bool).unwrap_or(true);
            match crate::evolve_lab::run_audio_to_midi(&root, audio_path, output_path, polyphonic) {
                Ok(stdout) => ok_text(stdout),
                Err(e) => err_text(e),
            }
        }
        "visual_feedback" => {
            let audio_path = args.get("audio_path").and_then(Value::as_str);
            let midi_path = args.get("midi_path").and_then(Value::as_str);
            let code = args.get("code").and_then(Value::as_str);
            let output_path = args.get("output_path").and_then(Value::as_str);
            match crate::evolve_lab::run_visual_feedback(&root, audio_path, midi_path, code, output_path) {
                Ok(stdout) => ok_text(stdout),
                Err(e) => err_text(e),
            }
        }
        "faust_dsp" => {
            let Some(dsp_code) = args
                .get("dsp_code")
                .or_else(|| args.get("code"))
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            else {
                return err_text("Missing `dsp_code` for `cockpit_evolve(action:'faust_dsp')`.".into());
            };
            let output_path = args.get("output_path").and_then(Value::as_str);
            let freq_hz = args.get("freq_hz").and_then(Value::as_f64).unwrap_or(220.0);
            let duration_secs = args.get("duration_secs").and_then(Value::as_f64).unwrap_or(2.0);
            match crate::evolve_lab::run_faust_dsp(&root, dsp_code, output_path, freq_hz, duration_secs) {
                Ok(stdout) => ok_text(stdout),
                Err(e) => err_text(e),
            }
        }
        "music_score" => {
            let Some(midi_path) = args.get("midi_path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
                return err_text("Missing `midi_path` for `cockpit_evolve(action:'music_score')`.".into());
            };
            let output_path = args.get("output_path").and_then(Value::as_str);
            match crate::evolve_lab::run_music_score(&root, midi_path, output_path) {
                Ok(stdout) => ok_text(stdout),
                Err(e) => err_text(e),
            }
        }
        _ => {
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10).clamp(1, 50) as usize;
            let entries: Vec<_> = crate::evolve_lab::read_lab_entries(&root, domain).into_iter().take(limit).collect();
            ok_text(serde_json::to_string_pretty(&entries).unwrap_or_else(|_| "[]".into()))
        }
    }
}

pub(super) fn handle_web_read(args: &Value) -> Value {
    let url = args
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let budget = args.get("token_budget").and_then(Value::as_u64).unwrap_or(3500) as usize;
    let max_chars = args.get("max_chars").and_then(Value::as_u64).unwrap_or(14_000) as usize;

    let effective_url = url.or_else(|| {
        query.filter(|q| {
            let low = q.to_ascii_lowercase();
            low.starts_with("http://") || low.starts_with("https://")
        })
    });

    if let Some(target_url) = effective_url {
        return match crate::web_read::read_url_markdown(target_url, budget, max_chars) {
            Ok(res) => {
                let safe = crate::hooks::sanitize_and_fence_untrusted(&res.url, &res.content);
                if !safe.findings.is_empty() {
                    mark_session_tainted();
                }
                ok_text(format!(
                    "# {} (source={}, chars={}, truncated={}, injection_flags={})\n\n{}",
                    res.url,
                    res.source,
                    res.char_count,
                    res.truncated,
                    safe.findings.len(),
                    safe.fenced
                ))
            }
            Err(e) => err_text(e),
        };
    }

    if let Some(search_query) = query {
        #[cfg(test)]
        if args.get("_offline_test").and_then(Value::as_bool) == Some(true) {
            return err_text(format!(
                "Web search fallback unavailable offline for query `{search_query}`. Pass `url: \"https://...\"` directly to `cockpit_web_read`, or use `cockpit_research` to store sources."
            ));
        }
        return match crate::web_read::search_web_markdown(search_query, budget, max_chars) {
            Ok(res) => {
                let safe = crate::hooks::sanitize_and_fence_untrusted(&res.url, &res.content);
                if !safe.findings.is_empty() {
                    mark_session_tainted();
                }
                ok_text(format!(
                    "# Search: {} (source={}, chars={}, truncated={}, injection_flags={})\n\n{}",
                    search_query,
                    res.source,
                    res.char_count,
                    res.truncated,
                    safe.findings.len(),
                    safe.fenced
                ))
            }
            Err(e) => err_text(format!(
                "Web search for `{search_query}` failed ({e}). Pass `url: \"https://...\"` to `cockpit_web_read` to read a specific page, or use `cockpit_research`."
            )),
        };
    }

    err_text(
        "Missing `url` (or `query`) for `cockpit_web_read`. Pass `url: \"https://...\"` to read a page, or `query: \"...\"` for a web search (or use `cockpit_research`).".into(),
    )
}

pub(super) fn handle_doc(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("index");
    let Some(path_str) = args.get("path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) else {
        return err_text("Missing `path` for `cockpit_doc`.".into());
    };
    let path = resolve_fs_path(Some(path_str));
    match action {
        "read_range" => {
            let start = args.get("start_line").and_then(Value::as_u64).unwrap_or(1) as usize;
            let end = args.get("end_line").and_then(Value::as_u64).unwrap_or(120) as usize;
            match crate::doc_tools::read_document_range(&path, start, end) {
                Ok(out) => {
                    let safe = crate::hooks::sanitize_and_fence_untrusted(
                        &path.to_string_lossy(),
                        &out,
                    );
                    if !safe.findings.is_empty() {
                        mark_session_tainted();
                    }
                    ok_text(safe.fenced)
                }
                Err(e) => err_text(e),
            }
        }
        "export_xlsx" => {
            let sheet = args.get("sheet").and_then(Value::as_str).unwrap_or("Datos");
            let headers: Vec<String> = args
                .get("headers")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let rows: Vec<Vec<String>> = args
                .get("rows")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_array)
                        .map(|r| {
                            r.iter()
                                .map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
                                .collect()
                        })
                        .collect()
                })
                .unwrap_or_default();
            match crate::doc_tools::export_xlsx(&path, sheet, &headers, &rows) {
                Ok(out) => ok_text(out),
                Err(e) => err_text(e),
            }
        }
        _ => match crate::doc_tools::index_document(&path) {
            Ok(idx) => ok_text(serde_json::to_string_pretty(&idx).unwrap_or_default()),
            Err(e) => err_text(e),
        },
    }
}

