//! Inteligencia de código en Rust puro: esqueletos estructurales (`fs_skeleton`),
//! repomap determinista en caché, radio de impacto (`blast_radius`), co-cambios en Git
//! y sugerencia de tests impactados (`impacted_tests_hint`).
//!
//! Cero dependencias C/C++ para compilaciones rápidas en Windows, Linux y macOS.

mod blast;
mod graph;
mod highlight;
mod repomap;
mod session_snapshot;
mod skeleton;
mod skeleton_brace;
mod skeleton_extra;
mod symbol_edit;
mod symbols;

#[cfg(test)]
mod tests;

pub use blast::{blast_radius, cochange_neighbors, impacted_tests_hint};
pub use graph::{graph_call_path, graph_explore, graph_query};
pub use highlight::{HighlightSpan, HighlightState, TokenKind, highlight_code_line, highlight_code_line_stateful};
pub use repomap::build_or_load_repomap;
pub use session_snapshot::{
    DEFAULT_MAX_SNAPSHOT_BYTES, DEFAULT_SNAPSHOT_TIMEOUT, build_turn1_workspace_snapshot,
    is_valid_snapshot_project_dir,
};
pub use skeleton::{extract_skeleton, extract_skeleton_focused};
pub use symbol_edit::{
    SymbolEditResult, extract_symbol_source, find_symbol_span, replace_symbol_body,
};
pub use symbols::{
    DelimiterBalance, SymbolSpan, check_delimiter_balance, enclosing_symbol,
    is_skeleton_supported, symbol_ranges_for_file,
};
