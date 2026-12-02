//! Edición estructural por símbolo (`replace_symbol_body` y `extract_symbol_source`)
//! para ahorrar 50%–65% de tokens en agentes de código sin reimprimir archivos enteros.

use std::path::Path;

use super::symbols::{
    SymbolSpan, check_delimiter_balance, is_symbol_definition_line, symbol_ranges_for_file,
};

/// Resultado de reemplazar un símbolo por nombre en un archivo fuente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolEditResult {
    pub updated_source: String,
    pub start_line: usize,
    pub end_line: usize,
    pub replaced_lines: usize,
    pub new_lines: usize,
    pub signature: String,
}

/// Busca el rango exacto de un símbolo (función, struct, clase, método o trait) por nombre.
pub fn find_symbol_span(path: &Path, source: &str, symbol_name: &str) -> Result<SymbolSpan, String> {
    let name = symbol_name.trim();
    if name.is_empty() {
        return Err("El nombre del símbolo no puede estar vacío.".into());
    }
    let spans = symbol_ranges_for_file(path, source);
    let matches: Vec<SymbolSpan> = spans
        .into_iter()
        .filter(|span| is_symbol_definition_line(&span.signature, name))
        .collect();

    match matches.len() {
        0 => Err(format!(
            "No se encontró la definición del símbolo `{name}` en `{}`.",
            path.display()
        )),
        1 => Ok(matches.into_iter().next().unwrap()),
        n => Err(format!(
            "El símbolo `{name}` apareció {n} veces en `{}`; usa `fs_patch` o especifica un archivo más acotado.",
            path.display()
        )),
    }
}

/// Extrae únicamente el código fuente de un símbolo concreto (evitando leer el archivo completo).
pub fn extract_symbol_source(
    path: &Path,
    source: &str,
    symbol_name: &str,
) -> Result<(SymbolSpan, String), String> {
    let span = find_symbol_span(path, source, symbol_name)?;
    let lines: Vec<&str> = source.lines().collect();
    if span.start_line == 0 || span.end_line > lines.len() || span.start_line > span.end_line {
        return Err("Rango de líneas del símbolo fuera de los límites del archivo.".into());
    }
    let body = lines[(span.start_line - 1)..span.end_line].join("\n");
    Ok((span, body))
}

/// Reemplaza el bloque completo de un símbolo por nombre verificando el balance de delimitadores.
pub fn replace_symbol_body(
    path: &Path,
    source: &str,
    symbol_name: &str,
    new_symbol_code: &str,
) -> Result<SymbolEditResult, String> {
    let had_crlf = source.contains("\r\n");
    let src_lf = source.replace("\r\n", "\n");
    let repl_lf = new_symbol_code.replace("\r\n", "\n");
    let trimmed_repl = repl_lf.trim_end_matches('\n');
    if trimmed_repl.trim().is_empty() {
        return Err("El reemplazo del símbolo no puede estar vacío.".into());
    }

    let bal = check_delimiter_balance(trimmed_repl);
    if bal.brace_diff != 0 || bal.paren_diff != 0 {
        return Err(format!(
            "Delimitadores desbalanceados en el nuevo código de `{symbol_name}` (llaves {:+}, paréntesis {:+}).",
            bal.brace_diff, bal.paren_diff
        ));
    }

    let span = find_symbol_span(path, &src_lf, symbol_name)?;
    let lines: Vec<&str> = src_lf.lines().collect();
    if span.start_line == 0 || span.end_line > lines.len() {
        return Err("El rango del símbolo excede el archivo actual.".into());
    }

    let mut out: Vec<&str> = Vec::with_capacity(lines.len() + 16);
    out.extend_from_slice(&lines[..(span.start_line - 1)]);
    let new_lines_vec: Vec<&str> = trimmed_repl.lines().collect();
    let new_lines_count = new_lines_vec.len();
    out.extend_from_slice(&new_lines_vec);
    if span.end_line < lines.len() {
        out.extend_from_slice(&lines[span.end_line..]);
    }

    let mut joined = out.join("\n");
    if src_lf.ends_with('\n') {
        joined.push('\n');
    }
    if had_crlf {
        joined = joined.replace('\n', "\r\n");
    }

    Ok(SymbolEditResult {
        updated_source: joined,
        start_line: span.start_line,
        end_line: span.end_line,
        replaced_lines: span.end_line - span.start_line + 1,
        new_lines: new_lines_count,
        signature: span.signature,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_rust_function_by_symbol_name_preserving_neighbors() {
        let src = "fn alpha() -> i32 {\n    1\n}\n\nfn beta() -> i32 {\n    2\n}\n";
        let res = replace_symbol_body(
            Path::new("demo.rs"),
            src,
            "beta",
            "fn beta() -> i32 {\n    42\n}",
        )
        .unwrap();
        assert_eq!(res.start_line, 5);
        assert_eq!(res.end_line, 7);
        assert!(res.updated_source.contains("fn alpha() -> i32 {\n    1\n}"));
        assert!(res.updated_source.contains("fn beta() -> i32 {\n    42\n}"));
    }

    #[test]
    fn extracts_pub_crate_and_pub_in_rust_symbols() {
        let src = "pub(crate) struct ActivePalette {\n    pub(crate) is_dark: bool,\n}\n\nimpl Demo {\n    pub(in crate::app) fn render_card(&self) -> usize {\n        42\n    }\n}\n";
        let (span, body) = extract_symbol_source(Path::new("apply.rs"), src, "ActivePalette").unwrap();
        assert_eq!((span.start_line, span.end_line), (1, 3));
        assert!(body.contains("pub(crate) is_dark: bool"));

        let (fn_span, fn_body) = extract_symbol_source(Path::new("apply.rs"), src, "render_card").unwrap();
        assert_eq!((fn_span.start_line, fn_span.end_line), (6, 8));
        assert!(fn_body.contains("42"));
    }

    #[test]
    fn rejects_unbalanced_braces_in_symbol_replacement() {
        let src = "fn broken() {\n    let x = 1;\n}\n";
        let err = replace_symbol_body(
            Path::new("demo.rs"),
            src,
            "broken",
            "fn broken() {\n    let x = 2;",
        )
        .unwrap_err();
        assert!(err.contains("Delimitadores desbalanceados"));
    }
}
