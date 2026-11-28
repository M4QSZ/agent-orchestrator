//! Mediciones de ablación de compresión: `code_intel`, `cli_filter` y `compact_context`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use orchestrator_runtime::{cli_filter, code_intel, compact_context};

use crate::types::{est_tokens, reduction_pct, round2, AblationRow};

/// Resultados agregados de las pruebas de compresión de contexto y CLI.
pub(crate) struct AblationOutput {
    pub rows: Vec<AblationRow>,
    pub skel_pcts: Vec<f64>,
    pub cli_pcts: Vec<f64>,
    pub cap_pct: f64,
    pub ho_pct: f64,
    pub mask_pct: f64,
}

/// Resuelve un archivo objetivo admitiendo tanto archivo plano como módulo en carpeta (`mod.rs`).
fn resolve_target_file(root: &Path, rel: &str) -> PathBuf {
    let direct = root.join(rel);
    if direct.is_file() {
        return direct;
    }
    if let Some(stem) = rel.strip_suffix(".rs") {
        let mod_path = root.join(stem).join("mod.rs");
        if mod_path.is_file() {
            return mod_path;
        }
    }
    direct
}

/// Ejecuta los benchmarks de esqueletos AST, filtro CLI y compactación de historial.
pub(crate) fn run_ablation_suite(root: &Path) -> AblationOutput {
    let mut rows = Vec::new();
    let skel_pcts = bench_skeletons(root, &mut rows);
    let cli_pcts = bench_cli_filter(&mut rows);
    let (cap_pct, ho_pct, mask_pct) = bench_compaction(&mut rows);

    AblationOutput {
        rows,
        skel_pcts,
        cli_pcts,
        cap_pct,
        ho_pct,
        mask_pct,
    }
}

fn bench_skeletons(root: &Path, rows: &mut Vec<AblationRow>) -> Vec<f64> {
    let target_files = [
        "crates/ui/src/app.rs",
        "crates/runtime/src/mcp_server.rs",
        "crates/core/src/agent.rs",
        "crates/runtime/src/router.rs",
    ];
    let mut skel_pcts = Vec::new();
    for rel in target_files {
        let full = resolve_target_file(root, rel);
        let raw = fs::read_to_string(&full).expect("read target source file");
        let t0 = Instant::now();
        let skel = code_intel::extract_skeleton(&full, &raw, false, None);
        let dt = t0.elapsed().as_micros();
        let b_tok = est_tokens(&raw);
        let o_tok = est_tokens(&skel);
        let pct = reduction_pct(b_tok, o_tok);
        skel_pcts.push(pct);
        rows.push(AblationRow {
            category: "code_intel_skeleton".into(),
            case_name: rel.into(),
            baseline_bytes: raw.len(),
            optimized_bytes: skel.len(),
            baseline_est_tokens: b_tok,
            optimized_est_tokens: o_tok,
            reduction_pct: round2(pct),
            latency_us: dt,
            notes: format!(
                "{} raw lines -> {} skeleton lines",
                raw.lines().count(),
                skel.lines().count()
            ),
        });
    }
    skel_pcts
}

