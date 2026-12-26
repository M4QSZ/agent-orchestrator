//! Índice de entidades de workspace (`$0`, sin subprocesos bloqueantes) para menciones `@`
//! enriquecidas y predicción inline *ghost-text* consciente del repositorio, proyectos, crates,
//! skills, ramas Git, puentes MCP, modelos, presets, hilos recientes, equipos remotos y símbolos.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::autocomplete_usage::{fold_spanish, is_stopword_pub};
use crate::code_intel::{is_skeleton_supported, symbol_ranges_for_file};

const MAX_REPO_COMMANDS: usize = 24;
const MAX_SYMBOL_FILE_BYTES: u64 = 256 * 1024;
const MAX_SYMBOLS_PER_FILE: usize = 24;
const MAX_TOTAL_SYMBOLS: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntityKind {
    Repo,
    Project,
    Skill,
    Branch,
    Bridge,
    Model,
    Preset,
    Thread,
    Peer,
    Symbol,
    Directory,
    Command,
}

impl EntityKind {
    /// Etiqueta corta usada en badges y filtros `@tag:`.
    pub fn prefix_tag(&self) -> &'static str {
        match self {
            Self::Repo => "repo",
            Self::Project => "proj",
            Self::Skill => "skill",
            Self::Branch => "branch",
            Self::Bridge => "mcp",
            Self::Model => "model",
            Self::Preset => "preset",
            Self::Thread => "chat",
            Self::Peer => "peer",
            Self::Symbol => "sym",
            Self::Directory => "dir",
            Self::Command => "cmd",
        }
    }

    /// Token exacto insertado al aceptar una mención `@` de esta entidad.
    pub fn at_insert_token(&self, id: &str) -> String {
        match self {
            Self::Repo => format!("@repo:{id}"),
            Self::Project => format!("@proj:{id}"),
            Self::Skill => format!("@skill:{id}"),
            Self::Branch => format!("@branch:{id}"),
            Self::Bridge => format!("@mcp:{id}"),
            Self::Model => format!("@model:{id}"),
            Self::Preset => format!("@preset:{id}"),
            Self::Thread => format!("@chat:{id}"),
            Self::Peer => format!("@peer:{id}"),
            Self::Symbol => format!("@#{id}"),
            Self::Directory => format!("@{id}"),
            Self::Command => format!("@cmd:{id}"),
        }
    }

    fn matches_cue(self, cue: Self) -> bool {
        match cue {
            Self::Repo | Self::Project => matches!(self, Self::Repo | Self::Project),
            other => self == other,
        }
    }

    fn is_unprefixed_at_searchable(self) -> bool {
        matches!(
            self,
            Self::Repo
                | Self::Project
                | Self::Skill
                | Self::Branch
                | Self::Bridge
                | Self::Preset
                | Self::Peer
                | Self::Thread
        )
    }

    fn is_freeform_inline_eligible(self) -> bool {
        matches!(
            self,
            Self::Repo
                | Self::Project
                | Self::Skill
                | Self::Bridge
                | Self::Branch
                | Self::Symbol
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionEntity {
    pub kind: EntityKind,
    pub id: String,
    pub label: String,
    pub detail: String,
    pub path_or_ref: String,
    pub aliases: Vec<String>,
    pub boost: i32,
}

impl MentionEntity {
    fn preferred_inline_text(&self) -> &str {
        match self.kind {
            EntityKind::Project | EntityKind::Thread => {
                if !self.label.is_empty() {
                    &self.label
                } else {
                    &self.id
                }
            }
            _ => {
                if !self.id.is_empty() {
                    &self.id
                } else {
                    &self.label
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct WorkspaceEntityIndex {
    pub entities: Vec<MentionEntity>,
    pub repo_commands: Vec<String>,
}

/// Detecta si la palabra previa (normalizada con `fold_spanish`) introduce una entidad concreta
/// del workspace en español o inglés.
pub fn detect_entity_cue(prev_word_folded: &str, draft_folded: &str) -> Option<EntityKind> {
    let w = prev_word_folded.trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '-');
    if w.is_empty() {
        return None;
    }
    match w {
        "repo" | "repositorio" | "workspace" | "crate" | "paquete" | "submodulo" | "worktree" => {
            Some(EntityKind::Repo)
        }
        "proyecto" | "project" => Some(EntityKind::Project),
        "skill" | "skills" | "habilidad" | "habilidades" => Some(EntityKind::Skill),
        "usa" | "aplica" | "activa"
            if draft_folded.contains("skill") || draft_folded.contains("habilidad") =>
        {
            Some(EntityKind::Skill)
        }
        "rama" | "branch" | "checkout" | "merge" | "rebase" => Some(EntityKind::Branch),
        "mcp" | "bridge" | "bridges" | "puente" | "puentes" | "conexion" | "integracion" => {
            Some(EntityKind::Bridge)
        }
        "modelo" | "model" | "modelos" | "delega" | "compara" => Some(EntityKind::Model),
        "preset" | "presets" | "perfil" => Some(EntityKind::Preset),
        "chat" | "hilo" | "thread" | "conversacion" => Some(EntityKind::Thread),
        "equipo" | "peer" | "pc" | "offload" | "remoto" => Some(EntityKind::Peer),
        "carpeta" | "directorio" | "folder" | "modulo" | "module" => Some(EntityKind::Directory),
        _ => None,
    }
}

fn is_connector_word(folded: &str) -> bool {
    matches!(
        folded,
        "a" | "al"
            | "el"
            | "la"
            | "los"
            | "las"
            | "de"
            | "del"
            | "en"
            | "con"
            | "por"
            | "para"
            | "to"
            | "in"
            | "on"
            | "at"
            | "the"
            | "with"
            | "for"
            | "from"
    )
}

fn is_generic_freeform_word(folded: &str) -> bool {
    matches!(
        folded,
        "main"
            | "test"
            | "tests"
            | "code"
            | "file"
            | "files"
            | "data"
            | "info"
            | "list"
            | "edit"
            | "read"
            | "open"
            | "save"
            | "load"
            | "init"
            | "show"
            | "help"
            | "make"
            | "build"
            | "check"
            | "start"
            | "stop"
            | "view"
            | "user"
            | "name"
            | "type"
            | "item"
            | "node"
            | "core"
            | "base"
            | "util"
            | "utils"
            | "index"
            | "state"
            | "crear"
            | "hacer"
            | "poner"
            | "quitar"
            | "mover"
            | "abrir"
            | "ver"
            | "usar"
            | "nuevo"
            | "nueva"
            | "archivo"
            | "codigo"
            | "cambio"
            | "cambios"
            | "error"
            | "lista"
            | "panel"
            | "boton"
            | "texto"
    )
}

#[inline]
fn fold_char_fast(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' => 'a',
        'é' | 'è' | 'ë' => 'e',
        'í' | 'ì' | 'ï' => 'i',
        'ó' | 'ò' | 'ö' => 'o',
        'ú' | 'ù' | 'ü' => 'u',
        'ñ' => 'n',
        other => other,
    }
}

#[inline]
fn starts_with_folded(candidate: &str, prefix_folded: &str) -> bool {
    let mut c_it = candidate.chars();
    for p in prefix_folded.chars() {
        let Some(c) = c_it.next() else {
            return false;
        };
        if fold_char_fast(c) != p {
            return false;
        }
    }
    true
}

#[inline]
fn equals_folded(candidate: &str, target_folded: &str) -> bool {
    let mut c_it = candidate.chars();
    let mut t_it = target_folded.chars();
    loop {
        match (c_it.next(), t_it.next()) {
            (Some(c), Some(t)) => {
                if fold_char_fast(c) != t {
                    return false;
                }
            }
            (None, None) => return true,
            _ => return false,
        }
    }
}

fn collect_draft_tokens(draft_folded: &str) -> Vec<&str> {
    draft_folded
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '_' | '/' | '.' | ':'))
        .filter(|tok| !tok.is_empty())
        .map(|tok| tok.trim_start_matches('@').trim_start_matches('#'))
        .filter(|tok| !tok.is_empty())
        .collect()
}

fn entity_already_in_draft_tokens(entity: &MentionEntity, draft_tokens: &[&str]) -> bool {
    draft_tokens.iter().any(|&tok| {
        (!entity.id.is_empty() && equals_folded(&entity.id, tok))
            || (!entity.label.is_empty() && equals_folded(&entity.label, tok))
    })
}

fn parse_cargo_package_name(toml_text: &str) -> Option<String> {
    let mut in_package = false;
    for line in toml_text.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package
            && let Some(rest) = trimmed.strip_prefix("name")
            && let Some(val) = rest.trim_start().strip_prefix('=')
        {
            let name = val.trim().trim_matches('"').trim_matches('\'').trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn parse_cargo_workspace_members(toml_text: &str) -> Vec<String> {
    let mut in_workspace = false;
    let mut collecting = false;
    let mut raw_array = String::new();

    for line in toml_text.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('[') && !collecting {
            in_workspace = trimmed == "[workspace]";
            continue;
        }
        if !in_workspace {
            continue;
        }
        if !collecting {
            if let Some(rest) = trimmed.strip_prefix("members")
                && let Some(after_eq) = rest.trim_start().strip_prefix('=')
                && let Some(bracket_pos) = after_eq.find('[')
            {
                let slice = &after_eq[bracket_pos + 1..];
                if let Some(end_pos) = slice.find(']') {
                    raw_array.push_str(&slice[..end_pos]);
                    break;
                } else {
                    raw_array.push_str(slice);
                    raw_array.push(' ');
                    collecting = true;
                }
            }
        } else if let Some(end_pos) = trimmed.find(']') {
            raw_array.push_str(&trimmed[..end_pos]);
            break;
        } else {
            raw_array.push_str(trimmed);
            raw_array.push(' ');
        }
    }

    let mut out = Vec::new();
    for item in raw_array.split(',') {
        let cleaned = item.trim().trim_matches('"').trim_matches('\'').trim();
        if !cleaned.is_empty() {
            out.push(cleaned.replace('\\', "/"));
        }
    }
    out
}

fn expand_member_pattern(root: &Path, pattern: &str, marker_file: &str) -> Vec<String> {
    let norm = pattern.trim().replace('\\', "/").trim_matches('/').to_string();
    if norm.is_empty() {
        return Vec::new();
    }
    if let Some(prefix) = norm.strip_suffix("/*") {
        let base = if prefix.is_empty() {
            root.to_path_buf()
        } else {
            root.join(prefix)
        };
        let Ok(entries) = std::fs::read_dir(&base) else {
            return Vec::new();
        };
        let mut dirs: Vec<String> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if !marker_file.is_empty() && !path.join(marker_file).is_file() {
                continue;
            }
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.starts_with('.') {
                    continue;
                }
                let rel = if prefix.is_empty() {
                    name.to_string()
                } else {
                    format!("{prefix}/{name}")
                };
                dirs.push(rel);
            }
        }
        dirs.sort();
        return dirs;
    }
    if norm.contains('*') {
        return Vec::new();
    }
    let full = root.join(&norm);
    if full.is_dir() && (marker_file.is_empty() || full.join(marker_file).is_file()) {
        vec![norm]
    } else {
        Vec::new()
    }
}

fn parse_package_json_workspaces(val: &serde_json::Value) -> Vec<String> {
    let mut patterns = Vec::new();
    if let Some(ws) = val.get("workspaces") {
        if let Some(arr) = ws.as_array() {
            for item in arr {
                if let Some(s) = item.as_str() {
                    patterns.push(s.to_string());
                }
            }
        } else if let Some(arr) = ws.get("packages").and_then(|p| p.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str() {
                    patterns.push(s.to_string());
                }
            }
        }
    }
    patterns
}

fn extract_symbol_ident(signature: &str) -> Option<String> {
    let mut s = signature.trim();
    if s.is_empty() {
        return None;
    }
    // Trim visibility qualifiers with parens like `pub(crate) `, `pub(super) `.
    loop {
        if let Some(rest) = s.strip_prefix("pub(")
            && let Some(close) = rest.find(')')
        {
            s = rest[close + 1..].trim_start();
            continue;
        }
        let mut stripped = false;
        for kw in [
            "pub ",
            "async ",
            "unsafe ",
            "extern ",
            "export ",
            "default ",
            "declare ",
            "abstract ",
            "static ",
            "private ",
            "protected ",
            "public ",
            "internal ",
            "final ",
            "override ",
            "virtual ",
            "local ",
            "inline ",
            "const ",
        ] {
            if let Some(rest) = s.strip_prefix(kw) {
                s = rest.trim_start();
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }

    // Handle `impl<T> Trait for TypeName` or `impl<T> TypeName`.
    if let Some(rest) = s.strip_prefix("impl")
        && (rest.starts_with(char::is_whitespace) || rest.starts_with('<'))
    {
        let body = rest.trim_start();
        let after_generics = skip_balanced_angles(body).trim_start();
        let target = if let Some(pos) = after_generics.find(" for ") {
            after_generics[pos + 5..].trim_start()
        } else {
            after_generics
        };
        return take_leading_ident(target);
    }

    // Handle Go method receiver `func (s *Server) Handle(...)`.
    if let Some(rest) = s.strip_prefix("func ") {
        let body = rest.trim_start();
        if let Some(after_lparen) = body.strip_prefix('(')
            && let Some(close) = after_lparen.find(')')
        {
            return take_leading_ident(after_lparen[close + 1..].trim_start());
        }
        return take_leading_ident(body);
    }

    // Standard declaration keywords across Rust, TS/JS, Python, C#, Java, Kotlin, Swift, Lua/Luau.
    for kw in [
        "fn ",
        "function ",
        "def ",
        "struct ",
        "enum ",
        "trait ",
        "class ",
        "interface ",
        "type ",
        "mod ",
        "protocol ",
        "actor ",
        "object ",
        "let ",
        "var ",
    ] {
        if let Some(rest) = s.strip_prefix(kw) {
            let trimmed = rest.trim_start();
            // Handle Lua `function Mod:Update(...)` or `function Mod.Update(...)`.
            let candidate = trimmed
                .split(['(', '<', '{', '=', ':'])
                .next()
                .unwrap_or(trimmed)
                .trim();
            if let Some(after_dot) = candidate.rsplit('.').next()
                && let Some(ident) = take_leading_ident(after_dot)
            {
                return Some(ident);
            }
            return take_leading_ident(trimmed);
        }
    }

    // Fallback: Rust `pub const FOO: ...` where `const ` was already stripped above, or C-like `RetType func_name(`.
    if let Some(paren_pos) = s.find('(') {
        let before = s[..paren_pos].trim_end();
        let last_tok = before
            .split(|c: char| c.is_whitespace() || matches!(c, '*' | '&' | ':' | '.'))
            .rfind(|t| !t.is_empty());
        if let Some(tok) = last_tok
            && let Some(ident) = take_leading_ident(tok)
        {
            return Some(ident);
        }
    }

    take_leading_ident(s)
}

fn skip_balanced_angles(s: &str) -> &str {
    if !s.starts_with('<') {
        return s;
    }
    let mut depth = 0i32;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return &s[idx + 1..];
                }
            }
            _ => {}
        }
    }
    s
}

