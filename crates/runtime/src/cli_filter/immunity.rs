//! Memoria de inmunidad del compilador (`.cockpit/immunity.json`) y memoria negativa MERIT
//! (`.cockpit/dead_ends.json`) para evitar repetir errores de API o estrategias fallidas.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use super::core::strip_ansi_and_cr;

const IMMUNITY_ERROR_CODES: &[&str] = &[
    "E0599", "E0308", "E0433", "E0425", "E0277", "E0061", "E0560", "E0609", "E0382", "E0502",
    "TS2339", "TS2345", "TS2322", "TS2554",
];

fn pending_immunity() -> &'static Mutex<HashMap<PathBuf, HashMap<String, Vec<String>>>> {
    static PENDING: OnceLock<Mutex<HashMap<PathBuf, HashMap<String, Vec<String>>>>> =
        OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(HashMap::new()))
}

fn normalize_rel_key(project_root: &Path, raw_path: &str) -> String {
    let p = Path::new(raw_path.trim());
    let rel = p.strip_prefix(project_root).unwrap_or(p);
    rel.to_string_lossy()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_string()
}

/// Extrae pares `(archivo_relativo, regla_corta)` para errores de API/tipos en salidas rustc/tsc.
pub fn extract_compiler_errors(project_root: &Path, raw: &str) -> Vec<(String, String)> {
    let cleaned = strip_ansi_and_cr(raw);
    let mut found: Vec<(String, String)> = Vec::new();
    let mut active_err: Option<String> = None;
    let mut last_pushed_ix: Option<usize> = None;

    for line in cleaned.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("error[")
            && let Some((code, msg)) = rest.split_once("]:")
            && IMMUNITY_ERROR_CODES.contains(&code)
        {
            let short_msg: String = msg.trim().chars().take(90).collect();
            active_err = Some(format!("Evitar {code}: {short_msg}"));
            last_pushed_ix = None;
            continue;
        }
        if let Some(ref err_rule) = active_err
            && let Some(loc) = t.strip_prefix("--> ")
        {
            let file_part = loc.split(':').next().unwrap_or(loc).trim();
            if !file_part.is_empty() {
                let key = normalize_rel_key(project_root, file_part);
                found.push((key, err_rule.clone()));
                last_pushed_ix = Some(found.len() - 1);
            }
            active_err = None;
            continue;
        }
        if let Some(ix) = last_pushed_ix
            && let Some(help_msg) = t.strip_prefix("help: ")
            && !help_msg.trim().is_empty()
        {
            let short_help: String = help_msg.trim().chars().take(72).collect();
            if !found[ix].1.contains(" | help: ") {
                found[ix].1.push_str(&format!(" | help: {short_help}"));
            }
            last_pushed_ix = None;
            continue;
        }
        if let Some((loc_part, rest)) = t.split_once("): error ")
            && let Some((code, msg)) = rest.split_once(':')
            && IMMUNITY_ERROR_CODES.contains(&code.trim())
            && let Some((file_part, _)) = loc_part.split_once('(')
        {
            let key = normalize_rel_key(project_root, file_part);
            let short_msg: String = msg.trim().chars().take(90).collect();
            found.push((key, format!("Evitar {}: {short_msg}", code.trim())));
            last_pushed_ix = None;
        }
    }
    found
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub(super) enum ImmunityEntry {
    Rich {
        rule: String,
        #[serde(default)]
        recorded_lines: usize,
        #[serde(default)]
        recorded_at: i64,
    },
    Legacy(String),
}

impl ImmunityEntry {
    fn rule(&self) -> &str {
        match self {
            Self::Rich { rule, .. } | Self::Legacy(rule) => rule,
        }
    }

    pub(super) fn is_valid_for(&self, current_lines: Option<usize>, now_unix: i64) -> bool {
        const MAX_AGE_SECS: i64 = 21 * 86_400;
        match self {
            Self::Legacy(_) => true,
            Self::Rich {
                recorded_lines,
                recorded_at,
                ..
            } => {
                if *recorded_at > 0 && now_unix.saturating_sub(*recorded_at) > MAX_AGE_SECS {
                    return false;
                }
                if *recorded_lines > 0
                    && let Some(cur) = current_lines
                {
                    let drift = cur.abs_diff(*recorded_lines);
                    let limit = (*recorded_lines / 3).max(40);
                    if drift > limit {
                        return false;
                    }
                }
                true
            }
        }
    }
}

fn file_line_count(path: &Path) -> Option<usize> {
    std::fs::read_to_string(path).ok().map(|s| s.lines().count())
}

