//! Cloudflare Code Mode MCP (`cockpit_search` + `cockpit_execute`) y compresión TSV/Markdown.
//!
//! Activable con `COCKPIT_MCP_PROFILE=codemode` (alias `2tool` / `cloudflare`) o vía
//! `cockpit_settings(mcp_profile: "codemode")` sin romper el modo por defecto.

use super::*;

#[cfg(test)]
mod codemode_tests;
mod operations;
mod refs;
mod response;
mod search;

use operations::{NormalizedExecuteOp, parse_execute_op};
pub(in crate::mcp_server) use operations::extract_execute_ops;
use refs::{StepMemory, resolve_args_refs, value_to_inline_str};
use response::{
    apply_result_projection,
    compress_agent_response_for_tool,
    default_max_chars_for_tool,
};
#[cfg(test)]
pub(in crate::mcp_server) use response::compress_agent_response;
pub(in crate::mcp_server) use search::handle_codemode_search;

const MAX_EXECUTE_OPS: usize = 12;
const MAX_EXECUTE_OUTPUT_CHARS: usize = 8_192;

fn sanitize_tsv_cell(raw: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut prev_ws = false;
    let mut count = 0usize;
    for ch in raw.chars() {
        let mapped = match ch {
            '\t' | '\n' | '\r' => ' ',
            other => other,
        };
        if mapped == ' ' {
            if prev_ws || out.is_empty() {
                continue;
            }
            prev_ws = true;
        } else {
            prev_ws = false;
        }
        if count >= max_chars {
            if max_chars >= 3 {
                while out.chars().count() > max_chars - 1 {
                    out.pop();
                }
                out.push('…');
            }
            break;
        }
        out.push(mapped);
        count += 1;
    }
    out.trim_end().to_string()
}

