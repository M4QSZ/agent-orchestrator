//! Generación y caché multiplataforma del repomap determinista del workspace.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::symbols::{contains_symbol_word, fnv1a64};

const DIRTY_CACHE_TTL: Duration = Duration::from_millis(1_500);
const DIRTY_CACHE_MAX_ENTRIES: usize = 32;

/// Construye o carga un repomap determinista compacto (<= ~5.500 caracteres) cacheado por
/// `(git HEAD, archivos sucios + mtime/len)` en el directorio de caché del usuario.
pub fn build_or_load_repomap(workspace_root: &Path) -> String {
    let head = read_git_head_fast(workspace_root);
    let dirty_files = dirty_workspace_paths(workspace_root);
    let key = workspace_cache_key_with_head(workspace_root, head.as_deref(), &dirty_files);
    let cache_path = repomap_cache_path(workspace_root);
    if let Some(path) = &cache_path
        && let Ok(cached) = std::fs::read_to_string(path)
        && let Some((stored_key, body)) = cached.split_once('\n')
        && stored_key == key
    {
        return body.to_string();
    }

    let mut entries: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut import_headers: HashMap<String, String> = HashMap::new();
    collect_source_symbols_with_headers(
        workspace_root,
        workspace_root,
        0,
        &mut entries,
        Some(&mut import_headers),
    );

    // Impulso ligero a módulos muy importados sin ruido de PageRank por identificador.
    let mut import_refs: HashMap<String, i32> = HashMap::new();
    let stems: Vec<(String, String)> = entries
        .keys()
        .filter_map(|rel| {
            let stem = Path::new(rel).file_stem()?.to_str()?.to_string();
            if stem.len() >= 4
                && !matches!(stem.as_str(), "main" | "lib" | "mod" | "index" | "test" | "tests")
            {
                Some((rel.clone(), stem))
            } else {
                None
            }
        })
        .collect();
    for (rel, import_header) in &import_headers {
        if import_header.is_empty() {
            continue;
        }
        for (target_rel, stem) in &stems {
            if target_rel != rel && contains_symbol_word(import_header, stem) {
                *import_refs.entry(target_rel.clone()).or_insert(0) += 1;
            }
        }
    }

    let dirty_set: HashSet<&str> = dirty_files.iter().map(|s| s.as_str()).collect();
    // KV-cache stable base ranking: keep dirty files out of the prefix score so editing a file
    // does not reshuffle the top of `# Repomap` and invalidate prompt KV-cache prefixes.
    let mut dirty_entries: Vec<(String, Vec<String>)> = Vec::new();
    let mut ranked: Vec<(i32, String, Vec<String>)> = entries
        .into_iter()
        .filter(|(_, syms)| !syms.is_empty())
        .map(|(rel, syms)| {
            if dirty_set.contains(rel.as_str()) {
                dirty_entries.push((rel.clone(), syms.clone()));
            }
            let mut score = (syms.len().min(8) as i32) * 2;
            score += import_refs.get(&rel).copied().unwrap_or(0).min(8) * 4;
            if rel.ends_with("/lib.rs")
                || rel.ends_with("/main.rs")
                || rel.ends_with("/mod.rs")
                || rel.ends_with("/app.rs")
                || rel.ends_with("/index.ts")
            {
                score += 15;
            }
            (score, rel, syms)
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    dirty_entries.sort_by(|a, b| a.0.cmp(&b.0));

    let base_budget = if dirty_entries.is_empty() { 5_500 } else { 4_600 };
    let mut out = String::from("# Repomap\n");
    for (_, rel, syms) in ranked.into_iter().take(45) {
        let line = format!(
            "- {rel}: {}\n",
            syms.into_iter().take(6).collect::<Vec<_>>().join(", ")
        );
        if out.len() + line.len() > base_budget {
            out.push_str("... [repomap truncado]\n");
            break;
        }
        out.push_str(&line);
    }
    if !dirty_entries.is_empty() {
        out.push_str("\n# Dirty\n");
        for (rel, syms) in dirty_entries.into_iter().take(12) {
            let line = format!(
                "- {rel}: {}\n",
                syms.into_iter().take(6).collect::<Vec<_>>().join(", ")
            );
            if out.len() + line.len() > 5_500 {
                break;
            }
            out.push_str(&line);
        }
    }

    if let Some(path) = cache_path {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, format!("{key}\n{out}"));
    }
    out
}

#[cfg(test)]
pub(super) fn collect_source_symbols(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut BTreeMap<String, Vec<String>>,
) {
    collect_source_symbols_with_headers(root, dir, depth, out, None);
}

fn collect_source_symbols_with_headers(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut BTreeMap<String, Vec<String>>,
    mut import_headers: Option<&mut HashMap<String, String>>,
) {
    if depth > 5 || out.len() >= 240 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if out.len() >= 240 {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || matches!(name.as_str(), "target" | "node_modules" | "dist" | "build")
        {
            continue;
        }
        if path.is_dir() {
            collect_source_symbols_with_headers(
                root,
                &path,
                depth + 1,
                out,
                import_headers.as_deref_mut(),
            );
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("rs" | "ts" | "tsx" | "py" | "kt" | "swift")
        ) && let Ok(content) = std::fs::read_to_string(&path)
        {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let mut seen_syms = HashSet::new();
            let syms: Vec<String> = content
                .lines()
                .filter_map(extract_symbol_name_from_line)
                .filter(|s| seen_syms.insert(s.clone()))
                .take(12)
                .collect();
            if !syms.is_empty() {
                if let Some(headers) = import_headers.as_deref_mut() {
                    let header: String = content
                        .lines()
                        .take(80)
                        .filter(|l| {
                            let t = l.trim_start();
                            t.starts_with("use ")
                                || t.starts_with("mod ")
                                || t.starts_with("import ")
                                || t.starts_with("from ")
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    if !header.is_empty() {
                        headers.insert(rel.clone(), header);
                    }
                }
                out.insert(rel, syms);
            }
        }
    }
}

fn extract_symbol_name_from_line(line: &str) -> Option<String> {
    let t = line.trim();
    if let Some(rest) = t.strip_prefix("impl")
        && (rest.starts_with(' ') || rest.starts_with('<'))
    {
        let target = rest
            .trim_start()
            .split_whitespace()
            .find(|tok| {
                !tok.starts_with('<')
                    && *tok != "for"
                    && tok.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            })
            .map(|tok| {
                tok.chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect::<String>()
            })
            .unwrap_or_default();
        if !target.is_empty() {
            return Some(format!("impl {target}"));
        }
    }
    for prefix in [
        "pub fn ",
        "pub async fn ",
        "pub(crate) fn ",
        "pub(crate) async fn ",
        "pub struct ",
        "pub enum ",
        "pub trait ",
        "fn ",
        "async fn ",
        "struct ",
        "enum ",
        "export function ",
        "export async function ",
        "export class ",
        "function ",
        "def ",
        "async def ",
        "class ",
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            let ident: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !ident.is_empty() {
                return Some(ident);
            }
        }
    }
    None
}

fn is_valid_git_oid(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn find_git_dir(root: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut cur = Some(root);
    while let Some(dir) = cur {
        let dot_git = dir.join(".git");
        if dot_git.is_dir() {
            return Some((dot_git.clone(), dot_git));
        }
        if dot_git.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&dot_git)
                && let Some(rest) = raw.trim().strip_prefix("gitdir:")
            {
                let target = Path::new(rest.trim());
                let git_dir = if target.is_absolute() {
                    target.to_path_buf()
                } else {
                    dir.join(target)
                };
                let common_dir = std::fs::read_to_string(git_dir.join("commondir"))
                    .ok()
                    .map(|c| {
                        let rel = Path::new(c.trim());
                        if rel.is_absolute() {
                            rel.to_path_buf()
                        } else {
                            git_dir.join(rel)
                        }
                    })
                    .unwrap_or_else(|| git_dir.clone());
                return Some((git_dir, common_dir));
            }
            return None;
        }
        cur = dir.parent();
    }
    None
}

fn lookup_packed_ref(path: &Path, ref_name: &str) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('^') {
            continue;
        }
        if let Some((oid, name)) = trimmed.split_once(' ')
            && name.trim() == ref_name
            && is_valid_git_oid(oid)
        {
            return Some(oid.to_string());
        }
    }
    None
}

