//! Enrutador inteligente de tareas, comparativa empírica (`benchmarks.json`) y
//! selector de subagentes consciente de cuota en tiempo real entre Claude Code,
//! Codex CLI, Antigravity (`agy`) y OpenCode.

mod assess;
mod benchmarks;
mod budget;
mod cascade;
mod classify;
mod failover;
mod heuristics;
mod live_bench;
mod prompt_structurer;
mod prompt_tools;
mod session_audit;
mod subagents;
mod types;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_handoff;

pub use benchmarks::{
    benchmarks_path, classify_cost_tier, heuristic_baseline, load_benchmarks, load_benchmarks_from,
    model_key, record_turn_observation, record_turn_observation_for_task, save_benchmarks,
    save_benchmarks_to,
};
#[cfg(test)]
pub(crate) use budget::quota_pacing_weight;
pub use budget::{
    compute_engine_budgets, pick_quota_failover_route, rank_model_values, recommend_model,
    recommend_model_deep, recommend_model_with_stickiness,
};
pub use cascade::{build_rlm_cascade_plan, should_escalate_cascade};
pub use classify::{
    EFFORT_TIERS, EffortTierGuide, classify_delegate_intent, classify_model_role, classify_prompt,
    classify_prompt_calibrated, detect_delegate_domain, effort_tier_guide, estimate_prompt,
    is_ambiguous_estimate, recommend_delegate_effort,
};
pub use failover::{
    is_engine_circuit_open, is_failover_trigger, pick_cross_provider_verifier,
    pick_failover_candidate, pick_failover_candidate_for_error,
    pick_failover_candidate_with_cooldowns, pick_failover_engine, record_engine_failure,
    record_engine_success,
};
pub use heuristics::{break_even, evaluate_abstention, recommend_dynamic_effort};
pub use live_bench::{detect_live_proxy_url, run_live_benchmark_suite};
pub use prompt_structurer::{
    LocalStructureOutcome, structure_prompt_zero_cost, structure_prompt_zero_cost_in_dir,
};
pub use prompt_tools::{
    build_blind_diff_review_prompt, build_prompt_optimizer_instruction, clean_ai_optimized_prompt,
    coordinator_context, detect_multi_task_signals, optimize_prompt_with_ai, recommend_topology,
    simple_coordinator_context,
};
pub use session_audit::{
    AbComparison, AggregateMetrics, SessionAuditOptions, SessionAuditReport, SessionMetrics,
    audit_local_sessions, format_audit_report_tsv, parse_timestamp_secs, parse_transcript_file,
    parse_transcript_str,
};
pub use subagents::{pick_auto_subagent, pick_auto_subagent_for, recommend_subagent_matrix};
pub use types::{
    AbstentionVerdict, BenchmarkRunOutcome, BenchmarkStore, CandidateModelInfo, CascadePlan,
    CostTier, DelegateIntent, DynamicEffortBudget, EffortMode, EngineBudget, HandoffEstimate,
    ModelBenchmarkEntry, ModelRole, ModelValueRank, OrchestrationTopology, PromptOptimizeLanguage,
    PromptOptimizeOutcome, RoutingDecision, StickyCacheHint, SubagentRecommendation, TaskClass,
    TaskEstimate, TaskRunStats, ValueTier, quota_label,
};
