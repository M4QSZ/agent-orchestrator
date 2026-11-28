//! Git Publish 2.0 y Multibuffer Review (puro Rust, multiplataforma Win/Linux/macOS):
//!
//! - Particionado real `Staged / Unstaged / Untracked` + stage/unstage selectivo por archivo.
//! - Commit, Push y creación de PR (incluyendo `Draft PR`) desde **cualquier rama** (normal o worktree).
//! - Generador determinista `$0` de borrador de título/cuerpo de Commit/PR desde el diff real.
//! - Extracción plana de hunks (`MultibufferHunk`) para revisión en un solo scroll.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::git::{current_branch, git_output, hidden_cmd, is_git_repo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitFileSection {
    Staged,
    Unstaged,
    Untracked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitStatusEntry {
    pub path: String,
    pub section: GitFileSection,
    pub status_code: String,
    pub additions: usize,
    pub deletions: usize,
    pub is_binary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrDraft {
    pub branch: String,
    pub base_branch: String,
    pub title: String,
    pub body: String,
    pub staged_count: usize,
    pub unstaged_count: usize,
    pub untracked_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultibufferHunk {
    pub file: String,
    pub header: String,
    pub body_lines: Vec<String>,
    pub additions: usize,
    pub deletions: usize,
}

fn parse_numstat_map(raw: &str) -> HashMap<String, (usize, usize, bool)> {
    let mut map = HashMap::new();
    for line in raw.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(a), Some(d), Some(p)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let path = p.trim().trim_matches('"').replace('\\', "/");
        if a == "-" || d == "-" {
            map.insert(path, (0, 0, true));
        } else {
            map.insert(
                path,
                (
                    a.parse::<usize>().unwrap_or(0),
                    d.parse::<usize>().unwrap_or(0),
                    false,
                ),
            );
        }
    }
    map
}

/// Lista todos los cambios del repo separados estrictamente en `Staged`, `Unstaged` y `Untracked`.
pub fn list_partitioned_status(dir: &Path) -> Result<Vec<GitStatusEntry>, String> {
    let root = is_git_repo(dir).ok_or_else(|| "La carpeta actual no es un repositorio Git.".to_string())?;
    let status_out = git_output(&root, &["status", "--porcelain=v1", "-uall"])?;
    let staged_stats = parse_numstat_map(
        &git_output(&root, &["diff", "--cached", "--numstat"]).unwrap_or_default(),
    );
    let unstaged_stats =
        parse_numstat_map(&git_output(&root, &["diff", "--numstat"]).unwrap_or_default());

    let mut entries = Vec::new();
    for line in status_out.lines().take(400) {
        if line.len() < 4 {
            continue;
        }
        let bytes = line.as_bytes();
        let idx_ch = bytes[0] as char;
        let wt_ch = bytes[1] as char;
        let raw_path = line[3..].trim();
        let path = raw_path
            .split(" -> ")
            .last()
            .unwrap_or(raw_path)
            .trim_matches('"')
            .replace('\\', "/");
        if path.is_empty() {
            continue;
        }
        if idx_ch == '?' && wt_ch == '?' {
            entries.push(GitStatusEntry {
                path,
                section: GitFileSection::Untracked,
                status_code: "??".into(),
                additions: 0,
                deletions: 0,
                is_binary: false,
            });
            continue;
        }
        if idx_ch != ' ' {
            let (adds, dels, bin) = staged_stats.get(&path).copied().unwrap_or((0, 0, false));
            entries.push(GitStatusEntry {
                path: path.clone(),
                section: GitFileSection::Staged,
                status_code: idx_ch.to_string(),
                additions: adds,
                deletions: dels,
                is_binary: bin,
            });
        }
        if wt_ch != ' ' {
            let (adds, dels, bin) = unstaged_stats.get(&path).copied().unwrap_or((0, 0, false));
            entries.push(GitStatusEntry {
                path,
                section: GitFileSection::Unstaged,
                status_code: wt_ch.to_string(),
                additions: adds,
                deletions: dels,
                is_binary: bin,
            });
        }
    }
    Ok(entries)
}

pub fn stage_file(dir: &Path, rel_path: &str) -> Result<(), String> {
    let root = is_git_repo(dir).ok_or_else(|| "No es un repositorio Git.".to_string())?;
    let _ = git_output(&root, &["add", "--", rel_path])?;
    Ok(())
}

pub fn unstage_file(dir: &Path, rel_path: &str) -> Result<(), String> {
    let root = is_git_repo(dir).ok_or_else(|| "No es un repositorio Git.".to_string())?;
    // Soporta repos sin primer commit (fallback a `git rm --cached`).
    if git_output(&root, &["reset", "HEAD", "--", rel_path]).is_err() {
        let _ = git_output(&root, &["rm", "--cached", "--", rel_path])?;
    }
    Ok(())
}

pub fn stage_all(dir: &Path) -> Result<(), String> {
    let root = is_git_repo(dir).ok_or_else(|| "No es un repositorio Git.".to_string())?;
    let _ = git_output(&root, &["add", "-A"])?;
    Ok(())
}

/// Detecta rama base remota (`main` o `master`) con fallback a `main`.
pub fn detect_default_base_branch(repo_root: &Path) -> String {
    if let Ok(raw) = git_output(repo_root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]) {
        if let Some(b) = raw.trim().strip_prefix("origin/")
            && !b.is_empty()
        {
            return b.to_string();
        }
    }
    for cand in ["main", "master"] {
        if git_output(repo_root, &["rev-parse", "--verify", cand]).is_ok() {
            return cand.to_string();
        }
    }
    "main".into()
}