/// Resuelve `HEAD` en Rust puro leyendo `.git/HEAD` (+ ref suelta o `packed-refs`,
/// incluyendo worktrees con archivo `.git`), con fallback a `git rev-parse HEAD`.
pub(super) fn read_git_head_fast(root: &Path) -> Option<String> {
    if let Some((git_dir, common_dir)) = find_git_dir(root) {
        if let Ok(head_raw) = std::fs::read_to_string(git_dir.join("HEAD")) {
            let trimmed = head_raw.trim();
            if let Some(ref_rest) = trimmed.strip_prefix("ref:") {
                let ref_name = ref_rest.trim();
                for base in [&git_dir, &common_dir] {
                    if let Ok(oid_raw) = std::fs::read_to_string(base.join(ref_name)) {
                        let oid = oid_raw.trim();
                        if is_valid_git_oid(oid) {
                            return Some(oid.to_string());
                        }
                    }
                }
                if let Some(oid) = lookup_packed_ref(&common_dir.join("packed-refs"), ref_name)
                    .or_else(|| {
                        (git_dir != common_dir)
                            .then(|| lookup_packed_ref(&git_dir.join("packed-refs"), ref_name))
                            .flatten()
                    })
                {
                    return Some(oid);
                }
            } else if is_valid_git_oid(trimmed) {
                return Some(trimmed.to_string());
            }
        }
        return git_short_output(root, &["rev-parse", "HEAD"]);
    }
    if std::env::var_os("GIT_DIR").is_some() {
        return git_short_output(root, &["rev-parse", "HEAD"]);
    }
    None
}

