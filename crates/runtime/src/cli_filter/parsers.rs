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
        if line.starts_with("diff --git ") || line.starts_with("+++ ") || line.starts_with("--- ") {
            if skipped_in_hunk > 0 {
                out.push(format!("... [{skipped_in_hunk} líneas del hunk omitidas]"));
                skipped_in_hunk = 0;
            }
            hunk_lines = 0;
            out.push(line.to_string());
        } else if line.starts_with("@@ ") {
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
