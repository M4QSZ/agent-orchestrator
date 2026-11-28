//! Estado compacto de cuotas (`cockpit_app_status`) y auto-recompilación segura multiplataforma.

use super::*;

pub(super) fn run_hidden_cargo(repo_root: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = std::process::Command::new("cargo");
    cmd.args(args)
        .current_dir(repo_root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("Failed to run cargo: {e}"))?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let tail: Vec<&str> = combined.lines().rev().take(35).collect();
    let snippet = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
    if out.status.success() {
        Ok(snippet)
    } else {
        Err(format!("cargo {} exited {:?}:\n{snippet}", args.join(" "), out.status.code()))
    }
}


pub(super) fn compact_status(
    kinds: &[orchestrator_core::AgentKind; 4],
    telemetry: &[Option<accounts::AccountTelemetry>; 4],
    ranking: &[router::SubagentRecommendation],
    include_live: bool,
) -> String {
    let engines: Vec<Value> = kinds
        .iter()
        .zip(telemetry.iter())
        .filter_map(|(kind, t)| {
            let t = t.as_ref()?;
            let quota: Vec<String> = t
                .windows
                .iter()
                .map(|w| {
                    let free = (100.0 - w.used_percent).clamp(0.0, 100.0);
                    match &w.reset_label {
                        Some(reset) if !reset.is_empty() => format!("{} {:.0}% libre (reinicia {})", w.label, free, reset),
                        _ => format!("{} {:.0}% libre", w.label, free),
                    }
                })
                .collect();
            Some(json!({
                "engine": kind.executable_name(),
                "ok": t.logged_in,
                "plan": t.plan_label,
                "quota": quota,
            }))
        })
        .collect();
    let recommended: Vec<String> = ranking
        .iter()
        .map(|r| format!("{}: {} / {} · {} · {}", r.role, r.engine, r.model,
            router::quota_label(r.engine_remaining_pct), r.cost_tier))
        .collect();
    serde_json::to_string(&json!({
        "engines": if include_live { Value::from(engines) } else { Value::from("omitido (include_live_usage:false)") },
        "recommended_subagents": recommended,
        "host_limits": crate::resource_guard::host_limits_cached(),
        "avoid": [
            "opencode-go/* (requiere suscripción OpenCode Go activa)",
            "groq/qwen/qwen3.8-27b (F · tope 7k ITPM rompe tools)",
            "gemini-3.8-flash / deepseek-v4.1-flash-free para código complejo o 3D (C/D · solo lectura/info)"
        ],
        "active_sessions": crate::coordination::active_sessions().len(),
        "more": "detail:true para mapa de arquitectura, uso por modelo y modelos descubiertos",
    }))
    .unwrap_or_default()
}

