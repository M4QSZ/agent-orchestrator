//! Private Git index: captures dirty + untracked source without altering the user's index or HEAD.
//! Undo refuses to overwrite edits made after the turn. Binary files are handled by Git.
// cockpit-size: Private index operations and tests share Git state and safety invariants; task scope forbids new modules.
use crate::skills::app_data_dir;
use serde::{Deserialize, Serialize};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const GIT_CHECKPOINT_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub run_id: String,
    pub thread_id: String,
    pub root: PathBuf,
    pub before: String,
    pub after: Option<String>,
    pub restored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_kind: Option<orchestrator_core::AgentKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_class: Option<crate::router::TaskClass>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GreenSnapshot {
    pub run_id: String,
    pub root: PathBuf,
    pub tree: String,
    pub verified_by: String,
    pub ts_utc: i64,
}

fn git(root: &Path, index: Option<&Path>, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "true")
        .env("GCM_INTERACTIVE", "never");
    if let Some(index) = index {
        cmd.env("GIT_INDEX_FILE", index);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let out_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut p) = stdout_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut p) = stderr_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let started = Instant::now();
    let deadline = started + GIT_CHECKPOINT_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_reader.join();
                    let _ = err_reader.join();
                    return Err(format!(
                        "git {} excedió el timeout ({}s)",
                        args.first().copied().unwrap_or(""),
                        GIT_CHECKPOINT_TIMEOUT.as_secs()
                    ));
                }
                let elapsed = started.elapsed();
                let delay = if elapsed < Duration::from_millis(20) { 2 } else if elapsed < Duration::from_millis(100) { 5 } else { 15 };
                std::thread::sleep(Duration::from_millis(delay));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_reader.join();
                let _ = err_reader.join();
                return Err(e.to_string());
            }
        }
    };
    let stdout = out_reader.join().unwrap_or_default();
    let stderr = err_reader.join().unwrap_or_default();
    if status.success() {
        Ok(stdout)
    } else {
        Err(String::from_utf8_lossy(&stderr).into())
    }
}

fn find_git_root_fast(start: &Path) -> Option<PathBuf> {
    let mut cur = if start.is_dir() {
        start.to_path_buf()
    } else {
        start.parent()?.to_path_buf()
    };
    loop {
        if cur.join(".git").exists() {
            return Some(cur);
        }
        if !cur.pop() {
            return None;
        }
    }
}

fn is_disallowed_checkpoint_root(dir: &Path) -> bool {
    let norm = |p: &Path| {
        let c = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        c.to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_ascii_lowercase()
    };
    let target = norm(dir);
    if target.is_empty() || target.len() <= 3 {
        // `/` or `c:` drive root
        return true;
    }
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        && norm(&home) == target
    {
        return true;
    }
    let app_dir = norm(&app_data_dir());
    if !app_dir.is_empty() && (target == app_dir || target.starts_with(&format!("{app_dir}/"))) {
        return true;
    }
    false
}

fn repo_index_hash(root: &Path) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in root.to_string_lossy().as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn with_worktree_index<T>(
    root: &Path,
    action: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let cp_dir = app_data_dir().join("checkpoints");
    std::fs::create_dir_all(&cp_dir).map_err(|e| e.to_string())?;
    let persistent = cp_dir.join(format!("index-{:016x}", repo_index_hash(root)));
    let persistent_ok = (|| -> Result<(), String> {
        if !persistent.is_file() {
            git(root, Some(&persistent), &["read-tree", "--empty"])?;
        }
        // Incremental update against the persistent per-repo index avoids re-hashing unchanged files.
        git(root, Some(&persistent), &["add", "-A", "--", "."])?;
        Ok(())
    })()
    .is_ok();
    if persistent_ok {
        return action(&persistent);
    }
    // Fallback to an isolated temp index if the persistent index is locked by a parallel run or corrupt.
    let index = cp_dir.join(format!("index-{}", uuid_name()));
    let result = (|| {
        git(root, Some(&index), &["read-tree", "--empty"])?;
        git(root, Some(&index), &["add", "-A", "--", "."])?;
        action(&index)
    })();
    let _ = std::fs::remove_file(index);
    result
}

fn tree(root: &Path) -> Result<String, String> {
    with_worktree_index(root, |index| {
        Ok(String::from_utf8_lossy(&git(root, Some(index), &["write-tree"])?)
            .trim()
            .to_string())
    })
}

