//! Filtros especializados para salidas de `cargo`, `git status`, `git diff` y suites JS/Python.

use std::collections::HashMap;

/// Compacta salidas de `cargo check/build/test` omitiendo líneas `Compiling` y tests `ok`.
pub(super) fn filter_cargo(input: &str) -> String {
    let mut out = Vec::new();
    let mut ok_tests = 0usize;
    let mut compiled = 0usize;
    let mut warning_counts: HashMap<String, usize> = HashMap::new();
    let mut in_failure_block = false;

    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if in_failure_block {
                out.push(String::new());
            }
            continue;
        }
        if trimmed.starts_with("Downloading ")
            || trimmed.starts_with("Downloaded ")
            || trimmed.starts_with("Compiling ")
            || trimmed.starts_with("Checking ")
            || trimmed.starts_with("Locking ")
            || trimmed.starts_with("Updating ")
            || trimmed.starts_with("Fresh ")
        {
            compiled += 1;
            continue;
        }
        if trimmed.starts_with("test ") && trimmed.ends_with(" ... ok") {
            ok_tests += 1;
            continue;
        }
        if trimmed == "failures:" {
            in_failure_block = true;
            out.push(line.to_string());
            continue;
        }
        if trimmed.starts_with("test result:") {
            in_failure_block = false;
            if ok_tests > 0 {
                out.push(format!("[{ok_tests} tests ok omitidos]"));
                ok_tests = 0;
            }
            out.push(line.to_string());
            continue;
        }
        if trimmed.starts_with("warning:") {
            let count = warning_counts.entry(trimmed.to_string()).or_insert(0);
            *count += 1;
            if *count <= 3 {
                out.push(line.to_string());
            } else if *count == 4 {
                out.push(format!("{trimmed} (repetido; más ocurrencias omitidas)"));
            }
            continue;
        }
        out.push(line.to_string());
    }

    if ok_tests > 0 {
        out.push(format!("[{ok_tests} tests ok omitidos]"));
    }
    if compiled > 0 && out.is_empty() {
        out.push(format!(
            "[cargo: {compiled} pasos de compilación completados sin errores]"
        ));
    }
    out.join("\n")
}

