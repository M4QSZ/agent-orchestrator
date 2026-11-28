//! Telemetría local-first de Cockpit: aceptación de diffs, salud de herramientas, micro-skills,
//! perfil de estilo auto-aprendido (`.cockpit/rules/style.md`) y huellas conductuales de trayectorias.

mod behavioral;
pub mod sharing;
mod store;
mod summary;
mod types;

#[cfg(test)]
mod tests;

pub use behavioral::{analyze_behavioral_fingerprints, classify_failure_signature};
pub use store::{
    append_eval_case, append_event, append_trajectory_trace, load_eval_cases, load_events,
    load_micro_skills_brief, load_trajectory_traces, record_long_run, record_micro_skill,
    record_mobile_transport, record_session_crash, record_silent_failure, record_token_saving,
    record_turn_timing, record_ui_jank, record_vertical_workflow, trace_log_path,
};
pub use summary::{
    detect_turn_anomaly, distill_style_profile, distill_style_profile_from_disk,
    prunable_zero_use_tools, summarize,
};
pub use types::{
    BehavioralGroupStats, BehavioralReport, EvalCase, MicroSkillEntry, MicroSkillsStore,
    TelemetryEvent, TelemetrySummary, ToolHealthRow, TrajectoryTrace, VerticalHealthRow,
};
