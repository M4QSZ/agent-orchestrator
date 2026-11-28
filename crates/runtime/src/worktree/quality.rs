//! Auditoría anti-gaming sobre diffs y compuerta de calidad multiplataforma antes de fusionar.

use std::path::Path;

use super::git::{git_output, hidden_cmd};

/// Inspecciona un `git diff` buscando atajos que debiliten tests (`#[ignore]`, `.skip(`,
/// `#[allow(warnings)]` o eliminación neta de múltiples aserciones).
pub fn audit_diff_for_test_gaming(raw_diff: &str) -> Vec<String> {
    let mut findings = Vec::new();
    let mut cur_file = String::from("<diff>");
    let mut removed_asserts = 0usize;
    let mut added_asserts = 0usize;

    let flush_asserts = |file: &str, rem: usize, add: usize, out: &mut Vec<String>| {
        if rem >= 2 && rem > add {
            out.push(format!(
                "{file}: se eliminaron {rem} aserciones (solo {add} añadidas) — revisa que no se debilitaron tests"
            ));
        }
    };

    for line in raw_diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            flush_asserts(&cur_file, removed_asserts, added_asserts, &mut findings);
            removed_asserts = 0;
            added_asserts = 0;
            cur_file = rest
                .split_whitespace()
                .last()
                .unwrap_or("<diff>")
                .trim_start_matches("b/")
                .to_string();
            continue;
        }
        if line.starts_with("+++") || line.starts_with("---") || line.starts_with("@@") {
            continue;
        }
        if let Some(added) = line.strip_prefix('+') {
            let trimmed = added.trim();
            let low = trimmed.to_ascii_lowercase();
            if trimmed.contains("#[ignore]") || trimmed.contains("#[ignore =") {
                findings.push(format!("{cur_file}: añadió `#[ignore]` en test"));
            }
            if low.contains(".skip(")
                || low.contains("pytest.mark.skip")
                || low.contains("unittest.skip")
            {
                findings.push(format!(
                    "{cur_file}: añadió skip de test (`{}`)",
                    trimmed.chars().take(60).collect::<String>()
                ));
            }
            if trimmed.contains("#[allow(warnings)]") || trimmed.contains("#![allow(warnings)]") {
                findings.push(format!("{cur_file}: añadió `#[allow(warnings)]` global"));
            }
            if trimmed.contains("assert!")
                || trimmed.contains("assert_eq!")
                || trimmed.contains("assert_ne!")
                || trimmed.contains("expect(")
            {
                added_asserts += 1;
            }
        } else if let Some(removed) = line.strip_prefix('-') {
            let trimmed = removed.trim();
            if trimmed.contains("assert!")
                || trimmed.contains("assert_eq!")
                || trimmed.contains("assert_ne!")
                || trimmed.contains("expect(")
            {
                removed_asserts += 1;
            }
        }
    }
    flush_asserts(&cur_file, removed_asserts, added_asserts, &mut findings);
    findings.dedup();
    findings
}

/// Ejecuta la compuerta automática del proyecto (`cargo check`, `tsc`, `npm run build` o `pytest`)
/// junto con la auditoría anti-gaming antes de fusionar un worktree (Windows, Linux y macOS).
pub fn run_quality_gate(worktree_path: &Path) -> Result<String, String> {
    let diff_raw = git_output(worktree_path, &["diff", "--no-color", "HEAD"]).unwrap_or_default();
    let gaming_alerts = audit_diff_for_test_gaming(&diff_raw);
    if !gaming_alerts.is_empty() {
        return Err(format!(
            "✗ Alerta Anti-Gaming (posible trampa en tests):\n- {}",
            gaming_alerts.join("\n- ")
        ));
    }
    let (label, program, args): (&str, &str, Vec<&str>) =
        if worktree_path.join("Cargo.toml").is_file() {
            ("cargo check", "cargo", vec!["check", "--message-format=short"])
        } else if worktree_path.join("tsconfig.json").is_file() {
            if cfg!(windows) {
                ("npx tsc --noEmit", "cmd", vec!["/C", "npx", "tsc", "--noEmit"])
            } else {
                ("npx tsc --noEmit", "npx", vec!["tsc", "--noEmit"])
            }
        } else if worktree_path.join("package.json").is_file() {
            if cfg!(windows) {
                ("npm run build", "cmd", vec!["/C", "npm", "run", "build"])
            } else {
                ("npm run build", "npm", vec!["run", "build"])
            }
        } else if worktree_path.join("pyproject.toml").is_file() {
            ("pytest -q", "pytest", vec!["-q"])
        } else {
            return Ok(
                "Sin gate automático detectado (sin Cargo.toml / package.json / pyproject.toml)."
                    .into(),
            );
        };

    let out = hidden_cmd(program, worktree_path)
        .args(&args)
        .output()
        .map_err(|e| format!("No se pudo ejecutar `{label}`: {e}"))?;
    if out.status.success() {
        Ok(format!("✓ Quality Gate OK ({label})"))
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let combined = if stderr.trim().is_empty() {
            stdout.as_ref()
        } else {
            stderr.as_ref()
        };
        let tail: Vec<&str> = combined
            .lines()
            .filter(|l| !l.trim().is_empty())
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        Err(format!("✗ Quality Gate falló ({label}):\n{}", tail.join("\n")))
    }
}
