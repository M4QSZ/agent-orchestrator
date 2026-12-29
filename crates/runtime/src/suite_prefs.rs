//! Persistencia JSON por app de Cockpit Suite Live View (ventana en vivo local, 0 tokens extra).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

pub const SUITE_APP_IDS: [&str; 4] = ["inertia", "cluster", "orbit", "kepler"];
const PREFS_FILE: &str = "suite_live_prefs.json";

/// Normaliza el id de app de Cockpit Suite (`tess` se fusionó en `kepler`).
pub fn normalize_suite_app_id(app_id: &str) -> String {
    match app_id.trim().to_ascii_lowercase().as_str() {
        "tess" => "kepler".to_string(),
        other => other.to_string(),
    }
}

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
        self.apps.get(&normalize_suite_app_id(app_id)).cloned().unwrap_or_default()
    }

    pub fn set_for(&mut self, app_id: &str, prefs: SuiteAppLivePrefs) {
        self.apps.insert(normalize_suite_app_id(app_id), prefs);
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

pub(crate) fn parse_suite_live_config(raw: &str) -> SuiteLiveConfig {
    let has_explicit_kepler = serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|v| v.get("apps")?.get("kepler").map(|_| true))
        .unwrap_or(false);
    let mut cfg: SuiteLiveConfig = serde_json::from_str(raw).unwrap_or_default();
    if let Some(legacy_tess) = cfg.apps.remove("tess")
        && !has_explicit_kepler
    {
        cfg.apps.insert("kepler".to_string(), legacy_tess);
    }
    for id in SUITE_APP_IDS {
        cfg.apps.entry(id.to_string()).or_default();
    }
    cfg
}

pub fn read_suite_live_config_from(path: &Path) -> SuiteLiveConfig {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return SuiteLiveConfig::default();
    };
    parse_suite_live_config(&raw)
}

pub fn read_suite_live_config() -> SuiteLiveConfig {
    read_suite_live_config_from(&suite_live_config_path())
}

pub fn save_suite_live_config_to(path: &Path, cfg: &SuiteLiveConfig) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(cfg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    atomic_write_bytes(path, &bytes).map_err(std::io::Error::other)
}

pub fn save_suite_live_config(cfg: &SuiteLiveConfig) -> std::io::Result<()> {
    save_suite_live_config_to(&suite_live_config_path(), cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_json_roundtrip_work() {
        assert_eq!(SUITE_APP_IDS, ["inertia", "cluster", "orbit", "kepler"]);
        assert_eq!(normalize_suite_app_id("Tess"), "kepler");
        let mut cfg = SuiteLiveConfig::default();
        for id in SUITE_APP_IDS {
            let p = cfg.prefs_for(id);
            assert!(!p.show_live_window && p.wow_step_animation && p.idle_low_power);
            assert_eq!(p.step_delay_ms, 60);
        }
        cfg.set_for("cluster", SuiteAppLivePrefs { show_live_window: true, step_delay_ms: 45, ..Default::default() });
        let tmp = std::env::temp_dir().join(format!("cockpit-suite-prefs-test-{}.json", std::process::id()));
        save_suite_live_config_to(&tmp, &cfg).expect("save suite_live_prefs");
        let loaded = read_suite_live_config_from(&tmp);
        let _ = std::fs::remove_file(&tmp);
        assert!(loaded.prefs_for("cluster").show_live_window);
        assert_eq!(loaded.prefs_for("cluster").step_delay_ms, 45);
        assert_eq!(loaded.prefs_for("orbit"), SuiteAppLivePrefs::default());

        let migrated = parse_suite_live_config(r#"{"apps":{"tess":{"show_live_window":true}}}"#);
        assert!(migrated.apps.get("tess").is_none());
        assert!(migrated.prefs_for("kepler").show_live_window);
        assert!(migrated.apps.contains_key("cluster"));
    }
}