fn repo_root(root: &Path) -> Result<PathBuf, String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    static REPO_ROOT_CACHE: OnceLock<Mutex<HashMap<PathBuf, PathBuf>>> = OnceLock::new();

    // Fast pure-Rust `.git` lookup avoids spawning `/usr/bin/git` on macOS without Xcode CLT
    // and never scans `$HOME` / `/` (which triggers TCC dialogs and hangs).
    let candidate = find_git_root_fast(root)
        .ok_or_else(|| "Sin repositorio Git en la carpeta actual".to_string())?;
    if is_disallowed_checkpoint_root(&candidate) {
        return Err("Checkpoint omitido en carpeta HOME/raíz".into());
    }
    if !cfg!(test)
        && let Ok(cache) = REPO_ROOT_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock()
        && let Some(cached) = cache.get(&candidate)
        && cached.join(".git").exists()
    {
        return Ok(cached.clone());
    }
    let repo = git(&candidate, None, &["rev-parse", "--show-toplevel"])?;
    let resolved = PathBuf::from(String::from_utf8_lossy(&repo).trim());
    if is_disallowed_checkpoint_root(&resolved) {
        return Err("Checkpoint omitido en carpeta HOME/raíz".into());
    }
    if !cfg!(test)
        && let Ok(mut cache) = REPO_ROOT_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock()
    {
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(candidate, resolved.clone());
    }
    Ok(resolved)
}
fn uuid_name() -> String {
    orchestrator_core::AgentId::new().to_string()
}
fn validate_run_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("Identificador de ejecución inválido.".into());
    }
    Ok(())
}

fn file(id: &str) -> Result<PathBuf, String> {
    validate_run_id(id)?;
    Ok(app_data_dir()
        .join("checkpoints")
        .join(format!("{id}.json")))
}

fn save(cp: &Checkpoint) -> Result<(), String> {
    let path = file(&cp.run_id)?;
    let result = crate::workspace_state::atomic_write_bytes(
        &path,
        &serde_json::to_vec(cp).map_err(|e| e.to_string())?,
    );
    if result.is_ok() {
        invalidate_checkpoint_index();
    }
    result
}

pub fn begin(root: &Path, run_id: &str, thread_id: &str) -> Result<Checkpoint, String> {
    begin_with_meta(root, run_id, thread_id, None, None, None)
}

pub fn begin_with_meta(
    root: &Path,
    run_id: &str,
    thread_id: &str,
    agent_kind: Option<orchestrator_core::AgentKind>,
    model_id: Option<String>,
    task_class: Option<crate::router::TaskClass>,
) -> Result<Checkpoint, String> {
    validate_run_id(run_id)?;
    // Do not automatically create a repository: the user may intentionally work without Git.
    let root = repo_root(root)?;
    let cp = Checkpoint {
        run_id: run_id.into(),
        thread_id: thread_id.into(),
        before: tree(&root)?,
        root,
        after: None,
        restored: false,
        agent_kind,
        model_id,
        task_class,
    };
    // Protect trees from Git garbage collection; no commits or user branch mutations.
    git(
        &cp.root,
        None,
        &[
            "update-ref",
            &format!("refs/cockpit/{run_id}/before"),
            &cp.before,
        ],
    )?;
    save(&cp)?;
    Ok(cp)
}
pub fn finish(mut cp: Checkpoint) -> Result<(), String> {
    validate_run_id(&cp.run_id)?;
    let after = tree(&cp.root)?;
    git(
        &cp.root,
        None,
        &[
            "update-ref",
            &format!("refs/cockpit/{}/after", cp.run_id),
            &after,
        ],
    )?;
    cp.after = Some(after);
    save(&cp)?;
    static LAST_PRUNE: std::sync::OnceLock<std::sync::Mutex<Option<Instant>>> = std::sync::OnceLock::new();
    let mut last = LAST_PRUNE.get_or_init(|| std::sync::Mutex::new(None))
        .lock().unwrap_or_else(|e| e.into_inner());
    if last.is_none_or(|time| time.elapsed() >= Duration::from_secs(300)) {
        *last = Some(Instant::now());
        std::thread::spawn(|| { let _ = prune_old_checkpoints(15, 7); });
    }
    Ok(())
}

