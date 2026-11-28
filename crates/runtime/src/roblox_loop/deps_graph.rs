//! Grafo de dependencias `require(...)` y Remotes Luau (`$0` tokens) con detección de huérfanos.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::detect::collect_luau_files;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LuauFileDeps {
    pub file: String,
    pub requires: Vec<String>,
    pub fires: Vec<String>,
    pub listens: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LuauDepsGraph {
    pub files_scanned: usize,
    pub entries: Vec<LuauFileDeps>,
    pub orphan_fired_remotes: Vec<String>,
    pub orphan_listened_remotes: Vec<String>,
}

fn strip_luau_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && (in_single || in_double) {
            i += 2;
            continue;
        }
        if b == b'\'' && !in_double {
            in_single = !in_single;
        } else if b == b'"' && !in_single {
            in_double = !in_double;
        } else if !in_single && !in_double && b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn is_luau_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn extract_balanced_parens(s: &str, open_idx: usize) -> Option<&str> {
    let mut depth = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    let mut prev_bs = false;
    for (rel, ch) in s[open_idx..].char_indices() {
        if prev_bs {
            prev_bs = false;
            continue;
        }
        if ch == '\\' && (in_single || in_double) {
            prev_bs = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if in_single || in_double {
            continue;
        }
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth == 0 {
                return Some(&s[open_idx + 1..open_idx + rel]);
            }
        }
    }
    None
}

fn extract_quoted_name(expr: &str) -> Option<String> {
    for q in ['"', '\''] {
        if let Some(start) = expr.find(q) {
            let rest = &expr[start + 1..];
            if let Some(end) = rest.find(q) {
                let candidate = rest[..end].trim();
                if !candidate.is_empty() && candidate.len() <= 80 {
                    return Some(candidate.to_string());
                }
            }
        }
    }
    None
}

fn extract_receiver_before(line: &str, op_idx: usize) -> Option<String> {
    let prefix = line[..op_idx].trim_end();
    if prefix.is_empty() {
        return None;
    }
    if let Some(stripped) = prefix.strip_suffix(')') {
        if let Some(open) = stripped.rfind('(')
            && let Some(q) = extract_quoted_name(&stripped[open..])
        {
            return Some(q);
        }
    } else if let Some(stripped) = prefix.strip_suffix(']')
        && let Some(open) = stripped.rfind('[')
        && let Some(q) = extract_quoted_name(&stripped[open..])
    {
        return Some(q);
    }
    let mut start = prefix.len();
    for (idx, ch) in prefix.char_indices().rev() {
        if is_luau_ident_char(ch) || ch == '.' {
            start = idx;
        } else {
            break;
        }
    }
    let raw = prefix[start..].trim_matches('.');
    (!raw.is_empty()).then(|| raw.to_string())
}

fn canonical_remote_name(raw_receiver: &str, aliases: &HashMap<String, String>) -> String {
    if let Some(mapped) = aliases.get(raw_receiver) {
        return mapped.clone();
    }
    let leaf = raw_receiver.rsplit('.').next().unwrap_or(raw_receiver);
    if let Some(mapped) = aliases.get(leaf) {
        return mapped.clone();
    }
    leaf.to_string()
}

fn collect_local_remote_aliases(code_line: &str, aliases: &mut HashMap<String, String>) {
    let trimmed = code_line.trim_start();
    let Some(rest) = trimmed.strip_prefix("local ") else {
        return;
    };
    let Some((lhs, rhs)) = rest.split_once('=') else {
        return;
    };
    let var = lhs.split(':').next().unwrap_or("").trim();
    if var.is_empty() || !var.chars().all(is_luau_ident_char) {
        return;
    }
    let rhs_t = rhs.trim();
    if rhs_t.contains("WaitForChild(") || rhs_t.contains("FindFirstChild(") {
        if let Some(name) = extract_quoted_name(rhs_t) {
            aliases.insert(var.to_string(), name);
        }
        return;
    }
    if rhs_t.contains("Remotes") || rhs_t.contains("Remote") || rhs_t.contains("Events") || rhs_t.contains("Net") {
        if let Some(q) = extract_quoted_name(rhs_t) {
            aliases.insert(var.to_string(), q);
        } else if let Some(last) = rhs_t.split(['.', ':']).next_back() {
            let clean: String = last.chars().take_while(|c| is_luau_ident_char(*c)).collect();
            if !clean.is_empty() && !matches!(clean.as_str(), "new" | "Parent" | "Clone") {
                aliases.insert(var.to_string(), clean);
            }
        }
    }
}