pub(super) fn dirty_workspace_paths(root: &Path) -> Vec<String> {
    static DIRTY_CACHE: OnceLock<Mutex<HashMap<PathBuf, (Instant, Vec<String>)>>> = OnceLock::new();
    let cache_key = if cfg!(test) {
        None
    } else {
        let canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let cache = DIRTY_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(guard) = cache.lock()
            && let Some((ts, cached)) = guard.get(&canon)
            && ts.elapsed() < DIRTY_CACHE_TTL
        {
            return cached.clone();
        }
        Some(canon)
    };

    let status = git_short_output(root, &["status", "--porcelain"]).unwrap_or_default();
    let paths: Vec<String> = status
        .lines()
        .filter_map(|line| {
            let trimmed = line.get(3..)?.trim();
            let path = trimmed
                .rsplit_once(" -> ")
                .map(|(_, dst)| dst)
                .unwrap_or(trimmed)
                .trim_matches('"')
                .replace('\\', "/");
            (!path.is_empty()).then_some(path)
        })
        .collect();

    if let Some(canon) = cache_key {
        let cache = DIRTY_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut guard) = cache.lock() {
            if guard.len() >= DIRTY_CACHE_MAX_ENTRIES && !guard.contains_key(&canon) {
                guard.retain(|_, (ts, _)| ts.elapsed() < DIRTY_CACHE_TTL);
                if guard.len() >= DIRTY_CACHE_MAX_ENTRIES {
                    guard.clear();
                }
            }
            guard.insert(canon, (Instant::now(), paths.clone()));
        }
    }
    paths
}

pub(super) fn workspace_cache_key_with_head(
    root: &Path,
    head: Option<&str>,
    dirty_files: &[String],
) -> String {
    let head = head.unwrap_or("nogit");
    let mut fp = String::new();
    for rel in dirty_files {
        fp.push_str(rel);
        fp.push('|');
        if let Ok(meta) = std::fs::metadata(root.join(rel)) {
            let len = meta.len();
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            fp.push_str(&format!("{len}:{mtime}\n"));
        } else {
            fp.push_str("missing\n");
        }
    }
    let status_hash = fnv1a64(fp.as_bytes());
    format!("{head}:{status_hash:016x}")
}

#[allow(dead_code)]
pub(super) fn workspace_cache_key_with_dirty(root: &Path, dirty_files: &[String]) -> String {
    let head = read_git_head_fast(root);
    workspace_cache_key_with_head(root, head.as_deref(), dirty_files)
}

/// Ejecuta un subcomando corto de Git sin ventana de consola en Windows.
pub(super) fn git_short_output(root: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(root);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub(super) fn user_cache_root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            if cfg!(target_os = "macos") {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Caches"))
            } else {
                std::env::var_os("XDG_CACHE_HOME")
                    .map(PathBuf::from)
                    .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            }
        })
        .map(|base| base.join("agent-orchestrator"))
}

/// Resuelve la ruta del caché del repomap en Windows, macOS y Linux.
fn repomap_cache_path(root: &Path) -> Option<PathBuf> {
    let hash = fnv1a64(root.to_string_lossy().as_bytes());
    Some(user_cache_root()?.join(format!("repomap_{hash:016x}.txt")))
}