fn bench_cli_filter(rows: &mut Vec<AblationRow>) -> Vec<f64> {
    let mut synthetic_cargo_test = String::new();
    synthetic_cargo_test.push_str("   Compiling orchestrator-core v0.1.0\n");
    synthetic_cargo_test.push_str("   Compiling orchestrator-runtime v0.1.0\n");
    synthetic_cargo_test.push_str("    Finished `test` profile [unoptimized] target(s) in 4.21s\n");
    synthetic_cargo_test.push_str("     Running unittests src\\lib.rs (target\\debug\\deps\\orchestrator_runtime.exe)\n\nrunning 123 tests\n");
    for i in 1..=123 {
        synthetic_cargo_test.push_str(&format!(
            "test module_{:02}::tests::case_{:03}_passes_with_expected_behavior ... ok\n",
            i % 12,
            i
        ));
    }
    synthetic_cargo_test.push_str("\ntest result: ok. 123 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 8.12s\n");

    let mut verbose_stacktrace = String::new();
    verbose_stacktrace.push_str("thread 'main' panicked at crates/ui/src/app.rs:1420:9:\nindex out of bounds: the len is 3 but the index is 5\nstack backtrace:\n");
    for i in 0..45 {
        if i == 2 {
            verbose_stacktrace.push_str("   2: orchestrator_ui::app::AgentCockpitApp::render_header\n             at /workspace/crates/ui/src/app.rs:1420:9\n");
        } else {
            verbose_stacktrace.push_str(&format!(
                "  {i:2}: gpui::elements::div::Div::paint::<gpui::window::Window>\n             at /cargo/registry/src/gpui-ce-0.3.0/src/elements/div.rs:{}:17\n",
                100 + i * 7
            ));
        }
    }

    let mut repeated_logs = String::new();
    for i in 0..80 {
        repeated_logs.push_str(&format!(
            "2026-11-19T18:00:{:02}Z INFO orchestrator_runtime::remote_server heartbeat request_id=req_{:04} latency_ms={}\n",
            i % 60,
            1000 + i,
            12 + (i % 5)
        ));
    }
    repeated_logs.push_str("2026-11-19T18:01:20Z ERROR orchestrator_runtime::accounts quota check returned HTTP 429\n");

    let cli_cases = [
        ("cargo_test_123_pass", Some("cargo test"), synthetic_cargo_test.as_str()),
        ("rust_45_frame_stacktrace", Some("cargo run"), verbose_stacktrace.as_str()),
        ("repetitive_80_log_lines", Some("tail logs"), repeated_logs.as_str()),
    ];
    let mut cli_pcts = Vec::new();
    for (name, cmd, raw) in cli_cases {
        let t0 = Instant::now();
        let filtered = cli_filter::filter_cli_output(cmd, raw, None);
        let dt = t0.elapsed().as_micros();
        let b_tok = est_tokens(raw);
        let o_tok = est_tokens(&filtered.text);
        let pct = reduction_pct(b_tok, o_tok);
        cli_pcts.push(pct);
        rows.push(AblationRow {
            category: "cli_filter".into(),
            case_name: name.into(),
            baseline_bytes: filtered.raw_bytes,
            optimized_bytes: filtered.filtered_bytes,
            baseline_est_tokens: b_tok,
            optimized_est_tokens: o_tok,
            reduction_pct: round2(pct),
            latency_us: dt,
            notes: format!("{} -> {} bytes", filtered.raw_bytes, filtered.filtered_bytes),
        });
    }
    cli_pcts
}

