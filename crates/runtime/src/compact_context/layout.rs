//! Layout KV-cache safe (`PromptLayout`) y enmascaramiento de observaciones antiguas.

use super::capsule::build;
use super::text::HistoryTurn;

/// Disposición de prompt que mantiene `static_prefix` idéntico byte a byte entre turnos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptLayout {
    /// Reglas y repomap inmutables para preservar el KV-cache del proveedor.
    pub static_prefix: String,
    /// Cápsula dinámica de historial u observaciones añadida después del prefijo fijo.
    pub dynamic_capsule: String,
    /// Petición textual literal del usuario.
    pub user_request: String,
}

impl PromptLayout {
    /// Renderiza el prompt final combinando prefijo estático, cápsula dinámica y petición actual.
    pub fn render(&self) -> String {
        let mut out = String::new();
        if !self.static_prefix.trim().is_empty() {
            out.push_str(self.static_prefix.trim_end());
            out.push_str("\n\n");
        }
        if !self.dynamic_capsule.trim().is_empty() {
            out.push_str(self.dynamic_capsule.trim_end());
            out.push_str("\n[Current request]\n");
        }
        out.push_str(&self.user_request);
        out
    }
}

/// Observación de herramienta candidata a enmascaramiento tras varios turnos.
#[derive(Debug, Clone)]
pub struct ToolObservation<'a> {
    pub tool: &'a str,
    pub target: &'a str,
    pub output: &'a str,
    pub is_error: bool,
    pub is_diff: bool,
    /// Turnos transcurridos desde la observación (`0` = actual, `>= 3` = elegible).
    pub age: usize,
}

/// Enmascara observaciones antiguas (`age >= 3`) preservando último error, último diff y archivos activos.
pub fn mask_observations(
    observations: &[ToolObservation<'_>],
    active_edited_files: &[&str],
) -> Vec<String> {
    let last_error_idx = observations.iter().rposition(|o| o.is_error);
    let last_diff_idx = observations.iter().rposition(|o| o.is_diff);
    observations
        .iter()
        .enumerate()
        .map(|(idx, obs)| {
            let is_protected = Some(idx) == last_error_idx
                || Some(idx) == last_diff_idx
                || obs.age < 3
                || active_edited_files
                    .iter()
                    .any(|f| !f.is_empty() && obs.target.contains(f));
            if is_protected || obs.output.len() <= 240 {
                format!("[{}: {}]\n{}", obs.tool, obs.target, obs.output)
            } else {
                format!(
                    "[Observación omitida: {} en {} ({} bytes)]",
                    obs.tool,
                    obs.target,
                    obs.output.len()
                )
            }
        })
        .collect()
}

/// Construye un `PromptLayout` donde `static_prefix` nunca muta entre turnos.
pub fn build_layout(
    static_prefix: &str,
    turns: &[HistoryTurn<'_>],
    synced: usize,
    request: &str,
) -> PromptLayout {
    let capsule = build(turns, synced, request);
    PromptLayout {
        static_prefix: static_prefix.to_string(),
        dynamic_capsule: capsule.text,
        user_request: request.to_string(),
    }
}
