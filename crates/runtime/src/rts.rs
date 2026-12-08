//! Regression Test Selection (RTS): maps changed files in `git status` to targeted
//! test/check commands so agents verify only affected modules (5-10x faster, minimal log tokens).

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RtsPlan {
    pub changed_files: Vec<String>,
    pub commands: Vec<String>,
    pub lsp_targets: Vec<String>,
}

/// Pure file-to-test mapper (easy to unit test without spawning git/cargo).
pub fn plan_for_files(files: &[String]) -> RtsPlan {
    let mut cmds = BTreeSet::new();
    let mut lsp_targets = BTreeSet::new();
    let mut changed_files = Vec::new();

    for raw in files {
        let norm = raw.trim().replace('\\', "/");
        if norm.is_empty() {
            continue;
        }
        changed_files.push(norm.clone());

        if let Some(rest) = norm.strip_prefix("crates/runtime/src/")
            && let Some(stem) = rest.strip_suffix(".rs")
        {
            let mod_name = stem.split('/').next().unwrap_or(stem);
            if mod_name == "lib" || mod_name == "main" {
                cmds.insert("cargo test -p orchestrator-runtime --lib".to_string());
            } else {
                cmds.insert(format!("cargo test -p orchestrator-runtime --lib {mod_name}"));
            }
        } else if let Some(rest) = norm.strip_prefix("crates/core/src/")
            && let Some(stem) = rest.strip_suffix(".rs")
        {
            let mod_name = stem.split('/').next().unwrap_or(stem);
            if mod_name == "lib" || mod_name == "main" {
                cmds.insert("cargo test -p orchestrator-core --lib".to_string());
            } else {
                cmds.insert(format!("cargo test -p orchestrator-core --lib {mod_name}"));
            }
        } else if norm.starts_with("crates/ui/src/") && norm.ends_with(".rs") {
            cmds.insert("cargo check -p orchestrator-ui".to_string());
        } else if norm.ends_with(".py") {
            let fname = norm.rsplit('/').next().unwrap_or(&norm);
            if fname.starts_with("test_") || fname.ends_with("_test.py") {
                cmds.insert(format!("pytest -q {norm}"));
            } else {
                let py = if cfg!(windows) { "python" } else { "python3" };
                cmds.insert(format!("{py} -m py_compile {norm}"));
            }
        } else if norm.ends_with(".ts") || norm.ends_with(".tsx") {
            cmds.insert("npx --no-install tsc --noEmit".to_string());
        } else if norm.ends_with(".luau") || norm.ends_with(".lua") {
            lsp_targets.insert(norm);
        }
    }

    RtsPlan {
        changed_files,
        commands: cmds.into_iter().collect(),
        lsp_targets: lsp_targets.into_iter().collect(),
    }
}

pub fn select_tests_for_diff(root: &Path) -> Result<RtsPlan, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(["status", "--porcelain"])
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("git status failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let files: Vec<String> = stdout
        .lines()
        .filter_map(|line| {
            if line.len() < 4 {
                return None;
            }
            let path_part = line[3..].trim();
            let path = path_part
                .rsplit_once(" -> ")
                .map(|(_, dst)| dst)
                .unwrap_or(path_part)
                .trim_matches('"');
            (!path.is_empty()).then(|| path.to_string())
        })
        .collect();
    Ok(plan_for_files(&files))
}

pub fn run_rts(root: &Path) -> Result<String, String> {
    let plan = select_tests_for_diff(root)?;
    if plan.commands.is_empty() && plan.lsp_targets.is_empty() {
        return Ok("RTS: sin archivos de código modificados para verificar.".into());
    }
    let mut lines = Vec::new();
    let mut all_ok = true;
    for cmd_str in &plan.commands {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/C", cmd_str]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", cmd_str]);
            c
        };
        cmd.current_dir(root);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        match cmd.output() {
            Ok(out) if out.status.success() => {
                crate::cli_filter::record_compiler_outcome(root, "", true);
                lines.push(format!("[OK] {cmd_str}"));
            }
            Ok(out) => {
                all_ok = false;
                let err = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&out.stdout).trim(),
                    String::from_utf8_lossy(&out.stderr).trim()
                );
                crate::cli_filter::record_compiler_outcome(root, &err, false);
                let tail: String = err.trim().chars().rev().take(600).collect::<String>().chars().rev().collect();
                lines.push(format!("[FAIL] {cmd_str}\n{tail}"));
            }
            Err(e) => {
                all_ok = false;
                lines.push(format!("[ERR] {cmd_str}: {e}"));
            }
        }
    }
    if !plan.lsp_targets.is_empty() {
        lines.push(format!(
            "[LSP] {} archivo(s) Lua/Luau modificados (usa cockpit_lsp diagnostics): {}",
            plan.lsp_targets.len(),
            plan.lsp_targets.iter().take(6).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    let header = if all_ok {
        format!("RTS OK ({} comando(s))", plan.commands.len())
    } else {
        format!("RTS FAIL ({} comando(s))", plan.commands.len())
    };
    let report = format!("{header}\n{}", lines.join("\n"));
    if all_ok {
        Ok(report)
    } else {
        Err(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_rust_python_and_luau_files_to_targeted_checks() {
        let plan = plan_for_files(&[
            "crates/runtime/src/hooks.rs".into(),
            "crates/runtime/src/toon.rs".into(),
            "crates/ui/src/app.rs".into(),
            "herramientas/test_gen.py".into(),
            "herramientas/builder.py".into(),
            "scripts/combat.luau".into(),
        ]);
        assert!(plan.commands.contains(&"cargo test -p orchestrator-runtime --lib hooks".to_string()));
        assert!(plan.commands.contains(&"cargo test -p orchestrator-runtime --lib toon".to_string()));
        assert!(plan.commands.contains(&"cargo check -p orchestrator-ui".to_string()));
        assert!(plan.commands.contains(&"pytest -q herramientas/test_gen.py".to_string()));
        let expected_py = if cfg!(windows) {
            "python -m py_compile herramientas/builder.py"
        } else {
            "python3 -m py_compile herramientas/builder.py"
        };
        assert!(plan.commands.contains(&expected_py.to_string()));
        assert_eq!(plan.lsp_targets, vec!["scripts/combat.luau".to_string()]);
    }
}
