//! Pruebas unitarias de `cli_filter` (filtros Cargo/Git, Drain-lite, inmunidad, shims y hooks).

use std::path::{Path, PathBuf};

use super::immunity::ImmunityEntry;
use super::shims::{
    SHIMMED_CLI_TOOLS, format_cli_shim_script, locate_windows_cli_shim_exe, sync_windows_cli_shims,
};
use super::*;

#[test]
fn filters_cargo_test_noise_and_keeps_failure_intact() {
    let mut raw = String::from(
        "   Compiling orchestrator-core v0.1.0\n   Compiling orchestrator-runtime v0.1.0\n",
    );
    for i in 0..100 {
        raw.push_str(&format!("test module::tests::case_{i} ... ok\n"));
    }
    raw.push_str("test module::tests::failing_case ... FAILED\n\nfailures:\n\n---- module::tests::failing_case stdout ----\nthread 'main' panicked at crates/runtime/src/foo.rs:42:5:\nassertion `left == right` failed\n\ntest result: FAILED. 100 passed; 1 failed; 0 ignored\n");

    let res = filter_cli_output(Some("cargo test"), &raw, None);
    assert!(
        res.filtered_bytes * 100 <= res.raw_bytes * 40,
        "expected >=60% reduction, got {} -> {}",
        res.raw_bytes,
        res.filtered_bytes
    );
    assert!(res.text.contains("failing_case ... FAILED"));
    assert!(res.text.contains("panicked at crates/runtime/src/foo.rs:42:5"));
    assert!(res.text.contains("test result: FAILED. 100 passed; 1 failed"));
}

#[test]
fn compacts_git_status_by_group() {
    let raw = " M crates/runtime/src/app.rs\n M crates/runtime/src/lib.rs\n?? notes.txt\n";
    let res = filter_cli_output(Some("git status -s"), raw, None);
    assert_eq!(
        res.text,
        "M: crates/runtime/src/app.rs, crates/runtime/src/lib.rs | ??: notes.txt"
    );
}

#[test]
fn folds_external_stacktrace_frames_and_keeps_workspace_frames() {
    let raw = "\
thread 'main' panicked at crates/runtime/src/router.rs:10:5:
boom
   0: std::panicking::begin_panic
   1: core::ops::function::FnOnce::call_once
   2: tokio::runtime::task::raw::poll
   3: orchestrator_runtime::router::tests::demo at crates/runtime/src/router.rs:10
";
    let folded = fold_stacktraces(raw);
    assert!(folded.contains("panicked at crates/runtime/src/router.rs:10:5"));
    assert!(folded.contains("orchestrator_runtime::router::tests::demo"));
    assert!(folded.contains("[... 3 frames internos omitidos]"));
}

