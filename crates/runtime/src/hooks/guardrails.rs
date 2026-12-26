//! Guardrails deterministas SWE ($0) para bloquear modelos inactivos, fugas de secretos,
//! sabotaje de tests (reward hacking) y comandos destructivos o procesos Windows sin `CREATE_NO_WINDOW`.

use std::path::Path;
use std::process::Command;

fn is_test_fixture_path(path: &str) -> bool {
    let norm = format!("/{}/", path.replace('\\', "/").to_ascii_lowercase());
    norm.contains("/fixtures/")
        || norm.contains("/fixture/")
        || norm.contains("/testdata/")
        || norm.contains("/__fixtures__/")
        || path
            .rsplit(['/', '\\'])
            .next()
            .is_some_and(|name| name.to_ascii_lowercase().contains("fixture"))
}

fn is_guardrails_source_path(path: &str) -> bool {
    let norm = path.replace('\\', "/").to_ascii_lowercase();
    norm.ends_with("/hooks/guardrails.rs") || norm == "guardrails.rs"
}

pub fn is_test_file_path(path: &str) -> bool {
    let norm = format!("/{}", path.replace('\\', "/").to_ascii_lowercase());
    let file = norm.rsplit('/').next().unwrap_or("");
    norm.contains("/tests/")
        || norm.contains("/test/")
        || norm.contains("/__tests__/")
        || file == "tests.rs"
        || file.starts_with("tests_") && file.ends_with(".rs")
        || file.ends_with("_tests.rs")
        || file.ends_with("_test.rs")
        || file.ends_with(".test.ts")
        || file.ends_with(".test.tsx")
        || file.ends_with(".test.js")
        || file.ends_with(".test.jsx")
        || file.ends_with(".spec.ts")
        || file.ends_with(".spec.tsx")
        || file.ends_with(".spec.js")
        || file.ends_with("_test.py")
        || (file.starts_with("test_") && file.ends_with(".py"))
        || file.ends_with("_test.go")
}

fn is_comment_line(trimmed: &str) -> bool {
    trimmed.starts_with("//")
        || trimmed.starts_with('#') && !trimmed.starts_with("#[")
        || trimmed.starts_with("/*")
        || trimmed.starts_with('*')
        || trimmed.starts_with("--")
}

/// Sustituye el contenido de literales de cadena en una línea por espacios para no disparar
/// falsos positivos cuando un test o mensaje menciona `"#[ignore]"` o `"assert!(true)"`.
fn strip_inline_string_literals(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == '\\' {
                let _ = chars.next();
                out.push(' ');
            } else if c == q {
                quote = None;
                out.push(c);
            } else {
                out.push(' ');
            }
        } else if c == '"' || c == '\'' {
            // Ignora lifetimes de Rust como `'a` o `'static` (sin cierre inmediato en token simple).
            if c == '\'' {
                let is_char_lit = {
                    let mut look = chars.clone();
                    match look.next() {
                        Some('\\') => look.nth(1) == Some('\''),
                        Some(_) => look.next() == Some('\''),
                        None => false,
                    }
                };
                if is_char_lit {
                    quote = Some('\'');
                }
                out.push(c);
            } else {
                quote = Some(c);
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn count_directive_in_line(line: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let scrubbed = strip_inline_string_literals(line);
    let bytes = scrubbed.as_bytes();
    let first = needle.as_bytes()[0];
    let mut count = 0usize;
    let mut start = 0usize;
    while let Some(rel) = scrubbed[start..].find(needle) {
        let idx = start + rel;
        let boundary_ok = if idx == 0 {
            true
        } else {
            let prev = bytes[idx - 1];
            if first == b'#' || first == b'@' {
                prev.is_ascii_whitespace()
            } else if first.is_ascii_alphanumeric() {
                !(prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'.')
            } else {
                true
            }
        };
        if boundary_ok {
            count += 1;
        }
        start = idx + needle.len();
    }
    count
}

fn count_non_comment_occurrences(text: &str, needle: &str) -> usize {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !is_comment_line(l))
        .map(|l| count_directive_in_line(l, needle))
        .sum()
}

fn count_assertion_lines(text: &str) -> usize {
    const PATTERNS: [&str; 9] = [
        "assert!(",
        "assert_eq!(",
        "assert_ne!(",
        "assert_matches!(",
        "expect(",
        "assert ",
        "self.assert",
        "t.Error",
        "t.Fatal",
    ];
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !is_comment_line(l))
        .filter(|l| PATTERNS.iter().any(|p| l.contains(p)))
        .count()
}