fn take_leading_ident(s: &str) -> Option<String> {
    let trimmed = s.trim_start_matches(['*', '&', ' ']);
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let mut ident = String::new();
    ident.push(first);
    for c in chars {
        if c.is_ascii_alphanumeric() || c == '_' {
            ident.push(c);
        } else {
            break;
        }
    }
    if ident.len() < 3 {
        return None;
    }
    let low = ident.to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "pub"
            | "for"
            | "let"
            | "var"
            | "def"
            | "end"
            | "self"
            | "impl"
            | "type"
            | "struct"
            | "enum"
            | "trait"
            | "class"
            | "async"
            | "const"
            | "static"
            | "return"
            | "import"
            | "export"
            | "default"
            | "function"
            | "module"
            | "interface"
    ) {
        return None;
    }
    Some(ident)
}

fn score_text_match(candidate: &str, query_folded: &str, base_weight: i32) -> Option<i32> {
    if candidate.is_empty() {
        return None;
    }
    if equals_folded(candidate, query_folded) {
        return Some(base_weight + 160);
    }
    if starts_with_folded(candidate, query_folded) {
        return Some(base_weight + 115);
    }
    let cand_folded: String = if candidate.is_ascii() {
        candidate.to_ascii_lowercase()
    } else {
        fold_spanish(candidate)
    };
    if let Some(pos) = cand_folded.find(query_folded) {
        let prev_is_sep = pos == 0
            || cand_folded[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| matches!(c, '-' | '_' | '/' | ' ' | ':' | '.'));
        return Some(base_weight + if prev_is_sep { 82 } else { 58 });
    }
    // Lightweight ordered subsequence fallback for queries >= 3 chars.
    if query_folded.len() >= 3 {
        let mut q_iter = query_folded.chars().peekable();
        for ch in cand_folded.chars() {
            if q_iter.peek() == Some(&ch) {
                q_iter.next();
            }
        }
        if q_iter.peek().is_none() {
            return Some(base_weight + 20);
        }
    }
    None
}

