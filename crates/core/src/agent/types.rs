//! Identificadores, perfiles de lanzamiento y eventos normalizados de agentes CLI.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::task_plan::TaskPlan;

/// Identificador único para una sesión de agente orquestada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AgentId(pub Uuid);

impl AgentId {
    /// Genera un nuevo identificador UUID v4.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Parsea un `AgentId` a partir de una cadena UUID.
    pub fn from_uuid_str(s: &str) -> Option<Self> {
        Uuid::parse_str(s.trim()).ok().map(Self)
    }

    /// Devuelve el prefijo corto de 8 caracteres para etiquetas legibles.
    pub fn short(&self) -> String {
        self.0.to_string().chars().take(8).collect()
    }
}

impl Default for AgentId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for AgentId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Motores CLI de agentes de código soportados por Cockpit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentKind {
    ClaudeCode,
    CodexCli,
    Antigravity,
    OpenCode,
}

impl AgentKind {
    /// Nombre visible en la interfaz de usuario.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::CodexCli => "Codex CLI",
            Self::Antigravity => "Antigravity",
            Self::OpenCode => "OpenCode",
        }
    }

    /// Nombre del ejecutable principal en `PATH`.
    pub fn executable_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::CodexCli => "codex",
            Self::Antigravity => "agy",
            Self::OpenCode => "opencode",
        }
    }

    /// Etiqueta corta para insignias y encabezados.
    pub fn badge_tag(self) -> &'static str {
        match self {
            Self::ClaudeCode => "CLAUDE",
            Self::CodexCli => "CODEX",
            Self::Antigravity => "AGY",
            Self::OpenCode => "OPENCODE",
        }
    }
}

/// Estado normalizado del ciclo de vida mostrado en el panel lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AgentStatus {
    Idle,
    Thinking,
    Waiting,
    Completed,
    Error,
}

impl AgentStatus {
    /// Etiqueta corta del estado.
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Thinking => "Thinking",
            Self::Waiting => "Waiting",
            Self::Completed => "Completed",
            Self::Error => "Error",
        }
    }

    /// Indica si el agente sigue activo o esperando salida.
    pub fn is_active(self) -> bool {
        matches!(self, Self::Thinking | Self::Waiting)
    }
}

/// Perfil de permisos / sandbox para ejecuciones headless de los CLIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PermissionProfile {
    #[default]
    SafeReadOnly,
    AcceptEdits,
    FullAutoBypass,
}

/// Configuración completa de lanzamiento para un subproceso de agente.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentLaunchSpec {
    pub id: AgentId,
    pub name: String,
    pub kind: AgentKind,
    pub prompt: String,
    /// Indica si el llamador ya expandió comandos de skills antes de añadir contexto.
    #[serde(default)]
    pub skills_expanded: bool,
    pub working_dir: PathBuf,
    pub model: Option<String>,
    /// Esfuerzo de razonamiento: `"low"` | `"medium"` | `"high"` | `"max"`.
    #[serde(default)]
    pub effort: Option<String>,
    /// Nivel de velocidad / service tier cuando el CLI lo soporta (`"fast"` | `"ultrafast"`).
    #[serde(default)]
    pub speed_tier: Option<String>,
    /// Habilita control del navegador cuando el CLI lo soporta (`--chrome`).
    #[serde(default)]
    pub browser: bool,
    /// Habilita herramientas integradas de control de PC en el servidor MCP de Cockpit.
    #[serde(default)]
    pub pc_control: bool,
    /// Adjunta únicamente el servidor MCP `cockpit`, omitiendo puentes opcionales pesados.
    #[serde(default)]
    pub lean_mcp: bool,
    /// Ejecuta el agente en la nube (`--remote-agent` / `--cloud`) sin servidores MCP locales.
    #[serde(default)]
    pub cloud_no_mcp: bool,
    /// Lista opcional de puentes MCP permitidos para reducir tokens de esquema.
    #[serde(default)]
    pub allowed_bridges: Option<Vec<String>>,
    /// Identificador nativo de sesión/conversación para reanudar turnos previos.
    #[serde(default)]
    pub resume_id: Option<String>,
    /// Variables de entorno adicionales (p. ej. `CLAUDE_CONFIG_DIR`).
    #[serde(default)]
    pub env: Vec<(String, String)>,
    /// Archivos o imágenes adjuntas desde el compositor.
    #[serde(default)]
    pub attachments: Vec<PathBuf>,
    pub permission_profile: PermissionProfile,
    /// Si es `true`, exige validar la política VPN activa antes de lanzar el proceso.
    pub requires_network: bool,
    /// Proxy HTTP local opcional respaldado por túnel aislado.
    pub proxy_url: Option<String>,
}