/// Registra fallos de compilación en memoria y promueve los resueltos a `.cockpit/immunity.json`
/// en cuanto una compilación posterior resulta exitosa.
pub fn record_compiler_outcome(project_root: &Path, raw_output: &str, succeeded: bool) -> usize {
    let root_key = std::fs::canonicalize(project_root).unwrap_or_else(|_| project_root.to_path_buf());
    let mut guard = pending_immunity().lock().unwrap_or_else(|e| e.into_inner());
    if !succeeded {
        let errs = extract_compiler_errors(project_root, raw_output);
        if errs.is_empty() {
            return 0;
        }
        const MAX_PENDING_ROOTS: usize = 24;
        const MAX_PENDING_FILES_PER_ROOT: usize = 64;
        if guard.len() >= MAX_PENDING_ROOTS && !guard.contains_key(&root_key) {
            if let Some(evict_key) = guard.keys().next().cloned() {
                guard.remove(&evict_key);
            }
        }
        let entry = guard.entry(root_key).or_default();
        for (file, rule) in errs {
            if entry.len() >= MAX_PENDING_FILES_PER_ROOT && !entry.contains_key(&file) {
                continue;
            }
            let list = entry.entry(file).or_default();
            if !list.contains(&rule) && list.len() < 4 {
                list.push(rule);
            }
        }
        return 0;
    }

    let Some(resolved) = guard.remove(&root_key) else {
        return 0;
    };
    drop(guard);
    if resolved.is_empty() {
        return 0;
    }

    let now_unix = chrono::Utc::now().timestamp();
    let immunity_path = project_root.join(".cockpit").join("immunity.json");
    let mut store: BTreeMap<String, Vec<ImmunityEntry>> = std::fs::read_to_string(&immunity_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let mut promoted = 0usize;
    for (file, rules) in resolved {
        let cur_lines = file_line_count(&project_root.join(&file)).unwrap_or(0);
        let entry = store.entry(file).or_default();
        entry.retain(|item| item.is_valid_for((cur_lines > 0).then_some(cur_lines), now_unix));
        for rule in rules {
            if !entry.iter().any(|e| e.rule() == rule) {
                if entry.len() >= 3 {
                    entry.remove(0);
                }
                entry.push(ImmunityEntry::Rich {
                    rule,
                    recorded_lines: cur_lines,
                    recorded_at: now_unix,
                });
                promoted += 1;
            }
        }
    }
    while store.len() > 80 {
        if let Some(first_key) = store.keys().next().cloned() {
            store.remove(&first_key);
        } else {
            break;
        }
    }
    if promoted > 0
        && let Ok(bytes) = serde_json::to_vec_pretty(&store)
    {
        let _ = crate::workspace_state::atomic_write_bytes(&immunity_path, &bytes);
    }
    promoted
}

/// Devuelve hasta 3 notas válidas de inmunidad para `file_path` invalidando notas vencidas o desfasadas.
pub fn immunity_notes_for_file(project_root: &Path, file_path: &Path) -> Vec<String> {
    let immunity_path = project_root.join(".cockpit").join("immunity.json");
    let Ok(raw) = std::fs::read_to_string(&immunity_path) else {
        return Vec::new();
    };
    let Ok(store) = serde_json::from_str::<BTreeMap<String, Vec<ImmunityEntry>>>(&raw) else {
        return Vec::new();
    };
    let rel = normalize_rel_key(project_root, &file_path.to_string_lossy());
    let Some(entries) = store.get(&rel) else {
        return Vec::new();
    };
    let abs = if file_path.is_absolute() {
        file_path.to_path_buf()
    } else {
        project_root.join(file_path)
    };
    let cur_lines = file_line_count(&abs);
    let now_unix = chrono::Utc::now().timestamp();
    entries
        .iter()
        .filter(|e| e.is_valid_for(cur_lines, now_unix))
        .map(|e| e.rule().to_string())
        .collect()
}

/// Persiste una entrada de memoria negativa (callejón sin salida) en `.cockpit/dead_ends.json`.
pub fn record_dead_end(project_root: &Path, summary: &str) {
    let clean: String = summary.trim().chars().take(180).collect();
    if clean.is_empty() {
        return;
    }
    let dir = project_root.join(".cockpit");
    let file = dir.join("dead_ends.json");
    let mut list: Vec<String> = std::fs::read_to_string(&file)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if list.iter().any(|item| item == &clean) {
        return;
    }
    list.push(clean);
    if list.len() > 20 {
        let drop_n = list.len() - 20;
        list.drain(..drop_n);
    }
    if std::fs::create_dir_all(&dir).is_ok()
        && let Ok(bytes) = serde_json::to_vec_pretty(&list)
    {
        let _ = std::fs::write(&file, bytes);
    }
}

/// Devuelve los últimos `limit` intentos fallidos registrados en el proyecto.
pub fn recent_dead_ends(project_root: &Path, limit: usize) -> Vec<String> {
    let file = project_root.join(".cockpit").join("dead_ends.json");
    let list: Vec<String> = std::fs::read_to_string(&file)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let keep = limit.min(list.len());
    list[list.len() - keep..].to_vec()
}

/// Construye un bloque compacto de memoria dual verificada MERIT para relevos entre motores.
pub fn merit_handoff_notes(project_root: &Path, edited_files: &[&str]) -> String {
    let mut lines = Vec::new();
    for f in edited_files.iter().take(4) {
        for note in immunity_notes_for_file(project_root, Path::new(f))
            .into_iter()
            .take(2)
        {
            lines.push(format!("+ Fix ({f}): {note}"));
        }
    }
    for de in recent_dead_ends(project_root, 3) {
        lines.push(format!("- Avoid: {de}"));
    }
    if lines.is_empty() {
        return String::new();
    }
    let mut out = String::from("[MERIT verified memory]\n");
    for l in lines {
        if out.len() + l.len() + 1 > 640 {
            break;
        }
        out.push_str(&l);
        out.push('\n');
    }
    out
}