/// Genera un borrador editable `$0` de título y descripción de Commit/PR desde el estado Git actual.
pub fn draft_commit_and_pr_from_diff(dir: &Path) -> Result<PrDraft, String> {
    let root = is_git_repo(dir).ok_or_else(|| "La carpeta actual no es un repositorio Git.".to_string())?;
    let branch = current_branch(&root).unwrap_or_else(|| "HEAD".into());
    let base_branch = detect_default_base_branch(&root);
    let entries = list_partitioned_status(&root)?;
    let staged_count = entries.iter().filter(|e| e.section == GitFileSection::Staged).count();
    let unstaged_count = entries.iter().filter(|e| e.section == GitFileSection::Unstaged).count();
    let untracked_count = entries.iter().filter(|e| e.section == GitFileSection::Untracked).count();

    let scope = entries
        .first()
        .and_then(|e| e.path.split('/').next())
        .filter(|s| !s.is_empty() && !s.contains('.'))
        .unwrap_or("repo");
    let total_adds: usize = entries.iter().map(|e| e.additions).sum();
    let total_dels: usize = entries.iter().map(|e| e.deletions).sum();

    let title = if entries.is_empty() {
        format!("chore({scope}): sync branch {branch}")
    } else if entries.len() == 1 {
        let name = entries[0].path.rsplit('/').next().unwrap_or(&entries[0].path);
        format!("feat({scope}): update {name}")
    } else {
        format!(
            "feat({scope}): update {} files (+{total_adds}/-{total_dels})",
            entries.len()
        )
    };

    let mut body = String::from("## Resumen\n\n");
    body.push_str(&format!(
        "- Rama: `{branch}` → `{base_branch}`\n- Cambios: {staged_count} staged · {unstaged_count} unstaged · {untracked_count} nuevos (+{total_adds}/-{total_dels})\n\n## Archivos modificados\n"
    ));
    for e in entries.iter().take(25) {
        let sec = match e.section {
            GitFileSection::Staged => "staged",
            GitFileSection::Unstaged => "unstaged",
            GitFileSection::Untracked => "new",
        };
        body.push_str(&format!(
            "- `[{} · {}]` `{}` (+{}/-{})\n",
            e.status_code, sec, e.path, e.additions, e.deletions
        ));
    }
    if entries.len() > 25 {
        body.push_str(&format!("- … y {} archivo(s) más.\n", entries.len() - 25));
    }

    Ok(PrDraft {
        branch,
        base_branch,
        title,
        body,
        staged_count,
        unstaged_count,
        untracked_count,
    })
}

