//! Benchmark determinista reproducible y gratuito para el informe técnico de Cockpit.
//!
//! Ejecutar desde la raíz del repositorio:
//!   `cargo run -p orchestrator-runtime --example paper_benchmark`
//!
//! Escribe las métricas exactas en:
//!   - `docs/paper/results/deterministic_ablation.json`
//!   - `docs/paper/results/deterministic_ablation.csv`

mod ablation;
mod scenarios;
mod types;

use std::fs;

use types::{avg, repo_root, round2, BenchmarkReport, SummaryStats};

fn main() {
    let root = repo_root();
    let ab = ablation::run_ablation_suite(&root);
    let loop_guard_rows = scenarios::run_loop_guard_scenarios();
    let (routing_rows, routing_hits) = scenarios::run_routing_scenarios();

    let tp = loop_guard_rows.iter().filter(|r| r.expected_trigger && r.triggered).count();
    let fp = loop_guard_rows.iter().filter(|r| !r.expected_trigger && r.triggered).count();
    let routing_acc = (routing_hits as f64 / routing_rows.len() as f64) * 100.0;

    let report = BenchmarkReport {
        generated_at_utc: chrono::Utc::now().to_rfc3339(),
        repo_root: "agent-orchestrator".into(),
        token_estimator: "ceil(chars / 4) offline deterministic BPE proxy".into(),
        ablation_rows: ab.rows,
        loop_guard_rows,
        routing_rows,
        summary: SummaryStats {
            skeleton_avg_reduction_pct: round2(avg(&ab.skel_pcts)),
            cli_filter_avg_reduction_pct: round2(avg(&ab.cli_pcts)),
            compaction_capsule_reduction_pct: round2(ab.cap_pct),
            compaction_handoff_reduction_pct: round2(ab.ho_pct),
            observation_masking_reduction_pct: round2(ab.mask_pct),
            loop_guard_true_positives: tp,
            loop_guard_false_positives: fp,
            routing_accuracy_pct: round2(routing_acc),
        },
    };

    let out_dir = root.join("docs").join("paper").join("results");
    fs::create_dir_all(&out_dir).expect("create docs/paper/results");
    let json_path = out_dir.join("deterministic_ablation.json");
    let csv_path = out_dir.join("deterministic_ablation.csv");

    fs::write(&json_path, serde_json::to_string_pretty(&report).unwrap()).expect("write json");

    let mut csv = String::from(
        "category,case_name,baseline_bytes,optimized_bytes,baseline_est_tokens,optimized_est_tokens,reduction_pct,latency_us,notes\n",
    );
    for r in &report.ablation_rows {
        csv.push_str(&format!(
            "{},{},{},{},{},{},{:.2},{},\"{}\"\n",
            r.category,
            r.case_name,
            r.baseline_bytes,
            r.optimized_bytes,
            r.baseline_est_tokens,
            r.optimized_est_tokens,
            r.reduction_pct,
            r.latency_us,
            r.notes.replace('"', "'")
        ));
    }
    fs::write(&csv_path, csv).expect("write csv");

    println!("Wrote {}", json_path.display());
    println!("Wrote {}", csv_path.display());
    println!("{}", serde_json::to_string_pretty(&report.summary).unwrap());
}