fn green_file(run_id: &str) -> Result<PathBuf, String> {
    validate_run_id(run_id)?;
    Ok(app_data_dir()
        .join("checkpoints")
        .join(format!("{run_id}.green.json")))
}

fn load_green_snapshot(
    path: &Path,
    root: &Path,
    run_id: &str,
) -> Result<Option<GreenSnapshot>, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let snapshot: GreenSnapshot = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if snapshot.run_id != run_id || snapshot.root != root {
        return Err("El checkpoint verde pertenece a otra ejecución o repositorio.".into());
    }
    Ok(Some(snapshot))
}

/// Records the first verified worktree for this run and returns its tree hash.
pub fn record_green_snapshot(root: &Path, run_id: &str, verified_by: &str) -> Result<String, String> {
    let path = green_file(run_id)?;
    let root = repo_root(root)?;
    if let Some(snapshot) = load_green_snapshot(&path, &root, run_id)? {
        return Ok(snapshot.tree);
    }

    let snapshot = GreenSnapshot {
        run_id: run_id.into(),
        tree: tree(&root)?,
        root,
        verified_by: verified_by.into(),
        ts_utc: chrono::Utc::now().timestamp(),
    };
    // Pin by tree hash so concurrent recorders cannot replace the first tree's Git ref.
    git(
        &snapshot.root,
        None,
        &[
            "update-ref",
            &format!("refs/cockpit/green/{}", snapshot.tree),
            &snapshot.tree,
        ],
    )?;
    let bytes = serde_json::to_vec(&snapshot).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())
        .map_err(|e| e.to_string())?;
    temp.write_all(&bytes).map_err(|e| e.to_string())?;
    match temp.persist_noclobber(&path) {
        Ok(_) => Ok(snapshot.tree),
        Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
            load_green_snapshot(&path, &snapshot.root, run_id)?
                .map(|winner| winner.tree)
                .ok_or_else(|| "El checkpoint verde ya no está disponible.".into())
        }
        Err(e) => Err(e.error.to_string()),
    }
}

pub fn check_regression_after_green(root: &Path, run_id: &str, currently_green: bool) -> Option<String> {
    if currently_green {
        return None;
    }
    let path = green_file(run_id).ok()?;
    let root = repo_root(root).ok()?;
    let snapshot = load_green_snapshot(&path, &root, run_id).ok()??;
    (tree(&root).ok()? != snapshot.tree).then(|| {
        format!(
            "Regresión después de una verificación exitosa ({}) en la ejecución {run_id}. Checkpoint verde: {}.",
            snapshot.verified_by, snapshot.tree
        )
    })
}

/// Restores the saved worktree using a private index and returns the restored tree hash.
pub fn restore_green_snapshot(root: &Path, run_id: &str) -> Result<String, String> {
    let path = green_file(run_id)?;
    let root = repo_root(root)?;
    let snapshot = load_green_snapshot(&path, &root, run_id)?
        .ok_or_else(|| format!("No hay checkpoint verde para la ejecución {run_id}."))?;
    with_worktree_index(&root, |index| {
        git(
            &root,
            Some(index),
            &["read-tree", "--reset", "-u", "--", &snapshot.tree],
        )?;
        Ok(snapshot.tree)
    })
}

/// Removes old checkpoint metadata files and their `refs/cockpit/<run_id>/{before,after}` Git refs.
/// Keeps at most `keep_last_per_thread` recent checkpoints per thread and drops anything older than `max_age_days`.
pub fn prune_old_checkpoints(keep_last_per_thread: usize, max_age_days: u64) -> usize {
    prune_in_dir(
        &app_data_dir().join("checkpoints"),
        keep_last_per_thread,
        max_age_days,
    )
}

