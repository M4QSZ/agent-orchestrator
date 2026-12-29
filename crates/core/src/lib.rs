pub mod agent;
pub mod ansi;
pub mod chat_timeline;
pub mod pet_beta;
pub mod vpn;

pub use agent::{
    AgentEvent, AgentId, AgentKind, AgentLaunchSpec, AgentStatus, AgentSummary,
    PermissionProfile, StreamChannel, TaskNode, TaskPlan, TaskStatus,
};
pub use ansi::{AnsiColor, AnsiParser, AnsiStyle, StyledSegment};
pub use vpn::{
    VpnBackendKind, VpnConnectionState, VpnEvent, VpnGuardDecision, VpnGuardPolicy,
    VpnIsolationMode, VpnServiceStatus, VpnTunnelInfo, evaluate_vpn_guard,
};

/// Unified event envelope sent from `orchestrator-runtime` to the GPUI thread.
#[derive(Debug, Clone)]
pub enum RuntimeEvent {
    Agent(AgentEvent),
    Vpn(VpnEvent),
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::agent::parse_stream_json_line;
    use crate::vpn::evaluate_vpn_guard;

    #[test]
    fn parses_claude_and_antigravity_stream_json() {
        let id = AgentId::new();
        let line = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Hello from agent"}]}}"#;
        let events = parse_stream_json_line(id, AgentKind::ClaudeCode, line, Utc::now()).unwrap();
        assert!(matches!(events.first(), Some(AgentEvent::MarkdownDelta { markdown, .. }) if markdown.contains("Hello from agent")));

        let agy_line = r#"{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"READY"}}"#;
        let agy_events = parse_stream_json_line(id, AgentKind::Antigravity, agy_line, Utc::now()).unwrap();
        assert!(matches!(agy_events.first(), Some(AgentEvent::MarkdownDelta { markdown, .. }) if markdown == "READY"));
    }

    #[test]
    fn parses_codex_exec_json_item() {
        let id = AgentId::new();
        let line = r#"{"type":"item.completed","item":{"type":"agent_message","text":"Codex done"}}"#;
        let events = parse_stream_json_line(id, AgentKind::CodexCli, line, Utc::now()).unwrap();
        assert!(matches!(events.first(), Some(AgentEvent::MarkdownDelta { markdown, .. }) if markdown.contains("Codex done")));
    }

    #[test]
    fn strips_ansi_and_preserves_colors() {
        let mut parser = AnsiParser::new();
        let segs = parser.parse_chunk("\x1b[32mOK\x1b[0m plain");
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].text, "OK");
        assert_eq!(segs[0].style.fg, Some(AnsiColor::Green));
        assert_eq!(segs[1].text, " plain");
    }

    #[test]
    fn strict_app_only_policy_rejects_system_wide_vpn() {
        let mut tunnel = VpnTunnelInfo::default();
        tunnel.state = VpnConnectionState::Connected;
        tunnel.isolation_mode = VpnIsolationMode::SystemWideOrManual;

        let decision = evaluate_vpn_guard(VpnGuardPolicy::StrictAppOnly, &tunnel, true);
        assert!(matches!(decision, VpnGuardDecision::Blocked { .. }));

        tunnel.isolation_mode = VpnIsolationMode::AppScopedProxy;
        let allowed = evaluate_vpn_guard(VpnGuardPolicy::StrictAppOnly, &tunnel, true);
        assert_eq!(allowed, VpnGuardDecision::Allowed);
    }
}
