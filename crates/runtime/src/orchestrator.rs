use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use chrono::Utc;
use flume::Receiver;
use orchestrator_core::{
    AgentEvent, AgentId, AgentLaunchSpec, AgentStatus, RuntimeEvent, VpnEvent, VpnGuardDecision,
    VpnGuardPolicy, VpnTunnelInfo, evaluate_vpn_guard,
};
use tokio::sync::{RwLock, mpsc};
use tracing::{info, warn};

use crate::agent_runner::{AgentInputCommand, RunningAgent, spawn_agent_headless, uses_cockpit_proxy};
use crate::proton_vpn::ProtonVpnManager;

/// Commands sent asynchronously from the GPUI thread to the Tokio orchestrator loop.
#[derive(Debug)]
pub enum OrchestratorCommand {
    LaunchAgent(AgentLaunchSpec),
    SendAgentInput { agent_id: AgentId, line: String },
    InterruptAgent { agent_id: AgentId },
    StopAgent { agent_id: AgentId },
    VpnConnect { server_or_country: Option<String> },
    VpnDisconnect,
    VpnRefresh,
    VpnScanDownloads,
    VpnOpenDesktop,
    ImportVpnProfile { source_path: PathBuf },
    SetVpnGuardPolicy(VpnGuardPolicy),
}

/// Non-blocking handle held by the GPUI root entity to dispatch runtime commands
/// and receive normalized events over a `flume` channel.
#[derive(Clone)]
pub struct OrchestratorHandle {
    pub command_tx: mpsc::UnboundedSender<OrchestratorCommand>,
    pub event_rx: Receiver<RuntimeEvent>,
}

impl OrchestratorHandle {
    pub fn launch_agent(&self, spec: AgentLaunchSpec) {
        let _ = self.command_tx.send(OrchestratorCommand::LaunchAgent(spec));
    }

    pub fn send_input(&self, agent_id: AgentId, line: impl Into<String>) {
        let _ = self.command_tx.send(OrchestratorCommand::SendAgentInput {
            agent_id,
            line: line.into(),
        });
    }

    pub fn stop_agent(&self, agent_id: AgentId) {
        let _ = self
            .command_tx
            .send(OrchestratorCommand::StopAgent { agent_id });
    }

    pub fn interrupt_agent(&self, agent_id: AgentId) {
        let _ = self.command_tx.send(OrchestratorCommand::InterruptAgent { agent_id });
    }

    pub fn vpn_connect(&self, server_or_country: Option<String>) {
        let _ = self
            .command_tx
            .send(OrchestratorCommand::VpnConnect { server_or_country });
    }

    pub fn vpn_disconnect(&self) {
        let _ = self.command_tx.send(OrchestratorCommand::VpnDisconnect);
    }

    pub fn vpn_refresh(&self) {
        let _ = self.command_tx.send(OrchestratorCommand::VpnRefresh);
    }

    pub fn vpn_scan_downloads(&self) {
        let _ = self.command_tx.send(OrchestratorCommand::VpnScanDownloads);
    }

    pub fn vpn_open_desktop(&self) {
        let _ = self.command_tx.send(OrchestratorCommand::VpnOpenDesktop);
    }

    pub fn import_vpn_profile(&self, source_path: PathBuf) {
        let _ = self
            .command_tx
            .send(OrchestratorCommand::ImportVpnProfile { source_path });
    }

    pub fn set_vpn_guard_policy(&self, policy: VpnGuardPolicy) {
        let _ = self
            .command_tx
            .send(OrchestratorCommand::SetVpnGuardPolicy(policy));
    }
}

/// Owns the multi-threaded Tokio runtime driving all agents and the embedded WireGuard VPN monitor.
pub struct OrchestratorRuntime {
    tokio_rt: Option<tokio::runtime::Runtime>,
    vpn_manager: ProtonVpnManager,
    handle: OrchestratorHandle,
}

impl Drop for OrchestratorRuntime {
    fn drop(&mut self) {
        let roblox_done = std::thread::Builder::new()
            .name("cockpit-roblox-shutdown".into())
            .spawn(crate::roblox_explorer::shutdown)
            .ok();
        if let Some(rt) = self.tokio_rt.take() {
            rt.block_on(async {
                let _ = tokio::time::timeout(
                    Duration::from_millis(600),
                    self.vpn_manager.disconnect(),
                )
                .await;
            });
            rt.shutdown_timeout(Duration::from_millis(350));
        }
        if let Some(handle) = roblox_done {
            let deadline = std::time::Instant::now() + Duration::from_millis(200);
            while !handle.is_finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if handle.is_finished() {
                let _ = handle.join();
            }
        }
    }
}