impl WorkspaceEntityIndex {
    /// Detecta comandos nativos del repositorio leyendo `package.json`, `Cargo.toml` y `Makefile`
    /// sin lanzar ningún subproceso bloqueante (tope: 24 comandos).
    pub fn detect_repo_commands(root: &Path) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        let push_cmd = |out: &mut Vec<String>, seen: &mut HashSet<String>, cmd: String| {
            if out.len() >= MAX_REPO_COMMANDS {
                return;
            }
            let norm = cmd.trim().to_string();
            if norm.is_empty() {
                return;
            }
            if seen.insert(norm.to_ascii_lowercase()) {
                out.push(norm);
            }
        };

        // 1. package.json scripts -> `npm run <script>`
        let pkg_path = root.join("package.json");
        if let Ok(raw) = std::fs::read_to_string(&pkg_path)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
            && let Some(scripts) = val.get("scripts").and_then(|s| s.as_object())
        {
            const PRIORITY_SCRIPTS: &[&str] = &[
                "test",
                "build",
                "check",
                "lint",
                "typecheck",
                "dev",
                "start",
                "format",
            ];
            for &name in PRIORITY_SCRIPTS {
                if scripts.contains_key(name) {
                    push_cmd(&mut out, &mut seen, format!("npm run {name}"));
                }
            }
            for name in scripts.keys() {
                if out.len() >= MAX_REPO_COMMANDS {
                    break;
                }
                if !name.is_empty() && name.len() <= 40 && !name.contains(char::is_whitespace) {
                    push_cmd(&mut out, &mut seen, format!("npm run {name}"));
                }
            }
        }

