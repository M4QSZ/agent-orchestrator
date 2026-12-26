//! Tipos de datos, estado interno y helpers de persistencia atómica del servidor remoto.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use hyper::body::Bytes;
use orchestrator_core::{AgentId, PermissionProfile};
use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

/// Puerto TCP del servidor HTTP remoto de Cockpit.
pub const PORT: u16 = 47823;
/// Puerto UDP usado para auto-descubrimiento en red local Wi-Fi/LAN.
pub const DISCOVERY_PORT: u16 = 47824;
/// Identificador de cliente para instancias Cockpit de escritorio.
pub const DESKTOP_CLIENT: &str = "desktop";

/// Prompt enviado desde un cliente móvil o equipo Cockpit remoto.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prompt {
    pub id: AgentId,
    pub thread: AgentId,
    pub text: String,
    /// Proyecto (ruta o nombre) para abrir un hilo nuevo cuando `thread` es desconocido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Perfil de permisos solicitado; se limpia salvo que el dispositivo sea confiable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<PermissionProfile>,
    /// Modelo opcional elegido por el cliente remoto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Nivel de esfuerzo de razonamiento (`auto`|`low`|`medium`|`high`|`max`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    /// Rellenado por el servidor según el dispositivo emparejado (`Some("desktop")`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// Rutas de archivos/imágenes subidos previamente vía `/v1/upload` dentro de `attachments/`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
}

impl Prompt {
    /// Indica si el prompt provino de otro equipo Cockpit de escritorio.
    pub fn from_desktop(&self) -> bool {
        self.via.as_deref() == Some(DESKTOP_CLIENT)
    }
}

/// Acción encolada por clientes remotos para consumo del hilo principal de la UI.
#[derive(Debug)]
pub enum Action {
    Assistant {
        device: AgentId,
        request: serde_json::Value,
        respond: tokio::sync::oneshot::Sender<Result<serde_json::Value, String>>,
    },
    Prompt(Prompt),
    Stop(AgentId),
    Steer { thread: AgentId, text: String },
    ThreadConfig {
        thread: AgentId,
        model: Option<String>,
        effort: Option<String>,
        profile: Option<PermissionProfile>,
    },
    SwitchSpace {
        space_id: Option<u64>,
        mode: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Device {
    pub(super) id: AgentId,
    pub(super) label: String,
    pub(super) signature: String,
    pub(super) expires_at: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) client: String,
    #[serde(default)]
    pub(super) trusted: bool,
    /// Clave AES-GCM de 256 bits envuelta en reposo (`v1:<nonce>:<ct>`) para Cockpit Mesh.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) mesh_key_enc: String,
}

/// Vista pública de un dispositivo emparejado para mostrar en la interfaz del host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairedDevice {
    pub id: AgentId,
    pub label: String,
    pub desktop: bool,
    pub trusted: bool,
    pub expires_at: i64,
}

/// Solicitud pendiente de enlace PC-a-PC propuesta desde el teléfono.
#[derive(Debug, Clone)]
pub struct PendingPeerLink {
    pub secret: String,
    pub peer_url: String,
    pub peer_host: String,
    pub requested_by: String,
    pub trusted: bool,
    pub accepted: bool,
    pub until: Instant,
}

pub(super) struct Pairing {
    pub(super) otp: String,
    pub(super) until: Instant,
    pub(super) attempts: u8,
    pub(super) trusted: bool,
}

/// Solicitud interactiva encolada por un agente para el teléfono emparejado.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceRequest {
    pub id: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub options: Vec<String>,
    pub created_at: i64,
}

/// Respuesta devuelta por el dispositivo móvil a una `DeviceRequest`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceResponse {
    pub request_id: String,
    pub device_label: String,
    pub approved: bool,
    #[serde(default)]
    pub text: String,
    pub responded_at: i64,
}

/// Evento incremental del bus remoto indexado por `seq` monotónico (Desktop / iOS / Android / PWA).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteEventEnvelope {
    pub seq: u64,
    pub ts: i64,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(default)]
    pub payload: serde_json::Value,
}

pub(super) struct State {
    pub(super) secret: Vec<u8>,
    pub(super) pairing: Option<Pairing>,
    pub(super) previous_pairing: Option<Pairing>,
    pub(super) failed_pairs_by_ip: HashMap<IpAddr, (u8, Instant)>,
    pub(super) devices: Vec<Device>,
    pub(super) peer_links: Vec<PendingPeerLink>,
    pub(super) actions: VecDeque<Action>,
    pub(super) device_requests: VecDeque<DeviceRequest>,
    pub(super) device_responses: VecDeque<DeviceResponse>,
    pub(super) snapshot: Arc<Bytes>,
    pub(super) snapshot_hash: u64,
    pub(super) rev: u64,
    pub(super) event_seq: u64,
    pub(super) event_log: VecDeque<RemoteEventEnvelope>,
    pub(super) event_notify: Arc<tokio::sync::Notify>,
    pub(super) action_wake_tx: flume::Sender<()>,
    pub(super) action_wake_rx: flume::Receiver<()>,
    pub(super) recent: VecDeque<AgentId>,
    pub(super) mesh_replay: crate::mesh_crypto::ReplayCache,
    pub(super) wallpaper_path: Option<std::path::PathBuf>,
}

impl State {
    /// Despierta de inmediato al hilo UI (sin bloquear Tokio) cuando entra una acción remota.
    pub(super) fn notify_action(&self) {
        let _ = self.action_wake_tx.try_send(());
    }
}

/// Manejador clonable del servidor HTTP remoto en segundo plano.
#[derive(Clone)]
pub struct Remote(pub(super) Arc<Mutex<State>>);

impl Remote {
    /// Adquiere el bloqueo del estado remoto tolerando recuperación ante un mutex envenenado.
    pub(super) fn lock_state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

pub(super) fn load<T: serde::de::DeserializeOwned>(filename: &str) -> Option<T> {
    serde_json::from_slice(&std::fs::read(app_data_dir().join(filename)).ok()?).ok()
}

pub(super) fn store<T: Serialize>(filename: &str, value: &T) -> Result<(), String> {
    atomic_write_bytes(
        &app_data_dir().join(filename),
        &serde_json::to_vec(value).map_err(|error| error.to_string())?,
    )
}
