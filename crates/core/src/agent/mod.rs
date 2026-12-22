//! Tipos centrales de agentes, planes de tareas estructurados y parser unificado NDJSON.
//!
//! Normaliza el flujo en vivo de **Claude Code**, **Codex CLI**, **Antigravity (`agy`)**
//! y **OpenCode** en una secuencia uniforme de [`AgentEvent`].

mod activity;
mod parser_agy;
mod parser_claude;
mod parser_codex;
mod parser_opencode;
mod stream_helpers;
mod task_plan;
mod task_plan_markdown;
mod task_plan_parse;
mod types;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_task_plan;

pub use activity::friendly_activity;
pub use parser_agy::strip_system_message_blocks;
pub use parser_opencode::{parse_stream_json_line, parse_stream_json_line_with_state};
pub use stream_helpers::StreamParseState;
pub use task_plan::{TaskNode, TaskPlan, TaskStatus};
pub use types::{
    AgentEvent, AgentId, AgentKind, AgentLaunchSpec, AgentStatus, AgentSummary, PermissionProfile,
    StreamChannel,
};