impl OrchestratorRuntime {
    pub fn start() -> Result<Self> {
        crate::resource_guard::start();
        let tokio_rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("orchestrator-tokio")
            .enable_all()
            .build()?;

        let (command_tx, mut command_rx) = mpsc::unbounded_channel::<OrchestratorCommand>();
        let (event_tx, event_rx) = flume::unbounded::<RuntimeEvent>();

        let vpn_manager = ProtonVpnManager::new();
        let guard_policy = Arc::new(RwLock::new(VpnGuardPolicy::default()));

        tokio_rt.spawn({
            let vpn_manager = vpn_manager.clone();
            let event_tx = event_tx.clone();
            let guard_policy = guard_policy.clone();
            async move {
                // Auto-connect built-in WireGuard tunnel on launch ONLY when `.conf` exists
                // and no Proton VPN tunnel is already active on Windows.
                let initial = vpn_manager.refresh_status().await;
                if initial.state != orchestrator_core::VpnConnectionState::Connected
                    && !initial.service_status.available_profiles.is_empty()
                {
                    let (ok, msg) = vpn_manager.connect(None).await;
                    let _ = event_tx.send(RuntimeEvent::Vpn(VpnEvent::ControlFeedback {
                        success: ok,
                        message: msg,
                        timestamp: Utc::now(),
                    }));
                    let refreshed = vpn_manager.refresh_status().await;
                    let _ = event_tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(refreshed)));
                } else {
                    let _ = event_tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(initial)));
                }

                // Start adaptive VPN monitor (45s idle/disconnected, 12s connected, immediate wakeup on VPN commands).
                vpn_manager.spawn_monitor(event_tx.clone());

                let active_agents: Arc<tokio::sync::Mutex<HashMap<AgentId, RunningAgent>>> =
                    Arc::new(tokio::sync::Mutex::new(HashMap::new()));
                let cancelled_pending: Arc<tokio::sync::Mutex<HashSet<AgentId>>> =
                    Arc::new(tokio::sync::Mutex::new(HashSet::new()));