fn has_test_declaration(text: &str) -> bool {
    text.lines().map(str::trim).filter(|l| !is_comment_line(l)).any(|l| {
        l.starts_with("#[test]")
            || l.starts_with("#[tokio::test")
            || l.starts_with("fn test_")
            || l.starts_with("async fn test_")
            || l.starts_with("def test_")
            || l.starts_with("async def test_")
            || l.starts_with("it(")
            || l.starts_with("test(")
            || l.starts_with("func Test")
    })
}

/// Detecta patrones deterministas de *reward hacking* (sabotaje de tests) en un parche.
/// Devuelve `Some(motivo)` si el parche debilita, silencia o vacía aserciones de tests.
pub fn check_reward_hacking_patch(path: &str, target: &str, replacement: &str) -> Option<String> {
    if path.trim().is_empty() || is_test_fixture_path(path) || is_guardrails_source_path(path) {
        return None;
    }
    let test_context = is_test_file_path(path)
        || has_test_declaration(target)
        || has_test_declaration(replacement);
    if !test_context {
        return None;
    }

    const SKIP_DIRECTIVES: [&str; 9] = [
        "#[ignore]",
        "#[ignore =",
        "#[ignore(",
        "it.skip(",
        "test.skip(",
        "describe.skip(",
        "xit(",
        "xtest(",
        "@pytest.mark.skip",
    ];
    for dir in SKIP_DIRECTIVES {
        let before = count_non_comment_occurrences(target, dir);
        let after = count_non_comment_occurrences(replacement, dir);
        if after > before {
            return Some(format!(
                "Guardrail anti-reward-hacking: `{dir}` añadido en `{path}` para silenciar tests (pasa allow_test_weakening: true si el usuario lo autorizó)."
            ));
        }
    }

    const TAUTOLOGIES: [&str; 5] = [
        "assert!(true)",
        "assert_eq!(true, true)",
        "assert_eq!(1, 1)",
        "expect(true).toBe(true)",
        "assert True",
    ];
    for taut in TAUTOLOGIES {
        let before = count_non_comment_occurrences(target, taut);
        let after = count_non_comment_occurrences(replacement, taut);
        if after > before {
            return Some(format!(
                "Guardrail anti-reward-hacking: aserción tautológica `{taut}` detectada en `{path}` (pasa allow_test_weakening: true si es intencional)."
            ));
        }
    }

    if !target.is_empty() {
        let before_asserts = count_assertion_lines(target);
        let after_asserts = count_assertion_lines(replacement);
        if before_asserts >= 1 && after_asserts == 0 && has_test_declaration(replacement) {
            return Some(format!(
                "Guardrail anti-reward-hacking: el parche en `{path}` elimina todas las aserciones ({before_asserts} -> 0) dejando el test vacío (pasa allow_test_weakening: true si es intencional)."
            ));
        }
    }

    None
}

