//! Persistencia JSON por app de Cockpit Suite Live View (Efecto WOW local, 0 tokens extra).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

pub const SUITE_APP_IDS: [&str; 4] = ["inertia", "orbit", "tess", "kepler"];
const PREFS_FILE: &str = "suite_live_prefs.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SuiteAppLivePrefs {
    pub show_live_window: bool,
    pub wow_step_animation: bool,
    pub step_delay_ms: u16,
    pub idle_low_power: bool,
}

impl Default for SuiteAppLivePrefs {
    fn default() -> Self {
        Self {
            show_live_window: false,
            wow_step_animation: true,
            step_delay_ms: 60,
            idle_low_power: true,
        }
    }
}

impl SuiteAppLivePrefs {
    pub fn to_live_view_json(&self) -> Value {
        json!({
            "show_live_window": self.show_live_window,
            "wow_step_animation": self.wow_step_animation,
            "step_delay_ms": self.step_delay_ms,
            "idle_low_power": self.idle_low_power,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SuiteLiveConfig {
    pub apps: BTreeMap<String, SuiteAppLivePrefs>,
}

impl Default for SuiteLiveConfig {
    fn default() -> Self {
        let apps = SUITE_APP_IDS
            .into_iter()
            .map(|id| (id.to_string(), SuiteAppLivePrefs::default()))
            .collect();
        Self { apps }
    }
}

impl SuiteLiveConfig {
    pub fn prefs_for(&self, app_id: &str) -> SuiteAppLivePrefs {
        self.apps.get(&app_id.trim().to_ascii_lowercase()).cloned().unwrap_or_default()
    }

    pub fn set_for(&mut self, app_id: &str, prefs: SuiteAppLivePrefs) {
        self.apps.insert(app_id.trim().to_ascii_lowercase(), prefs);
    }
}

pub fn suite_live_config_path() -> PathBuf {
    if let Ok(custom) = std::env::var("COCKPIT_SUITE_PREFS_PATH")
        && !custom.trim().is_empty()
    {
        return PathBuf::from(custom.trim());
    }
    app_data_dir().join(PREFS_FILE)
}

pub fn read_suite_live_config() -> SuiteLiveConfig {
    let Ok(raw) = std::fs::read_to_string(suite_live_config_path()) else {
        return SuiteLiveConfig::default();
    };
    let mut cfg: SuiteLiveConfig = serde_json::from_str(&raw).unwrap_or_default();
    for id in SUITE_APP_IDS {
        cfg.apps.entry(id.to_string()).or_default();
    }
    cfg
}

pub fn save_suite_live_config(cfg: &SuiteLiveConfig) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(cfg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    atomic_write_bytes(&suite_live_config_path(), &bytes).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_json_roundtrip_work() {
        let mut cfg = SuiteLiveConfig::default();
        for id in SUITE_APP_IDS {
            let p = cfg.prefs_for(id);
            assert!(!p.show_live_window && p.wow_step_animation && p.idle_low_power);
            assert_eq!(p.step_delay_ms, 60);
        }
        cfg.set_for("inertia", SuiteAppLivePrefs { show_live_window: true, step_delay_ms: 45, ..Default::default() });
        save_suite_live_config(&cfg).expect("save suite_live_prefs");
        let loaded = read_suite_live_config();
        assert!(loaded.prefs_for("inertia").show_live_window);
        assert_eq!(loaded.prefs_for("inertia").step_delay_ms, 45);
        assert_eq!(loaded.prefs_for("orbit"), SuiteAppLivePrefs::default());
    }
}
