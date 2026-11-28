//! Tipos de datos compartidos para equipos remotos, hilos, turnos y estado sincronizado.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Preferencia de transporte para contactar a un equipo emparejado desde Cockpit Desktop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerTransport {
    /// Wi-Fi LAN primero y respaldo automático a Relay 4G si la LAN falla.
    #[default]
    Auto,
    /// Fuerza tráfico por el enlace HTTPS Relay 4G (ideal para probar 4G incluso en el mismo Wi-Fi).
    RelayOnly,
    /// Usa solo la dirección primaria LAN/directa sin conmutar al Relay.
    LanOnly,
}

/// Equipo Cockpit emparejado guardado localmente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub id: String,
    pub label: String,
    /// Dirección primaria: LAN `http://192.168.x.x:47823` o Relay `https://<worker>/n/<node>`.
    pub origin: String,
    /// Dirección de respaldo 4G/WAN opcional (p. ej. relay HTTPS `https://<worker>/n/<node>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay_origin: Option<String>,
    pub token: String,
    /// Si el host otorgó "equipo de confianza", los prompts pueden elegir perfil de permisos.
    #[serde(default)]
    pub trusted: bool,
    #[serde(default)]
    pub expires_at: i64,
    /// Modo de transporte preferido (`auto`, `relay_only`, `lan_only`).
    #[serde(default)]
    pub transport: PeerTransport,
}

impl Peer {
    /// Devuelve la dirección HTTPS de Relay 4G si existe (propia o como origen primario HTTPS).
    pub fn relay_endpoint(&self) -> Option<&str> {
        self.relay_origin
            .as_deref()
            .filter(|r| !r.trim().is_empty())
            .or_else(|| self.origin.starts_with("https://").then_some(self.origin.as_str()))
    }

    pub fn has_relay(&self) -> bool {
        self.relay_endpoint().is_some()
    }
}

/// Turno individual (usuario o asistente) reportado por un equipo remoto.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct RemoteTurn {
    #[serde(default)]
    pub id: Value,
    #[serde(default)]
    pub user: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

/// Hilo de conversación expuesto por un equipo remoto.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct RemoteThread {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub project_path: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub queued: usize,
    #[serde(default)]
    pub turns: Vec<RemoteTurn>,
}

/// Proyecto anunciado por un equipo remoto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct RemoteProject {
    pub name: String,
    #[serde(default)]
    pub path: String,
}

/// Instantánea del estado remoto devuelta por `GET /v1/state`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct RemoteState {
    #[serde(default)]
    pub rev: u64,
    #[serde(default)]
    pub active: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub threads: Vec<RemoteThread>,
    #[serde(default)]
    pub projects: Vec<RemoteProject>,
    #[serde(default)]
    pub resources: String,
}

impl RemoteState {
    /// Proyectos anunciados por el host más cualquier carpeta presente solo en hilos
    /// (compatibilidad con versiones antiguas que no publicaban `projects`).
    pub fn project_list(&self) -> Vec<RemoteProject> {
        let mut list = self.projects.clone();
        for thread in &self.threads {
            let Some(name) = thread.project.clone() else {
                continue;
            };
            let path = thread.project_path.clone().unwrap_or_default();
            if !list
                .iter()
                .any(|p| p.name == name && (path.is_empty() || p.path == path))
            {
                list.push(RemoteProject { name, path });
            }
        }
        list
    }
}

/// Respuesta de comprobación rápida `GET /v1/hello`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    pub trusted: bool,
    pub expires_at: i64,
}