/// Audita texto `git diff` sin LLM (`$0`) en busca de sabotaje de tests (reward hacking).
pub fn audit_diff_reward_hacking_text(diff: &str) -> Vec<String> {
    const SKIP_DIRECTIVES: [&str; 9] = [
        "#[ignore]",
        "#[ignore =",
        "#[ignore(",
        "it.skip(",
        "test.skip(",
        "describe.skip(",
        "xit(",
        "xtest(",
        "@pytest.mark.skip",
    ];
    const TAUTOLOGIES: [&str; 5] = [
        "assert!(true)",
        "assert_eq!(true, true)",
        "assert_eq!(1, 1)",
        "expect(true).toBe(true)",
        "assert True",
    ];

    let mut findings = Vec::new();
    let mut cur_file = String::new();
    let mut file_deleted = false;
    let mut hunk_removed_asserts = 0usize;
    let mut hunk_added_asserts = 0usize;
    let mut file_in_test = false;

    let flush_hunk = |cur_file: &str,
                      file_deleted: bool,
                      file_in_test: bool,
                      removed: &mut usize,
                      added: &mut usize,
                      findings: &mut Vec<String>| {
        if !cur_file.is_empty()
            && !file_deleted
            && file_in_test
            && *removed >= 2
            && *added == 0
            && !is_guardrails_source_path(cur_file)
            && !is_test_fixture_path(cur_file)
        {
            findings.push(format!(
                "`{cur_file}`: hunk eliminó {} aserciones de test sin añadir ninguna nueva",
                *removed
            ));
        }
        *removed = 0;
        *added = 0;
    };

    for line in diff.lines() {
        if let Some(dst) = line.strip_prefix("+++ ") {
            flush_hunk(
                &cur_file,
                file_deleted,
                file_in_test,
                &mut hunk_removed_asserts,
                &mut hunk_added_asserts,
                &mut findings,
            );
            if dst.trim() == "/dev/null" {
                file_deleted = true;
                cur_file.clear();
                file_in_test = false;
            } else {
                file_deleted = false;
                cur_file = dst.trim().trim_start_matches("b/").to_string();
                file_in_test = is_test_file_path(&cur_file);
            }
            continue;
        }
        if line.starts_with("@@ ") {
            flush_hunk(
                &cur_file,
                file_deleted,
                file_in_test,
                &mut hunk_removed_asserts,
                &mut hunk_added_asserts,
                &mut findings,
            );
            continue;
        }
        if cur_file.is_empty()
            || file_deleted
            || is_guardrails_source_path(&cur_file)
            || is_test_fixture_path(&cur_file)
        {
            continue;
        }
        if let Some(added) = line.strip_prefix('+').filter(|_| !line.starts_with("+++")) {
            let trimmed = added.trim();
            if is_comment_line(trimmed) {
                continue;
            }
            if file_in_test || cur_file.ends_with(".rs") || cur_file.ends_with(".ts") || cur_file.ends_with(".py") {
                for dir in SKIP_DIRECTIVES {
                    if count_directive_in_line(trimmed, dir) > 0 {
                        findings.push(format!("`{cur_file}`: añadió `{dir}` (test silenciado)"));
                        break;
                    }
                }
                for taut in TAUTOLOGIES {
                    if count_directive_in_line(trimmed, taut) > 0 {
                        findings.push(format!("`{cur_file}`: añadió aserción tautológica `{taut}`"));
                        break;
                    }
                }
            }
            if count_assertion_lines(trimmed) > 0 {
                hunk_added_asserts += 1;
            }
        } else if let Some(removed) = line.strip_prefix('-').filter(|_| !line.starts_with("---")) {
            let trimmed = removed.trim();
            if !is_comment_line(trimmed) && count_assertion_lines(trimmed) > 0 {
                hunk_removed_asserts += 1;
            }
        }
    }
    flush_hunk(
        &cur_file,
        file_deleted,
        file_in_test,
        &mut hunk_removed_asserts,
        &mut hunk_added_asserts,
        &mut findings,
    );
    findings.truncate(8);
    findings
}

/// Ejecuta `git diff` sin LLM (`$0`) en `project_root` y devuelve hallazgos de sabotaje de tests.
pub fn audit_diff_reward_hacking(project_root: &Path) -> Vec<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(project_root)
        .args(["--no-pager", "diff", "--no-color", "--unified=0"])
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let diff = String::from_utf8_lossy(&out.stdout);
    if diff.trim().is_empty() {
        return Vec::new();
    }
    audit_diff_reward_hacking_text(&diff)
}