                while let Some(cmd) = command_rx.recv().await {
                    match cmd {
                        OrchestratorCommand::LaunchAgent(mut spec) => {
                            let vpn_snapshot: VpnTunnelInfo =
                                vpn_manager.cached_snapshot().await;
                            let policy = *guard_policy.read().await;

                            let use_cockpit_proxy = uses_cockpit_proxy(spec.kind);
                            match evaluate_vpn_guard(policy, &vpn_snapshot, spec.requires_network && use_cockpit_proxy) {
                                VpnGuardDecision::Blocked { reason } => {
                                    warn!(agent = %spec.name, %reason, "Agent launch blocked by VPN guard");
                                    let _ = event_tx.send(RuntimeEvent::Vpn(
                                        VpnEvent::AgentGuardTriggered {
                                            agent_name: spec.name.clone(),
                                            agent_kind: spec.kind,
                                            blocked: true,
                                            reason: reason.clone(),
                                            timestamp: Utc::now(),
                                        },
                                    ));
                                    let _ = event_tx.send(RuntimeEvent::Agent(AgentEvent::Error {
                                        agent_id: spec.id,
                                        message: format!("Blocked by Proton VPN Guard: {reason}"),
                                        timestamp: Utc::now(),
                                    }));
                                    continue;
                                }
                                VpnGuardDecision::Warn { reason } => {
                                    let _ = event_tx.send(RuntimeEvent::Vpn(
                                        VpnEvent::AgentGuardTriggered {
                                            agent_name: spec.name.clone(),
                                            agent_kind: spec.kind,
                                            blocked: false,
                                            reason,
                                            timestamp: Utc::now(),
                                        },
                                    ));
                                }
                                VpnGuardDecision::Allowed => {}
                            }

                            if !use_cockpit_proxy {
                                spec.proxy_url = None;
                            } else if let Some(proxy_url) = vpn_snapshot.proxy_url.clone() {
                                spec.proxy_url = Some(proxy_url);
                            }

                            let agent_id = spec.id;
                            let agents_map = active_agents.clone();
                            let cancelled_set = cancelled_pending.clone();
                            let tx = event_tx.clone();
                            tokio::spawn(async move {
                                let rt_handle = tokio::runtime::Handle::current();
                                let tx_for_spawn = tx.clone();
                                let spawn_res = tokio::task::spawn_blocking(move || {
                                    let _guard = rt_handle.enter();
                                    spawn_agent_headless(spec, tx_for_spawn)
                                })
                                .await;
                                match spawn_res {
                                    Ok(Ok(running)) => {
                                        let was_cancelled = cancelled_set.lock().await.remove(&agent_id);
                                        if was_cancelled {
                                            let _ = running.input_tx.send(AgentInputCommand::Kill).await;
                                        } else {
                                            let input_tx_watch = running.input_tx.clone();
                                            agents_map.lock().await.insert(agent_id, running);
                                            // Reap `agent_id` automatically when the agent task exits
                                            // and drops `input_rx` so `active_agents` never leaks.
                                            input_tx_watch.closed().await;
                                            let mut map = agents_map.lock().await;
                                            if map
                                                .get(&agent_id)
                                                .is_some_and(|entry| entry.input_tx.same_channel(&input_tx_watch))
                                            {
                                                map.remove(&agent_id);
                                            }
                                        }
                                    }
                                    Ok(Err(err)) => {
                                        let _ = cancelled_set.lock().await.remove(&agent_id);
                                        let _ = tx.send(RuntimeEvent::Agent(AgentEvent::Error {
                                            agent_id,
                                            message: err.to_string(),
                                            timestamp: Utc::now(),
                                        }));
                                    }
                                    Err(join_err) => {
                                        let _ = cancelled_set.lock().await.remove(&agent_id);
                                        let _ = tx.send(RuntimeEvent::Agent(AgentEvent::Error {
                                            agent_id,
                                            message: format!("Agent launch task failed: {join_err}"),
                                            timestamp: Utc::now(),
                                        }));
                                    }
                                }
                            });
                        }
                        OrchestratorCommand::SendAgentInput { agent_id, line } => {
                            let input_tx = active_agents
                                .lock()
                                .await
                                .get(&agent_id)
                                .map(|a| a.input_tx.clone());
                            if let Some(input_tx) = input_tx {
                                let _ = input_tx.send(AgentInputCommand::SendLine(line)).await;
                                let _ = event_tx.send(RuntimeEvent::Agent(
                                    AgentEvent::StatusChanged {
                                        agent_id,
                                        status: AgentStatus::Thinking,
                                        reason: Some("Prompt sent".into()),
                                        timestamp: Utc::now(),
                                    },
                                ));
                            }
                        }
                        OrchestratorCommand::InterruptAgent { agent_id } => {
                            let removed = active_agents.lock().await.remove(&agent_id);
                            if let Some(agent) = removed {
                                let _ = agent.input_tx.send(AgentInputCommand::Interrupt).await;
                            } else {
                                cancelled_pending.lock().await.insert(agent_id);
                                let _ = event_tx.send(RuntimeEvent::Agent(AgentEvent::Completed {
                                    agent_id,
                                    exit_code: None,
                                    timestamp: Utc::now(),
                                }));
                            }
                        }
                        OrchestratorCommand::StopAgent { agent_id } => {
                            let removed = active_agents.lock().await.remove(&agent_id);
                            if let Some(agent) = removed {
                                let _ = agent.input_tx.send(AgentInputCommand::Kill).await;
                            } else {
                                cancelled_pending.lock().await.insert(agent_id);
                            }
                            let parent_run = agent_id.to_string();
                            tokio::task::spawn_blocking(move || {
                                let _ = crate::coordination::cancel_delegated_sessions_for_thread(
                                    None,
                                    Some(&parent_run),
                                    "Detenido al parar el agente principal",
                                );
                            });
                            let _ = event_tx.send(RuntimeEvent::Agent(
                                AgentEvent::StatusChanged {
                                    agent_id,
                                    status: AgentStatus::Idle,
                                    reason: Some("Stopped by user".into()),
                                    timestamp: Utc::now(),
                                },
                            ));
                        }
                        OrchestratorCommand::VpnConnect { server_or_country } => {
                            let vpn_mgr = vpn_manager.clone();
                            let tx = event_tx.clone();
                            tokio::spawn(async move {
                                let (success, message) = vpn_mgr.connect(server_or_country).await;
                                let _ = tx.send(RuntimeEvent::Vpn(VpnEvent::ControlFeedback {
                                    success,
                                    message,
                                    timestamp: Utc::now(),
                                }));
                                let info = vpn_mgr.refresh_status().await;
                                let _ = tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(info)));
                                vpn_mgr.notify_monitor();
                            });
                        }
                        OrchestratorCommand::VpnDisconnect => {
                            let vpn_mgr = vpn_manager.clone();
                            let tx = event_tx.clone();
                            tokio::spawn(async move {
                                let (success, message) = vpn_mgr.disconnect().await;
                                let _ = tx.send(RuntimeEvent::Vpn(VpnEvent::ControlFeedback {
                                    success,
                                    message,
                                    timestamp: Utc::now(),
                                }));
                                let info = vpn_mgr.refresh_status().await;
                                let _ = tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(info)));
                                vpn_mgr.notify_monitor();
                            });
                        }
                        OrchestratorCommand::ImportVpnProfile { source_path } => {
                            let vpn_mgr = vpn_manager.clone();
                            let tx = event_tx.clone();
                            tokio::spawn(async move {
                                match vpn_mgr.import_profile(&source_path).await {
                                    Ok(profile_name) => {
                                        let (success, message) =
                                            vpn_mgr.connect(Some(profile_name)).await;
                                        let _ = tx.send(RuntimeEvent::Vpn(
                                            VpnEvent::ControlFeedback {
                                                success,
                                                message,
                                                timestamp: Utc::now(),
                                            },
                                        ));
                                    }
                                    Err(err) => {
                                        let _ = tx.send(RuntimeEvent::Vpn(
                                            VpnEvent::ControlFeedback {
                                                success: false,
                                                message: err,
                                                timestamp: Utc::now(),
                                            },
                                        ));
                                    }
                                }
                                let info = vpn_mgr.refresh_status().await;
                                let _ = tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(info)));
                                vpn_mgr.notify_monitor();
                            });
                        }
                        OrchestratorCommand::VpnRefresh => {
                            let vpn_mgr = vpn_manager.clone();
                            let tx = event_tx.clone();
                            tokio::spawn(async move {
                                let info = vpn_mgr.refresh_status().await;
                                let _ = tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(info)));
                                vpn_mgr.notify_monitor();
                            });
                        }
                        OrchestratorCommand::VpnScanDownloads => {
                            let vpn_mgr = vpn_manager.clone();
                            let tx = event_tx.clone();
                            tokio::spawn(async move {
                                match vpn_mgr.scan_and_import_downloads().await {
                                    Ok(profile_name) => {
                                        let (success, message) =
                                            vpn_mgr.connect(Some(profile_name)).await;
                                        let _ = tx.send(RuntimeEvent::Vpn(
                                            VpnEvent::ControlFeedback {
                                                success,
                                                message,
                                                timestamp: Utc::now(),
                                            },
                                        ));
                                    }
                                    Err(err) => {
                                        let _ = tx.send(RuntimeEvent::Vpn(
                                            VpnEvent::ControlFeedback {
                                                success: false,
                                                message: err,
                                                timestamp: Utc::now(),
                                            },
                                        ));
                                    }
                                }
                                let info = vpn_mgr.refresh_status().await;
                                let _ = tx.send(RuntimeEvent::Vpn(VpnEvent::StatusUpdated(info)));
                                vpn_mgr.notify_monitor();
                            });
                        }
                        OrchestratorCommand::VpnOpenDesktop => {
                            let vpn_mgr = vpn_manager.clone();
                            let tx = event_tx.clone();
                            tokio::spawn(async move {
                                let (success, message) = vpn_mgr.open_proton_desktop().await;
                                let _ = tx.send(RuntimeEvent::Vpn(VpnEvent::ControlFeedback {
                                    success,
                                    message,
                                    timestamp: Utc::now(),
                                }));
                            });
                        }
                        OrchestratorCommand::SetVpnGuardPolicy(policy) => {
                            info!(?policy, "Updated Proton VPN guard policy");
                            *guard_policy.write().await = policy;
                        }
                    }
                }
            }
        });

        Ok(Self {
            tokio_rt: Some(tokio_rt),
            vpn_manager,
            handle: OrchestratorHandle {
                command_tx,
                event_rx,
            },
        })
    }

    pub fn handle(&self) -> OrchestratorHandle {
        self.handle.clone()
    }
}
