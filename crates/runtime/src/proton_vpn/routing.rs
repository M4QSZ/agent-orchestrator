//! Persisted per-CLI & component routing policy for Cockpit's app-isolated Proton VPN proxy.

use std::fs;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

use orchestrator_core::AgentKind;
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

/// Controls which CLI engines and Cockpit subsystems route traffic through the
/// app-isolated Proton VPN proxy (`127.0.0.1:18080`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VpnRoutingConfig {
    /// Google / Antigravity (`agy`)
    #[serde(default = "default_true")]
    pub antigravity: bool,
    /// OpenAI / Codex (`codex`)
    #[serde(default = "default_true")]
    pub codex: bool,
    /// Anthropic / Claude Code (`claude`)
    #[serde(default = "default_true")]
    pub claude: bool,
    /// OpenCode (`opencode`)
    #[serde(default)]
    pub opencode: bool,
    /// Google Colab & direct provider HTTP calls
    #[serde(default = "default_true")]
    pub colab_and_apis: bool,
}

impl Default for VpnRoutingConfig {
    fn default() -> Self {
        Self {
            antigravity: true,
            codex: true,
            claude: true,
            opencode: false,
            colab_and_apis: true,
        }
    }
}

impl VpnRoutingConfig {
    pub fn allows_agent(&self, kind: AgentKind) -> bool {
        match kind {
            AgentKind::Antigravity => self.antigravity,
            AgentKind::CodexCli => self.codex,
            AgentKind::ClaudeCode => self.claude,
            AgentKind::OpenCode => self.opencode,
        }
    }

    pub fn set_agent(&mut self, kind: AgentKind, enabled: bool) {
        match kind {
            AgentKind::Antigravity => self.antigravity = enabled,
            AgentKind::CodexCli => self.codex = enabled,
            AgentKind::ClaudeCode => self.claude = enabled,
            AgentKind::OpenCode => self.opencode = enabled,
        }
    }

    pub fn all_enabled() -> Self {
        Self {
            antigravity: true,
            codex: true,
            claude: true,
            opencode: true,
            colab_and_apis: true,
        }
    }

    pub fn all_disabled() -> Self {
        Self {
            antigravity: false,
            codex: false,
            claude: false,
            opencode: false,
            colab_and_apis: false,
        }
    }

    pub fn enabled_count(&self) -> usize {
        [
            self.antigravity,
            self.codex,
            self.claude,
            self.opencode,
            self.colab_and_apis,
        ]
        .into_iter()
        .filter(|b| *b)
        .count()
    }
}

fn routing_path() -> PathBuf {
    crate::skills::app_data_dir().join("vpn_routing.json")
}

fn load_from_disk() -> VpnRoutingConfig {
    let Ok(raw) = fs::read_to_string(routing_path()) else {
        return VpnRoutingConfig::default();
    };
    serde_json::from_str::<VpnRoutingConfig>(&raw).unwrap_or_default()
}

fn cache() -> &'static RwLock<VpnRoutingConfig> {
    static CACHE: OnceLock<RwLock<VpnRoutingConfig>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(load_from_disk()))
}

/// Returns the active per-CLI VPN routing config (cached in memory).
pub fn vpn_routing_config() -> VpnRoutingConfig {
    *cache().read().unwrap_or_else(|e| e.into_inner())
}

/// Persists and activates an updated per-CLI VPN routing config.
pub fn save_vpn_routing_config(cfg: VpnRoutingConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(&cfg).map_err(|e| e.to_string())?;
    crate::workspace_state::atomic_write_bytes(&routing_path(), &bytes)?;
    *cache().write().unwrap_or_else(|e| e.into_inner()) = cfg;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_routing_matches_legacy_engine_policy() {
        let cfg = VpnRoutingConfig::default();
        assert!(cfg.allows_agent(AgentKind::Antigravity));
        assert!(cfg.allows_agent(AgentKind::CodexCli));
        assert!(cfg.allows_agent(AgentKind::ClaudeCode));
        assert!(!cfg.allows_agent(AgentKind::OpenCode));
        assert!(cfg.colab_and_apis);
        assert_eq!(cfg.enabled_count(), 4);
    }

    #[test]
    fn set_agent_and_presets_toggle_cleanly() {
        let mut cfg = VpnRoutingConfig::all_disabled();
        assert_eq!(cfg.enabled_count(), 0);
        cfg.set_agent(AgentKind::OpenCode, true);
        assert!(cfg.allows_agent(AgentKind::OpenCode));
        assert_eq!(cfg.enabled_count(), 1);
        assert_eq!(VpnRoutingConfig::all_enabled().enabled_count(), 5);
    }
}
