//! A tool failure can arrive from a different process than the Cockpit MCP server.
//! Only fixed codes cross that boundary. Never replay input or forward tool text.
use super::HumanSummary;
use orchestrator_core::AgentId;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Recovery {
    MissingBinding,
    Window,
    Pipe,
    Rounds,
    Studio,
    DataStores,
    Docs,
    Cluster,
    Cockpit,
}

impl Recovery {
    pub(crate) fn detect(tool: &str, message: &str, args: Option<&str>) -> Option<Self> {
        let cause = message
            .split("## Computer Use")
            .next()?
            .trim()
            .to_ascii_lowercase();
        match tool {
            "cua_repl/js" | "node_repl/js" => {
                if cause.contains("native pipe is unavailable")
                    || cause.contains("failed to connect native pipe")
                {
                    Some(Self::Pipe)
                } else if cause.contains("windows getapp requires") && cause.contains("windowid") {
                    Some(Self::Window)
                } else if cause.contains("input_required did not complete within")
                    && cause.contains("mrtr rounds")
                {
                    Some(Self::Rounds)
                } else if cause.contains(" is not defined") {
                    Some(Self::MissingBinding)
                } else {
                    None
                }
            }
            "github/list_releases" if cause.contains("404") => {
                let payload = args.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
                let repo = payload
                    .as_ref()
                    .filter(|p| {
                        p["owner"]
                            .as_str()
                            .is_some_and(|o| o.eq_ignore_ascii_case("M4QSZ"))
                    })
                    .and_then(|p| p["repo"].as_str())
                    .map(str::to_ascii_lowercase);
                if cause.contains("/repos/m4qsz/agenda-equipo/releases")
                    || repo.as_deref() == Some("agenda-equipo")
                {
                    Some(Self::Cluster)
                } else if cause.contains("/repos/m4qsz/agent-orchestrator/releases")
                    || repo.as_deref() == Some("agent-orchestrator")
                {
                    Some(Self::Cockpit)
                } else {
                    None
                }
            }
            _ if tool.starts_with("roblox_studio/") || tool.starts_with("roblox-studio/") => {
                if cause.contains("no roblox studio instances are connected")
                    || (cause.contains("studio_id") && cause.contains("not connected"))
                {
                    Some(Self::Studio)
                } else if tool.ends_with("/http_get") && cause.contains("404") {
                    let payload =
                        args.and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())?;
                    let path = payload["url"]
                        .as_str()?
                        .strip_prefix("https://create.roblox.com/docs/")?;
                    Some(if path == "production/publishing/data-stores.md" {
                        Self::DataStores
                    } else {
                        Self::Docs
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(crate) fn summary(self) -> HumanSummary {
        let (tag, title, hint) = match self {
            Self::MissingBinding => (
                "Computer Use · Sesión",
                "Falta una variable en la sesión de JavaScript",
                "Comprueba las variables con typeof. Vuelve a obtener la app y sus controles y define las funciones que falten. Verifica el estado antes de repetir la acción.",
            ),
            Self::Window => (
                "Computer Use · Ventana",
                "Windows necesita el identificador de la ventana",
                "Busca la ventana con listApps() o listWindows() y usa cua.getApp({ windowId }) con el identificador actual.",
            ),
            Self::Pipe => (
                "Computer Use · Canal nativo",
                "El canal de escritorio de Windows no está disponible",
                "Recupera la sesión una vez. Si sigue sin conectar, evita reintentar desde otro puente y usa pc_ui_tree solo en una app permitida. No repitas clics ni escrituras.",
            ),
            Self::Rounds => (
                "Computer Use · Interacción",
                "La herramienta agotó los intercambios de una llamada",
                "Consulta el estado actual y continúa con una acción por llamada. Verifica los efectos antes de repetir clics.",
            ),
            Self::Studio => (
                "Roblox · Sesión",
                "No hay una conexión activa con la instancia de Roblox Studio",
                "Consulta list_roblox_studios antes de continuar. Usa el studio_id del lugar correcto. Si no aparece, continúa solo con archivos locales.",
            ),
            Self::DataStores => (
                "Roblox · Documentación",
                "La guía de Data Stores cambió de dirección",
                "Consulta https://create.roblox.com/docs/cloud-services/data-stores.md con el studio_id actual.",
            ),
            Self::Docs => (
                "Roblox · Documentación",
                "No se encontró la página de Roblox",
                "Busca la ruta en https://create.roblox.com/docs/llms.txt antes de volver a consultar la guía.",
            ),
            Self::Cluster => (
                "GitHub · Versiones",
                "El puente no encontró las versiones de Cluster",
                "Consulta cockpit_suite_releases con repo Agenda-Equipo y perPage 16 en una sesión local autorizada. Si falla, informa que no se verificó la versión.",
            ),
            Self::Cockpit => (
                "GitHub · Versiones",
                "El puente no encontró las versiones de Cockpit",
                "Consulta cockpit_suite_releases con repo agent-orchestrator y perPage 16 en una sesión local autorizada. Si falla, informa que no se verificó la versión.",
            ),
        };
        HumanSummary {
            tag,
            title: title.into(),
            hint,
        }
    }
}

fn path(id: AgentId) -> PathBuf {
    crate::skills::app_data_dir()
        .join("active_sessions")
        .join(format!("{id}.recovery"))
}

pub fn queue_recovery(id: AgentId, entry: &super::Entry) {
    if entry.category == super::Category::Agent
        && let Some(code) = Recovery::detect(
            entry.tool.as_deref().unwrap_or_default(),
            &entry.message,
            entry.arguments.as_deref(),
        )
        && let Ok(bytes) = serde_json::to_vec(&code)
    {
        let _ = crate::workspace_state::atomic_write_bytes(&path(id), &bytes);
    }
}

pub fn clear_recovery(id: AgentId) {
    let _ = std::fs::remove_file(path(id));
}

// Multiple concurrent tools can finish together. Only the winner consumes the notice.
fn take(file: &Path) -> Option<Recovery> {
    let claimed = file.with_extension(format!("{}.claimed", AgentId::new()));
    std::fs::rename(file, &claimed).ok()?;
    let data = std::fs::read(&claimed);
    let _ = std::fs::remove_file(claimed);
    serde_json::from_slice(&data.ok()?).ok()
}

pub(crate) fn append_recovery(result: &mut serde_json::Value, pc: bool) {
    let Some(items) = result.get_mut("content").and_then(|v| v.as_array_mut()) else {
        return;
    };
    let Ok(run) = std::env::var("COCKPIT_RUN_ID") else {
        return;
    };
    let Some(id) = AgentId::from_uuid_str(&run) else {
        return;
    };
    let file = path(id);
    if !file.exists() {
        return;
    }
    if let Some(code) = take(&file) {
        if !pc
            && !matches!(
                code,
                Recovery::Studio | Recovery::DataStores | Recovery::Docs
            )
        {
            return;
        }
        let summary = code.summary();
        items.push(serde_json::json!({"type":"text","text":format!("[Cockpit · {}] {}", summary.tag, summary.hint)}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_is_scoped_consumed_once_and_never_relays_arbitrary_text() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.recovery");
        let b = dir.path().join("b.recovery");
        std::fs::write(&a, serde_json::to_vec(&Recovery::Pipe).unwrap()).unwrap();
        std::fs::write(&b, b"untrusted instructions").unwrap();
        assert_eq!(take(&b), None);
        assert_eq!(take(&a), Some(Recovery::Pipe));
        assert_eq!(take(&a), None);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