/// Hace commit (y opcionalmente `git push -u origin HEAD`) desde cualquier rama o worktree.
pub fn commit_and_push(
    dir: &Path,
    message: &str,
    stage_all_if_nothing_staged: bool,
    push: bool,
) -> Result<String, String> {
    let root = is_git_repo(dir).ok_or_else(|| "La carpeta actual no es un repositorio Git.".to_string())?;
    let msg = message.trim();
    if msg.is_empty() {
        return Err("Escribe un mensaje de commit antes de publicar.".into());
    }
    let staged_before = git_output(&root, &["diff", "--cached", "--name-only"]).unwrap_or_default();
    if staged_before.trim().is_empty() {
        if stage_all_if_nothing_staged {
            stage_all(&root)?;
        } else {
            return Err("No hay archivos en Staged. Marca archivos o activa stage automático.".into());
        }
    }
    let commit_out = git_output(&root, &["commit", "-m", msg])?;
    let mut summary = commit_out.lines().next().unwrap_or("Commit creado.").trim().to_string();
    if push {
        let branch = current_branch(&root).unwrap_or_else(|| "HEAD".into());
        git_output(&root, &["push", "-u", "origin", &branch])?;
        summary.push_str(&format!(" · Push enviado a `origin/{branch}`."));
    }
    Ok(summary)
}

/// Crea un Pull Request (normal o `Draft PR`) desde cualquier rama usando GitHub CLI (`gh`).
pub fn create_pr_from_any_branch(
    dir: &Path,
    title: &str,
    body: &str,
    base_branch: Option<&str>,
    draft: bool,
) -> Result<String, String> {
    let root = is_git_repo(dir).ok_or_else(|| "La carpeta actual no es un repositorio Git.".to_string())?;
    let branch = current_branch(&root)
        .ok_or_else(|| "HEAD está desacoplado; cambia a una rama antes de crear un PR.".to_string())?;
    let base = base_branch
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| detect_default_base_branch(&root));
    if branch == base {
        return Err(format!(
            "Estás sobre la rama base `{base}`. Crea una rama o worktree antes de abrir un PR."
        ));
    }
    let title = title.trim();
    if title.is_empty() {
        return Err("El título del PR no puede estar vacío.".into());
    }
    // Asegura que la rama esté publicada en origin antes de llamar a `gh pr create`.
    git_output(&root, &["push", "-u", "origin", &branch])?;

    let mut args = vec![
        "pr",
        "create",
        "--base",
        base.as_str(),
        "--head",
        branch.as_str(),
        "--title",
        title,
        "--body",
        body,
    ];
    if draft {
        args.push("--draft");
    }
    let out = hidden_cmd("gh", &root)
        .args(&args)
        .output()
        .map_err(|e| format!("No se pudo ejecutar `gh` (instala GitHub CLI): {e}"))?;
    if out.status.success() {
        let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if url.is_empty() {
            format!("PR{} creado para `{branch}`.", if draft { " (Draft)" } else { "" })
        } else {
            url
        })
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "gh pr create falló.".into()
        } else {
            err
        })
    }
}

/// Parsea todos los hunks del diff del repositorio en una lista plana para Multibuffer Review.
pub fn load_multibuffer_hunks(dir: &Path, max_hunks: usize) -> Result<Vec<MultibufferHunk>, String> {
    let root = is_git_repo(dir).ok_or_else(|| "La carpeta actual no es un repositorio Git.".to_string())?;
    let raw = git_output(&root, &["diff", "--no-color", "--unified=3"]).unwrap_or_default();
    Ok(parse_multibuffer_hunks(&raw, max_hunks.clamp(1, 200)))
}

