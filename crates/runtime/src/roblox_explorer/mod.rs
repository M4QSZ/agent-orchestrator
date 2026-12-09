//! Cliente MCP stdio directo (`$0` tokens) para Roblox Studio (`StudioMCP.exe --stdio`).
//!
//! Usado por el panel derecho Roblox Studio Explorer para listar instancias abiertas de Studio,
//! navegar el `DataModel` bajo demanda (`max_depth: 1`), buscar por palabras clave e
//! inspeccionar propiedades/atributos sin consumir tokens de IA.

mod api;
mod audits_watch;
mod direct_edit;
mod import_ugc_audit;
mod parse_inspect;
mod parse_tree;
mod session;
mod types;

#[cfg(test)]
mod tests;

pub use api::{
    ensure_edit_mode, fetch_children, get_studio_state, inspect_node, list_studios, search_nodes,
};
pub use audits_watch::{
    RobloxPerfReport, RobloxUiAuditIssue, RobloxUiAuditReport, WatchItem, WatchKind,
    WatchReadResult, build_perf_memory_check_luau, build_ui_audit_luau, build_watchlist_read_luau,
    build_watchlist_write_luau, format_perf_report, format_ui_audit_report,
    format_watchlist_prompt_snippet, parse_perf_output, parse_ui_audit_output,
    parse_watchlist_read_output, refresh_watchlist_batch, run_live_gui_snapshot,
    run_live_perf_check, run_live_scene_snapshot, run_live_ui_audit, run_live_ui_style,
    write_watchlist_item,
};
pub use import_ugc_audit::{
    RobloxImportIssue, RobloxImportVerifyReport, RobloxUgcAuditReport, build_import_verify_luau,
    build_ugc_audit_luau, format_import_verify_report, format_ugc_audit_report,
    parse_import_verify_output, parse_ugc_audit_output, run_live_import_verify, run_live_ugc_audit,
};
pub use direct_edit::{
    EDITABLE_PROPERTIES, LuauScalarValue, build_get_tags_luau, build_resolve_instance_luau,
    build_set_attribute_luau, build_set_property_luau, build_tag_luau, escape_luau_string,
    execute_edit_luau, execute_live_luau, execute_live_luau_timeout, inspect_node_with_tags,
    parse_luau_scalar, parse_tags_luau_output, set_attribute, set_property, set_tag,
};
pub use parse_inspect::parse_inspect_payload;
pub use parse_tree::{
    parse_state_text, parse_studios_payload, parse_tree_payload, sort_children, sort_root_services,
};
pub use session::shutdown;
pub use types::{RobloxNodeInspect, RobloxTreeNode, StudioInstanceInfo};
