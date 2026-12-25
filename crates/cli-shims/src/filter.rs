//! Pure-`std` deterministic CLI output filter, Drain-lite log folding, `@spill` tickets,
//! and PATH shim runner (`cockpit-shim`).

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Default character budget returned to the LLM from filtered CLI output.
pub const DEFAULT_MAX_CHARS: usize = 2_400;

/// CLI tools wrapped by automatic PATH shims.
pub const SHIMMED_CLI_TOOLS: &[&str] = &[
    "cargo", "git", "npm", "pnpm", "yarn", "pytest", "vitest", "jest", "tsc", "go", "eslint",
    "ruff", "mypy", "pyright", "biome",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilteredOutput {
    pub text: String,
    pub raw_bytes: usize,
    pub filtered_bytes: usize,
}

impl FilteredOutput {
    pub fn saved_bytes(&self) -> usize {
        self.raw_bytes.saturating_sub(self.filtered_bytes)
    }
}

/// Returns `true` when the CLI command emits noisy human-readable output safe to filter
/// (never filters machine flags like `--json`, `--porcelain`, `-z`, `--short`, or `git diff`).
pub fn should_filter_cli_command(program: &str, args: &[String]) -> bool {
    let base = Path::new(program)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(program)
        .to_ascii_lowercase();
    let has_machine_flag = args.iter().any(|a| {
        let low = a.to_ascii_lowercase();
        low.contains("--json")
            || low.contains("--message-format=json")
            || low.contains("--porcelain")
            || low == "-z"
            || low == "--short"
    });
    if has_machine_flag {
        return false;
    }
    let first = args
        .first()
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match base.as_str() {
        "cargo" => matches!(first.as_str(), "test" | "check" | "build" | "clippy"),
        "git" => first == "status",
        "npm" | "pnpm" | "yarn" => {
            matches!(first.as_str(), "test" | "install" | "ci")
                || (first == "run"
                    && args
                        .get(1)
                        .is_some_and(|s| matches!(s.as_str(), "test" | "build" | "lint" | "check")))
        }
        "pytest" | "vitest" | "jest" | "tsc" | "eslint" | "ruff" | "mypy" | "pyright" | "biome" => {
            true
        }
        "go" => matches!(first.as_str(), "test" | "build" | "vet"),
        _ => false,
    }
}

/// Pure-`std` ANSI CSI/OSC escape sequence + `\r` progress overwrite stripper.
pub fn strip_ansi_and_cr(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for line in input.split('\n') {
        let last_seg = line.rsplit('\r').next().unwrap_or(line);
        let bytes = last_seg.as_bytes();
        let mut i = 0usize;
        let mut plain = String::with_capacity(last_seg.len());
        while i < bytes.len() {
            if bytes[i] == 0x1b && i + 1 < bytes.len() {
                match bytes[i + 1] {
                    b'[' => {
                        i += 2;
                        while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                            i += 1;
                        }
                        if i < bytes.len() {
                            i += 1;
                        }
                        continue;
                    }
                    b']' => {
                        i += 2;
                        while i < bytes.len() {
                            if bytes[i] == 0x07 {
                                i += 1;
                                break;
                            }
                            if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                                i += 2;
                                break;
                            }
                            i += 1;
                        }
                        continue;
                    }
                    _ => {
                        i += 2;
                        continue;
                    }
                }
            }
            if let Some(ch) = last_seg[i..].chars().next() {
                plain.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
        }
        out.push_str(plain.trim_end());
        out.push('\n');
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

pub fn fold_stacktraces(input: &str) -> String {
    let mut out = Vec::new();
    let mut folded_count = 0usize;
    for line in input.lines() {
        let trimmed = line.trim();
        let is_external_frame = (trimmed.starts_with("at ")
            || trimmed.contains("std::")
            || trimmed.contains("core::")
            || trimmed.contains("tokio::")
            || trimmed.contains("/rustc/")
            || trimmed.contains("\\rustc\\")
            || trimmed.contains("node_modules/")
            || trimmed.contains("node_modules\\")
            || trimmed.contains("site-packages/")
            || trimmed.contains("site-packages\\"))
            && !trimmed.starts_with("error")
            && !trimmed.starts_with("panicked at")
            && !trimmed.contains("crates/")
            && !trimmed.contains("crates\\")
            && !trimmed.contains("orchestrator_");

        if is_external_frame {
            folded_count += 1;
            continue;
        }
        if folded_count > 0 {
            out.push(format!("    [... {folded_count} frames internos omitidos]"));
            folded_count = 0;
        }
        out.push(line.to_string());
    }
    if folded_count > 0 {
        out.push(format!("    [... {folded_count} frames internos omitidos]"));
    }
    out.join("\n")
}

fn collapse_consecutive_duplicates(input: &str) -> String {
    let mut out = Vec::new();
    let mut prev: Option<&str> = None;
    let mut repeat = 0usize;
    for line in input.lines() {
        if prev == Some(line) {
            repeat += 1;
            continue;
        }
        if repeat > 0 {
            out.push(format!("... (x{} repeticiones)", repeat + 1));
            repeat = 0;
        }
        out.push(line.to_string());
        prev = Some(line);
    }
    if repeat > 0 {
        out.push(format!("... (x{} repeticiones)", repeat + 1));
    }
    out.join("\n")
}

fn filter_cargo(input: &str) -> String {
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

fn filter_git_status(input: &str) -> String {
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
            let key = match line[..2].trim() {
                "M" | "MM" => "M",
                "A" => "A",
                "D" => "D",
                "R" => "R",
                "??" => "??",
                _ => "?",
            };
            groups.entry(key).or_default().push(line[3..].trim().to_string());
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

fn filter_git_diff(input: &str, max_chars: usize) -> String {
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

fn filter_js_py_tests(input: &str) -> String {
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

fn filter_go_test(input: &str) -> String {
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

fn filter_typecheck_lint(input: &str) -> String {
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

pub fn fold_log_templates(input: &str) -> String {
    let lines: Vec<&str> = input.lines().collect();
    if lines.len() < 8 {
        return input.to_string();
    }
    struct Cluster {
        template: Vec<String>,
        count: usize,
        first_idx: usize,
        first_line: String,
        last_line: String,
    }
    let mut clusters: Vec<Cluster> = Vec::new();
    let mut index: HashMap<(usize, String), Vec<usize>> = HashMap::new();
    let mut line_cluster: Vec<Option<usize>> = vec![None; lines.len()];
    for (idx, &line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || is_protected_log_line(trimmed) {
            continue;
        }
        let tokens: Vec<String> = trimmed
            .split_whitespace()
            .map(normalize_drain_token)
            .collect();
        if tokens.len() < 3 || tokens.len() > 36 {
            continue;
        }
        let key = (tokens.len(), tokens[0].clone());
        let bucket = index.entry(key).or_default();
        let mut best_cid: Option<usize> = None;
        let mut best_sim = 0usize;
        for &cid in bucket.iter() {
            let tmpl = &clusters[cid].template;
            let matches = tmpl
                .iter()
                .zip(tokens.iter())
                .filter(|(a, b)| *a == *b || a.as_str() == "<*>")
                .count();
            if matches * 100 >= tokens.len() * 60 && matches > best_sim {
                best_sim = matches;
                best_cid = Some(cid);
            }
        }
        if let Some(cid) = best_cid {
            let c = &mut clusters[cid];
            for (slot, tok) in c.template.iter_mut().zip(tokens.iter()) {
                if slot != tok {
                    *slot = "<*>".to_string();
                }
            }
            c.count += 1;
            c.last_line = trimmed.to_string();
            line_cluster[idx] = Some(cid);
        } else if bucket.len() < 16 {
            let cid = clusters.len();
            clusters.push(Cluster {
                template: tokens,
                count: 1,
                first_idx: idx,
                first_line: trimmed.to_string(),
                last_line: trimmed.to_string(),
            });
            bucket.push(cid);
            line_cluster[idx] = Some(cid);
        }
    }
    if !clusters.iter().any(|c| c.count >= 3) {
        return input.to_string();
    }
    let mut out = Vec::with_capacity(lines.len());
    for (idx, &line) in lines.iter().enumerate() {
        match line_cluster[idx] {
            Some(cid) if clusters[cid].count >= 3 => {
                let c = &clusters[cid];
                if idx == c.first_idx {
                    let tmpl = c.template.join(" ");
                    let first_short = truncate_inline(&c.first_line, 72);
                    let last_short = truncate_inline(&c.last_line, 72);
                    out.push(format!(
                        "{tmpl} (x{}, first=`{first_short}`, last=`{last_short}`)",
                        c.count
                    ));
                }
            }
            _ => out.push(line.to_string()),
        }
    }
    out.join("\n")
}

fn is_protected_log_line(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("error")
        || lower.starts_with("fatal")
        || lower.starts_with("panic")
        || lower.contains("panicked at")
        || lower.contains("failed")
        || lower.starts_with("test result:")
        || lower.starts_with("failures:")
        || trimmed.starts_with("diff --git ")
        || trimmed.starts_with("@@ ")
        || trimmed.starts_with("+++ ")
        || trimmed.starts_with("--- ")
        || trimmed.starts_with("--> ")
        || trimmed.starts_with("... (x")
        || trimmed.starts_with("[...")
}

fn normalize_drain_token(tok: &str) -> String {
    let stripped = tok.trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | ',' | ';'));
    if stripped.is_empty() {
        return tok.to_string();
    }
    if let Some((k, v)) = stripped.split_once('=')
        && !k.is_empty()
        && !v.is_empty()
        && is_variable_atom(v)
    {
        return format!("{k}=<*>");
    }
    if is_variable_atom(stripped) {
        "<*>".to_string()
    } else {
        tok.to_string()
    }
}

fn is_variable_atom(s: &str) -> bool {
    let bytes = s.as_bytes();
    if !bytes.iter().any(|b| b.is_ascii_digit()) {
        return false;
    }
    if s.chars().all(|c| {
        c.is_ascii_digit()
            || matches!(c, '.' | '-' | ':' | '/' | 'T' | 'Z' | '+' | '#' | '%' | ',')
    }) {
        return true;
    }
    if bytes[0].is_ascii_digit() && s.len() <= 14 {
        let digit_prefix = s
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .count();
        if matches!(
            &s[digit_prefix..],
            "ns" | "us" | "µs" | "ms" | "s" | "m" | "h" | "B" | "KB" | "MB" | "GB" | "KiB" | "MiB"
        ) {
            return true;
        }
    }
    s.len() >= 8
        && s.trim_start_matches("0x")
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn truncate_inline(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn save_spill_ticket_in(spill_dir: &Path, raw: &str) -> Option<String> {
    std::fs::create_dir_all(spill_dir).ok()?;
    let hash = fnv1a64(raw.as_bytes());
    let id = format!("s{:08x}", (hash & 0xFFFF_FFFF) as u32);
    let path = spill_dir.join(format!("{id}.log"));
    if path.is_file() {
        return Some(id);
    }
    std::fs::write(&path, raw.as_bytes()).ok()?;
    const MAX_SPILL_FILES: usize = 96;
    const MAX_SPILL_TOTAL_BYTES: u64 = 32 * 1024 * 1024;
    if let Ok(rd) = std::fs::read_dir(spill_dir) {
        let mut entries: Vec<(std::time::SystemTime, u64, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let meta = e.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), p))
            })
            .collect();
        let mut total_bytes: u64 = entries.iter().map(|(_, len, _)| *len).sum();
        if entries.len() > MAX_SPILL_FILES || total_bytes > MAX_SPILL_TOTAL_BYTES {
            entries.sort_by_key(|(mt, _, _)| *mt);
            let mut remaining = entries.len();
            for (_, len, old) in entries {
                if remaining <= MAX_SPILL_FILES && total_bytes <= MAX_SPILL_TOTAL_BYTES {
                    break;
                }
                if old == path {
                    continue;
                }
                if std::fs::remove_file(&old).is_ok() {
                    remaining = remaining.saturating_sub(1);
                    total_bytes = total_bytes.saturating_sub(len);
                }
            }
        }
    }
    Some(id)
}

fn cap_text_in(spill_dir: &Path, input: &str, max_chars: usize) -> String {
    let total = input.chars().count();
    if total <= max_chars {
        return input.to_string();
    }
    let head_len = (max_chars * 2) / 3;
    let tail_len = max_chars.saturating_sub(head_len).saturating_sub(80);
    let head: String = input.chars().take(head_len).collect();
    let tail: String = input
        .chars()
        .rev()
        .take(tail_len)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let omitted = total.saturating_sub(head_len + tail_len);
    let spill_hint = save_spill_ticket_in(spill_dir, input)
        .map(|id| format!("; completo en @spill:{id} · usa fs_read_range(path=\"@spill:{id}\")"))
        .unwrap_or_default();
    format!("{head}\n... [{omitted} chars omitidos{spill_hint}]\n{tail}")
}

pub fn filter_cli_output_in(
    spill_dir: &Path,
    command_hint: Option<&str>,
    raw: &str,
    max_chars: Option<usize>,
) -> FilteredOutput {
    let raw_bytes = raw.len();
    let cleaned = strip_ansi_and_cr(raw);
    let hint = command_hint.unwrap_or("").to_ascii_lowercase();
    let is_diff = hint.contains("git diff") || cleaned.starts_with("diff --git ");
    let processed = if hint.contains("cargo ")
        || cleaned.contains("test result:")
        || cleaned.contains("Compiling ")
        || cleaned.contains("error[E")
    {
        filter_cargo(&cleaned)
    } else if hint.contains("git status") {
        filter_git_status(&cleaned)
    } else if is_diff {
        filter_git_diff(&cleaned, 3_500)
    } else if hint.contains("go test")
        || cleaned.contains("=== RUN ")
        || cleaned.contains("--- PASS:")
    {
        filter_go_test(&cleaned)
    } else if hint.contains("tsc")
        || hint.contains("eslint")
        || hint.contains("ruff")
        || hint.contains("mypy")
        || hint.contains("pyright")
        || hint.contains("biome")
        || cleaned.contains("error TS")
    {
        filter_typecheck_lint(&cleaned)
    } else if hint.contains("npm test")
        || hint.contains("pytest")
        || hint.contains("vitest")
        || hint.contains("jest")
    {
        filter_js_py_tests(&cleaned)
    } else {
        cleaned
    };

    let folded = fold_stacktraces(&processed);
    let deduped = collapse_consecutive_duplicates(&folded);
    let templated = if is_diff {
        deduped
    } else {
        fold_log_templates(&deduped)
    };
    let cap = max_chars.unwrap_or(DEFAULT_MAX_CHARS);
    let text = cap_text_in(spill_dir, &templated, cap);
    let filtered_bytes = text.len();
    FilteredOutput {
        text,
        raw_bytes,
        filtered_bytes,
    }
}

fn paths_same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let trimmed = s.trim_end_matches('/');
        if cfg!(windows) {
            trimmed.to_ascii_lowercase()
        } else {
            trimmed.to_string()
        }
    };
    norm(a) == norm(b)
}

fn cleaned_path_excluding_dir(raw_path: Option<&std::ffi::OsStr>, exclude_dir: &Path) -> std::ffi::OsString {
    let Some(raw) = raw_path else {
        return std::ffi::OsString::new();
    };
    let kept: Vec<PathBuf> = std::env::split_paths(raw)
        .filter(|dir| !dir.as_os_str().is_empty() && !paths_same_dir(dir, exclude_dir))
        .collect();
    std::env::join_paths(kept).unwrap_or_default()
}

fn resolve_real_program_excluding_dir(
    program: &str,
    raw_path: Option<&std::ffi::OsStr>,
    exclude_dir: &Path,
) -> Option<PathBuf> {
    let p = Path::new(program);
    if p.components().count() > 1 {
        return p.is_file().then(|| p.to_path_buf());
    }
    let raw = raw_path?;
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ".com", ""]
    } else {
        &[""]
    };
    for dir in std::env::split_paths(raw) {
        if dir.as_os_str().is_empty() || paths_same_dir(&dir, exclude_dir) {
            continue;
        }
        for ext in exts {
            let candidate = if ext.is_empty() || program.to_ascii_lowercase().ends_with(ext) {
                dir.join(program)
            } else {
                dir.join(format!("{program}{ext}"))
            };
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(windows)]
fn is_disk_file_handle(stream: impl std::os::windows::io::AsHandle) -> bool {
    use std::os::windows::io::AsRawHandle as _;
    const FILE_TYPE_DISK: u32 = 0x0001;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileType(h_file: *mut std::ffi::c_void) -> u32;
    }
    let raw = stream.as_handle().as_raw_handle();
    !raw.is_null() && unsafe { GetFileType(raw) } == FILE_TYPE_DISK
}

fn writing_log_file() -> bool {
    #[cfg(unix)]
    fn regular(stream: impl std::os::fd::AsFd) -> bool {
        stream
            .as_fd()
            .try_clone_to_owned()
            .map(std::fs::File::from)
            .and_then(|f| f.metadata())
            .is_ok_and(|m| m.is_file())
    }
    #[cfg(windows)]
    fn regular(stream: impl std::os::windows::io::AsHandle) -> bool {
        is_disk_file_handle(stream)
    }
    #[cfg(not(any(unix, windows)))]
    fn regular<T>(_: T) -> bool {
        false
    }
    regular(std::io::stdout()) || regular(std::io::stderr())
}

fn append_token_saving_telemetry(app_dir: &Path, raw_bytes: usize, kept_bytes: usize, detail: &str) {
    let saved = raw_bytes.saturating_sub(kept_bytes);
    if saved < 256 {
        return;
    }
    let ts_utc = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let est_tokens = saved.div_ceil(4);
    let clipped: String = detail.chars().take(120).collect();
    let line = serde_json::json!({
        "kind": "token_saving",
        "ts_utc": ts_utc,
        "source": "cli_shim",
        "raw_bytes": raw_bytes,
        "kept_bytes": kept_bytes,
        "est_tokens_saved": est_tokens,
        "detail": clipped,
    })
    .to_string();
    let path = app_dir.join("telemetry.jsonl");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

/// Runs `<program> [args...]` with deterministic CLI output filtering (used by `cockpit-shim`).
pub fn run_cli_filter_exec(args: &[String]) -> i32 {
    let Some((prog, rest)) = args.split_first() else {
        eprintln!("Usage: cockpit-shim --filter-exec <program> [args...]");
        return 2;
    };
    let app_dir = crate::app_data_dir();
    let shim_dir = app_dir.join("cli_shims");
    let raw_path = std::env::var_os("PATH");
    let clean_path = cleaned_path_excluding_dir(raw_path.as_deref(), &shim_dir);
    let resolved = resolve_real_program_excluding_dir(prog, raw_path.as_deref(), &shim_dir)
        .unwrap_or_else(|| PathBuf::from(prog));

    let mut cmd = std::process::Command::new(&resolved);
    cmd.args(rest)
        .env("COCKPIT_FILTER_ACTIVE", "1")
        .env("PATH", &clean_path);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    if !should_filter_cli_command(prog, rest) || writing_log_file() {
        return cmd.status().map(|s| s.code().unwrap_or(1)).unwrap_or(127);
    }
    let Ok(output) = cmd.output() else {
        eprintln!("cockpit-shim: failed spawning `{}`", resolved.display());
        return 127;
    };
    let code = output.status.code().unwrap_or(1);
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let hint = format!("{prog} {}", rest.join(" "));
    let spill_dir = app_dir.join("spill");
    let filtered = filter_cli_output_in(&spill_dir, Some(&hint), &combined, Some(3_200));
    if filtered.saved_bytes() >= 256 {
        append_token_saving_telemetry(&app_dir, combined.len(), filtered.text.len(), &hint);
        if output.stdout.is_empty() && !output.stderr.is_empty() {
            eprint!("{}", filtered.text);
            if !filtered.text.ends_with('\n') {
                eprintln!();
            }
        } else {
            print!("{}", filtered.text);
            if !filtered.text.ends_with('\n') {
                println!();
            }
        }
    } else {
        let _ = std::io::stdout().write_all(&output.stdout);
        let _ = std::io::stderr().write_all(&output.stderr);
    }
    code
}
