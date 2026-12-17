//! Pipeline principal de filtrado CLI, limpieza ANSI/CR y plegado de stacktraces.

use super::drain::fold_log_templates;
use super::parsers::{
    filter_cargo, filter_git_diff, filter_git_status, filter_go_test, filter_js_py_tests,
    filter_typecheck_lint,
};
use super::spill::cap_text;

/// Límite predeterminado de caracteres devueltos al modelo por salida CLI filtrada.
pub const DEFAULT_MAX_CHARS: usize = 2_400;

/// Resultado del filtrado determinista de salida CLI con métricas de ahorro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilteredOutput {
    pub text: String,
    pub raw_bytes: usize,
    pub filtered_bytes: usize,
}

impl FilteredOutput {
    /// Devuelve los bytes ahorrados respecto a la salida bruta original.
    pub fn saved_bytes(&self) -> usize {
        self.raw_bytes.saturating_sub(self.filtered_bytes)
    }
}

/// Filtra stdout/stderr bruto usando pistas del comando o heurísticas de contenido.
pub fn filter_cli_output(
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
    let text = cap_text(&templated, cap);
    let filtered_bytes = text.len();

    FilteredOutput {
        text,
        raw_bytes,
        filtered_bytes,
    }
}

/// Elimina secuencias ANSI y sobrescrituras de barras de progreso con retorno de carro `\r`.
pub(super) fn strip_ansi_and_cr(input: &str) -> String {
    let mut parser = orchestrator_core::AnsiParser::new();
    let mut out = String::with_capacity(input.len());
    for line in input.split('\n') {
        let last_seg = line.rsplit('\r').next().unwrap_or(line);
        let plain: String = parser
            .parse_chunk(last_seg)
            .into_iter()
            .map(|s| s.text)
            .collect();
        out.push_str(plain.trim_end());
        out.push('\n');
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// Pliega frames de librerías externas (`std::`, `core::`, `tokio::`, `node_modules/`,
/// `site-packages/`) conservando intactos los frames del workspace y cabeceras de error/panic.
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
