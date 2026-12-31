#![recursion_limit = "256"]

pub mod accounts;
pub mod agent_runner;
pub mod app_settings;
pub mod approvals;
pub mod assistant_bot;
pub mod attachments;
pub mod bridges;
pub mod cli_catalog;
pub mod gws_mcp;
pub mod cli_filter;
pub mod code_intel;
pub mod compact_context;
pub mod history;
pub mod loop_guard;
pub mod mcp_server;
pub mod models;
pub mod orchestrator;
pub mod pc_control;
pub mod pc_overlay;
pub mod proton_vpn;
pub mod router;
pub mod skills;
pub mod suite_prefs;
pub mod system_audio;
pub mod ui_sounds;
pub mod voice;
pub mod voice_playback;
pub mod tiny_asr;
pub mod live_voice;
pub mod license;
pub mod workspace_state;

pub use orchestrator::{OrchestratorCommand, OrchestratorHandle, OrchestratorRuntime};
pub use proton_vpn::ProtonVpnManager;

pub mod slash;
pub mod checkpoints;
pub mod coordination;
pub mod resource_guard;
pub mod remote_server;
pub mod remote_client;
pub mod provider_api;
pub mod browser_open;
pub mod browser_profile;
pub mod browser_snapshot;
pub mod cdp_browser;
#[cfg(any(target_os = "linux", test))]
pub mod linux_headless_browser;
pub mod diagnostics;
pub mod incident_inbox;
pub mod hooks;
pub mod timers;
pub mod worktree;
pub mod p2p_iroh;
pub mod mesh_crypto;
pub mod telemetry;
pub mod lsp_client;
pub mod toon;
pub mod rts;
pub mod retrace;
pub mod compiled_ai;
pub mod cartridge;
pub mod speculative_cache;
pub mod video_frames;
pub mod blender_audit;
pub mod watchdog;
pub mod debug_probes;
pub mod video_edit;
pub mod skills_sync;
pub mod roblox_loop;
pub mod roblox_assets;
pub mod roblox_explorer;
pub mod unity_audit;
pub mod web_read;
pub mod doc_tools;
pub mod updater;
pub mod user_profile;
pub mod cloud_session;
pub mod relay_bridge;
pub mod evolve_lab;
pub mod docs_lookup;
pub mod diff_radar;
pub mod offload;
pub mod long_run;
pub mod http_client;
pub mod embedded_terminal;
pub mod live_preview;
pub mod memory_db;
pub mod memory_semantic;
pub mod presets;
pub mod research;
pub mod personal_tools;
pub mod canva_studio;
pub mod colab_runner;
pub mod pinned_ais;
pub mod pinned_rules;
pub mod project_config;
pub mod whatsapp;
pub mod chat_relay;
pub mod local_history;

pub use cockpit_predictive::autocomplete_usage;
pub use cockpit_predictive::predictive;

/// Registra los hooks de `orchestrator-runtime` (`workspace_state` + `code_intel`) dentro de
/// `cockpit-predictive` de forma idempotente (cero dependencias circulares).
pub fn register_predictive_hooks() {
    cockpit_predictive::predictive::lm::backfill::register_workspace_prompt_loader(|base_dir| {
        let mut prompts = Vec::new();
        if let Some(state) = crate::workspace_state::load_workspace_state_in(base_dir) {
            for thread in &state.threads {
                if thread.trashed_at.is_some() {
                    continue;
                }
                for turn in &thread.turns {
                    if !turn.is_user {
                        continue;
                    }
                    let text = turn.user_text.trim();
                    if !text.is_empty() {
                        prompts.push(text.to_string());
                    }
                }
            }
        }
        prompts
    });
    cockpit_predictive::predictive::entities::register_symbol_signature_extractor(|path, source| {
        if !crate::code_intel::is_skeleton_supported(path) {
            return None;
        }
        Some(
            crate::code_intel::symbol_ranges_for_file(path, source)
                .into_iter()
                .map(|span| span.signature)
                .collect(),
        )
    });
}
