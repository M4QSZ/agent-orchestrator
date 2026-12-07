//! Utilidades acotadas de Git para listar archivos modificados y parsear diffs.

use super::*;

pub(in crate::app) fn run_git_bounded(dir: &Path, args: &[&str], max_bytes: usize) -> Option<(String, bool)> {
    use std::io::Read;
    if !dir.ancestors().any(|p| p.join(".git").exists()) {
        return None;
    }
    let mut cmd = std::process::Command::new("git");
    cmd.arg("-C")
        .arg(dir)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let mut buf = Vec::new();
    let mut truncated = false;
    if let Some(mut stdout) = child.stdout.take() {
        let mut handle = stdout.by_ref().take((max_bytes + 1) as u64);
        let _ = handle.read_to_end(&mut buf);
        if buf.len() > max_bytes {
            buf.truncate(max_bytes);
            truncated = true;
            let _ = child.kill();
        }
    }
    let _ = child.wait();
    let text = String::from_utf8_lossy(&buf).to_string();
    (!text.trim().is_empty()).then_some((text, truncated))
}

pub(in crate::app) fn load_git_changed_files(dir: &Path) -> (Vec<DiffFileEntry>, Option<String>) {
    let mut map: std::collections::BTreeMap<String, DiffFileEntry> = std::collections::BTreeMap::new();
    if let Some((status_out, _)) = run_git_bounded(dir, &["status", "--porcelain=v1"], 128 * 1024) {
        for line in status_out.lines().take(240) {
            if line.len() < 4 {
                continue;
            }
            let Some(raw_path) = line.get(3..).map(str::trim) else {
                continue;
            };
            let path = raw_path
                .split(" -> ")
                .last()
                .unwrap_or(raw_path)
                .trim_matches('"')
                .replace('\\', "/");
            if path.is_empty() {
                continue;
            }
            map.entry(path.clone()).or_insert(DiffFileEntry {
                path,
                adds: 0,
                dels: 0,
                is_binary: false,
            });
        }
    }
    for args in [
        &["diff", "--numstat"][..],
        &["diff", "--cached", "--numstat"][..],
    ] {
        if let Some((numstat, _)) = run_git_bounded(dir, args, 128 * 1024) {
            for line in numstat.lines().take(240) {
                let mut parts = line.splitn(3, '\t');
                let (Some(a), Some(d), Some(p)) = (parts.next(), parts.next(), parts.next()) else {
                    continue;
                };
                let path = p.trim().trim_matches('"').replace('\\', "/");
                let entry = map.entry(path.clone()).or_insert(DiffFileEntry {
                    path,
                    adds: 0,
                    dels: 0,
                    is_binary: false,
                });
                if a == "-" || d == "-" {
                    entry.is_binary = true;
                } else {
                    entry.adds = entry.adds.saturating_add(a.parse::<usize>().unwrap_or(0));
                    entry.dels = entry.dels.saturating_add(d.parse::<usize>().unwrap_or(0));
                }
            }
        }
    }
    let files: Vec<DiffFileEntry> = map.into_values().take(160).collect();
    let note = if files.is_empty() {
        Some("Sin cambios pendientes en esta carpeta (o no es repo Git).".into())
    } else {
        None
    };
    (files, note)
}