impl AgentLaunchSpec {
    /// Crea una especificación por defecto con perfil `AcceptEdits`.
    pub fn new(kind: AgentKind, prompt: impl Into<String>, working_dir: PathBuf) -> Self {
        let id = AgentId::new();
        Self {
            id,
            name: format!("{} #{}", kind.display_name(), id.short().chars().take(4).collect::<String>()),
            kind,
            prompt: prompt.into(),
            skills_expanded: false,
            working_dir,
            model: None,
            effort: None,
            speed_tier: None,
            browser: false,
            pc_control: false,
            lean_mcp: false,
            cloud_no_mcp: false,
            allowed_bridges: None,
            resume_id: None,
            env: Vec::new(),
            attachments: Vec::new(),
            permission_profile: PermissionProfile::AcceptEdits,
            requires_network: true,
            proxy_url: None,
        }
    }
}

/// Canal de origen para la salida cruda o formateada de un proceso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StreamChannel {
    Stdout,
    Stderr,
    System,
}

/// Instantánea resumida mostrada en la lista lateral de sesiones.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentSummary {
    pub id: AgentId,
    pub name: String,
    pub kind: AgentKind,
    pub status: AgentStatus,
    pub working_dir: PathBuf,
    pub model: Option<String>,
    pub last_activity: DateTime<Utc>,
    pub last_message_preview: String,
}

/// Eventos normalizados emitidos por el runtime sin importar el CLI subyacente.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AgentEvent {
    Spawned {
        agent_id: AgentId,
        name: String,
        kind: AgentKind,
        working_dir: PathBuf,
        command_line: String,
        timestamp: DateTime<Utc>,
    },
    /// Identificador nativo de sesión reportado por el CLI para futuros `--resume`.
    SessionInitialized {
        agent_id: AgentId,
        kind: AgentKind,
        session_id: String,
        timestamp: DateTime<Utc>,
    },
    StatusChanged {
        agent_id: AgentId,
        status: AgentStatus,
        reason: Option<String>,
        timestamp: DateTime<Utc>,
    },
    /// Fragmento Markdown extraído del stream JSON o salida PTY limpia.
    MarkdownDelta {
        agent_id: AgentId,
        markdown: String,
        timestamp: DateTime<Utc>,
    },
    /// Línea cruda PTY con secuencias ANSI SGR para inspección en consola.
    AnsiOutput {
        agent_id: AgentId,
        channel: StreamChannel,
        raw_ansi: String,
        timestamp: DateTime<Utc>,
    },
    ToolActivity {
        agent_id: AgentId,
        tool_name: String,
        summary: String,
        timestamp: DateTime<Utc>,
    },
    /// Fragmento de razonamiento en vivo durante un turno.
    ThinkingDelta {
        agent_id: AgentId,
        thought: String,
        timestamp: DateTime<Utc>,
    },
    /// Archivo leído, buscado o editado durante el turno (con diff opcional).
    FileTouched {
        agent_id: AgentId,
        path: String,
        modified: bool,
        snippet: Option<String>,
        timestamp: DateTime<Utc>,
    },
    Completed {
        agent_id: AgentId,
        exit_code: Option<i32>,
        timestamp: DateTime<Utc>,
    },
    /// Contabilidad de tokens y costo reportados por el CLI.
    Usage {
        agent_id: AgentId,
        input_tokens: u64,
        output_tokens: u64,
        cache_tokens: u64,
        thinking_tokens: u64,
        cost_usd: Option<f64>,
        timestamp: DateTime<Utc>,
    },
    /// Resumen de cuota o límite de velocidad reportado por el CLI.
    Quota {
        agent_id: AgentId,
        summary: String,
        timestamp: DateTime<Utc>,
    },
    Error {
        agent_id: AgentId,
        message: String,
        timestamp: DateTime<Utc>,
    },
    /// Error aislado de una herramienta MCP sin marcar todo el turno como fallido.
    ToolFailed {
        agent_id: AgentId,
        server: String,
        tool: String,
        arguments: String,
        message: String,
        timestamp: DateTime<Utc>,
    },
    /// Actualización estructurada de la lista de fases/tareas del turno.
    TaskPlanUpdated {
        agent_id: AgentId,
        plan: TaskPlan,
        /// Si es `true`, reemplaza el plan actual; si es `false`, fusiona por id/título.
        replace: bool,
        timestamp: DateTime<Utc>,
    },
}