fn prune_in_dir(dir: &Path, keep_last_per_thread: usize, max_age_days: u64) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let cutoff = (max_age_days > 0)
        .then(|| {
            std::time::SystemTime::now()
                .checked_sub(std::time::Duration::from_secs(max_age_days.saturating_mul(86_400)))
        })
        .flatten();

    let mut by_thread: std::collections::HashMap<String, Vec<(std::time::SystemTime, PathBuf, Checkpoint)>> =
        std::collections::HashMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(cp) = serde_json::from_slice::<Checkpoint>(&bytes) else {
            continue;
        };
        let mtime = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        by_thread
            .entry(cp.thread_id.clone())
            .or_default()
            .push((mtime, path, cp));
    }

    let mut pruned = 0usize;
    for mut group in by_thread.into_values() {
        // Newest first.
        group.sort_by(|a, b| b.0.cmp(&a.0));
        for (idx, (mtime, path, cp)) in group.into_iter().enumerate() {
            let too_many = idx >= keep_last_per_thread;
            let too_old = cutoff.is_some_and(|c| mtime < c);
            if !too_many && !too_old {
                continue;
            }
            if cp.root.is_dir() {
                let _ = git(
                    &cp.root,
                    None,
                    &["update-ref", "-d", &format!("refs/cockpit/{}/before", cp.run_id)],
                );
                let _ = git(
                    &cp.root,
                    None,
                    &["update-ref", "-d", &format!("refs/cockpit/{}/after", cp.run_id)],
                );
            }
            if std::fs::remove_file(&path).is_ok() {
                pruned += 1;
            }
        }
    }
    if pruned > 0 {
        invalidate_checkpoint_index();
    }
    pruned
}
type CheckpointIndex = std::collections::HashMap<String, (std::time::SystemTime, Checkpoint)>;

fn checkpoint_index() -> &'static std::sync::Mutex<Option<(PathBuf, std::time::SystemTime, CheckpointIndex)>> {
    static INDEX: std::sync::OnceLock<std::sync::Mutex<Option<(PathBuf, std::time::SystemTime, CheckpointIndex)>>> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| std::sync::Mutex::new(None))
}

