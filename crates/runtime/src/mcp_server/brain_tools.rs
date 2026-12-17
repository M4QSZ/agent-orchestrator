//! Herramientas MCP del cerebro SQLite FTS5, Modo Simple diario, Presets y Deep Research ($0).

use std::path::Path;

use serde_json::{Value, json};

use super::fs_browse::resolve_fs_path;
use super::protocol::{err_text, mark_session_tainted, ok_text};

pub(super) fn handle_memory(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("recall");
    let proj_root = args
        .get("working_dir")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(|s| resolve_fs_path(Some(s)));
    match action {
        "remember" | "save" => {
            let scope_raw = args.get("scope").and_then(Value::as_str).unwrap_or("global");
            let scope = if scope_raw.eq_ignore_ascii_case("project") {
                proj_root
                    .as_deref()
                    .map(crate::memory_db::normalize_project_scope)
                    .unwrap_or_else(|| "global".into())
            } else {
                scope_raw.to_string()
            };
            let category = args.get("category").and_then(Value::as_str).unwrap_or("fact");
            let title = args.get("title").and_then(Value::as_str).unwrap_or("");
            let content = args.get("content").and_then(Value::as_str).unwrap_or("");
            let tags = args.get("tags").and_then(Value::as_str).unwrap_or("");
            match crate::memory_db::remember(&scope, category, title, content, tags) {
                Ok(entry) => ok_text(serde_json::to_string_pretty(&entry).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "list" => {
            let scope_filter = args
                .get("scope")
                .and_then(Value::as_str)
                .map(|s| {
                    if s.eq_ignore_ascii_case("project") {
                        proj_root
                            .as_deref()
                            .map(crate::memory_db::normalize_project_scope)
                            .unwrap_or_else(|| "global".into())
                    } else {
                        s.to_string()
                    }
                });
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            match crate::memory_db::list_memories(scope_filter.as_deref(), limit) {
                Ok(items) => ok_text(serde_json::to_string_pretty(&items).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "forget" | "delete" => {
            let Some(id) = args.get("id").and_then(Value::as_i64) else {
                return err_text("Pasa `id` entero para `action:'forget'`.".into());
            };
            match crate::memory_db::forget(id) {
                Ok(true) => ok_text(format!("Memoria #{id} eliminada.")),
                Ok(false) => err_text(format!("No existe la memoria #{id}.")),
                Err(e) => err_text(e),
            }
        }
        "supersede" => {
            let Some(id) = args.get("id").and_then(Value::as_i64) else {
                return err_text("Pasa `id` entero para `action:'supersede'`.".into());
            };
            let replaced_by = args.get("replaced_by_id").and_then(Value::as_i64);
            match crate::memory_db::supersede(id, replaced_by) {
                Ok(true) => ok_text(format!(
                    "Memoria #{id} marcada como `superseded` (replaced_by={:?}); ya no se inyectará en prompts.",
                    replaced_by
                )),
                Ok(false) => err_text(format!("No existe la memoria #{id}.")),
                Err(e) => err_text(e),
            }
        }
        "reinforce" => {
            let Some(id) = args.get("id").and_then(Value::as_i64) else {
                return err_text("Pasa `id` entero para `action:'reinforce'`.".into());
            };
            match crate::memory_db::reinforce(id) {
                Ok(true) => ok_text(format!("Memoria #{id} reforzada (mayor prioridad ACE/decay).")),
                Ok(false) => err_text(format!("No existe la memoria activa #{id}.")),
                Err(e) => err_text(e),
            }
        }
        "search_threads" => {
            let q = args.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            match crate::memory_db::search_threads(q, limit) {
                Ok(hits) => ok_text(serde_json::to_string_pretty(&hits).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "code_search" => {
            let q = args.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(15) as usize;
            let root = proj_root
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")));
            match crate::memory_db::search_code_semantic(&root, q, limit) {
                Ok(hits) => ok_text(serde_json::to_string_pretty(&hits).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        _ => {
            let q = args.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
            match crate::memory_db::recall(q, proj_root.as_deref(), limit) {
                Ok(items) => ok_text(serde_json::to_string_pretty(&items).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
    }
}

pub(super) fn handle_personal(args: &Value) -> Value {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("list_notes");
    match action {
        "save_note" => {
            let title = args.get("title").and_then(Value::as_str).unwrap_or("");
            let body = args.get("body").and_then(Value::as_str).unwrap_or("");
            let append = args.get("append").and_then(Value::as_bool).unwrap_or(false);
            match crate::personal_tools::save_note(title, body, append) {
                Ok(meta) => ok_text(serde_json::to_string_pretty(&meta).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "list_notes" => {
            let q = args.get("query").and_then(Value::as_str);
            let list = crate::personal_tools::list_notes(q);
            ok_text(serde_json::to_string_pretty(&list).unwrap_or_default())
        }
        "read_note" => {
            let title = args
                .get("title")
                .or_else(|| args.get("slug"))
                .and_then(Value::as_str)
                .unwrap_or("");
            match crate::personal_tools::read_note(title) {
                Ok(body) => ok_text(body),
                Err(e) => err_text(e),
            }
        }
        "add_reminder" => {
            let title = args.get("title").and_then(Value::as_str).unwrap_or("");
            let mins = args.get("in_minutes").and_then(Value::as_i64).unwrap_or(30);
            match crate::personal_tools::add_reminder(title, mins) {
                Ok(rem) => ok_text(serde_json::to_string_pretty(&rem).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "list_reminders" => {
            let include_done = args.get("include_done").and_then(Value::as_bool).unwrap_or(false);
            let list = crate::personal_tools::list_reminders(include_done);
            ok_text(serde_json::to_string_pretty(&list).unwrap_or_default())
        }
        "complete_reminder" => {
            let Some(id) = args.get("id").and_then(Value::as_u64) else {
                return err_text("Pasa `id` del recordatorio a completar.".into());
            };
            match crate::personal_tools::complete_reminder(id) {
                Ok(true) => ok_text(format!("Recordatorio #{id} completado.")),
                Ok(false) => err_text(format!("No existe el recordatorio #{id}.")),
                Err(e) => err_text(e),
            }
        }
        "list_calendar" => {
            let days = args.get("days_ahead").and_then(Value::as_u64).unwrap_or(7);
            let res = crate::personal_tools::list_calendar_events(days);
            if res
                .get("google_calendar")
                .and_then(Value::as_str)
                .is_some_and(|s| s.starts_with("connected"))
            {
                mark_session_tainted();
            }
            ok_text(serde_json::to_string_pretty(&res).unwrap_or_default())
        }
        "add_event" => {
            let title = args.get("title").and_then(Value::as_str).unwrap_or("");
            let start = args.get("start").and_then(Value::as_str).unwrap_or("");
            let end = args.get("end").and_then(Value::as_str).unwrap_or("");
            let notes = args.get("notes").and_then(Value::as_str).unwrap_or("");
            match crate::personal_tools::add_agenda_event_in(
                &crate::skills::app_data_dir(),
                title,
                start,
                end,
                notes,
            ) {
                Ok(ev) => ok_text(serde_json::to_string_pretty(&ev).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        other => err_text(format!("Acción desconocida `{other}` en `cockpit_personal`.")),
    }
}

pub(super) fn handle_research(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("list");
    let root = resolve_fs_path(args.get("working_dir").and_then(Value::as_str));
    match action {
        "start" => {
            let topic = args.get("topic").and_then(Value::as_str).unwrap_or("");
            match crate::research::start_or_open_dossier(&root, topic) {
                Ok(d) => ok_text(serde_json::to_string_pretty(&d).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "fetch_source" => {
            let slug = args.get("slug").and_then(Value::as_str).unwrap_or("");
            let url = args.get("url").and_then(Value::as_str).unwrap_or("");
            let max_chars = args.get("max_chars").and_then(Value::as_u64).unwrap_or(6_000) as usize;
            match crate::research::fetch_and_add_source(&root, slug, url, max_chars) {
                Ok((_dossier, src)) => {
                    if !src.injection_flags.is_empty() {
                        mark_session_tainted();
                    }
                    ok_text(serde_json::to_string_pretty(&src).unwrap_or_default())
                }
                Err(e) => err_text(e),
            }
        }
        "record" => {
            let slug = args.get("slug").and_then(Value::as_str).unwrap_or("");
            let findings: Vec<String> = args
                .get("findings")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let summary = args.get("summary").and_then(Value::as_str);
            match crate::research::record_findings(&root, slug, &findings, summary) {
                Ok(md_path) => ok_text(format!("Reporte actualizado en `{}`", md_path.display())),
                Err(e) => err_text(e),
            }
        }
        "read" => {
            let slug = args.get("slug").and_then(Value::as_str).unwrap_or("");
            let md_path = crate::research::dossier_markdown_path(&root, slug);
            match std::fs::read_to_string(&md_path) {
                Ok(txt) => ok_text(txt),
                Err(e) => err_text(format!("No se pudo leer `{}`: {e}", md_path.display())),
            }
        }
        _ => {
            let list: Vec<Value> = crate::research::list_dossiers(&root)
                .into_iter()
                .map(|d| {
                    json!({
                        "slug": d.slug,
                        "topic": d.topic,
                        "sources": d.sources.len(),
                        "findings": d.findings.len(),
                        "report": crate::research::dossier_markdown_path(Path::new(&root), &d.slug).display().to_string(),
                    })
                })
                .collect();
            ok_text(serde_json::to_string_pretty(&list).unwrap_or_default())
        }
    }
}

pub(super) fn handle_preset(args: &Value) -> Value {
    let action = args.get("action").and_then(Value::as_str).unwrap_or("list");
    let proj_root = args
        .get("working_dir")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(|s| resolve_fs_path(Some(s)));
    match action {
        "save" => {
            let p = crate::presets::PresetProfile {
                id: args.get("id").and_then(Value::as_str).unwrap_or("").into(),
                name: args.get("name").and_then(Value::as_str).unwrap_or("").into(),
                mode: args.get("mode").and_then(Value::as_str).unwrap_or("both").into(),
                description: args.get("description").and_then(Value::as_str).unwrap_or("").into(),
                preferred_model: args.get("preferred_model").and_then(Value::as_str).map(str::to_string),
                effort: args.get("effort").and_then(Value::as_str).unwrap_or("medium").into(),
                token_budget: args.get("token_budget").and_then(Value::as_u64).map(|v| v as u32),
                enabled_bridges: args
                    .get("enabled_bridges")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                    .unwrap_or_else(|| vec!["cockpit".into()]),
                skills: args
                    .get("skills")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                    .unwrap_or_default(),
                system_instructions: args.get("system_instructions").and_then(Value::as_str).unwrap_or("").into(),
                builtin: false,
            };
            match crate::presets::save_custom_preset(p, proj_root.as_deref()) {
                Ok(saved) => ok_text(serde_json::to_string_pretty(&saved).unwrap_or_default()),
                Err(e) => err_text(e),
            }
        }
        "delete" => {
            let id = args.get("id").and_then(Value::as_str).unwrap_or("");
            match crate::presets::delete_custom_preset(id, proj_root.as_deref()) {
                Ok(true) => ok_text(format!("Preset `{id}` eliminado.")),
                Ok(false) => err_text(format!("Preset custom `{id}` no encontrado.")),
                Err(e) => err_text(e),
            }
        }
        _ => {
            let mode = args.get("mode").and_then(Value::as_str);
            let list = crate::presets::list_presets(proj_root.as_deref(), mode);
            ok_text(serde_json::to_string_pretty(&list).unwrap_or_default())
        }
    }
}
