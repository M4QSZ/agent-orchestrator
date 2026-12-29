//! Servidor MCP stdio integrado (`orchestrator-ui --mcp-bridge [--pc-control]`).
//!
//! Organizado por responsabilidad en módulos pequeños:
//! - `protocol`: bucle JSON-RPC sobre stdio, taint guard, inyección de steer y `LoopGuard`.
//! - `schemas_*`: definiciones de esquemas MCP, filtrado por modo y minificación.
//! - `dispatch*`: enrutamiento principal, gestión de puentes/skills y control local de PC.
//! - `fs_*`: exploración, búsqueda rápida, lectura deduplicada con hashlines y parcheo atómico.
//! - `delegate_*`: delegación síncrona/asíncrona de subagentes, cascada RLM y benchmarks.
//! - `dev_tools`, `game_audits`, `evolve_web`, `media_video`: herramientas especializadas.
//! - `tasks_store`, `oracle_offload`, `status_rebuild`: tareas, oráculo, offload y auto-compilación.

mod brain_tools;
mod canva_tools;
mod codemode;
mod colab_tools;
mod cluster;
mod delegate_exec;
mod delegate_handler;
mod delegate_helpers;
mod delegate_store;
mod dev_tools;
mod dispatch;
mod dispatch_bridges;
mod dispatch_pc;
mod evolve_web;
mod fs_browse;
mod fs_fast_context;
mod fs_patch;
mod fs_patch_helpers;
mod fs_read;
mod fs_read_dedup;
mod game_audits;
mod http_transport;
pub const DEFAULT_HTTP_PORT: u16 = 48622;
mod media_video;
mod meta_tools;
mod offload_handler;
mod oracle_offload;
mod protocol;
mod protocol_modern;
mod relay_tools;
mod run_checks;
mod schemas_core;
mod schemas_domain;
mod schemas_ext;
mod schemas_pc;
mod status_rebuild;
pub mod suite_launcher;
pub mod suite_live;
mod tasks_store;
mod whatsapp_tools;

pub(crate) use dispatch::call_tool_from_hook;
pub use cluster::{
    format_compact_checklist, format_plan_compact_checklist, sync_checklist_to_cluster_async,
};

#[cfg(test)]
mod compact_status_tests;
#[cfg(test)]
mod delegation_tests;
#[cfg(test)]
mod graph_explore_tests;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::time::Instant;

use serde_json::{Value, json};

use crate::accounts;
use crate::agent_runner;
use crate::bridges::{
    self, BridgeState, CustomBridge, detect_cockpit_repo_root, missing_requirement, slugify_id,
};
use crate::models::{self, CustomModel};
use crate::pc_control::{self, MouseAction};
use crate::router;
use crate::skills;

use self::canva_tools::*;
use self::codemode::*;
use self::colab_tools::*;
use self::delegate_exec::*;
use self::delegate_handler::*;
use self::delegate_helpers::*;
use self::delegate_store::*;
use self::dev_tools::*;
use self::dispatch::*;
use self::dispatch_bridges::*;
use self::dispatch_pc::*;
use self::evolve_web::*;
use self::fs_browse::*;
use self::fs_fast_context::*;
use self::fs_patch::*;
use self::fs_patch_helpers::*;
use self::fs_read::*;
use self::fs_read_dedup::*;
use self::game_audits::*;
use self::media_video::*;
use self::meta_tools::*;
use self::offload_handler::*;
use self::oracle_offload::*;
use self::protocol::*;
use self::protocol_modern::*;
use self::run_checks::*;
use self::schemas_core::*;
pub use self::schemas_core::is_codemode_active;
pub(crate) use self::schemas_core::launch_inventory;
use self::schemas_domain::*;
use self::schemas_ext::*;
use self::schemas_pc::*;
use self::status_rebuild::*;
use self::tasks_store::*;
use self::whatsapp_tools::*;

/// Punto de entrada público del servidor MCP por entrada/salida estándar y Streamable HTTP 2.0.
pub use self::http_transport::{
    McpHttpReply, dispatch_mcp_http, into_hyper_response, run_streamable_http,
    run_streamable_http_blocking,
};
pub use self::protocol::run_stdio;
