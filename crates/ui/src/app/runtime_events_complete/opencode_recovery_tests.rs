use super::*;

#[test]
fn detects_opencode_failed_to_drain_session_case_insensitively() {
    assert!(is_opencode_drain_session_error("Failed to drain Session"));
    assert!(is_opencode_drain_session_error(
        "Error: failed to drain session (exit 1)"
    ));
    assert!(!is_opencode_drain_session_error("rate limit exceeded"));
}

#[test]
fn detects_agy_invalid_argument_and_code_400_errors() {
    assert!(is_agy_stale_session_error("API error: INVALID_ARGUMENT (code 400)"));
    assert!(is_agy_stale_session_error("rpc error: code: 400 bad request"));
    assert!(is_agy_stale_session_error("HTTP status 400 invalid argument"));
    assert!(!is_agy_stale_session_error("rate limit exceeded (429)"));
    assert!(!is_agy_stale_session_error("timeout after 4000ms"));
    assert!(is_invalid_model_selection_error(
        "invalid model selection (--model \"gemini-4-neon-xhigh\" --effort \"\"): model gemini-4-neon-xhigh is not recognized as a known model"
    ));
    assert!(!is_invalid_model_selection_error("connection reset by peer"));
}

#[test]
fn detects_agy_interrupted_and_allows_short_narration_retries() {
    assert!(is_agy_interrupted_error("interrupted"));
    assert!(is_agy_interrupted_error("  Interrupted  "));
    assert!(is_agy_interrupted_error(
        "Antigravity devolvió 'interrupted' en la sesión previa; sesión reiniciada automáticamente"
    ));
    assert!(!is_agy_interrupted_error("Stopped by user"));
    assert!(!is_agy_interrupted_error("interrupted by user"));

    let short_narration = "Voy a inspeccionar los archivos y ejecutar la verificación.";
    let long_narration = "x".repeat(SHORT_NARRATION_RETRY_LIMIT_CHARS);

    // AGY HTTP 400 retries with empty text or short narration (< 400 chars), not >= 400 chars.
    assert!(stale_session_retry_allowed(
        AgentKind::Antigravity,
        "API error: INVALID_ARGUMENT (code 400)",
        ""
    ));
    assert!(stale_session_retry_allowed(
        AgentKind::Antigravity,
        "API error: INVALID_ARGUMENT (code 400)",
        short_narration
    ));
    assert!(!stale_session_retry_allowed(
        AgentKind::Antigravity,
        "API error: INVALID_ARGUMENT (code 400)",
        &long_narration
    ));

    // AGY "interrupted" retries 1x on clean session with empty or short narration.
    assert!(stale_session_retry_allowed(
        AgentKind::Antigravity,
        "interrupted",
        ""
    ));
    assert!(stale_session_retry_allowed(
        AgentKind::Antigravity,
        "Antigravity devolvió 'interrupted' en la sesión previa",
        short_narration
    ));
    assert!(!stale_session_retry_allowed(
        AgentKind::Antigravity,
        "interrupted",
        &long_narration
    ));

    // OpenCode drain still requires empty markdown.
    assert!(stale_session_retry_allowed(
        AgentKind::OpenCode,
        "Failed to drain Session",
        ""
    ));
    assert!(!stale_session_retry_allowed(
        AgentKind::OpenCode,
        "Failed to drain Session",
        short_narration
    ));
}

#[test]
fn codex_cache_hit_ratio_does_not_double_count_cached_tokens() {
    // Codex input already includes cache: 90k cached out of 100k input = 90%.
    let codex_pct = cache_hit_ratio_pct(AgentKind::CodexCli, 100_000, 90_000);
    assert!((codex_pct - 90.0).abs() < 0.01);

    // Claude/AGY/OpenCode report uncached input + cached tokens separately: 90k / (10k + 90k) = 90%.
    let claude_pct = cache_hit_ratio_pct(AgentKind::ClaudeCode, 10_000, 90_000);
    assert!((claude_pct - 90.0).abs() < 0.01);

    assert_eq!(cache_hit_ratio_pct(AgentKind::CodexCli, 0, 0), 0.0);
}

#[test]
fn silent_exit0_tool_turn_with_active_plan_is_valid_intermediate_step() {
    // Valid silent persistent step: exit 0, no error, empty markdown, executed tools, persistent, actionable plan.
    assert!(is_valid_silent_persistent_step(
        false,
        Some(0),
        false,
        "   ",
        true,
        true,
        true
    ));
    // Empty response with NO tools and NO file changes remains an error.
    assert!(!is_valid_silent_persistent_step(
        false,
        Some(0),
        false,
        "",
        false,
        true,
        true
    ));
    // Non-zero exit or non-persistent mode or inactive plan does not qualify.
    assert!(!is_valid_silent_persistent_step(
        false,
        Some(1),
        false,
        "",
        true,
        true,
        true
    ));
    assert!(!is_valid_silent_persistent_step(
        false,
        Some(0),
        false,
        "",
        true,
        false,
        true
    ));
    assert!(!is_valid_silent_persistent_step(
        false,
        Some(0),
        false,
        "",
        true,
        true,
        false
    ));
}