        // 2. Cargo.toml workspace members -> `cargo test -p <member>`, `cargo check -p <member>`
        let cargo_path = root.join("Cargo.toml");
        if let Ok(raw) = std::fs::read_to_string(&cargo_path) {
            let member_patterns = parse_cargo_workspace_members(&raw);
            if !member_patterns.is_empty() {
                let mut member_pkgs: Vec<String> = Vec::new();
                for pat in &member_patterns {
                    for rel in expand_member_pattern(root, pat, "Cargo.toml") {
                        let member_toml = root.join(&rel).join("Cargo.toml");
                        let pkg_name = std::fs::read_to_string(&member_toml)
                            .ok()
                            .and_then(|t| parse_cargo_package_name(&t))
                            .unwrap_or_else(|| {
                                rel.rsplit('/').next().unwrap_or(rel.as_str()).to_string()
                            });
                        if !pkg_name.is_empty() {
                            member_pkgs.push(pkg_name);
                        }
                    }
                }
                for pkg in member_pkgs {
                    push_cmd(&mut out, &mut seen, format!("cargo test -p {pkg}"));
                    push_cmd(&mut out, &mut seen, format!("cargo check -p {pkg}"));
                    if out.len() >= MAX_REPO_COMMANDS {
                        break;
                    }
                }
            } else if parse_cargo_package_name(&raw).is_some() {
                push_cmd(&mut out, &mut seen, "cargo test".to_string());
                push_cmd(&mut out, &mut seen, "cargo check".to_string());
                push_cmd(&mut out, &mut seen, "cargo clippy".to_string());
            }
        }

        // 3. Makefile targets -> `make <target>`
        let makefile_path = if root.join("Makefile").is_file() {
            Some(root.join("Makefile"))
        } else if root.join("makefile").is_file() {
            Some(root.join("makefile"))
        } else {
            None
        };
        if let Some(mf) = makefile_path
            && let Ok(raw) = std::fs::read_to_string(&mf)
        {
            for line in raw.lines() {
                if out.len() >= MAX_REPO_COMMANDS {
                    break;
                }
                if line.starts_with(char::is_whitespace) || line.starts_with('#') {
                    continue;
                }
                let Some((lhs, _rhs)) = line.split_once(':') else {
                    continue;
                };
                if lhs.contains('=') || lhs.contains('$') || lhs.contains('%') {
                    continue;
                }
                for target in lhs.split_whitespace() {
                    if target.starts_with('.') || target.len() < 2 || target.len() > 36 {
                        continue;
                    }
                    if target
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
                    {
                        push_cmd(&mut out, &mut seen, format!("make {target}"));
                    }
                }
            }
        }