pub(in crate::app) fn load_git_file_diff(dir: &Path, file_path: &str, max_lines: usize) -> (Vec<ParsedDiffLine>, bool) {
    let max_bytes = (max_lines.saturating_mul(220)).clamp(32 * 1024, 256 * 1024);
    let raw = run_git_bounded(dir, &["diff", "--no-color", "--unified=3", "--", file_path], max_bytes)
        .or_else(|| {
            run_git_bounded(
                dir,
                &["diff", "--cached", "--no-color", "--unified=3", "--", file_path],
                max_bytes,
            )
        });
    let (body, byte_trunc) = match raw {
        Some(pair) => pair,
        None => {
            // Untracked or new file: read a bounded preview safely (skip binary files).
            let full = dir.join(file_path);
            let Ok(meta) = std::fs::metadata(&full) else {
                return (Vec::new(), false);
            };
            if meta.is_dir() {
                return (
                    vec![ParsedDiffLine {
                        line_no: None,
                        kind: 4,
                        text: "(Carpeta sin seguimiento)".into(),
                    }],
                    false,
                );
            }
            let Ok(mut file) = std::fs::File::open(&full) else {
                return (Vec::new(), false);
            };
            use std::io::Read;
            let mut buf = Vec::new();
            let _ = file.by_ref().take(32 * 1024).read_to_end(&mut buf);
            if buf.iter().take(512).any(|&b| b == 0) {
                return (
                    vec![ParsedDiffLine {
                        line_no: None,
                        kind: 4,
                        text: "(Archivo binario omitido para evitar lag)".into(),
                    }],
                    false,
                );
            }
            let txt = String::from_utf8_lossy(&buf).to_string();
            let mut out = Vec::new();
            for (i, line) in txt.lines().take(max_lines).enumerate() {
                out.push(ParsedDiffLine {
                    line_no: Some(i + 1),
                    kind: 1,
                    text: format!("+{}", clip_chars(line, 180)),
                });
            }
            let trunc = txt.lines().count() > max_lines || meta.len() > 32 * 1024;
            return (out, trunc);
        }
    };

    let mut out = Vec::with_capacity(max_lines.min(256));
    let mut cur_new_line: usize = 0;
    let mut line_trunc = byte_trunc;
    for line in body.lines() {
        if out.len() >= max_lines {
            line_trunc = true;
            break;
        }
        let clipped = clip_chars(line, 180);
        if line.starts_with("@@") {
            if let Some(plus) = line.split('+').nth(1)
                && let Some(num_str) = plus.split(|c: char| !c.is_ascii_digit()).next()
                && let Ok(n) = num_str.parse::<usize>()
            {
                cur_new_line = n.saturating_sub(1);
            }
            out.push(ParsedDiffLine { line_no: None, kind: 3, text: clipped });
        } else if line.starts_with("---")
            || line.starts_with("+++")
            || line.starts_with("diff --git")
            || line.starts_with("index ")
        {
            out.push(ParsedDiffLine { line_no: None, kind: 4, text: clipped });
        } else if line.starts_with('+') {
            cur_new_line = cur_new_line.saturating_add(1);
            out.push(ParsedDiffLine { line_no: Some(cur_new_line), kind: 1, text: clipped });
        } else if line.starts_with('-') {
            out.push(ParsedDiffLine { line_no: Some(cur_new_line.max(1)), kind: 2, text: clipped });
        } else {
            cur_new_line = cur_new_line.saturating_add(1);
            out.push(ParsedDiffLine { line_no: Some(cur_new_line), kind: 0, text: clipped });
        }
    }
    (out, line_trunc)
}

/// Fenced ``` / ~~~ blocks of a markdown reply as `(lang, code)`. An unclosed block at the
/// end (still streaming or cut) is kept too.
pub(in crate::app) fn fenced_blocks(markdown: &str) -> Vec<(Option<String>, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(String, Option<String>, Vec<&str>)> = None;
    for line in markdown.lines() {
        let trimmed = line.trim_start();
        let fence = ["```", "~~~"].into_iter().find(|f| trimmed.starts_with(f));
        match (&mut open, fence) {
            (None, Some(fence)) => {
                let Some(fence_ch) = fence.chars().next() else {
                    continue;
                };
                let marker = trimmed.chars().take_while(|c| *c == fence_ch).collect::<String>();
                let lang = trimmed.get(marker.len()..).unwrap_or("").trim();
                open = Some((marker, (!lang.is_empty()).then(|| lang.to_string()), Vec::new()));
            }
            (Some((marker, _, _)), Some(_))
                if trimmed.trim_end() == marker.as_str()
                    || trimmed
                        .strip_prefix(marker.as_str())
                        .is_some_and(|rest| rest.trim().is_empty()) =>
            {
                if let Some((_, lang, lines)) = open.take() {
                    blocks.push((lang, lines.join("\n")));
                }
            }
            (Some((_, _, lines)), _) => lines.push(line),
            (None, None) => {}
        }
    }
    if let Some((_, lang, lines)) = open
        && !lines.is_empty()
    {
        blocks.push((lang, lines.join("\n")));
    }
    blocks.retain(|(_, code)| !code.trim().is_empty());
    blocks
}