/// Tool 2 (`cockpit_execute`): orquestación secuencial en 1 round-trip con referencias
/// (`$prev`, `$0.result.id`, `$step_id.field`), bloqueo de recursión y salida TSV/Markdown.
pub(super) fn handle_codemode_execute(args: &Value, allow_pc_control: bool, depth: u32) -> Value {
    let ops = match extract_execute_ops(args) {
        Ok(list) => list,
        Err(msg) => return err_text(msg),
    };
    if ops.is_empty() {
        return err_text("`ops` cannot be empty".into());
    }
    if ops.len() > MAX_EXECUTE_OPS {
        return err_text(format!(
            "Execute exceeds limit of {MAX_EXECUTE_OPS} ops (received {}). No ops executed.",
            ops.len()
        ));
    }

    // Validate all ops (reject null items, malformed entries, missing tool & recursion) before running any op.
    let null_count = ops.iter().filter(|v| v.is_null()).count();
    let mut normalized: Vec<NormalizedExecuteOp> = Vec::with_capacity(ops.len());
    for (idx, op) in ops.iter().enumerate() {
        match parse_execute_op(idx, op, ops.len(), null_count) {
            Ok(parsed) => normalized.push(parsed),
            Err(msg) => return err_text(msg),
        }
    }

    let format = match args
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("tsv")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "md" | "markdown" => "md",
        _ => "tsv",
    };
    let continue_on_error = args
        .get("continue_on_error")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let summary_only = args
        .get("summary_only")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let page_limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| n.clamp(1, 500) as usize);
    let page_offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;

    let mut media = Vec::new();
    let mut history: Vec<StepMemory> = Vec::with_capacity(normalized.len());
    let mut op_meta: Vec<(String, usize, Option<String>)> = Vec::with_capacity(normalized.len());
    let mut summary_rows: Vec<(usize, String, String, bool, usize, String)> =
        Vec::with_capacity(normalized.len());
    let mut aborted = false;

    for (idx, op) in normalized.into_iter().enumerate() {
        let tool = op.tool;
        let step_id = op.step_id;
        let resolved_args = resolve_args_refs(&op.raw_args, &history);
        let max_chars = op.max_chars;
        let target_path = resolved_args
            .get("path")
            .and_then(Value::as_str)
            .map(|p| p.replace('\\', "/").to_ascii_lowercase());

        let res = call_tool_with_depth(&tool, &resolved_args, allow_pc_control, depth);
        let is_err = res.get("isError").and_then(Value::as_bool).unwrap_or(false);
        let (text, blocks) = operation_content(res);
        media.extend(blocks);
        let parsed = serde_json::from_str::<Value>(&text).ok();
        let preview = sanitize_tsv_cell(&text, 72);

        summary_rows.push((idx, step_id.clone(), tool.clone(), is_err, text.len(), preview));
        op_meta.push((tool, max_chars, target_path));
        history.push(StepMemory {
            id: step_id,
            text,
            parsed,
            is_err,
        });

        if is_err && !continue_on_error {
            aborted = true;
            break;
        }
    }

    let mut out = String::new();
    let single_compact = summary_rows.len() == 1
        && !summary_only
        && summary_rows[0].1.is_empty();

    if single_compact {
        let (_, _, tool, is_err, chars, _) = &summary_rows[0];
        let st = if *is_err { "err" } else { "ok" };
        let projected = apply_result_projection(&history[0].text, args);
        let compressed = compress_agent_response_for_tool(
            tool,
            &projected,
            format,
            op_meta[0].1,
            page_limit,
            page_offset,
        );
        out.push_str(&format!("# {tool} ({st} · {chars}c)\n"));
        out.push_str(&compressed);
    } else {
        if format == "md" {
            out.push_str("| # | id | tool | status | chars | preview |\n");
            out.push_str("| --- | --- | --- | --- | --- | --- |\n");
            for (idx, id, tool, is_err, chars, preview) in &summary_rows {
                let id_disp = if id.is_empty() { "-" } else { id.as_str() };
                let st = if *is_err { "err" } else { "ok" };
                let esc = preview.replace('|', "\\|");
                out.push_str(&format!("| {idx} | {id_disp} | {tool} | {st} | {chars} | {esc} |\n"));
            }
        } else {
            out.push_str("idx\tid\ttool\tstatus\tchars\tpreview\n");
            for (idx, id, tool, is_err, chars, preview) in &summary_rows {
                let id_disp = if id.is_empty() { "-" } else { id.as_str() };
                let st = if *is_err { "err" } else { "ok" };
                out.push_str(&format!("{idx}\t{id_disp}\t{tool}\t{st}\t{chars}\t{preview}\n"));
            }
        }

        if !summary_only && !history.is_empty() {
            if history.len() == 1 {
                let projected = apply_result_projection(&history[0].text, args);
                let compressed = compress_agent_response_for_tool(
                    &op_meta[0].0,
                    &projected,
                    format,
                    op_meta[0].1,
                    page_limit,
                    page_offset,
                );
                if format == "md" {
                    out.push_str("\n### Result\n");
                } else {
                    out.push_str("\n# result\n");
                }
                out.push_str(&compressed);
            } else {
                // Multi-op batch: emit bodies for ALL ops (instead of discarding ops[0..n-1]),
                // skipping earlier `fs_read_range` bodies superseded by a later `fs_patch` on the same file.
                let last_idx = history.len() - 1;
                let per_non_final_cap = (MAX_EXECUTE_OUTPUT_CHARS / history.len()).clamp(800, 3_600);
                for (i, step) in history.iter().enumerate() {
                    let (ref tool, max_chars, ref target_path) = op_meta[i];
                    let superseded_read = i < last_idx
                        && tool == "fs_read_range"
                        && target_path.as_ref().is_some_and(|p| {
                            op_meta[i + 1..].iter().any(|(later_tool, _, later_path)| {
                                later_tool == "fs_patch" && later_path.as_ref() == Some(p)
                            })
                        });
                    if superseded_read {
                        continue;
                    }
                    let is_last = i == last_idx;
                    let projected = if is_last {
                        apply_result_projection(&step.text, args)
                    } else {
                        step.text.clone()
                    };
                    let cap = if is_last {
                        max_chars
                    } else {
                        max_chars.min(per_non_final_cap)
                    };
                    let (lim, off) = if is_last { (page_limit, page_offset) } else { (None, 0) };
                    let compressed = compress_agent_response_for_tool(tool, &projected, format, cap, lim, off);
                    if format == "md" {
                        out.push_str(&format!("\n### [{i}] {tool}\n"));
                    } else {
                        out.push_str(&format!("\n# [{i}] {tool}\n"));
                    }
                    out.push_str(&compressed);
                }
            }
        }
    }

    if out.len() > MAX_EXECUTE_OUTPUT_CHARS {
        let raw_len = out.len();
        let spill_suffix = crate::cli_filter::save_spill_ticket(&out)
            .map(|id| {
                format!(
                    "\n…[capped at 8KB · full output in @spill:{id} · use fs_read_range(path:\"@spill:{id}\")]"
                )
            })
            .unwrap_or_else(|| "\n…[capped at 8KB]".to_string());
        let cap = MAX_EXECUTE_OUTPUT_CHARS.saturating_sub(spill_suffix.len());
        let cut = out.floor_char_boundary(cap);
        out.truncate(cut);
        out.push_str(&spill_suffix);
        crate::telemetry::record_token_saving("codemode", raw_len, out.len(), "cockpit_execute_spill");
    }

    with_media(if aborted { err_text(out) } else { ok_text(out) }, media)
}