#[test]
fn project_immunity_learns_resolved_api_errors_and_serves_file_notes() {
    let dir = std::env::temp_dir().join(format!("cockpit_immunity_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let err_out = "\
error[E0599]: no method named `foo_bar` found for struct `Div`
  --> crates/ui/src/app.rs:120:14
";
    assert_eq!(record_compiler_outcome(&dir, err_out, false), 0);
    assert_eq!(record_compiler_outcome(&dir, "Finished dev profile", true), 1);

    let notes = immunity_notes_for_file(&dir, &dir.join("crates/ui/src/app.rs"));
    assert_eq!(notes.len(), 1);
    assert!(notes[0].contains("E0599"));
    assert!(notes[0].contains("foo_bar"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn drain_lite_folds_noisy_server_logs_and_preserves_errors() {
    let mut raw = String::new();
    for i in 0..120 {
        raw.push_str(&format!(
            "2026-11-19T13:50:{:02}Z INFO req_id=a1b2c3{:02x} GET /v1/state status=200 latency={}ms\n",
            i % 60,
            i,
            10 + (i % 7)
        ));
        if i == 60 {
            raw.push_str("ERROR database timeout on shard 3\n");
        }
    }
    let folded = fold_log_templates(&raw);
    assert!(
        folded.len() * 100 <= raw.len() * 15,
        "expected >=85% reduction, got {} -> {}",
        raw.len(),
        folded.len()
    );
    assert!(folded.contains("(x120, first="));
    assert!(folded.contains("ERROR database timeout on shard 3"));
}

#[test]
fn drain_lite_keeps_small_log_groups_verbatim() {
    let raw = "\
2026-11-19T13:50:01Z INFO boot step=1
2026-11-19T13:50:02Z INFO boot step=2
2026-11-19T13:50:03Z INFO ready port=47823
";
    assert_eq!(fold_log_templates(raw), raw);
}

#[test]
fn merit_dual_memory_records_dead_ends_and_formats_handoff_notes() {
    let dir = std::env::temp_dir().join(format!("cockpit_merit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    record_dead_end(
        &dir,
        "Do not use overflow_y_scrollbar without ScrollableElement import",
    );
    record_dead_end(
        &dir,
        "Do not use overflow_y_scrollbar without ScrollableElement import",
    );
    let ends = recent_dead_ends(&dir, 5);
    assert_eq!(ends.len(), 1);
    let notes = merit_handoff_notes(&dir, &[]);
    assert!(notes.contains("[MERIT verified memory]"));
    assert!(notes.contains("- Avoid: Do not use overflow_y_scrollbar"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deterministic_spill_ticket_and_rustc_help_capture() {
    let big: String = (0..120)
        .map(|i| {
            format!(
                "step_{i} alpha_beta_gamma_{} payload_token_check\n",
                i * 17 + 3
            )
        })
        .collect();
    let a = filter_cli_output(None, &big, Some(300));
    let b = filter_cli_output(None, &big, Some(300));
    assert_eq!(
        a.text, b.text,
        "identical raw output must emit identical @spill ticket for KV-cache"
    );
    assert!(a.text.contains("@spill:s"), "got: {}", a.text);

    let err_out = "\
error[E0599]: no method named `push_item` found for struct `Vec`
  --> crates/runtime/src/router.rs:88:12
   |
88 |     items.push_item(x);
   |           ^^^^^^^^^
   |
help: a method with a similar name exists: `push`
";
    let errs = extract_compiler_errors(Path::new("."), err_out);
    assert_eq!(errs.len(), 1);
    assert!(errs[0].1.contains("Evitar E0599"));
    assert!(
        errs[0]
            .1
            .contains("help: a method with a similar name exists: `push`"),
        "got {}",
        errs[0].1
    );
}

#[test]
fn immunity_invalidates_expired_and_structurally_drifted_notes() {
    let dir = std::env::temp_dir().join(format!("cockpit_bitemp_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let target = dir.join("src/lib.rs");
    std::fs::write(&target, "fn a() {}\n".repeat(10)).unwrap();

    let now = chrono::Utc::now().timestamp();
    let fresh = ImmunityEntry::Rich {
        rule: "fresh rule".into(),
        recorded_lines: 10,
        recorded_at: now,
    };
    let expired = ImmunityEntry::Rich {
        rule: "expired rule".into(),
        recorded_lines: 10,
        recorded_at: now - 30 * 86_400,
    };
    let drifted = ImmunityEntry::Rich {
        rule: "drifted rule".into(),
        recorded_lines: 10,
        recorded_at: now,
    };
    assert!(fresh.is_valid_for(Some(12), now));
    assert!(!expired.is_valid_for(Some(10), now));
    assert!(!drifted.is_valid_for(Some(90), now));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_shim_filters_noisy_human_commands_and_skips_machine_json() {
    assert!(should_filter_cli_command("cargo", &["test".into()]));
    assert!(should_filter_cli_command("git", &["status".into()]));
    assert!(!should_filter_cli_command(
        "git",
        &["status".into(), "--porcelain".into()]
    ));
    assert!(!should_filter_cli_command(
        "cargo",
        &["check".into(), "--message-format=json".into()]
    ));
    assert!(!should_filter_cli_command("git", &["diff".into()]));
}

#[test]
fn compacts_verbose_human_git_status() {
    let raw = "\
On branch main
Your branch is up to date with 'origin/main'.

Changes not staged for commit:
  (use \"git add <file>...\" to update what will be committed)
  (use \"git restore <file>...\" to discard changes in working directory)
\tmodified:   crates/runtime/src/cli_filter.rs
\tmodified:   crates/runtime/src/telemetry.rs

Untracked files:
  (use \"git add <file>...\" to include in what will be committed)
\tnotes.txt
";
    let res = filter_cli_output(Some("git status"), raw, None);
    assert!(
        res.text
            .contains("M: crates/runtime/src/cli_filter.rs, crates/runtime/src/telemetry.rs")
    );
    assert!(res.text.contains("??: notes.txt"));
    assert!(!res.text.contains("use \"git add"));
    assert!(
        res.saved_bytes() >= 150,
        "expected meaningful savings, got {}",
        res.saved_bytes()
    );
}

#[test]
fn claude_pre_tool_hook_rewrites_safe_commands_and_preserves_input_fields() {
    let exe = r"C:\cockpit\orchestrator-ui.exe";
    let rewritten =
        rewrite_bash_command_for_filter("cargo test -p orchestrator-runtime --lib", exe).unwrap();
    assert_eq!(
        rewritten,
        "\"C:/cockpit/orchestrator-ui.exe\" --filter-exec cargo test -p orchestrator-runtime --lib"
    );

    assert!(rewrite_bash_command_for_filter("pytest -k \"foo bar\"", exe).is_some());
    assert!(rewrite_bash_command_for_filter("git status", exe).is_some());
    assert!(rewrite_bash_command_for_filter("git status --porcelain", exe).is_none());
    assert!(rewrite_bash_command_for_filter("cargo test | head -n 20", exe).is_none());
    assert_eq!(
        rewrite_bash_command_for_filter("cd sub && cargo test", exe).as_deref(),
        Some("cd sub && \"C:/cockpit/orchestrator-ui.exe\" --filter-exec cargo test")
    );
    assert_eq!(
        rewrite_bash_command_for_filter("cargo test 2>&1", exe).as_deref(),
        Some("\"C:/cockpit/orchestrator-ui.exe\" --filter-exec cargo test 2>&1")
    );
    assert!(rewrite_bash_command_for_filter("echo hi && cargo test", exe).is_none());
    assert!(rewrite_bash_command_for_filter("cargo test > out.log", exe).is_none());
    assert!(rewrite_bash_command_for_filter("cargo test $(echo foo)", exe).is_none());
    assert!(rewrite_bash_command_for_filter("RUST_LOG=debug cargo test", exe).is_none());
    assert!(rewrite_bash_command_for_filter(&rewritten, exe).is_none());

    let hook_in = serde_json::json!({
        "tool_name": "Bash",
        "tool_input": {
            "command": "cargo check -p orchestrator-ui",
            "description": "Verify UI compiles",
            "timeout": 60000
        }
    });
    let resp = build_claude_pre_tool_response(&hook_in, exe).expect("PreToolUse JSON");
    let specific = &resp["hookSpecificOutput"];
    assert_eq!(specific["hookEventName"], "PreToolUse");
    assert!(specific.get("permissionDecision").is_none());
    assert_eq!(specific["updatedInput"]["description"], "Verify UI compiles");
    assert_eq!(specific["updatedInput"]["timeout"], 60000);
    assert_eq!(
        specific["updatedInput"]["command"],
        "\"C:/cockpit/orchestrator-ui.exe\" --filter-exec cargo check -p orchestrator-ui"
    );

    let non_bash = serde_json::json!({
        "tool_name": "Read",
        "tool_input": { "file_path": "foo.rs" }
    });
    assert!(build_claude_pre_tool_response(&non_bash, exe).is_none());
}

#[test]
fn cli_shim_path_resolution_skips_shim_dir_to_prevent_recursion() {
    let dir = tempfile::tempdir().unwrap();
    let shim_dir = dir.path().join("cli_shims");
    let real_dir = dir.path().join("real_bin");
    std::fs::create_dir_all(&shim_dir).unwrap();
    std::fs::create_dir_all(&real_dir).unwrap();

    #[cfg(target_os = "windows")]
    let (shim_file, real_file) = (shim_dir.join("cargo.cmd"), real_dir.join("cargo.exe"));
    #[cfg(not(target_os = "windows"))]
    let (shim_file, real_file) = (shim_dir.join("cargo"), real_dir.join("cargo"));

    std::fs::write(&shim_file, "shim").unwrap();
    std::fs::write(&real_file, "real").unwrap();

    let joined = std::env::join_paths([&shim_dir, &real_dir]).unwrap();
    let cleaned = cleaned_path_excluding_dir(Some(joined.as_os_str()), &shim_dir);
    let cleaned_dirs: Vec<PathBuf> = std::env::split_paths(&cleaned).collect();
    assert_eq!(cleaned_dirs, vec![real_dir.clone()]);

    let resolved =
        resolve_real_program_excluding_dir("cargo", Some(joined.as_os_str()), &shim_dir)
            .expect("should resolve real cargo");
    assert_eq!(resolved, real_file);

    let script = format_cli_shim_script(
        "cargo",
        Path::new("C:\\app\\orchestrator-ui.exe"),
        &real_file,
        true,
    );
    assert!(script.contains("COCKPIT_FILTER_ACTIVE"));
    assert!(script.contains("if not exist \"C:\\app\\orchestrator-ui.exe\" goto :direct"));
    assert!(script.contains("--filter-exec cargo"));
}

#[test]
fn shimmed_cli_tools_lists_all_supported_tools() {
    assert_eq!(
        SHIMMED_CLI_TOOLS,
        &[
            "cargo", "git", "npm", "pnpm", "yarn", "pytest", "vitest", "jest", "tsc", "go",
            "eslint", "ruff", "mypy", "pyright", "biome"
        ]
    );
}

#[test]
fn locate_windows_cli_shim_exe_requires_console_shim_and_never_uses_gui_binaries() {
    let dir = tempfile::tempdir().unwrap();
    let ui_exe = dir.path().join("orchestrator-ui.exe");
    let mcp_exe = dir.path().join("cockpit-mcp.exe");
    std::fs::write(&ui_exe, b"ui").unwrap();
    std::fs::write(&mcp_exe, b"mcp").unwrap();
    // GUI binaries (`orchestrator-ui.exe`, `cockpit-mcp.exe`) must never be hardlinked
    // as Windows CLI shims because PowerShell 5.1 launches GUI-subsystem exes asynchronously.
    assert_eq!(locate_windows_cli_shim_exe(&ui_exe), None);
    assert_eq!(locate_windows_cli_shim_exe(&mcp_exe), None);

    let shim_exe = dir.path().join("cockpit-shim.exe");
    std::fs::write(&shim_exe, b"shim").unwrap();
    assert_eq!(locate_windows_cli_shim_exe(&ui_exe), Some(shim_exe.clone()));
    assert_eq!(locate_windows_cli_shim_exe(&mcp_exe), Some(shim_exe.clone()));
    assert_eq!(locate_windows_cli_shim_exe(&shim_exe), Some(shim_exe));
}

#[test]
fn windows_cli_shims_clean_batch_files_and_sync_exe_links() {
    let dir = tempfile::tempdir().unwrap();
    let shim_dir = dir.path().join("cli_shims");
    let real_dir = dir.path().join("real_bin");
    let bin_dir = dir.path().join("app_bin");
    std::fs::create_dir_all(&shim_dir).unwrap();
    std::fs::create_dir_all(&real_dir).unwrap();
    std::fs::create_dir_all(&bin_dir).unwrap();

    // Stale legacy batch shims should be removed.
    std::fs::write(shim_dir.join("cargo.cmd"), b"@echo off").unwrap();
    std::fs::write(shim_dir.join("git.bat"), b"@echo off").unwrap();

    let source_exe = bin_dir.join("cockpit-mcp.exe");
    std::fs::write(&source_exe, b"cockpit-mcp-v1").unwrap();

    #[cfg(target_os = "windows")]
    let (real_cargo, real_git) = (real_dir.join("cargo.exe"), real_dir.join("git.exe"));
    #[cfg(not(target_os = "windows"))]
    let (real_cargo, real_git) = (real_dir.join("cargo"), real_dir.join("git"));

    std::fs::write(&real_cargo, b"real-cargo").unwrap();
    std::fs::write(&real_git, b"real-git").unwrap();

    let joined_path = std::env::join_paths([&shim_dir, &real_dir]).unwrap();
    assert!(sync_windows_cli_shims(
        &shim_dir,
        &source_exe,
        Some(joined_path.as_os_str())
    ));

    assert!(!shim_dir.join("cargo.cmd").exists());
    assert!(!shim_dir.join("git.bat").exists());
    assert_eq!(
        std::fs::read(shim_dir.join("cargo.exe")).unwrap(),
        b"cockpit-mcp-v1"
    );
    assert_eq!(
        std::fs::read(shim_dir.join("git.exe")).unwrap(),
        b"cockpit-mcp-v1"
    );
    assert!(!shim_dir.join("pytest.exe").exists());

    // Replacing source_exe with a new file (different size) updates existing shims.
    let updated_tmp = bin_dir.join("cockpit-mcp-v2.exe");
    std::fs::write(&updated_tmp, b"cockpit-mcp-v2-longer").unwrap();
    std::fs::remove_file(&source_exe).unwrap();
    std::fs::rename(&updated_tmp, &source_exe).unwrap();

    // Removing real git removes its shim on the next sync.
    std::fs::remove_file(&real_git).unwrap();

    assert!(sync_windows_cli_shims(
        &shim_dir,
        &source_exe,
        Some(joined_path.as_os_str())
    ));
    assert_eq!(
        std::fs::read(shim_dir.join("cargo.exe")).unwrap(),
        b"cockpit-mcp-v2-longer"
    );
    assert!(!shim_dir.join("git.exe").exists());
}

#[cfg(windows)]
#[test]
fn windows_disk_file_check_distinguishes_log_files_from_pipes() {
    use std::os::windows::process::CommandExt;
    let tmp = tempfile::tempfile().unwrap();
    assert!(super::shims::is_disk_file_handle(&tmp));
    let mut child = std::process::Command::new("cmd")
        .args(["/c", "echo hi"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .creation_flags(0x0800_0000)
        .spawn()
        .unwrap();
    let pipe_out = child.stdout.take().unwrap();
    assert!(
        !super::shims::is_disk_file_handle(&pipe_out),
        "anonymous pipe must not be misclassified as a redirected disk log file"
    );
    let _ = child.wait();
}