/// Parsea un archivo Luau buscando `require(...)` más llamadas y escuchas de RemoteEvent/RemoteFunction.
pub fn extract_luau_file_deps(rel_path: &str, src: &str) -> (LuauFileDeps, BTreeSet<String>, BTreeSet<String>) {
    let mut aliases: HashMap<String, String> = HashMap::new();
    let mut requires = BTreeSet::<String>::new();
    let mut fires = BTreeSet::<String>::new();
    let mut listens = BTreeSet::<String>::new();
    let mut fired_names = BTreeSet::<String>::new();
    let mut listened_names = BTreeSet::<String>::new();

    const FIRE_METHODS: &[&str] = &[
        ":FireServer(",
        ":FireClient(",
        ":FireAllClients(",
        ":InvokeServer(",
        ":InvokeClient(",
    ];
    const LISTEN_EVENTS: &[&str] = &[
        ".OnServerEvent",
        ".OnClientEvent",
        ".OnServerInvoke",
        ".OnClientInvoke",
    ];

    for raw_line in src.lines() {
        let line = strip_luau_line_comment(raw_line);
        if line.trim().is_empty() {
            continue;
        }
        collect_local_remote_aliases(line, &mut aliases);

        let mut cursor = 0usize;
        while let Some(rel) = line[cursor..].find("require(") {
            let abs = cursor + rel;
            let boundary_ok = abs == 0
                || !line[..abs]
                    .chars()
                    .next_back()
                    .is_some_and(is_luau_ident_char);
            if boundary_ok && let Some(inner) = extract_balanced_parens(line, abs + "require".len()) {
                let target = inner.trim();
                if !target.is_empty() {
                    requires.insert(target.to_string());
                }
            }
            cursor = abs + "require(".len();
        }

        for &pat in FIRE_METHODS {
            let mut pos = 0usize;
            while let Some(rel) = line[pos..].find(pat) {
                let abs = pos + rel;
                let method = pat.trim_start_matches(':').trim_end_matches('(');
                if let Some(recv) = extract_receiver_before(line, abs) {
                    let remote = canonical_remote_name(&recv, &aliases);
                    fired_names.insert(remote.clone());
                    fires.insert(format!("{remote} ({method})"));
                }
                pos = abs + pat.len();
            }
        }

        for &pat in LISTEN_EVENTS {
            let mut pos = 0usize;
            while let Some(rel) = line[pos..].find(pat) {
                let abs = pos + rel;
                let event = pat.trim_start_matches('.');
                if let Some(recv) = extract_receiver_before(line, abs) {
                    let remote = canonical_remote_name(&recv, &aliases);
                    listened_names.insert(remote.clone());
                    listens.insert(format!("{remote} ({event})"));
                }
                pos = abs + pat.len();
            }
        }
    }

    (
        LuauFileDeps {
            file: rel_path.to_string(),
            requires: requires.into_iter().collect(),
            fires: fires.into_iter().collect(),
            listens: listens.into_iter().collect(),
        },
        fired_names,
        listened_names,
    )
}

/// Escanea archivos `.lua`/`.luau` en `root` a `$0` para construir el grafo de `require` + Remotes
/// y detectar Remotes huérfanos (disparados sin listener o escuchados sin caller).
pub fn build_luau_deps_graph(root: &Path, max_files: usize) -> LuauDepsGraph {
    let mut files = Vec::new();
    collect_luau_files(root, 0, &mut files);
    files.sort();
    let cap = max_files.clamp(1, 2_000);
    files.truncate(cap);

    let mut entries = Vec::new();
    let mut all_fired: BTreeMap<String, usize> = BTreeMap::new();
    let mut all_listened: BTreeMap<String, usize> = BTreeMap::new();
    let mut files_scanned = 0usize;

    for path in files {
        let Ok(src) = std::fs::read_to_string(&path) else {
            continue;
        };
        files_scanned += 1;
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let (deps, fired, listened) = extract_luau_file_deps(&rel, &src);
        for f in fired {
            *all_fired.entry(f).or_insert(0) += 1;
        }
        for l in listened {
            *all_listened.entry(l).or_insert(0) += 1;
        }
        if !deps.requires.is_empty() || !deps.fires.is_empty() || !deps.listens.is_empty() {
            entries.push(deps);
        }
    }

    let orphan_fired_remotes: Vec<String> = all_fired
        .keys()
        .filter(|k| !all_listened.contains_key(*k))
        .cloned()
        .collect();
    let orphan_listened_remotes: Vec<String> = all_listened
        .keys()
        .filter(|k| !all_fired.contains_key(*k))
        .cloned()
        .collect();

    LuauDepsGraph {
        files_scanned,
        entries,
        orphan_fired_remotes,
        orphan_listened_remotes,
    }
}