pub(super) fn handle_app_status(args: &Value) -> Value {
    let include_live = args
        .get("include_live_usage")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let repo_root = detect_cockpit_repo_root();
    let bin_name = if cfg!(windows) {
        "orchestrator-ui.exe"
    } else {
        "orchestrator-ui"
    };
    let exe_path = repo_root
        .as_ref()
        .map(|r| r.join("target").join("release").join(bin_name))
        .filter(|p| p.is_file());
    let data_dir = crate::skills::app_data_dir();

    let proxy = router::detect_live_proxy_url();
    let telemetry_arr: [Option<accounts::AccountTelemetry>; 4] = if include_live {
        collect_live_telemetry_array(proxy.as_deref())
    } else {
        [None, None, None, None]
    };

    let kinds = [
        orchestrator_core::AgentKind::ClaudeCode,
        orchestrator_core::AgentKind::CodexCli,
        orchestrator_core::AgentKind::Antigravity,
        orchestrator_core::AgentKind::OpenCode,
    ];
    let live_engines = if include_live {
        kinds
            .into_iter()
            .zip(telemetry_arr.iter())
            .filter_map(|(kind, tel_opt)| {
                let t = tel_opt.as_ref()?;
                Some(json!({
                    "engine": kind.executable_name(),
                    "display_name": kind.display_name(),
                    "logged_in": t.logged_in,
                    "account_label": t.account_label,
                    "email": t.email,
                    "plan": t.plan_label,
                    "providers": t.providers,
                    "quota_windows": t.windows.iter().map(|w| json!({
                        "label": w.label,
                        "used_percent": w.used_percent,
                        "free_percent": (100.0 - w.used_percent).clamp(0.0, 100.0),
                        "reset": w.reset_label,
                    })).collect::<Vec<_>>(),
                    "top_models_usage": t.models_usage.iter().take(6).map(|m| json!({
                        "model": m.model,
                        "input": m.input_tokens,
                        "output": m.output_tokens,
                        "cache": m.cache_tokens,
                        "turns": m.turns,
                        "cost_usd": m.cost_usd,
                    })).collect::<Vec<_>>(),
                    "note": t.note,
                }))
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let bench = router::load_benchmarks();
    let disc = models::load_discovered_models();
    let subagent_budget_ranking = router::recommend_subagent_matrix(&telemetry_arr, &bench, &disc);
    if !args.get("detail").and_then(|v| v.as_bool()).unwrap_or(false) {
        return ok_text(compact_status(&kinds, &telemetry_arr, &subagent_budget_ranking, include_live));
    }
    let newly_discovered_highlights: Vec<String> = disc
        .iter()
        .filter(|m| m.id.contains("carbon") || m.id.contains("iceman") || m.id.contains("longcat") || m.source == "agy-cli" || m.source == "codex-cache")
        .take(15)
        .map(|m| format!("{}: {}", m.kind.badge_tag(), m.id))
        .collect();

    let persisted: Value = accounts::load_usage_stats()
        .into_iter()
        .map(|(k, v)| {
            (
                k,
                json!({
                    "input": v.input,
                    "output": v.output,
                    "cache": v.cache,
                    "thinking": v.thinking,
                    "turns": v.turns,
                    "cost_usd": v.cost,
                }),
            )
        })
        .collect::<serde_json::Map<String, Value>>()
        .into();

    ok_text(
        serde_json::to_string(&json!({
            "app": "Cockpit (agent-orchestrator)",
            "active_sessions": crate::coordination::active_sessions(),
            "host_limits": crate::resource_guard::host_limits_cached(),
            "resources": crate::resource_guard::persisted_snapshot(),
            "repo_root": repo_root.as_ref().map(|p| p.display().to_string()),
            "release_exe": exe_path.as_ref().map(|p| p.display().to_string()),
            "self_guide_doc": repo_root.as_ref().map(|p| p.join("AGENTS.md").display().to_string()),
            "data_dir": data_dir.display().to_string(),
            "architecture_map": {
                "crates/core/src/agent.rs": "Unified NDJSON stream parser (Claude, Codex, AGY, OpenCode) -> ThinkingDelta, FileTouched (with diffs), MarkdownDelta, ToolActivity, Usage",
                "crates/runtime/src/agent_runner.rs": "Headless CLI process runner (CREATE_NO_WINDOW, .cmd shim resolver, OpenCode v2.3.0 flags, fatal quota/limit detection)",
                "crates/runtime/src/accounts.rs": "Live OAuth & disk quota telemetry (Claude 5h/7d OAuth API, Codex .codex JSONL, OpenCode stats --json, Copilot Free 200/2000, usage_stats.json)",
                "crates/runtime/src/bridges.rs": "MCP server config generator, prompt bridge hint, repo detection, 1-click bridges (Roblox, Blender, Unity, Lean 4, REAPER, FL Studio)",
                "crates/runtime/src/evolve_lab.rs": "Math & Music Discovery/Production Lab (`cockpit_evolve`: OEIS/arXiv/Mathlib novelty_radar, Z3/CaDiCaL/PySR math_solve & sat_solve, BasicPitch/pYIN audio_to_midi, FluidSynth/Pedalboard/Matchering music_render, Librosa music_analyze, LilyPond music_score, 2x2 visual_feedback PNG, Faust DSP)",
                "crates/runtime/src/mcp_server.rs": "Cockpit stdio MCP tools (cockpit_app_status, cockpit_self_rebuild, cockpit_delegate_agent, cockpit_evolve, fs_*, pc_*)",
                "crates/ui/src/catalog.rs": "Model catalog & plan/free classification",
                "crates/ui/src/app.rs": "GPUI desktop UI (chat, live thoughts/modified files, categorized Free vs Go model picker, Uso dashboard & user menu)"
            },
            "ai_routing_guide": {
                "free_fast_checks": ["opencode/deepseek-v4.1-flash-free", "opencode/big-pickle", "opencode/beam-free"],
                "free_complex_analysis": ["openrouter/nvidia/nemotron-3-ultra-550b-a55b:free", "openrouter/openrouter/free"],
                "copilot_free_0x": ["github-copilot/gpt-5-mini", "github-copilot/gpt-4.1", "github-copilot/gpt-5.4-nano"],
                "codex_cli": "Multi-file Rust edits, tests & refactoring (gpt-6-luna fast, gpt-6.1-sol/6.2-sol complex)",
                "claude_code": "Deep architecture, GPUI UI, subtle bugs (sonnet-5-5 / opus-5-5; monitor 7d quota)",
                "antigravity_google": "Large file reading, multimodal/UI checks (gemini-3.8-flash-medium / gemini-4-neon)",
                "avoid": ["opencode-go/* (only when Go plan is active)", "groq/qwen/qwen3.8-27b (7K ITPM overflow)"]
            },
            "self_edit_workflow": [
                "1. Inspect files with fs_tree / fs_search / fs_read_range under repo_root.",
                "2. Apply targeted edits via fs_patch.",
                "3. Verify without locking the open GUI: call cockpit_self_rebuild { apply_and_restart: false }.",
                "4. Once tests + check pass, call cockpit_self_rebuild { apply_and_restart: true } to compile release & hot-relaunch Cockpit."
            ],
            "live_engines": live_engines,
            "subagent_budget_ranking": subagent_budget_ranking,
            "discovered_live_models_count": disc.len(),
            "discovered_models_sample": newly_discovered_highlights,
            "empirical_benchmarks_count": bench.entries.values().filter(|e| e.is_empirical).count(),
            "persisted_cockpit_usage": persisted,
        }))
        .unwrap_or_default(),
    )
}

pub(super) fn handle_self_rebuild(args: &Value) -> Value {
    let apply_and_restart = args
        .get("apply_and_restart")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let Some(repo_root) = detect_cockpit_repo_root() else {
        return err_text("No se encontró el repositorio `agent-orchestrator` para auto-recompilar.".into());
    };

    let test_out = match run_hidden_cargo(
        &repo_root,
        &["test", "-p", "orchestrator-core", "-p", "orchestrator-runtime", "-j", "4"],
    ) {
        Ok(o) => {
            crate::cli_filter::record_compiler_outcome(&repo_root, &o, true);
            o
        }
        Err(e) => {
            crate::cli_filter::record_compiler_outcome(&repo_root, &e, false);
            return err_text(format!("Pruebas fallaron (no se reinicia la app):\n{e}"));
        }
    };

    let check_out = match run_hidden_cargo(
        &repo_root,
        &["check", "-p", "orchestrator-ui", "-j", "2"],
    ) {
        Ok(o) => {
            crate::cli_filter::record_compiler_outcome(&repo_root, &o, true);
            o
        }
        Err(e) => {
            crate::cli_filter::record_compiler_outcome(&repo_root, &e, false);
            return err_text(format!("Compilación UI falló (no se reinicia la app):\n{e}"));
        }
    };

    if !apply_and_restart {
        return ok_text(format!(
            "Verificación OK sin cerrar Cockpit:\n• Repo: {}\n• `cargo test`: OK\n{test_out}\n• `cargo check -p orchestrator-ui`: OK\n{check_out}",
            repo_root.display()
        ));
    }

    #[cfg(windows)]
    {
        let script = repo_root.join("scripts").join("apply-self-update.ps1");
        if !script.is_file() {
            return err_text(format!("Falta script updater en `{}`", script.display()));
        }

        let mut ps = std::process::Command::new("powershell");
        ps.args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &script.to_string_lossy(),
            "-RepoRoot",
            &repo_root.to_string_lossy(),
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP so the updater survives MCP exit.
        ps.creation_flags(0x0800_0000 | 0x0000_0200);
        match ps.spawn() {
            Ok(_) => ok_text(format!(
                "Tests y `cargo check` pasaron. Actualización release + reinicio de Cockpit lanzado en segundo plano.\nLog: %LOCALAPPDATA%\\agent-orchestrator\\self-update.log\nRepo: {}",
                repo_root.display()
            )),
            Err(e) => err_text(format!("Tests/check OK, pero falló lanzar apply-self-update.ps1: {e}")),
        }
    }
    #[cfg(not(windows))]
    {
        match run_hidden_cargo(&repo_root, &["build", "--release", "-p", "orchestrator-ui"]) {
            Ok(out) => ok_text(format!(
                "Tests, `cargo check` y compilación release completados en Unix/macOS.\nRepo: {}\n{out}",
                repo_root.display()
            )),
            Err(e) => err_text(format!("Tests/check OK, pero falló `cargo build --release`: {e}")),
        }
    }
}