        out.truncate(MAX_REPO_COMMANDS);
        out
    }

    /// Parsea miembros de `[workspace]` en `Cargo.toml` y `workspaces` en `package.json`
    /// como entidades `EntityKind::Repo` / `EntityKind::Directory`.
    pub fn detect_workspace_crates(root: &Path) -> Vec<MentionEntity> {
        let mut out: Vec<MentionEntity> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        // 1. Cargo.toml `[workspace] members`
        let cargo_path = root.join("Cargo.toml");
        if let Ok(raw) = std::fs::read_to_string(&cargo_path) {
            for pat in parse_cargo_workspace_members(&raw) {
                for rel in expand_member_pattern(root, &pat, "Cargo.toml") {
                    let dir_name = rel.rsplit('/').next().unwrap_or(rel.as_str()).to_string();
                    let member_toml = root.join(&rel).join("Cargo.toml");
                    let pkg_name = std::fs::read_to_string(&member_toml)
                        .ok()
                        .and_then(|t| parse_cargo_package_name(&t))
                        .unwrap_or_else(|| dir_name.clone());
                    let key = format!("cargo:{}", pkg_name.to_ascii_lowercase());
                    if !seen.insert(key) {
                        continue;
                    }
                    let mut aliases = Vec::new();
                    if !dir_name.eq_ignore_ascii_case(&pkg_name) {
                        aliases.push(dir_name);
                    }
                    if !rel.eq_ignore_ascii_case(&pkg_name) {
                        aliases.push(rel.clone());
                    }
                    out.push(MentionEntity {
                        kind: EntityKind::Repo,
                        id: pkg_name.clone(),
                        label: pkg_name,
                        detail: format!("crate · {rel}"),
                        path_or_ref: rel,
                        aliases,
                        boost: 16,
                    });
                }
            }
        }

        // 2. package.json `workspaces`
        let pkg_path = root.join("package.json");
        if let Ok(raw) = std::fs::read_to_string(&pkg_path)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        {
            for pat in parse_package_json_workspaces(&val) {
                for rel in expand_member_pattern(root, &pat, "") {
                    let dir_name = rel.rsplit('/').next().unwrap_or(rel.as_str()).to_string();
                    let sub_pkg = root.join(&rel).join("package.json");
                    let pkg_name = std::fs::read_to_string(&sub_pkg)
                        .ok()
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                        .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_string));

                    let (kind, id, detail) = match pkg_name {
                        Some(name) if !name.trim().is_empty() => (
                            EntityKind::Repo,
                            name.trim().to_string(),
                            format!("workspace · {rel}"),
                        ),
                        _ => (
                            EntityKind::Directory,
                            dir_name.clone(),
                            format!("dir · {rel}"),
                        ),
                    };

                    let key = format!("js:{}", id.to_ascii_lowercase());
                    if !seen.insert(key) {
                        continue;
                    }
                    let mut aliases = Vec::new();
                    if !dir_name.eq_ignore_ascii_case(&id) {
                        aliases.push(dir_name);
                    }
                    if !rel.eq_ignore_ascii_case(&id) {
                        aliases.push(rel.clone());
                    }
                    out.push(MentionEntity {
                        kind,
                        id: id.clone(),
                        label: id,
                        detail,
                        path_or_ref: rel,
                        aliases,
                        boost: 14,
                    });
                }
            }
        }

        out
    }

    /// Extrae símbolos top-level recientes desde `rel_files` usando `code_intel` (sin subprocesos).
    pub fn extract_recent_symbols(
        root: &Path,
        rel_files: &[String],
        max_files: usize,
    ) -> Vec<MentionEntity> {
        let mut out: Vec<MentionEntity> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for (file_idx, raw_rel) in rel_files.iter().take(max_files).enumerate() {
            if out.len() >= MAX_TOTAL_SYMBOLS {
                break;
            }
            let rel_norm = raw_rel.trim().replace('\\', "/");
            if rel_norm.is_empty() {
                continue;
            }
            let rel_path = Path::new(&rel_norm);
            let full_path: PathBuf = if rel_path.is_absolute() {
                rel_path.to_path_buf()
            } else {
                root.join(rel_path)
            };
            if !is_skeleton_supported(&full_path) {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&full_path) else {
                continue;
            };
            if !meta.is_file() || meta.len() > MAX_SYMBOL_FILE_BYTES {
                continue;
            }
            let Ok(source) = std::fs::read_to_string(&full_path) else {
                continue;
            };
            let spans = symbol_ranges_for_file(&full_path, &source);
            let mut per_file = 0usize;
            for span in spans {
                if per_file >= MAX_SYMBOLS_PER_FILE || out.len() >= MAX_TOTAL_SYMBOLS {
                    break;
                }
                let Some(ident) = extract_symbol_ident(&span.signature) else {
                    continue;
                };
                let key = format!("{}::{}", ident.to_ascii_lowercase(), rel_norm.to_ascii_lowercase());
                if !seen.insert(key) {
                    continue;
                }
                let boost = (14 - file_idx.min(10) as i32).max(2);
                out.push(MentionEntity {
                    kind: EntityKind::Symbol,
                    id: ident.clone(),
                    label: ident.clone(),
                    detail: rel_norm.clone(),
                    path_or_ref: format!("{rel_norm}#{ident}"),
                    aliases: Vec::new(),
                    boost,
                });
                per_file += 1;
            }
        }

        out
    }

    /// Sugiere una entidad inline (*ghost-text*) tanto por cue explícito (`en el proyecto `,
    /// `usa la skill `, `en la rama `, `activa el mcp `) como por completado libre de entidades
    /// distintivas (`Repo`, `Project`, `Skill`, `Bridge`, `Branch`, `Symbol`).
    pub fn suggest_inline_entity(
        &self,
        current_line: &str,
        trimmed: &str,
        last_word: &str,
        ends_with_space: bool,
    ) -> Option<(i32, String)> {
        if self.entities.is_empty() || trimmed.is_empty() || trimmed.starts_with('/') {
            return None;
        }
        if !ends_with_space && last_word.starts_with('@') {
            return None;
        }

        let draft_folded = fold_spanish(trimmed);
        let draft_tokens = collect_draft_tokens(&draft_folded);
        let words: Vec<&str> = current_line.split_whitespace().collect();

        // Determina el cue contextual (soporta conectores intermedios como `delega a `, `checkout a `).
        let cue_kind = if ends_with_space {
            let last_f = words.last().map(|w| fold_spanish(w)).unwrap_or_default();
            let prev_f = words
                .len()
                .checked_sub(2)
                .and_then(|i| words.get(i))
                .map(|w| fold_spanish(w))
                .unwrap_or_default();
            detect_entity_cue(&last_f, &draft_folded).or_else(|| {
                if is_connector_word(&last_f) {
                    detect_entity_cue(&prev_f, &draft_folded)
                } else {
                    None
                }
            })
        } else {
            let prev_idx = words.len().checked_sub(2);
            let prev_f = prev_idx
                .and_then(|i| words.get(i))
                .map(|w| fold_spanish(w))
                .unwrap_or_default();
            let prev2_f = words
                .len()
                .checked_sub(3)
                .and_then(|i| words.get(i))
                .map(|w| fold_spanish(w))
                .unwrap_or_default();
            detect_entity_cue(&prev_f, &draft_folded).or_else(|| {
                if is_connector_word(&prev_f) {
                    detect_entity_cue(&prev2_f, &draft_folded)
                } else {
                    None
                }
            })
        };

        // 1. Cue + espacio (`"en el proyecto "`, `"usa la skill "`, `"en la rama "`, `"activa el mcp "`)
        if ends_with_space {
            let cue = cue_kind?;
            let mut best: Option<(i32, &str)> = None;
            for ent in &self.entities {
                if !ent.kind.matches_cue(cue) {
                    continue;
                }
                let text = ent.preferred_inline_text();
                if text.is_empty() {
                    continue;
                }
                let exact_kind_bonus = if ent.kind == cue { 4 } else { 0 };
                let score = 265 + ent.boost + exact_kind_bonus;
                if best.as_ref().is_some_and(|(b, _)| score <= *b) {
                    continue;
                }
                if entity_already_in_draft_tokens(ent, &draft_tokens) {
                    continue;
                }
                best = Some((score, text));
            }
            return best.map(|(sc, s)| (sc, s.to_string()));
        }

        let clean_word = last_word
            .trim_start_matches(|c: char| matches!(c, '`' | '(' | '[' | '"' | '\''))
            .trim_end_matches(|c: char| matches!(c, ',' | '.' | ';' | ':'));
        let prefix_chars = clean_word.chars().count();
        let prefix_folded = fold_spanish(clean_word);

        // 2. Palabra parcial después de un cue (`>= 2` caracteres).
        if let Some(cue) = cue_kind {
            if prefix_chars < 2 {
                return None;
            }
            let mut best: Option<(i32, String)> = None;
            for ent in &self.entities {
                if !ent.kind.matches_cue(cue) {
                    continue;
                }
                let exact_kind_bonus = if ent.kind == cue { 4 } else { 0 };
                let max_possible =
                    275 + ent.boost + exact_kind_bonus + 6 + (prefix_chars.min(8) as i32 * 2);
                if best.as_ref().is_some_and(|(b, _)| max_possible <= *b) {
                    continue;
                }
                let mut matched: Option<(i32, &str)> = None;
                let candidates = std::iter::once((ent.id.as_str(), 6i32))
                    .chain(std::iter::once((ent.label.as_str(), 5i32)))
                    .chain(ent.aliases.iter().map(|a| (a.as_str(), 0i32)));

                for (cand, field_bonus) in candidates {
                    if cand.len() <= prefix_folded.len() || !starts_with_folded(cand, &prefix_folded)
                    {
                        continue;
                    }
                    if cand.chars().count() <= prefix_chars {
                        continue;
                    }
                    let score = 275
                        + ent.boost
                        + exact_kind_bonus
                        + field_bonus
                        + (prefix_chars.min(8) as i32 * 2);
                    if matched.as_ref().is_none_or(|(m, _)| score > *m) {
                        matched = Some((score, cand));
                    }
                }
                if let Some((score, cand)) = matched
                    && best.as_ref().is_none_or(|(b, _)| score > *b)
                    && !entity_already_in_draft_tokens(ent, &draft_tokens)
                {
                    let suffix: String = cand.chars().skip(prefix_chars).collect();
                    if !suffix.is_empty() {
                        best = Some((score, suffix));
                    }
                }
            }
            return best;
        }

        // 3. Completado libre de entidades distintivas (`>= 3` chars, sin cue obligatorio).
        if prefix_chars < 3 {
            return None;
        }
        let has_prev_words = words.len() >= 2;
        let has_distinctive_sep =
            clean_word.contains('-') || clean_word.contains('_') || clean_word.contains('/');
        if !has_prev_words && !has_distinctive_sep && prefix_chars < 4 {
            return None;
        }
        if !has_distinctive_sep
            && (is_stopword_pub(&prefix_folded)
                || (prefix_chars <= 5 && is_generic_freeform_word(&prefix_folded)))
        {
            return None;
        }

        let sep_bonus = if has_distinctive_sep { 12 } else { 0 };
        let prefix_bonus = prefix_chars.min(8) as i32 * 3;
        let mut best: Option<(i32, String)> = None;
        for ent in &self.entities {
            if !ent.kind.is_freeform_inline_eligible() {
                continue;
            }
            let max_possible = 225 + ent.boost + 6 + sep_bonus + prefix_bonus;
            if best.as_ref().is_some_and(|(b, _)| max_possible <= *b) {
                continue;
            }
            let mut matched: Option<(i32, &str)> = None;
            let candidates = std::iter::once((ent.id.as_str(), 6i32))
                .chain(std::iter::once((ent.label.as_str(), 4i32)))
                .chain(ent.aliases.iter().map(|a| (a.as_str(), 0i32)));

            for (cand, field_bonus) in candidates {
                if !starts_with_folded(cand, &prefix_folded) {
                    continue;
                }
                let cand_chars = cand.chars().count();
                if cand_chars < 5
                    && !cand.contains('-')
                    && !cand.contains('_')
                    && !cand.contains('/')
                {
                    continue;
                }
                if cand_chars <= prefix_chars + 1 {
                    continue;
                }
                let score = 225 + ent.boost + field_bonus + sep_bonus + prefix_bonus;
                if matched.as_ref().is_none_or(|(m, _)| score > *m) {
                    matched = Some((score, cand));
                }
            }
            if let Some((score, cand)) = matched
                && best.as_ref().is_none_or(|(b, _)| score > *b)
                && !entity_already_in_draft_tokens(ent, &draft_tokens)
            {
                let suffix: String = cand.chars().skip(prefix_chars).collect();
                if suffix.chars().count() >= 2 {
                    best = Some((score, suffix));
                }
            }
        }
        best
    }

    /// Búsqueda para el popup `@` con soporte de prefijos de categoría (`repo:`, `proj:`,
    /// `proyecto:`, `skill:`, `branch:`, `rama:`, `mcp:`, `bridge:`, `chat:`, `hilo:`,
    /// `model:`, `modelo:`, `preset:`, `peer:`, `equipo:`, `#`) y consultas directas sin prefijo.
    pub fn search_at_entities(&self, query: &str, limit: usize) -> Vec<(i32, MentionEntity)> {
        if limit == 0 || self.entities.is_empty() {
            return Vec::new();
        }
        let raw = query.trim().trim_start_matches('@');
        let folded_raw = fold_spanish(raw);

        let (kind_filter, needle): (Option<EntityKind>, &str) =
            if let Some(rest) = folded_raw.strip_prefix('#') {
                (Some(EntityKind::Symbol), rest.trim())
            } else if let Some((prefix, rest)) = folded_raw.split_once(':') {
                let mapped = match prefix {
                    "repo" => Some(EntityKind::Repo),
                    "proj" | "proyecto" => Some(EntityKind::Project),
                    "skill" => Some(EntityKind::Skill),
                    "branch" | "rama" => Some(EntityKind::Branch),
                    "mcp" | "bridge" => Some(EntityKind::Bridge),
                    "chat" | "hilo" => Some(EntityKind::Thread),
                    "model" | "modelo" => Some(EntityKind::Model),
                    "preset" => Some(EntityKind::Preset),
                    "peer" | "equipo" => Some(EntityKind::Peer),
                    "dir" => Some(EntityKind::Directory),
                    "cmd" => Some(EntityKind::Command),
                    "sym" => Some(EntityKind::Symbol),
                    _ => None,
                };
                if let Some(k) = mapped {
                    (Some(k), rest.trim())
                } else {
                    (None, folded_raw.as_str())
                }
            } else {
                (None, folded_raw.as_str())
            };

        let mut ranked: Vec<(i32, usize)> = Vec::new();
        for (idx, ent) in self.entities.iter().enumerate() {
            if let Some(req_kind) = kind_filter {
                if ent.kind != req_kind {
                    continue;
                }
            } else if !ent.kind.is_unprefixed_at_searchable() {
                continue;
            }

            let score = if needle.is_empty() {
                Some(100 + ent.boost)
            } else {
                let mut best_field: Option<i32> = score_text_match(&ent.id, needle, 30);
                if ent.label != ent.id
                    && let Some(s) = score_text_match(&ent.label, needle, 28)
                {
                    best_field = Some(best_field.map_or(s, |cur| cur.max(s)));
                }
                if best_field.is_none_or(|b| b < 140) {
                    for alias in &ent.aliases {
                        if let Some(s) = score_text_match(alias, needle, 18) {
                            best_field = Some(best_field.map_or(s, |cur| cur.max(s)));
                        }
                    }
                    if best_field.is_none_or(|b| b < 115) {
                        for text in [&ent.detail, &ent.path_or_ref] {
                            if let Some(s) = score_text_match(text, needle, 0) {
                                best_field = Some(best_field.map_or(s, |cur| cur.max(s)));
                            }
                        }
                    }
                }
                best_field.map(|s| s + ent.boost)
            };

            if let Some(sc) = score {
                ranked.push((sc, idx));
            }
        }

        ranked.sort_by(|a, b| {
            let ea = &self.entities[a.1];
            let eb = &self.entities[b.1];
            b.0.cmp(&a.0)
                .then_with(|| ea.id.len().cmp(&eb.id.len()))
                .then_with(|| ea.id.cmp(&eb.id))
        });
        ranked.truncate(limit);
        ranked
            .into_iter()
            .map(|(sc, idx)| (sc, self.entities[idx].clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_index() -> WorkspaceEntityIndex {
        WorkspaceEntityIndex {
            entities: vec![
                MentionEntity {
                    kind: EntityKind::Repo,
                    id: "orchestrator-runtime".into(),
                    label: "orchestrator-runtime".into(),
                    detail: "crate · crates/runtime".into(),
                    path_or_ref: "crates/runtime".into(),
                    aliases: vec!["runtime".into()],
                    boost: 16,
                },
                MentionEntity {
                    kind: EntityKind::Project,
                    id: "inertia-engine".into(),
                    label: "inertia-engine".into(),
                    detail: "D:/dev/inertia-engine".into(),
                    path_or_ref: "D:/dev/inertia-engine".into(),
                    aliases: vec!["inertia".into()],
                    boost: 22,
                },
                MentionEntity {
                    kind: EntityKind::Skill,
                    id: "caveman".into(),
                    label: "caveman".into(),
                    detail: "Terse caveman voice".into(),
                    path_or_ref: "caveman".into(),
                    aliases: vec!["brief".into()],
                    boost: 20,
                },
                MentionEntity {
                    kind: EntityKind::Branch,
                    id: "feat/predictive-entities".into(),
                    label: "feat/predictive-entities".into(),
                    detail: "git branch".into(),
                    path_or_ref: "feat/predictive-entities".into(),
                    aliases: vec!["predictive".into()],
                    boost: 18,
                },
                MentionEntity {
                    kind: EntityKind::Branch,
                    id: "main".into(),
                    label: "main".into(),
                    detail: "git branch".into(),
                    path_or_ref: "main".into(),
                    aliases: vec![],
                    boost: 10,
                },
                MentionEntity {
                    kind: EntityKind::Bridge,
                    id: "roblox-studio".into(),
                    label: "Roblox Studio".into(),
                    detail: "MCP bridge".into(),
                    path_or_ref: "roblox-studio".into(),
                    aliases: vec!["roblox".into()],
                    boost: 19,
                },
                MentionEntity {
                    kind: EntityKind::Model,
                    id: "claude-sonnet-5-5".into(),
                    label: "Claude Sonnet 5.5".into(),
                    detail: "Anthropic".into(),
                    path_or_ref: "claude-sonnet-5-5".into(),
                    aliases: vec!["sonnet".into()],
                    boost: 15,
                },
                MentionEntity {
                    kind: EntityKind::Preset,
                    id: "canva-studio".into(),
                    label: "Canva Studio".into(),
                    detail: "Preset".into(),
                    path_or_ref: "canva-studio".into(),
                    aliases: vec!["canva".into()],
                    boost: 12,
                },
                MentionEntity {
                    kind: EntityKind::Thread,
                    id: "thr-42".into(),
                    label: "Refactor compositor".into(),
                    detail: "hilo reciente".into(),
                    path_or_ref: "thr-42".into(),
                    aliases: vec![],
                    boost: 10,
                },
                MentionEntity {
                    kind: EntityKind::Peer,
                    id: "workstation-rtx".into(),
                    label: "Workstation RTX".into(),
                    detail: "LAN peer".into(),
                    path_or_ref: "workstation-rtx".into(),
                    aliases: vec!["rtx".into()],
                    boost: 14,
                },
                MentionEntity {
                    kind: EntityKind::Symbol,
                    id: "render_composer_card".into(),
                    label: "render_composer_card".into(),
                    detail: "crates/ui/src/app/composer.rs".into(),
                    path_or_ref: "crates/ui/src/app/composer.rs#render_composer_card".into(),
                    aliases: vec![],
                    boost: 14,
                },
            ],
            repo_commands: vec!["cargo test -p orchestrator-runtime".into()],
        }
    }

    #[test]
    fn entity_kind_tags_and_insert_tokens_match_spec() {
        assert_eq!(EntityKind::Repo.prefix_tag(), "repo");
        assert_eq!(EntityKind::Project.prefix_tag(), "proj");
        assert_eq!(EntityKind::Skill.prefix_tag(), "skill");
        assert_eq!(EntityKind::Branch.prefix_tag(), "branch");
        assert_eq!(EntityKind::Bridge.prefix_tag(), "mcp");
        assert_eq!(EntityKind::Model.prefix_tag(), "model");
        assert_eq!(EntityKind::Preset.prefix_tag(), "preset");
        assert_eq!(EntityKind::Thread.prefix_tag(), "chat");
        assert_eq!(EntityKind::Peer.prefix_tag(), "peer");
        assert_eq!(EntityKind::Symbol.prefix_tag(), "sym");
        assert_eq!(EntityKind::Directory.prefix_tag(), "dir");
        assert_eq!(EntityKind::Command.prefix_tag(), "cmd");

        assert_eq!(EntityKind::Repo.at_insert_token("runtime"), "@repo:runtime");
        assert_eq!(EntityKind::Skill.at_insert_token("caveman"), "@skill:caveman");
        assert_eq!(EntityKind::Branch.at_insert_token("main"), "@branch:main");
        assert_eq!(EntityKind::Bridge.at_insert_token("roblox"), "@mcp:roblox");
        assert_eq!(EntityKind::Thread.at_insert_token("thr-1"), "@chat:thr-1");
        assert_eq!(EntityKind::Model.at_insert_token("gpt-6"), "@model:gpt-6");
        assert_eq!(EntityKind::Preset.at_insert_token("canva"), "@preset:canva");
        assert_eq!(EntityKind::Peer.at_insert_token("pc-2"), "@peer:pc-2");
        assert_eq!(EntityKind::Symbol.at_insert_token("foo_bar"), "@#foo_bar");
        assert_eq!(EntityKind::Directory.at_insert_token("crates/ui"), "@crates/ui");
    }

    #[test]
    fn inline_entity_suggests_on_cues_partials_and_freeform() {
        let idx = sample_index();

        // Cue + space
        let (_, proj) = idx
            .suggest_inline_entity("en el proyecto ", "en el proyecto", "", true)
            .expect("project cue");
        assert_eq!(proj, "inertia-engine");

        let (_, skill) = idx
            .suggest_inline_entity("usa la skill ", "usa la skill", "", true)
            .expect("skill cue");
        assert_eq!(skill, "caveman");

        let (_, branch) = idx
            .suggest_inline_entity("en la rama ", "en la rama", "", true)
            .expect("branch cue");
        assert_eq!(branch, "feat/predictive-entities");

        let (_, bridge) = idx
            .suggest_inline_entity("activa el mcp ", "activa el mcp", "", true)
            .expect("mcp cue");
        assert_eq!(bridge, "roblox-studio");

        let (_, model) = idx
            .suggest_inline_entity("delega al modelo ", "delega al modelo", "", true)
            .expect("model cue");
        assert_eq!(model, "claude-sonnet-5-5");

        // Partial after cue (Repo/Project interchangeable)
        let (_, crate_sfx) = idx
            .suggest_inline_entity("en el proyecto orch", "en el proyecto orch", "orch", false)
            .expect("interchangeable repo/project partial");
        assert_eq!(crate_sfx, "estrator-runtime");

        let (_, branch_sfx) = idx
            .suggest_inline_entity("checkout ma", "checkout ma", "ma", false)
            .expect("branch partial");
        assert_eq!(branch_sfx, "in");

        // Free-form distinctive entity completion without cue
        let (_, sym_sfx) = idx
            .suggest_inline_entity("revisa render_comp", "revisa render_comp", "render_comp", false)
            .expect("freeform symbol");
        assert_eq!(sym_sfx, "oser_card");

        let (_, skill_sfx) = idx
            .suggest_inline_entity("modo cave", "modo cave", "cave", false)
            .expect("freeform skill");
        assert_eq!(skill_sfx, "man");

        // Never repeats an entity already present in draft
        assert!(
            idx.suggest_inline_entity(
                "usa la skill caveman y otra skill ",
                "usa la skill caveman y otra skill",
                "",
                true
            )
            .is_none()
        );
    }

    #[test]
    fn search_at_entities_supports_prefixed_and_unprefixed_queries() {
        let idx = sample_index();

        let repos = idx.search_at_entities("repo:run", 5);
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].1.id, "orchestrator-runtime");

        let skills = idx.search_at_entities("skill:cav", 5);
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].1.id, "caveman");

        let branches = idx.search_at_entities("rama:main", 5);
        assert_eq!(branches.len(), 1);
        assert_eq!(branches[0].1.id, "main");

        let bridges = idx.search_at_entities("mcp:rob", 5);
        assert_eq!(bridges.len(), 1);
        assert_eq!(bridges[0].1.id, "roblox-studio");

        let syms = idx.search_at_entities("#render_comp", 5);
        assert_eq!(syms.len(), 1);
        assert_eq!(syms[0].1.id, "render_composer_card");

        // Unprefixed direct queries across high-level entity kinds
        let direct = idx.search_at_entities("inertia", 5);
        assert_eq!(direct.first().map(|(_, e)| e.id.as_str()), Some("inertia-engine"));

        let direct_mcp = idx.search_at_entities("roblox", 5);
        assert_eq!(direct_mcp.first().map(|(_, e)| e.id.as_str()), Some("roblox-studio"));
    }

    #[test]
    fn detects_repo_commands_workspace_crates_and_recent_symbols_from_disk() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();

        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/*\"]\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("crates/alpha/src")).unwrap();
        std::fs::write(
            root.join("crates/alpha/Cargo.toml"),
            "[package]\nname = \"alpha-core\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates/alpha/src/lib.rs"),
            "pub struct AlphaEngine {\n    pub score: i32,\n}\n\npub fn compute_alpha_score(x: i32) -> i32 {\n    x + 1\n}\n",
        )
        .unwrap();
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"test":"vitest","build":"vite build"},"workspaces":["packages/*"]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("packages/web")).unwrap();
        std::fs::write(
            root.join("packages/web/package.json"),
            r#"{"name":"@app/web"}"#,
        )
        .unwrap();
        std::fs::write(root.join("Makefile"), ".PHONY: lint\nlint:\n\techo ok\n").unwrap();

        let cmds = WorkspaceEntityIndex::detect_repo_commands(root);
        assert!(cmds.iter().any(|c| c == "npm run test"));
        assert!(cmds.iter().any(|c| c == "npm run build"));
        assert!(cmds.iter().any(|c| c == "cargo test -p alpha-core"));
        assert!(cmds.iter().any(|c| c == "cargo check -p alpha-core"));
        assert!(cmds.iter().any(|c| c == "make lint"));

        let crates = WorkspaceEntityIndex::detect_workspace_crates(root);
        assert!(crates.iter().any(|e| e.kind == EntityKind::Repo && e.id == "alpha-core"));
        assert!(crates.iter().any(|e| e.id == "@app/web"));

        let syms = WorkspaceEntityIndex::extract_recent_symbols(
            root,
            &["crates/alpha/src/lib.rs".to_string()],
            4,
        );
        assert!(
            syms.iter()
                .any(|s| s.kind == EntityKind::Symbol && s.id == "compute_alpha_score")
        );
        assert!(
            syms.iter()
                .any(|s| s.path_or_ref == "crates/alpha/src/lib.rs#compute_alpha_score")
        );
    }
}
