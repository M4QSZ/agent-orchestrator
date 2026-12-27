//! Shared source-file budget for agent prompts, patches and completed turns.
use std::io::{self, BufRead, BufReader};
use std::path::Path;

pub const RULE: &str = "[Source size] Aim for 150 lines per source file. Above 150 review cohesion, \
above 300 separate independent responsibilities. Above 500 split or document a concrete technical \
reason in a comment in the first 30 lines (cockpit-size: followed by at least 5 words and 24 characters). \
Do not compress code to meet the limit.\n\n";

fn source(path: &Path) -> bool {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or_default();
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "rs" | "go" | "py" | "pyw" | "rb" | "php" | "java" | "kt" | "kts" | "swift"
            | "c" | "cpp" | "cc" | "cxx" | "h" | "hpp" | "cs" | "m" | "mm" | "scala"
            | "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "mts" | "cts" | "vue" | "svelte"
            | "html" | "htm" | "css" | "scss" | "sass" | "less" | "sql" | "lua" | "luau"
            | "sh" | "bash" | "zsh" | "ps1" | "psm1" | "dart" | "gd" | "ex" | "exs"
            | "applescript" | "iss" | "zig" | "jl" | "r" | "hs" | "fs" | "clj" | "pl"
    )
}

pub(crate) fn feedback(path: &Path, content: &str) -> &'static str {
    if !source(path) {
        return "";
    }
    match content.lines().take(501).count() {
        0..=150 => "",
        151..=300 => "\n[>150] Check that this file has one responsibility.",
        301..=500 => "\n[>300] Extract independent responsibilities before adding more code.",
        _ => "\n[>500] Verify that the cockpit-size justification still applies.",
    }
}

fn justified(line: &str) -> bool {
    let line = line.trim_start_matches('\u{feff}').trim_start();
    ["//!", "///", "//", "#", "--", "/*", "<!--", ";"].iter().any(|prefix| {
        let Some(reason) = line.strip_prefix(prefix).map(str::trim_start)
            .and_then(|s| s.strip_prefix("cockpit-size:")) else {
            return false;
        };
        let reason = reason.trim_end_matches("*/").trim_end_matches("-->").trim();
        reason.chars().count() >= 24
            && reason.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).count() >= 5
            && !["todo", "fixme", "tbd"].iter().any(|p| reason.to_ascii_lowercase().starts_with(p))
    })
}

fn validate(path: &Path, mut reader: impl BufRead) -> io::Result<()> {
    let mut buf = Vec::new();
    for n in 1..=501 {
        buf.clear();
        if reader.read_until(b'\n', &mut buf)? == 0 {
            return Ok(());
        }
        if n <= 30 && justified(&String::from_utf8_lossy(&buf)) {
            return Ok(());
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{} exceeds 500 lines. {}", path.display(), RULE.trim()),
    ))
}

pub(crate) fn write_checked(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> io::Result<()> {
    let path = path.as_ref();
    let data = data.as_ref();
    if source(path) {
        validate(path, data)?;
    }
    std::fs::write(path, data)
}

pub fn check_files<'a>(root: &Path, files: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
    let mut paths = files.into_iter().map(Path::new).filter(|p| source(p)).peekable();
    if paths.peek().is_none() {
        return Ok(());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    for path in paths {
        let abs = match root.join(path).canonicalize() {
            Ok(p) if p.starts_with(&root) && p.is_file() => p,
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let file = std::fs::File::open(abs).map_err(|e| format!("{}: {e}", path.display()))?;
        validate(path, BufReader::new(file)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
