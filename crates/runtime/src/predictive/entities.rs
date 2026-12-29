//! Índice de entidades de workspace (`$0`, sin subprocesos bloqueantes) para menciones `@`
//! enriquecidas y predicción inline *ghost-text* consciente del repositorio, proyectos, crates,
//! skills, ramas Git, puentes MCP, modelos, presets, hilos recientes, equipos remotos y símbolos.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::autocomplete_usage::{fold_spanish, is_stopword_pub};
use crate::code_intel::{is_skeleton_supported, symbol_ranges_for_file};

mod files;
mod matching;
mod symbols;
#[cfg(test)]
mod tests;
mod workspace;

pub use files::WorkspaceFileEntry;
pub use matching::detect_entity_cue;
use matching::{
    collect_draft_tokens,
    entity_already_in_draft_tokens,
    is_connector_word,
    is_generic_freeform_word,
    match_cli_command_inline,
    score_text_match,
    starts_with_folded,
};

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
                | Self::Command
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
                | Self::Command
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
    pub preset_ids: Vec<String>,
    pub workspace_files: Vec<WorkspaceFileEntry>,
}

impl WorkspaceEntityIndex {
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

        // 0. Comandos CLI multi-palabra (`cargo te`, `git st`, `npm r`, `corre cargo ch`).
        if let Some(cmd_hit) =
            match_cli_command_inline(&self.entities, current_line, ends_with_space, cue_kind)
        {
            return Some(cmd_hit);
        }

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