pub fn parse_multibuffer_hunks(raw_diff: &str, max_hunks: usize) -> Vec<MultibufferHunk> {
    let mut hunks = Vec::new();
    let mut current_file = String::new();
    let mut cur_header: Option<String> = None;
    let mut cur_lines: Vec<String> = Vec::new();
    let mut cur_adds = 0usize;
    let mut cur_dels = 0usize;

    let flush = |hunks: &mut Vec<MultibufferHunk>,
                 file: &str,
                 header: &mut Option<String>,
                 lines: &mut Vec<String>,
                 adds: &mut usize,
                 dels: &mut usize| {
        if let Some(h) = header.take()
            && !file.is_empty()
            && hunks.len() < max_hunks
        {
            hunks.push(MultibufferHunk {
                file: file.to_string(),
                header: h,
                body_lines: std::mem::take(lines),
                additions: *adds,
                deletions: *dels,
            });
        }
        lines.clear();
        *adds = 0;
        *dels = 0;
    };

    for line in raw_diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            flush(
                &mut hunks,
                &current_file,
                &mut cur_header,
                &mut cur_lines,
                &mut cur_adds,
                &mut cur_dels,
            );
            if hunks.len() >= max_hunks {
                break;
            }
            current_file = rest
                .split(" b/")
                .last()
                .unwrap_or("")
                .trim_matches('"')
                .to_string();
        } else if line.starts_with("@@") {
            flush(
                &mut hunks,
                &current_file,
                &mut cur_header,
                &mut cur_lines,
                &mut cur_adds,
                &mut cur_dels,
            );
            if hunks.len() >= max_hunks {
                break;
            }
            cur_header = Some(line.to_string());
        } else if cur_header.is_some()
            && !line.starts_with("--- ")
            && !line.starts_with("+++ ")
        {
            if line.starts_with('+') {
                cur_adds += 1;
            } else if line.starts_with('-') {
                cur_dels += 1;
            }
            if cur_lines.len() < 120 {
                cur_lines.push(line.to_string());
            }
        }
    }
    flush(
        &mut hunks,
        &current_file,
        &mut cur_header,
        &mut cur_lines,
        &mut cur_adds,
        &mut cur_dels,
    );
    hunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multibuffer_hunks_across_multiple_files() {
        let diff = "\
diff --git a/src/a.rs b/src/a.rs
--- a/src/a.rs
+++ b/src/a.rs
@@ -1,2 +1,3 @@
 fn a() {}
+fn b() {}
diff --git a/src/c.rs b/src/c.rs
--- a/src/c.rs
+++ b/src/c.rs
@@ -10,2 +10,1 @@
-let old = 1;
 let keep = 2;
";
        let hunks = parse_multibuffer_hunks(diff, 20);
        assert_eq!(hunks.len(), 2);
        assert_eq!(hunks[0].file, "src/a.rs");
        assert_eq!(hunks[0].additions, 1);
        assert_eq!(hunks[1].file, "src/c.rs");
        assert_eq!(hunks[1].deletions, 1);
    }

    #[test]
    fn partitions_staged_unstaged_and_untracked_in_temp_git_repo() {
        let dir = std::env::temp_dir().join(format!("cockpit_pub_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        git_output(&dir, &["init"]).unwrap();
        git_output(&dir, &["config", "user.email", "test@cockpit.local"]).unwrap();
        git_output(&dir, &["config", "user.name", "Cockpit Test"]).unwrap();
        std::fs::write(dir.join("base.txt"), "hello\n").unwrap();
        git_output(&dir, &["add", "base.txt"]).unwrap();
        git_output(&dir, &["commit", "-m", "init"]).unwrap();

        std::fs::write(dir.join("staged.txt"), "one\n").unwrap();
        stage_file(&dir, "staged.txt").unwrap();
        std::fs::write(dir.join("base.txt"), "hello\nworld\n").unwrap();
        std::fs::write(dir.join("new_file.txt"), "untracked\n").unwrap();

        let entries = list_partitioned_status(&dir).unwrap();
        assert!(entries.iter().any(|e| e.path == "staged.txt" && e.section == GitFileSection::Staged));
        assert!(entries.iter().any(|e| e.path == "base.txt" && e.section == GitFileSection::Unstaged));
        assert!(entries.iter().any(|e| e.path == "new_file.txt" && e.section == GitFileSection::Untracked));

        let draft = draft_commit_and_pr_from_diff(&dir).unwrap();
        assert_eq!(draft.staged_count, 1);
        assert_eq!(draft.unstaged_count, 1);
        assert_eq!(draft.untracked_count, 1);

        unstage_file(&dir, "staged.txt").unwrap();
        let after = list_partitioned_status(&dir).unwrap();
        assert!(!after.iter().any(|e| e.path == "staged.txt" && e.section == GitFileSection::Staged));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
