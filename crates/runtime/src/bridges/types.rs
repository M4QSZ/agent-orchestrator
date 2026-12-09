//! Tipos de datos de configuración, estado y transporte para puentes MCP.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Parámetro adicional requerido u opcional para un puente del catálogo.
#[derive(Debug, Clone, Copy)]
pub enum Input {
    None,
    /// El valor obligatorio se pasa como variable de entorno `var`.
    Env { var: &'static str, label: &'static str },
    /// El valor opcional se pasa como variable de entorno `var`; vacío permite OAuth/entorno previo.
    OptionalEnv { var: &'static str, label: &'static str },
    /// El valor obligatorio se envía como cabecera HTTP `Authorization: Bearer <valor>`.
    BearerHeader { label: &'static str },
    /// El valor obligatorio se añade a los argumentos CLI (después de `flag` si existe).
    Arg { flag: Option<&'static str>, label: &'static str },
}

/// Dependencia local necesaria para ejecutar un puente.
#[derive(Debug, Clone, Copy)]
pub enum Need {
    None,
    Cmd(&'static str),
    RobloxStudioMcp,
    ScarletMcp,
}

/// Definición estática de un puente integrado en el catálogo.
#[derive(Debug, Clone, Copy)]
pub struct Bridge {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub note: &'static str,
    /// Ejecutable local (`uvx`, `npx`, `cmd.exe`, …) o URL remota Streamable HTTP (`https://…`).
    pub command: &'static str,
    pub args: &'static [&'static str],
    pub input: Input,
    pub need: Need,
}

/// Estado persistido de activación y valor de un puente integrado.
#[derive(Debug, Clone, Default)]
pub struct BridgeState {
    pub enabled: bool,
    pub value: String,
}

/// Mapa de estado de todos los puentes integrados indexados por ID.
pub type State = BTreeMap<String, BridgeState>;

/// Puente MCP personalizado guardado en `custom-bridges.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomBridge {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// `"stdio"` o `"http"`.
    #[serde(default = "default_stdio")]
    pub kind: String,
    pub command_or_url: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_stdio() -> String {
    "stdio".to_string()
}

fn default_true() -> bool {
    true
}

/// Especificación de transporte resuelta para un servidor MCP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerTransport {
    Stdio {
        command: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
    Http {
        url: String,
        headers: Vec<(String, String)>,
    },
}

/// Servidor MCP listo para serializar hacia Claude, Codex, OpenCode o Antigravity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSpec {
    pub id: String,
    pub transport: ServerTransport,
}