fn invalidate_checkpoint_index() {
    *checkpoint_index().lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn latest(thread: &str) -> Result<Checkpoint, String> {
    let dir = app_data_dir().join("checkpoints");
    let modified = std::fs::metadata(&dir).and_then(|m| m.modified()).map_err(|_| {
        "Este chat no tiene checkpoints Git. Inicializa Git en el proyecto para habilitarlos.".to_string()
    })?;
    let mut cache = checkpoint_index().lock().unwrap_or_else(|e| e.into_inner());
    if cache.as_ref().is_none_or(|(path, mtime, _)| path != &dir || *mtime != modified) {
        let entries = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
        let mut index: CheckpointIndex = std::collections::HashMap::new();
        for entry in entries.flatten() {
            let Some((time, cp)) = (|| {
                let cp: Checkpoint = serde_json::from_slice(&std::fs::read(entry.path()).ok()?).ok()?;
                Some((entry.metadata().ok()?.modified().ok()?, cp))
            })() else { continue; };
            if !cp.restored && index.get(&cp.thread_id).is_none_or(|(old, _)| time >= *old) {
                index.insert(cp.thread_id.clone(), (time, cp));
            }
        }
        *cache = Some((dir, modified, index));
    }
    cache.as_ref().and_then(|(_, _, index)| index.get(thread)).map(|(_, cp)| cp.clone())
        .ok_or_else(|| "Este chat no tiene un checkpoint pendiente.".into())
}
pub fn has_pending(thread: &str) -> bool {
    latest(thread).is_ok_and(|cp| cp.after.is_some())
}

pub fn undo(thread: &str, confirmed: bool) -> Result<String, String> {
    let mut cp = latest(thread)?;
    let after = cp.after.as_deref().ok_or(
        "Turno interrumpido: revisa el diff antes de restaurar manualmente el checkpoint.",
    )?;
    if tree(&cp.root)? != after {
        return Err("Se detectaron cambios posteriores al turno. No se sobrescribió ningún archivo; revisa /diff.".into());
    }
    let files = git(
        &cp.root,
        None,
        &["diff", "--name-only", "-z", &cp.before, after],
    )?;
    let paths = files
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8(p.to_vec()).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    if !confirmed {
        return Ok(format!(
            "Se restaurarán {} archivos al estado anterior (incluidos cambios previos que ya tenías).\n{}\n\nConfirma con /undo confirmar",
            paths.len(),
            paths.join("\n")
        ));
    }
    // Restore only affected files. A newer edit anywhere in the worktree already vetoed undo.
    for p in &paths {
        let exists_before = !git(&cp.root, None, &["ls-tree", &cp.before, "--", p])?.is_empty();
        if exists_before {
            git(
                &cp.root,
                None,
                &["restore", "--source", &cp.before, "--worktree", "--", p],
            )?;
        } else {
            std::fs::remove_file(cp.root.join(p)).map_err(|e| e.to_string())?;
        }
    }
    cp.restored = true;
    save(&cp)?;
    // TensorZero-style implicit feedback: reverting an agent turn records a negative outcome
    // for that (model, task_class) in benchmarks.json so Auto-Router learns without manual votes.
    if let (Some(kind), Some(model_id)) = (cp.agent_kind, cp.model_id.as_deref()) {
        let mut store = crate::router::load_benchmarks();
        crate::router::record_turn_observation_for_task(
            &mut store,
            kind,
            model_id,
            model_id,
            0,
            0,
            false,
            Some("implicit_feedback:user_undo".into()),
            cp.task_class,
        );
        let _ = crate::router::save_benchmarks(&store);
    }
    Ok(format!(
        "Restaurados {} archivos. HEAD y el índice Git permanecen intactos.",
        paths.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checkpoint_preserves_dirty_input_and_rejects_later_edits() {
        let root = std::env::temp_dir().join(format!("cockpit-git-{}", uuid_name()));
        std::fs::create_dir_all(&root).unwrap();
        git(&root, None, &["init", "-q"]).unwrap();
        std::fs::write(root.join("a.txt"), "cambio previo").unwrap();
        let thread = uuid_name();
        let run = uuid_name();
        let cp = begin(&root, &run, &thread).unwrap();
        std::fs::write(root.join("a.txt"), "edición IA").unwrap();
        std::fs::write(root.join("nuevo.txt"), "nuevo").unwrap();
        finish(cp).unwrap();
        assert!(undo(&thread, false).unwrap().contains("2 archivos"));
        std::fs::write(root.join("a.txt"), "edición posterior").unwrap();
        assert!(undo(&thread, true).is_err());
        std::fs::write(root.join("a.txt"), "edición IA").unwrap();
        undo(&thread, true).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "cambio previo"
        );
        assert!(!root.join("nuevo.txt").exists());
        let _ = std::fs::remove_file(file(&run).unwrap());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn validates_run_id_in_file_and_green_file() {
        assert!(file("run_123-abc").is_ok());
        assert!(green_file("run_123-abc").is_ok());
        for bad in ["", ".", "..", "../escape", "a/b", r"a\b", "run.1", "run id"] {
            assert!(file(bad).is_err(), "file() must reject {bad:?}");
            assert!(green_file(bad).is_err(), "green_file() must reject {bad:?}");
        }
    }

    #[test]
    fn prune_in_dir_deletes_excess_refs_and_json() {
        let root = std::env::temp_dir().join(format!("cockpit-prune-repo-{}", uuid_name()));
        let cp_dir = std::env::temp_dir().join(format!("cockpit-prune-meta-{}", uuid_name()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&cp_dir).unwrap();
        git(&root, None, &["init", "-q"]).unwrap();
        std::fs::write(root.join("f.txt"), "v1").unwrap();
        let t = tree(&root).unwrap();

        let thread = uuid_name();
        let mut runs = Vec::new();
        for i in 0..3 {
            let run = format!("run-{i}-{}", uuid_name());
            git(&root, None, &["update-ref", &format!("refs/cockpit/{run}/before"), &t]).unwrap();
            git(&root, None, &["update-ref", &format!("refs/cockpit/{run}/after"), &t]).unwrap();
            let cp = Checkpoint {
                run_id: run.clone(),
                thread_id: thread.clone(),
                root: root.clone(),
                before: t.clone(),
                after: Some(t.clone()),
                restored: false,
                agent_kind: None,
                model_id: None,
                task_class: None,
            };
            std::fs::write(cp_dir.join(format!("{run}.json")), serde_json::to_vec(&cp).unwrap()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(25));
            runs.push(run);
        }

        let removed = prune_in_dir(&cp_dir, 1, 30);
        assert_eq!(removed, 2);
        assert!(!cp_dir.join(format!("{}.json", runs[0])).exists());
        assert!(!cp_dir.join(format!("{}.json", runs[1])).exists());
        assert!(cp_dir.join(format!("{}.json", runs[2])).exists());
        assert!(git(&root, None, &["rev-parse", "--verify", &format!("refs/cockpit/{}/before", runs[0])]).is_err());
        assert!(git(&root, None, &["rev-parse", "--verify", &format!("refs/cockpit/{}/before", runs[2])]).is_ok());

        let _ = std::fs::remove_dir_all(cp_dir);
        let _ = std::fs::remove_dir_all(root);
    }
}