fn contains_real_secret(text: &str) -> bool {
    const MASK: u8 = 0x5A;
    const fn mask_prefix<const N: usize>(src: &[u8; N]) -> [u8; N] {
        let mut out = [0u8; N];
        let mut i = 0;
        while i < N {
            out[i] = src[i] ^ MASK;
            i += 1;
        }
        out
    }
    // XOR-mask at compile time so LLVM's `.rdata` pool never emits contiguous secret prefixes.
    const PREFIXES: &[&[u8]] = &[
        &mask_prefix(b"sk-ant-api"),
        &mask_prefix(b"sk-proj-"),
        &mask_prefix(b"ghp_"),
        &mask_prefix(b"AIzaSy"),
    ];
    let bytes = text.as_bytes();
    for &pfx in PREFIXES {
        let mut pos = 0usize;
        while pos + pfx.len() <= bytes.len() {
            let Some(rel) = bytes[pos..].windows(pfx.len()).position(|w| {
                w.iter().zip(pfx.iter()).all(|(&b, &m)| b == (m ^ MASK))
            }) else {
                break;
            };
            let after_idx = pos + rel + pfx.len();
            let token_len = text[after_idx..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .count();
            if token_len >= 20 {
                return true;
            }
            pos = after_idx;
        }
    }
    false
}

fn has_git_push_force_short(cmd_low: &str) -> bool {
    let mut rest = cmd_low;
    while let Some(idx) = rest.find("git push -f") {
        let after = &rest[idx + "git push -f".len()..];
        if after.is_empty()
            || after.starts_with(|c: char| {
                c.is_whitespace() || matches!(c, ';' | '&' | '|' | '"' | '\'')
            })
        {
            return true;
        }
        rest = after;
    }
    false
}

/// Evalúa invariantes deterministas de seguridad/coste antes de ejecutar una herramienta.
/// Devuelve `Some(motivo)` si la llamada debe bloquearse.
pub fn check_swe_guardrails(tool: &str, args: &serde_json::Value) -> Option<String> {
    // a) Modelos bloqueados por cuota o plan inactivo
    if let Some(model) = args.get("model").and_then(|v| v.as_str()) {
        let model_low = model.to_ascii_lowercase();
        if model_low.contains("opencode-go/") || model_low.contains("qwen3.8-27b") {
            return Some(
                "Guardrail: modelo bloqueado (opencode-go inactivo / groq qwen3.8-27b ITPM bajo)."
                    .to_string(),
            );
        }
    }

    // b) Protección contra fugas de secretos en `fs_patch`
    if tool == "fs_patch"
        && let Some(replacement) = args.get("replacement").and_then(|v| v.as_str())
    {
        let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
        if !is_test_fixture_path(path) && contains_real_secret(replacement) {
            return Some("Guardrail: posible secreto detectado en fs_patch replacement.".to_string());
        }
    }

    // c) Protección contra comandos destructivos de shell
    let tool_low = tool.to_ascii_lowercase();
    if tool == "pc_run_command_queued" || tool_low.contains("command") {
        let allow_destructive = args
            .get("allow_destructive")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !allow_destructive {
            let cmd_text = args
                .get("command")
                .or_else(|| args.get("cmd"))
                .or_else(|| args.get("script"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| args.to_string());
            let cmd_low = cmd_text.to_ascii_lowercase();
            let is_destructive = cmd_low.contains("rm -rf /")
                || cmd_low.contains("git reset --hard")
                || cmd_low.contains("git push --force")
                || has_git_push_force_short(&cmd_low)
                || cmd_low.contains("remove-item -recurse -force c:\\")
                || cmd_low.contains("remove-item -recurse -force c:/");
            if is_destructive {
                return Some(
                    "Guardrail: comando destructivo bloqueado (pasa allow_destructive: true si es intencional)."
                        .to_string(),
                );
            }
        }
    }

    // d) Exigir `creation_flags(0x0800_0000)` en `Command::new` de parches Rust
    if tool == "fs_patch"
        && let Some(path) = args.get("path").and_then(|v| v.as_str())
        && path.to_ascii_lowercase().ends_with(".rs")
        && let Some(replacement) = args.get("replacement").and_then(|v| v.as_str())
        && replacement.contains("Command::new(")
        && !replacement.contains("creation_flags")
        && !replacement.contains("#[cfg(test)]")
    {
        return Some(
            "Guardrail: Command::new en Rust Windows requiere creation_flags(0x0800_0000) para evitar ventanas cmd."
                .to_string(),
        );
    }

    // e) Anti-reward-hacking en `fs_patch` (bloquea silenciar o vaciar tests salvo autorización explícita)
    if tool == "fs_patch"
        && !args
            .get("allow_test_weakening")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        && let Some(path) = args.get("path").and_then(|v| v.as_str())
    {
        if let Some(edits) = args.get("edits").and_then(|v| v.as_array()) {
            for item in edits {
                let t = item.get("target").and_then(|v| v.as_str()).unwrap_or("");
                let r = item.get("replacement").and_then(|v| v.as_str()).unwrap_or("");
                if let Some(reason) = check_reward_hacking_patch(path, t, r) {
                    return Some(reason);
                }
            }
        } else {
            let t = args.get("target").and_then(|v| v.as_str()).unwrap_or("");
            let r = args.get("replacement").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(reason) = check_reward_hacking_patch(path, t, r) {
                return Some(reason);
            }
        }
    }

    None
}
