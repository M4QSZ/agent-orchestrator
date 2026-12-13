//! Panel «Equipos» para controlar otras instalaciones de Cockpit por Wi-Fi/LAN local
//! (sin apps externas) o mediante relay HTTPS opcional.
//!
//! El trabajo de red se ejecuta fuera del hilo de UI mediante `orchestrator_runtime::remote_client`.

mod actions;
mod render_add;
mod render_peer;
mod render_sidebar;

use super::*;
use orchestrator_runtime::remote_client::{self, LanPeer, Peer, RemoteState};

const HELLO_EVERY: std::time::Duration = std::time::Duration::from_secs(20);

/// Pestaña activa dentro del modal «Equipos».
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum EquiposTab {
    Local,
    Add,
    Peer(String),
}

/// Estado de conexión en vivo de un equipo emparejado.
#[derive(Default)]
pub(super) struct PeerLive {
    pub online: Option<bool>,
    pub error: Option<String>,
    pub state: Option<RemoteState>,
    pub active_transport: Option<&'static str>,
}

/// Estado del cliente de equipos remotos incrustado en `AgentCockpitApp`.
pub(super) struct PeerHub {
    pub peers: Vec<Peer>,
    pub live: HashMap<String, PeerLive>,
    pub tab: EquiposTab,
    /// Hilo seleccionado en el equipo remoto (`None` + `new_chat` = redactando chat nuevo).
    pub thread: Option<String>,
    pub new_chat: bool,
    pub project: Option<String>,
    pub profile: PermissionProfile,
    pub notice: Option<String>,
    pub busy: bool,
    pub lan_found: Vec<LanPeer>,
    pub lan_scanning: bool,
    inflight: HashSet<String>,
    last_hello: Option<std::time::Instant>,
    pub origin_input: Entity<InputState>,
    pub otp_input: Entity<InputState>,
    pub label_input: Entity<InputState>,
    pub prompt_input: Entity<TextareaState>,
    transcript_scroll: ScrollHandle,
}

impl PeerHub {
    /// Inicializa el hub cargando equipos guardados en disco y creando los inputs GPUI.
    pub fn new(window: &mut Window, cx: &mut Context<AgentCockpitApp>) -> Self {
        Self {
            peers: remote_client::load_peers(),
            live: HashMap::new(),
            tab: EquiposTab::Local,
            thread: None,
            new_chat: false,
            project: None,
            profile: PermissionProfile::SafeReadOnly,
            notice: None,
            busy: false,
            lan_found: Vec::new(),
            lan_scanning: false,
            inflight: HashSet::new(),
            last_hello: None,
            origin_input: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(crate::i18n::t("http://192.168.x.x:47823 (Wi-Fi) or https://relay.workers.dev/n/... (4G)", "http://192.168.x.x:47823 (Wi-Fi) o https://relay.workers.dev/n/... (4G)"))
            }),
            otp_input: cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::t("8-digit code", "Código de 8 dígitos"))),
            label_input: cx.new(|cx| InputState::new(window, cx).placeholder(crate::i18n::t("Name (e.g. Linux laptop / Mac)", "Nombre (ej. Laptop Linux / Mac)"))),
            prompt_input: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(2, 6)
                    .placeholder(crate::i18n::t("Prompt for the remote computer…", "Prompt para el equipo remoto…"))
            }),
            transcript_scroll: ScrollHandle::new(),
        }
    }

    fn peer(&self, id: &str) -> Option<&Peer> {
        self.peers.iter().find(|p| p.id == id)
    }
}

fn status_dot(online: Option<bool>) -> gpui::Rgba {
    match online {
        Some(true) => rgb(0x22c55e),
        Some(false) => rgb(0xef4444),
        None => rgb(0x94a3b8),
    }
}

fn profile_label(profile: PermissionProfile) -> &'static str {
    match profile {
        PermissionProfile::SafeReadOnly => "Solo lectura",
        PermissionProfile::AcceptEdits => "Editar archivos",
        PermissionProfile::FullAutoBypass => "Acceso completo",
    }
}

/// Genera un identificador estable para elementos GPUI a partir de un prefijo y valor arbitrario.
pub(super) fn element_key(prefix: &str, value: &str) -> gpui::SharedString {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut hasher);
    format!("{prefix}-{:x}", hasher.finish()).into()
}