fn bench_compaction(rows: &mut Vec<AblationRow>) -> (f64, f64, f64) {
    let mut raw_turns_owned: Vec<(bool, String, String, Option<String>)> = Vec::new();
    for i in 1..=9 {
        raw_turns_owned.push((
            true,
            format!(
                "Turn #{i}: Update crates/ui/src/app.rs and crates/runtime/src/router.rs to refine UI component #{i}, verify with cargo check, and preserve existing layout constraints."
            ),
            String::new(),
            None,
        ));
        raw_turns_owned.push((
            false,
            format!(
                "Completed update #{i}. Read 420 lines of crates/ui/src/app.rs, inspected crates/runtime/src/router.rs, applied surgical patch with fs_patch, verified cargo test -p orchestrator-runtime (123 passed, 0 failed) and cargo check -p orchestrator-ui (0 errors). Detailed notes: preserved dark graphite theme tokens, avoided Windows console flash using 0x0800_0000, verified layout responsiveness across narrow and wide viewports, and checked serialization compatibility with workspace_state.json.\n{}",
                "Verification trace line: checked layout constraints and confirmed no regressions in panel state.\n".repeat(8)
            ),
            if i == 4 { "error[E0308]: mismatched types in arm 2".into() } else { String::new() },
            Some("crates/ui/src/app.rs".into()),
        ));
    }
    let raw_transcript: String = raw_turns_owned
        .iter()
        .map(|(u, txt, err, _)| format!("{}: {txt} {err}\n", if *u { "USER" } else { "ASSISTANT" }))
        .collect();
    let history_turns: Vec<compact_context::HistoryTurn<'_>> = raw_turns_owned
        .iter()
        .map(|(user, text, err, edited)| compact_context::HistoryTurn {
            user: *user,
            text: text.as_str(),
            error: if err.is_empty() { None } else { Some(err.as_str()) },
            edited_file: edited.as_deref(),
        })
        .collect();

    let t0 = Instant::now();
    let capsule = compact_context::build(&history_turns, 0, "Add periodic 90s quota timer and side-by-side diff toggle.");
    let dt_cap = t0.elapsed().as_micros();
    let cap_pct = reduction_pct(est_tokens(&raw_transcript), est_tokens(&capsule.text));
    rows.push(AblationRow {
        category: "context_compaction".into(),
        case_name: "18_turn_session_to_capsule".into(),
        baseline_bytes: raw_transcript.len(),
        optimized_bytes: capsule.text.len(),
        baseline_est_tokens: est_tokens(&raw_transcript),
        optimized_est_tokens: est_tokens(&capsule.text),
        reduction_pct: round2(cap_pct),
        latency_us: dt_cap,
        notes: format!("turns={}", history_turns.len()),
    });

    let t0 = Instant::now();
    let handoff = compact_context::build_handoff_5_lines(
        "Refine UI components, add 90s quota timer and side-by-side diff toggle",
        "Completed 9 UI and runtime refinements; 123 tests green",
        &["crates/ui/src/app.rs", "crates/runtime/src/router.rs", "crates/runtime/src/worktree.rs"],
        Some("error[E0308]: mismatched types in arm 2 (resolved)"),
        "Add periodic 90s quota timer and side-by-side diff toggle.",
    );
    let dt_ho = t0.elapsed().as_micros();
    let ho_pct = reduction_pct(est_tokens(&raw_transcript), est_tokens(&handoff));
    rows.push(AblationRow {
        category: "context_compaction".into(),
        case_name: "18_turn_session_to_5line_handoff".into(),
        baseline_bytes: raw_transcript.len(),
        optimized_bytes: handoff.len(),
        baseline_est_tokens: est_tokens(&raw_transcript),
        optimized_est_tokens: est_tokens(&handoff),
        reduction_pct: round2(ho_pct),
        latency_us: dt_ho,
        notes: format!("handoff_lines={}", handoff.lines().count()),
    });

    let obs_payloads: Vec<(String, String, String)> = (0..12)
        .map(|i| {
            let target = if i >= 10 { "crates/ui/src/app.rs" } else { "crates/runtime/src/old_file.rs" };
            let body = format!("// Tool output #{i}\n{}", "fn helper() { /* body lines */ }\n".repeat(40));
            ("fs_read_range".to_string(), target.to_string(), body)
        })
        .collect();
    let obs_refs: Vec<compact_context::ToolObservation<'_>> = obs_payloads
        .iter()
        .enumerate()
        .map(|(i, (tool, target, output))| compact_context::ToolObservation {
            tool: tool.as_str(),
            target: target.as_str(),
            output: output.as_str(),
            is_error: false,
            is_diff: false,
            age: 11 - i,
        })
        .collect();
    let raw_obs_all: String = obs_payloads.iter().map(|(_, _, b)| b.as_str()).collect::<Vec<_>>().join("\n");
    let t0 = Instant::now();
    let masked = compact_context::mask_observations(&obs_refs, &["crates/ui/src/app.rs"]);
    let dt_mask = t0.elapsed().as_micros();
    let masked_joined = masked.join("\n");
    let mask_pct = reduction_pct(est_tokens(&raw_obs_all), est_tokens(&masked_joined));
    rows.push(AblationRow {
        category: "observation_masking".into(),
        case_name: "12_tool_observations_masked".into(),
        baseline_bytes: raw_obs_all.len(),
        optimized_bytes: masked_joined.len(),
        baseline_est_tokens: est_tokens(&raw_obs_all),
        optimized_est_tokens: est_tokens(&masked_joined),
        reduction_pct: round2(mask_pct),
        latency_us: dt_mask,
        notes: "Retains active edited file & recent outputs; masks stale reads".into(),
    });

    (cap_pct, ho_pct, mask_pct)
}
