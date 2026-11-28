//! Escenarios deterministas de `LoopGuard` y precisión del clasificador `router`.

use std::time::Instant;

use orchestrator_runtime::{loop_guard, router};

use crate::types::{GuardScenarioRow, RoutingRow};

fn verdict_name(v: &loop_guard::GuardVerdict) -> &'static str {
    match v {
        loop_guard::GuardVerdict::Ok => "Ok",
        loop_guard::GuardVerdict::Degraded(_) => "Degraded",
        loop_guard::GuardVerdict::Tripped(_) => "Tripped",
    }
}

/// Evalúa verdaderos positivos y ausencia de falsos positivos en `LoopGuard`.
pub(crate) fn run_loop_guard_scenarios() -> Vec<GuardScenarioRow> {
    let mut rows = Vec::new();

    // Escenario A: lectura idéntica repetida (debe dispararse).
    {
        let mut g = loop_guard::LoopGuard::new();
        let mut trig = None;
        let mut vname = "Ok";
        for step in 1..=10 {
            let v = g.record_call("fs_read_range", r#"{"path":"app.rs","start_line":1}"#, None);
            if !matches!(v, loop_guard::GuardVerdict::Ok) {
                trig = Some(step);
                vname = verdict_name(&v);
                break;
            }
        }
        rows.push(GuardScenarioRow {
            scenario: "repeated_identical_read".into(),
            expected_trigger: true,
            triggered: trig.is_some(),
            verdict_kind: vname.into(),
            trigger_step: trig,
            total_steps: 10,
        });
    }

    // Escenario B: parche fallido repetido con el mismo error (debe dispararse).
    {
        let mut g = loop_guard::LoopGuard::new();
        let mut trig = None;
        let mut vname = "Ok";
        for step in 1..=10 {
            let v = g.record_call(
                "fs_patch",
                &format!(r#"{{"path":"app.rs","attempt":{step}}}"#),
                Some("target not found verbatim"),
            );
            if !matches!(v, loop_guard::GuardVerdict::Ok) {
                trig = Some(step);
                vname = verdict_name(&v);
                break;
            }
        }
        rows.push(GuardScenarioRow {
            scenario: "repeated_same_error_patch".into(),
            expected_trigger: true,
            triggered: trig.is_some(),
            verdict_kind: vname.into(),
            trigger_step: trig,
            total_steps: 10,
        });
    }

    // Escenario C: oscilación ping-pong A-B-A-B (debe dispararse).
    {
        let mut g = loop_guard::LoopGuard::new();
        let mut trig = None;
        let mut vname = "Ok";
        for step in 1..=12 {
            let (tool, sig) = if step % 2 == 1 {
                ("fs_search", r#"{"query":"render_header"}"#)
            } else {
                ("fs_read_range", r#"{"path":"router.rs","start_line":10}"#)
            };
            let v = g.record_call(tool, sig, None);
            if !matches!(v, loop_guard::GuardVerdict::Ok) {
                trig = Some(step);
                vname = verdict_name(&v);
                break;
            }
        }
        rows.push(GuardScenarioRow {
            scenario: "ping_pong_oscillation".into(),
            expected_trigger: true,
            triggered: trig.is_some(),
            verdict_kind: vname.into(),
            trigger_step: trig,
            total_steps: 12,
        });
    }

    // Escenario D: flujo normal variado (NO debe dispararse).
    {
        let mut g = loop_guard::LoopGuard::new();
        let mut trig = None;
        let mut vname = "Ok";
        let normal_calls = [
            ("fs_tree", "crates/"),
            ("fs_search", "render_header"),
            ("fs_read_range", r#"{"path":"app.rs","start_line":5410}"#),
            ("fs_patch", "app.rs:hunk1"),
            ("fs_read_range", r#"{"path":"worktree.rs","start_line":230}"#),
            ("fs_patch", "worktree.rs:hunk1"),
            ("cockpit_self_rebuild", "verify_only"),
        ];
        for (idx, (t, s)) in normal_calls.iter().enumerate() {
            let v = g.record_call(t, s, None);
            if !matches!(v, loop_guard::GuardVerdict::Ok) {
                trig = Some(idx + 1);
                vname = verdict_name(&v);
                break;
            }
        }
        rows.push(GuardScenarioRow {
            scenario: "normal_diverse_workflow".into(),
            expected_trigger: false,
            triggered: trig.is_some(),
            verdict_kind: vname.into(),
            trigger_step: trig,
            total_steps: normal_calls.len(),
        });
    }

    rows
}

/// Evalúa precisión y latencia de clasificación determinista de prompts en `router`.
pub(crate) fn run_routing_scenarios() -> (Vec<RoutingRow>, usize) {
    let routing_cases = [
        ("hola, que hora es?", false, router::TaskClass::Simple),
        ("resume este archivo en 3 lineas", false, router::TaskClass::Simple),
        ("fix the off-by-one bug in crates/ui/src/app.rs and run cargo test", false, router::TaskClass::CodingMedium),
        ("implement a side-by-side diff viewer with inline comments", false, router::TaskClass::CodingMedium),
        ("rediseña la arquitectura multi-crate con concurrencia y refactor completo del sistema de estado", false, router::TaskClass::DeepArchitecture),
        ("mira esta captura de pantalla y arregla la alineacion del boton", true, router::TaskClass::VisionOrMegaContext),
        ("architect a distributed multi-agent consensus and security audit across all crates", false, router::TaskClass::DeepArchitecture),
        ("explain what AgentKind enum does", false, router::TaskClass::Simple),
    ];
    let mut rows = Vec::new();
    let mut hits = 0usize;
    for (prompt, has_img, expected) in routing_cases {
        let t0 = Instant::now();
        let pred = router::classify_prompt(prompt, has_img);
        let dt = t0.elapsed().as_micros();
        let ok = pred == expected;
        if ok {
            hits += 1;
        }
        rows.push(RoutingRow {
            prompt: prompt.into(),
            has_images: has_img,
            expected_class: format!("{expected:?}"),
            predicted_class: format!("{pred:?}"),
            correct: ok,
            latency_us: dt,
        });
    }

    let _budgets = router::compute_engine_budgets(&[None, None, None, None], [None, None, None, None]);
    (rows, hits)
}
