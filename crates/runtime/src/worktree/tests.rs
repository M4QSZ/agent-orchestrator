//! Pruebas de integración del módulo de worktrees, bisect, anti-gaming y descarte de hunks.

use super::git::git_output;
use super::*;

#[test]
fn create_diff_merge_and_remove_worktree_end_to_end() {
    let dir = std::env::temp_dir().join(format!("cockpit-wt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    git_output(&dir, &["init"]).unwrap();
    git_output(&dir, &["config", "user.email", "test@cockpit.local"]).unwrap();
    git_output(&dir, &["config", "user.name", "Cockpit Test"]).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname=\"demo\"\n").unwrap();
    std::fs::write(dir.join("main.rs"), "fn main() {}\n").unwrap();
    git_output(&dir, &["add", "-A"]).unwrap();
    git_output(&dir, &["commit", "-m", "init"]).unwrap();

    let info = create_worktree(&dir, "Fix Router Bug!").expect("create_worktree");
    assert!(info.worktree_path.is_dir());
    assert!(info.branch.starts_with("cockpit/fix-router-bug-"));
    assert!(info.shared_cargo_target.is_some());

    std::fs::write(
        info.worktree_path.join("main.rs"),
        "fn main() { println!(\"hi\"); }\n",
    )
    .unwrap();
    let diff = diff_summary(&info.worktree_path, &info.base_branch).expect("diff_summary");
    assert_eq!(diff.files.len(), 1);
    assert_eq!(diff.files[0].path, "main.rs");
    assert_eq!(diff.total_additions, 1);

    let merged = merge_into_base(&info).expect("merge_into_base");
    assert!(!merged.is_empty());
    let main_after = std::fs::read_to_string(dir.join("main.rs")).unwrap();
    assert!(main_after.contains("println!"));

    remove_worktree(&info, true).expect("remove_worktree");
    assert!(!info.worktree_path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bisect_in_worktree_isolates_exact_culprit_commit_and_cleans_up() {
    let dir = std::env::temp_dir().join(format!("cockpit-bisect-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    git_output(&dir, &["init"]).unwrap();
    git_output(&dir, &["config", "user.email", "test@cockpit.local"]).unwrap();
    git_output(&dir, &["config", "user.name", "Cockpit Test"]).unwrap();

    let commits = [
        ("c1 good", "PASS\n"),
        ("c2 good", "PASS\n"),
        ("c3 introduces regression", "FAIL\n"),
        ("c4 still broken", "FAIL\n"),
        ("c5 still broken", "FAIL\n"),
    ];
    for (msg, body) in commits {
        std::fs::write(dir.join("status.txt"), body).unwrap();
        std::fs::write(dir.join("step.txt"), format!("{msg}\n")).unwrap();
        git_output(&dir, &["add", "-A"]).unwrap();
        git_output(&dir, &["commit", "-m", msg]).unwrap();
    }

    let check_cmd = if cfg!(windows) {
        "findstr /C:PASS status.txt >NUL"
    } else {
        "grep -q PASS status.txt"
    };
    let report = bisect_in_worktree(&dir, "HEAD~4", "HEAD", check_cmd).expect("bisect_in_worktree");
    assert_eq!(report.subject, "c3 introduces regression");
    assert!(report.files_changed.iter().any(|f| f == "status.txt"));
    assert!(report.diff_excerpt.contains("+FAIL"));
    let wt_parent = dir.join(".cockpit-worktrees");
    let remaining = std::fs::read_dir(&wt_parent)
        .map(|rd| rd.count())
        .unwrap_or(0);
    assert_eq!(remaining, 0, "bisect worktree should be removed after run");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn anti_gaming_auditor_flags_skipped_tests_and_deleted_asserts_only() {
    let cheating_diff = "\
diff --git a/crates/runtime/src/router.rs b/crates/runtime/src/router.rs
--- a/crates/runtime/src/router.rs
+++ b/crates/runtime/src/router.rs
@@ -10,5 +10,5 @@
+#[ignore]
+#[allow(warnings)]
-assert_eq!(a, b);
-assert!(ok);
";
    let alerts = audit_diff_for_test_gaming(cheating_diff);
    assert!(alerts.iter().any(|a| a.contains("#[ignore]")), "alerts={alerts:?}");
    assert!(
        alerts.iter().any(|a| a.contains("#[allow(warnings)]")),
        "alerts={alerts:?}"
    );
    assert!(alerts.iter().any(|a| a.contains("aserciones")), "alerts={alerts:?}");

    let clean_diff = "\
diff --git a/crates/runtime/src/router.rs b/crates/runtime/src/router.rs
--- a/crates/runtime/src/router.rs
+++ b/crates/runtime/src/router.rs
@@ -10,2 +10,4 @@
+assert_eq!(1 + 1, 2);
+assert!(true);
";
    assert!(audit_diff_for_test_gaming(clean_diff).is_empty());
}

#[test]
fn worktree_bootstrap_copies_env_and_discard_hunk_reverts_only_one_hunk() {
    let dir = std::env::temp_dir().join(format!(
        "cockpit_wt_hunk_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    git_output(&dir, &["init", "-b", "main"]).unwrap();
    git_output(&dir, &["config", "user.email", "test@cockpit.local"]).unwrap();
    git_output(&dir, &["config", "user.name", "Cockpit Test"]).unwrap();
    std::fs::write(dir.join(".gitignore"), ".env\n").unwrap();
    let initial = (1..=20)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(dir.join("demo.txt"), &initial).unwrap();
    git_output(&dir, &["add", "."]).unwrap();
    git_output(&dir, &["commit", "-m", "init"]).unwrap();

    std::fs::write(dir.join(".env"), "SECRET_KEY=demo\n").unwrap();
    let wt = create_worktree(&dir, "env-check").unwrap();
    assert_eq!(
        std::fs::read_to_string(wt.worktree_path.join(".env")).unwrap(),
        "SECRET_KEY=demo\n"
    );
    let _ = remove_worktree(&wt, true);

    let edited = initial
        .replace("line 2\n", "line 2 EDITED\n")
        .replace("line 19\n", "line 19 EDITED\n");
    std::fs::write(dir.join("demo.txt"), &edited).unwrap();
    let raw_diff = git_output(&dir, &["diff", "--", "demo.txt"]).unwrap();
    let lines: Vec<String> = raw_diff.lines().map(String::from).collect();
    let first_hunk_ix = lines.iter().position(|l| l.starts_with("@@")).unwrap();
    let second_hunk_ix = lines[first_hunk_ix + 1..]
        .iter()
        .position(|l| l.starts_with("@@"))
        .map(|p| first_hunk_ix + 1 + p)
        .unwrap();
    discard_diff_hunk(
        &dir,
        "demo.txt",
        &lines[first_hunk_ix],
        &lines[first_hunk_ix + 1..second_hunk_ix],
    )
    .unwrap();

    let after = std::fs::read_to_string(dir.join("demo.txt"))
        .unwrap()
        .replace("\r\n", "\n");
    assert!(
        after.contains("line 2\n") && !after.contains("line 2 EDITED"),
        "after={after:?}"
    );
    assert!(after.contains("line 19 EDITED\n"), "after={after:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cockpit_json_runs_create_and_remove_hooks_and_copies_paths_safely() {
    let dir = std::env::temp_dir().join(format!(
        "cockpit_json_wt_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(dir.join("config")).unwrap();
    git_output(&dir, &["init", "-b", "main"]).unwrap();
    git_output(&dir, &["config", "user.email", "test@cockpit.local"]).unwrap();
    git_output(&dir, &["config", "user.name", "Cockpit Test"]).unwrap();
    std::fs::write(dir.join(".gitignore"), ".env\nconfig/local.json\n").unwrap();
    std::fs::write(dir.join("README.md"), "# demo\n").unwrap();
    git_output(&dir, &["add", "."]).unwrap();
    git_output(&dir, &["commit", "-m", "init"]).unwrap();

    std::fs::write(dir.join(".env"), "API_MODE=test\n").unwrap();
    std::fs::write(dir.join("config").join("local.json"), "{\"ok\":true}\n").unwrap();
    let create_cmd = if cfg!(windows) {
        "echo hook-ok-%COCKPIT_BASE_BRANCH%> hook_created.txt"
    } else {
        "printf 'hook-ok-%s' \"$COCKPIT_BASE_BRANCH\" > hook_created.txt"
    };
    let marker_path = dir.join("removed_marker.txt");
    let remove_cmd = if cfg!(windows) {
        format!("echo removed> \"{}\"", marker_path.display())
    } else {
        format!("printf removed > \"{}\"", marker_path.display())
    };
    let cockpit_json = serde_json::json!({
        "worktree": {
            "copyEnvFiles": [".env"],
            "copyPaths": ["config/local.json", "../outside.txt"],
            "runOnWorktreeCreate": [create_cmd],
            "runOnWorktreeRemove": [remove_cmd],
            "timeoutSecs": 30
        }
    });
    std::fs::write(
        dir.join("cockpit.json"),
        serde_json::to_string_pretty(&cockpit_json).unwrap(),
    )
    .unwrap();

    let wt = create_worktree(&dir, "cockpit-json-test").unwrap();
    let report = wt.bootstrap_report.as_ref().expect("bootstrap_report");
    assert_eq!(report.config_path.as_deref(), Some("cockpit.json"));
    assert!(report.copied_files.contains(&".env".to_string()));
    assert!(report.copied_files.contains(&"config/local.json".to_string()));
    assert!(
        !report.copied_files.iter().any(|p| p.contains("..")),
        "path traversal must be blocked"
    );
    assert_eq!(report.commands.len(), 1);
    assert!(report.commands[0].ok, "hook failed: {:?}", report.commands[0]);
    let hook_out = std::fs::read_to_string(wt.worktree_path.join("hook_created.txt")).unwrap();
    assert!(hook_out.contains("hook-ok-main"), "hook_out={hook_out:?}");

    remove_worktree(&wt, true).unwrap();
    assert!(marker_path.is_file(), "runOnWorktreeRemove should execute before removal");
    let _ = std::fs::remove_dir_all(&dir);
}