/// Agrupa archivos de `git status` (formato corto o verboso) por categoría `M/A/D/R/??`.
pub(super) fn filter_git_status(input: &str) -> String {
    let mut groups: HashMap<&'static str, Vec<String>> = HashMap::new();
    let mut passthrough = Vec::new();
    let mut in_untracked = false;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if line.len() >= 4
            && matches!(
                &line[..2],
                " M" | "M " | "MM" | " A" | "A " | " D" | "D " | "??" | "R "
            )
        {
            let code = line[..2].trim();
            let key = match code {
                "M" | "MM" => "M",
                "A" => "A",
                "D" => "D",
                "R" => "R",
                "??" => "??",
                _ => "?",
            };
            groups
                .entry(key)
                .or_default()
                .push(line[3..].trim().to_string());
            continue;
        }
        if trimmed.starts_with("(use \"git ")
            || trimmed.starts_with("no changes added to commit")
            || trimmed.starts_with("nothing added to commit")
        {
            continue;
        }
        if trimmed == "Untracked files:" {
            in_untracked = true;
            continue;
        }
        if trimmed.starts_with("Changes ")
            || trimmed.starts_with("Unmerged paths:")
            || trimmed.starts_with("Your branch is ")
        {
            in_untracked = false;
            if trimmed.starts_with("Your branch is ") {
                passthrough.push(trimmed.to_string());
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("modified:") {
            in_untracked = false;
            groups.entry("M").or_default().push(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("new file:") {
            in_untracked = false;
            groups.entry("A").or_default().push(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("deleted:") {
            in_untracked = false;
            groups.entry("D").or_default().push(rest.trim().to_string());
        } else if let Some(rest) = trimmed.strip_prefix("renamed:") {
            in_untracked = false;
            groups.entry("R").or_default().push(rest.trim().to_string());
        } else if in_untracked && (line.starts_with('\t') || line.starts_with("  ")) {
            groups.entry("??").or_default().push(trimmed.to_string());
        } else {
            in_untracked = false;
            passthrough.push(trimmed.to_string());
        }
    }
    if groups.is_empty() {
        return input.trim().to_string();
    }
    let mut parts = Vec::new();
    for key in ["M", "A", "D", "R", "??", "?"] {
        if let Some(files) = groups.get(key) {
            parts.push(format!("{key}: {}", files.join(", ")));
        }
    }
    if !passthrough.is_empty() {
        parts.extend(passthrough);
    }
    parts.join(" | ")
}

/// Recorta hunks largos en `git diff` cuando el diff completo excede `max_chars`.
pub(super) fn filter_git_diff(input: &str, max_chars: usize) -> String {
    if input.len() <= max_chars {
        return input.trim().to_string();
    }
    let mut out = Vec::new();
    let mut hunk_lines = 0usize;
    let mut skipped_in_hunk = 0usize;
    for line in input.lines() {
        if line.starts_with("diff --git ")
            || line.starts_with("+++ ")
            || line.starts_with("--- ")
            || line.starts_with("@@ ")
        {
            if skipped_in_hunk > 0 {
                out.push(format!("... [{skipped_in_hunk} líneas del hunk omitidas]"));
                skipped_in_hunk = 0;
            }
            hunk_lines = 0;
            out.push(line.to_string());
        } else if hunk_lines < 24 {
            if line.starts_with(' ') && line.trim().is_empty() {
                skipped_in_hunk += 1;
                continue;
            }
            hunk_lines += 1;
            out.push(line.to_string());
        } else {
            skipped_in_hunk += 1;
        }
    }
    if skipped_in_hunk > 0 {
        out.push(format!("... [{skipped_in_hunk} líneas del hunk omitidas]"));
    }
    out.join("\n")
}

/// Omite líneas `PASS`/`PASSED` repetitivas de suites `pytest`, `vitest` y `jest`.
pub(super) fn filter_js_py_tests(input: &str) -> String {
    let mut out = Vec::new();
    let mut passed = 0usize;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("PASS ")
            || trimmed.starts_with("✓ ")
            || trimmed.starts_with("√ ")
            || trimmed.ends_with(" PASSED")
        {
            passed += 1;
            continue;
        }
        out.push(line.to_string());
    }
    if passed > 0 {
        out.insert(0, format!("[{passed} tests PASS omitidos]"));
    }
    out.join("\n")
}

/// Compacta salidas de `go test` omitiendo líneas `=== RUN`, `--- PASS:` y paquetes `ok` sin fallos.
/// Conserva al 100% cualquier `--- FAIL:`, `FAIL`, panic y trazas de error.
pub(super) fn filter_go_test(input: &str) -> String {
    let mut out = Vec::new();
    let mut passed_tests = 0usize;
    let mut passed_pkgs = 0usize;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("=== RUN")
            || trimmed.starts_with("=== PAUSE")
            || trimmed.starts_with("=== CONT")
        {
            continue;
        }
        if trimmed.starts_with("--- PASS:") || trimmed.starts_with("--- SKIP:") {
            passed_tests += 1;
            continue;
        }
        if trimmed.starts_with("ok\t") || trimmed.starts_with("ok  ") {
            passed_pkgs += 1;
            continue;
        }
        if trimmed == "PASS" {
            continue;
        }
        out.push(line.to_string());
    }
    if passed_tests > 0 || passed_pkgs > 0 {
        out.push(format!(
            "[go test: {passed_pkgs} paquetes / {passed_tests} tests ok omitidos]"
        ));
    }
    out.join("\n")
}

/// Compacta salidas de `tsc`, `eslint`, `ruff`, `mypy` y `pyright` conservando al 100%
/// cada error (`file:line:col`, código de regla/TS y resumen) y eliminando ruido decorativo.
pub(super) fn filter_typecheck_lint(input: &str) -> String {
    let mut out = Vec::new();
    let mut seen_help = 0usize;
    let mut suppressed_warnings: HashMap<String, usize> = HashMap::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.len() >= 3
            && trimmed
                .chars()
                .all(|c| matches!(c, '^' | '~' | '-' | '|' | ' '))
        {
            continue;
        }
        let low = trimmed.to_ascii_lowercase();
        if (low.contains(" warning ") || low.starts_with("warning:")) && !low.contains("error") {
            let key = low
                .split_once(" warning ")
                .map(|(_, rest)| rest.trim())
                .or_else(|| low.strip_prefix("warning:").map(str::trim))
                .unwrap_or(low.as_str())
                .to_string();
            let count = suppressed_warnings.entry(key).or_insert(0);
            *count += 1;
            if *count > 4 {
                continue;
            }
            if *count == 4 {
                out.push(format!("{trimmed} (más avisos repetidos omitidos)"));
                continue;
            }
        }
        if trimmed.starts_with("= help:") || trimmed.starts_with("help:") {
            seen_help += 1;
            if seen_help > 4 {
                continue;
            }
        }
        out.push(line.to_string());
    }
    out.join("\n")
}

#[cfg(test)]
mod extra_parser_tests {
    use super::*;

    #[test]
    fn filter_go_test_hides_passes_and_preserves_failures() {
        let raw = "=== RUN   TestAlpha\n--- PASS: TestAlpha (0.00s)\n=== RUN   TestBeta\n    beta_test.go:19: expected 4, got 5\n--- FAIL: TestBeta (0.01s)\nFAIL\tgithub.com/demo/pkg\t0.02s\nok  \tgithub.com/demo/other\t0.01s\n";
        let out = filter_go_test(raw);
        assert!(out.contains("beta_test.go:19: expected 4, got 5"));
        assert!(out.contains("--- FAIL: TestBeta"));
        assert!(out.contains("FAIL\tgithub.com/demo/pkg"));
        assert!(!out.contains("--- PASS: TestAlpha"));
        assert!(out.contains("[go test: 1 paquetes / 1 tests ok omitidos]"));
    }

    #[test]
    fn filter_typecheck_lint_keeps_all_errors_and_strips_caret_noise() {
        let raw = "src/app.ts(12,5): error TS2322: Type 'string' is not assignable to type 'number'.\n    ^^^^^^^\nsrc/a.ts:1:1 warning unused-var\nsrc/b.ts:2:1 warning unused-var\nsrc/c.ts:3:1 warning unused-var\nsrc/d.ts:4:1 warning unused-var\nsrc/e.ts:5:1 warning unused-var\nsrc/app.ts(44,9): error TS2304: Cannot find name 'foo'.\n";
        let out = filter_typecheck_lint(raw);
        assert!(out.contains("error TS2322"));
        assert!(out.contains("error TS2304"));
        assert!(!out.contains("^^^^^^^"));
        assert!(!out.contains("src/e.ts:5:1"));
    }
}