pub fn format_luau_deps_graph(graph: &LuauDepsGraph) -> String {
    let mut out = format!(
        "# Luau Dependency & Remote Graph ({} archivos escaneados, {} con deps/remotes)\n",
        graph.files_scanned,
        graph.entries.len()
    );
    if graph.entries.is_empty() {
        out.push_str("(Sin `require` ni RemoteEvent/RemoteFunction detectados en archivos .lua/.luau.)\n");
    } else {
        for e in &graph.entries {
            out.push_str(&format!("- {}\n", e.file));
            if !e.requires.is_empty() {
                out.push_str(&format!("  requires -> {}\n", e.requires.join(", ")));
            }
            if !e.fires.is_empty() {
                out.push_str(&format!("  fires -> {}\n", e.fires.join(", ")));
            }
            if !e.listens.is_empty() {
                out.push_str(&format!("  listens <- {}\n", e.listens.join(", ")));
            }
        }
    }
    if !graph.orphan_fired_remotes.is_empty() || !graph.orphan_listened_remotes.is_empty() {
        out.push_str("## Remotes huérfanos\n");
        if !graph.orphan_fired_remotes.is_empty() {
            out.push_str(&format!(
                "- Sin listener (fired sin escucha): {}\n",
                graph.orphan_fired_remotes.join(", ")
            ));
        }
        if !graph.orphan_listened_remotes.is_empty() {
            out.push_str(&format!(
                "- Sin caller (listened sin disparo): {}\n",
                graph.orphan_listened_remotes.join(", ")
            ));
        }
    } else if !graph.entries.is_empty() {
        out.push_str("## Remotes huérfanos\n- Ninguno (todos los Remotes tienen caller y listener).\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_luau_deps_graph_resolves_remote_aliases_and_finds_orphans() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join("src/Client")).unwrap();
        std::fs::create_dir_all(dir.path().join("src/Server")).unwrap();
        std::fs::write(
            dir.path().join("src/Client/Shop.client.luau"),
            r#"
local Pricing = require(game.ReplicatedStorage.Modules.Pricing)
local BuyRemote = Remotes:WaitForChild("BuyItem")
-- Remotes.CommentedOut:FireServer()
BuyRemote:FireServer("Sword")
Remotes.GhostPing:FireServer()
local resp = Remotes.GetBalance:InvokeServer()
"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("src/Server/Shop.server.luau"),
            r#"
local Pricing = require(game.ReplicatedStorage.Modules.Pricing)
local BuyEv = ReplicatedStorage.Remotes.BuyItem
BuyEv.OnServerEvent:Connect(function(player, item) end)
Remotes.GetBalance.OnServerInvoke = function(player) return 10 end
Remotes.DeadQuest.OnServerEvent:Connect(function(player) end)
"#,
        )
        .unwrap();

        let graph = build_luau_deps_graph(dir.path(), 100);
        assert_eq!(graph.files_scanned, 2);
        assert_eq!(graph.entries.len(), 2);
        assert_eq!(graph.orphan_fired_remotes, vec!["GhostPing"]);
        assert_eq!(graph.orphan_listened_remotes, vec!["DeadQuest"]);

        let rendered = format_luau_deps_graph(&graph);
        assert!(rendered.contains("requires -> game.ReplicatedStorage.Modules.Pricing"));
        assert!(rendered.contains("fires -> BuyItem (FireServer)"));
        assert!(rendered.contains("listens <- BuyItem (OnServerEvent)"));
        assert!(rendered.contains("Sin listener (fired sin escucha): GhostPing"));
        assert!(rendered.contains("Sin caller (listened sin disparo): DeadQuest"));
        assert!(!rendered.contains("CommentedOut"));
    }
}
