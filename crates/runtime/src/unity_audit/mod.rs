//! Unity 6 / C# Engineering & Audit Suite (`cockpit_unity_audit`, $0 / 0-GPU).
//!
//! Este módulo agrupa las utilidades de análisis y prueba de proyectos Unity:
//! - [`toolchain`]: detección de proyecto Unity, versión, ejecutable del Editor,
//!   render pipeline, paquetes instalados y contexto automático para prompts.
//! - [`auditor`]: auditoría estática de 10 reglas para scripts C#, escenas y `.asmdef`.
//! - [`runner`]: ejecución headless de Unity Test Framework (`EditMode` / `PlayMode`).

mod auditor;
mod runner;
mod toolchain;

#[cfg(test)]
mod tests;

use serde::Serialize;

pub use auditor::audit_unity_project;
pub use runner::run_unity_tests;
pub use toolchain::{
    find_unity_editor_exe, inspect_unity_toolchain, is_unity_project, read_unity_version,
    unity_project_context_hint,
};

/// Hallazgo individual reportado por el auditor estático de Unity.
#[derive(Debug, Clone, Serialize)]
pub struct UnityFinding {
    /// Identificador de regla (por ejemplo, `UNITY001`..`UNITY010`).
    pub rule: &'static str,
    /// Severidad del hallazgo (`high`, `medium`, `low`).
    pub severity: &'static str,
    /// Ruta relativa del archivo afectado respecto a la raíz del proyecto.
    pub file: String,
    /// Número de línea 1-indexado donde se detectó el patrón.
    pub line: usize,
    /// Recomendación accionable en español.
    pub message: String,
}

/// Resultado consolidado de una auditoría estática sobre un proyecto Unity.
#[derive(Debug, Clone, Serialize)]
pub struct UnityAuditReport {
    /// Ruta raíz del proyecto auditado.
    pub project_root: String,
    /// Total de archivos `.cs` escaneados en `Assets/`.
    pub files_scanned: usize,
    /// Cantidad total de hallazgos incluidos en `findings`.
    pub total_findings: usize,
    /// Lista detallada de hallazgos encontrados.
    pub findings: Vec<UnityFinding>,
}

/// Diagnóstico del entorno, paquetes y estructura de un proyecto Unity.
#[derive(Debug, Clone, Serialize)]
pub struct UnityToolchainReport {
    pub is_unity_project: bool,
    pub unity_version: Option<String>,
    pub unity_editor_exe: Option<String>,
    pub render_pipeline: String,
    pub packages: Vec<String>,
    pub has_input_system: bool,
    pub has_test_framework: bool,
    pub has_unity_mcp_package: bool,
    pub has_unitask: bool,
    pub has_animancer: bool,
    pub has_vcontainer: bool,
    pub has_r3: bool,
    pub has_animation_rigging: bool,
    pub has_netcode: bool,
    pub has_dotnet: bool,
    pub has_uvx: bool,
    pub cs_file_count: usize,
    pub asmdef_count: usize,
    pub scene_count: usize,
}
