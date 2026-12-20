//! A tool failure can arrive from a different process than the Cockpit MCP server.
//! Only fixed codes cross that boundary. Never replay input or forward tool text.
use super::HumanSummary;
use orchestrator_core::AgentId;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Recovery {
    Canva(super::canva::CanvaIssue),
    DriveAccount,
    DriveFolder,
    DriveItem,
    ConnectorApproval,
    BrowserHost,
    CodeModeRecursion,
    AgyMcpSchema,
    DesktopWindow,
    ImageQuota,
    OpenCodeSession,
    ChromePage,
    ChromeUpload,
    BrowserPath,
    BrowserFileProtocol,
    BrowserConnection,
    BrowserElement,
    BrowserServerDown,
    BrowserScreenshotTimeout,
    GitHubTokenScope,
    GitHubNotFound,
    Capture,
    Reset,
    TransportClosed,
    WindowState,
    Control,
    Modifier,
    Assemblies,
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
    pub(super) fn docs(url: &str) -> Option<Self> {
        let path = url.strip_prefix("https://create.roblox.com/docs/")?;
        Some(match path.split(['?', '#']).next()? {
            "production/publishing/data-stores.md" => Self::DataStores,
            "parts/assemblies.md" => Self::Assemblies,
            _ => Self::Docs,
        })
    }

    pub(crate) fn detect(tool: &str, message: &str, args: Option<&str>) -> Option<Self> {
        let cause = message
            .split("## Computer Use")
            .next()?
            .trim()
            .to_ascii_lowercase();
        let name = tool.to_ascii_lowercase();
        let tool = name.as_str();
        if let Some(issue) = super::canva::detect(tool, &cause, args) {
            return Some(Self::Canva(issue));
        }
        if tool.starts_with("codex_apps/google_drive.")
            || tool.starts_with("codex_apps/google_drive_")
            || tool.starts_with("mcp__codex_apps__google_drive_")
        {
            if cause.contains("non-empty string link_id") {
                return Some(Self::DriveAccount);
            }
            if cause.contains("google drive item is not a folder") {
                return Some(Self::DriveFolder);
            }
        }
        if cause.contains("mcp tool call requires approval")
            && cause.contains("approval policy is never")
            && !tool.contains("delegate")
        {
            return Some(Self::ConnectorApproval);
        }
        if tool == "cua_repl/js" && cause.contains("browser access host is unavailable") {
            return Some(Self::BrowserHost);
        }
        if matches!(tool, "cockpit/cockpit_execute" | "cockpit/cockpit_batch")
            && cause.contains("recursion blocked")
        {
            return Some(Self::CodeModeRecursion);
        }
        if tool.contains("call_mcp_tool")
            && (cause.contains("servername") || cause.contains("toolname"))
            && cause.contains("missing properties")
        {
            return Some(Self::AgyMcpSchema);
        }
        if matches!(
            tool,
            "cockpit/pc_focus_window"
                | "cockpit/pc_ui_tree"
                | "cockpit/pc_act"
                | "cockpit/cockpit_execute"
                | "cockpit/cockpit_batch"
        ) && (cause.contains("no se encontró la ventana")
            || cause.contains("no se pudo activar la aplicación")
            || cause.contains("no matching visible window")
            || cause.contains("no visible window matching"))
        {
            return Some(Self::DesktopWindow);
        }
        if tool == "cockpit/cockpit_generate_image" && cause.contains("429") {
            return Some(Self::ImageQuota);
        }
        if (tool.is_empty() || tool.starts_with("opencode"))
            && cause.contains("failed to drain session")
        {
            return Some(Self::OpenCodeSession);
        }
        let is_browser_tool = tool.starts_with("chrome_devtools/")
            || tool.starts_with("chrome-devtools/")
            || tool.starts_with("playwright/");
        if is_browser_tool {
            if cause.contains("outside allowed roots")
                || cause.contains("access denied: path")
                || cause.contains("file access denied")
            {
                return Some(Self::BrowserPath);
            }
            if cause.contains("file:") && cause.contains("protocol is blocked") {
                return Some(Self::BrowserFileProtocol);
            }
            if cause.contains("target.setdiscovertargets") && cause.contains("target closed")
                || cause.contains("could not connect to chrome")
                || cause.contains("waiting for the browser connection")
            {
                return Some(Self::BrowserConnection);
            }
            if cause.contains("err_connection_refused") {
                return Some(Self::BrowserServerDown);
            }
            if cause.contains("waiting for fonts to load") {
                return Some(Self::BrowserScreenshotTimeout);
            }
            if cause.contains("no longer exists on the page")
                || cause.contains("failed to interact with the element with uid")
                || cause.contains("did not become interactive")
                || (cause.contains("element uid") && cause.contains("not found"))
            {
                return Some(Self::BrowserElement);
            }
        }
        if tool.starts_with("github/") {
            if cause.contains("resource not accessible by personal access token") {
                return Some(Self::GitHubTokenScope);
            }
            if matches!(tool, "github/create_repository" | "github/list_commits")
                && cause.contains("404")
            {
                return Some(Self::GitHubNotFound);
            }
        }
        match tool {
            "chrome_devtools/upload_file" | "chrome-devtools/upload_file"
                if cause.contains("did not trigger a file chooser") =>
            {
                Some(Self::ChromeUpload)
            }
            _ if (tool.starts_with("chrome_devtools/") || tool.starts_with("chrome-devtools/"))
                && (cause.contains("the selected page has been closed")
                    || cause.ends_with("no page selected")) =>
            {
                Some(Self::ChromePage)
            }
            "cua_repl/js"
                if cause.contains("js execution timed out; kernel reset")
                    || cause.contains("kernel state was reset") =>
            {
                Some(Self::Reset)
            }
            "cua_repl/js"
                if cause.contains("screencapturekit.scstreamerrordomain code=-3811")
                    || cause.contains("screencapturekit.scstreamerrordomain code=-3812") =>
            {
                Some(Self::Capture)
            }
            "cua_repl/js"
                if cause.contains("ambiguous app identifier")
                    || cause.contains("timeoutreached")
                    || cause.ends_with("invalid app") =>
            {
                Some(Self::WindowState)
            }
            "cua_repl/js"
                if cause.contains("cannotclickoffscreenelement")
                    || cause.contains("axerror.notimplemented") =>
            {
                Some(Self::Control)
            }
            "cua_repl/js"
                if cause.contains("transport closed")
                    && !cause.contains("not allowed to use the app")
                    && !cause.contains("blocked by approval policy") =>
            {
                Some(Self::TransportClosed)
            }
            "cua_repl/js" if cause.contains(r#"keynotfound("shift")"#) => Some(Self::Modifier),
            "cua_repl/js" | "node_repl/js" => {
                if cause.contains("native pipe is unavailable")
                    || cause.contains("native pipe unavailable")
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
                    Self::docs(payload["url"].as_str()?)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(crate) fn summary(self) -> HumanSummary {
        let (tag, title, hint) = match self {
            Self::Canva(issue) => return issue.summary(),
            Self::DriveAccount => (
                "Drive · Cuenta",
                "Falta la conexión de Drive",
                "Consulta el esquema del conector activo y usa el link_id de la cuenta correcta y los campos requeridos por esa operación. No inventes ni reutilices un identificador de otra cuenta.",
            ),
            Self::DriveItem => (
                "Drive · Elemento",
                "Falta el identificador del archivo",
                "Verifica la cuenta y envía fileId con el identificador o enlace del elemento en get_file_metadata.",
            ),
            Self::DriveFolder => (
                "Drive · Carpeta",
                "El elemento seleccionado no es una carpeta",
                "Consulta get_file_metadata. Verifica mimeType y el destino de accesos directos. Usa list_folder_page solo con una carpeta confirmada.",
            ),
            Self::ConnectorApproval => (
                "MCP · Permisos",
                "La sesión no puede solicitar la aprobación que requiere esta herramienta",
                "No repitas la llamada ni cambies permisos. Conserva el trabajo pendiente e indica qué acción requiere aprobación en el cliente conectado.",
            ),
            Self::BrowserHost => (
                "Computer Use · Conexión",
                "El servicio de acceso al navegador no está disponible",
                "Verifica la conexión antes de recuperar la pestaña y leer su estado. No reintentes el canal desde node_repl. Para una ventana local autorizada usa pc_ui_tree.",
            ),
            Self::CodeModeRecursion => (
                "Code Mode · Recursión",
                "Se intentó anidar cockpit_execute dentro de sí mismo",
                "Pasa la operación real directamente en `tool` (p. ej. `cockpit_app_status`, `cockpit_tasks`, `fs_read_range`) sin volver a envolverla en `cockpit_execute`.",
            ),
            Self::AgyMcpSchema => (
                "Antigravity · Esquema MCP",
                "call_mcp_tool omitió ServerName o ToolName",
                "Usa siempre call_mcp_tool con los 3 campos exactos: ServerName:\"cockpit\", ToolName:\"cockpit_execute\", Arguments:{tool:\"<op>\", args:{...}}.",
            ),
            Self::DesktopWindow => (
                "Escritorio · Ventana",
                "La ventana solicitada no está disponible",
                "Actualiza pc_list_windows y usa el nombre completo de la ventana en pc_ui_tree. Para una pestaña en segundo plano, verifica el navegador y la pestaña antes de actuar.",
            ),
            Self::ImageQuota => (
                "Gemini · Cuota",
                "Gemini limitó la generación de imágenes",
                "Respeta el tiempo indicado por Gemini. No repitas la solicitud ni cambies de modelo para evitar el límite. Continúa con las tareas independientes.",
            ),
            Self::OpenCodeSession => (
                "OpenCode · Sesión",
                "OpenCode no pudo drenar la sesión previa",
                "Cockpit limpia automáticamente el ID de sesión de OpenCode y reintenta en sesión nueva. Si persiste, cambia de modelo o proveedor en OpenCode.",
            ),
            Self::ChromePage => (
                "Navegador · Pestaña",
                "Chrome no tiene seleccionada una pestaña abierta",
                "Usa list_pages. Solo si identificas la pestaña correcta, usa select_page con su pageId actual y luego take_snapshot. Descarta los uid anteriores.",
            ),
            Self::ChromeUpload => (
                "Navegador · Archivos",
                "El elemento seleccionado no acepta archivos",
                "Verifica si la carga ya ocurrió. Actualiza take_snapshot y usa el uid de un input de archivo o del botón que abre el selector. Comprueba si admite varios archivos. No repitas la carga sobre el mismo control fallido.",
            ),
            Self::BrowserPath => (
                "Navegador · Rutas",
                "El navegador bloqueó escribir fuera de las carpetas permitidas",
                "Omite filePath/filename para recibir la captura en línea, o guarda dentro del workspace activo (nunca fuera de raíces permitidas como ~/.gemini/.../scratch).",
            ),
            Self::BrowserFileProtocol => (
                "Navegador · Protocolo",
                "El navegador bloqueó el protocolo file://",
                "Sirve los archivos localmente sobre http://127.0.0.1 (por ejemplo con un servidor HTTP local) en lugar de abrir rutas file://.",
            ),
            Self::BrowserConnection => (
                "Navegador · Conexión",
                "El puente no pudo conectarse al navegador",
                "Abre Chrome Trabajo (:9223) desde Puentes MCP, acepta el permiso de depuración remota en Chrome o deja que Playwright use su perfil aislado.",
            ),
            Self::BrowserElement => (
                "Navegador · Elemento",
                "El elemento cambió o ya no está disponible en la página",
                "Ejecuta primero un take_snapshot nuevo para refrescar el DOM y usa el uid vigente; descarta los uid anteriores.",
            ),
            Self::BrowserServerDown => (
                "Navegador · Servidor local",
                "No hay ningún servidor respondiendo en el puerto local",
                "Inicia o verifica primero que el servidor local esté escuchando en http://127.0.0.1 antes de navegar.",
            ),
            Self::BrowserScreenshotTimeout => (
                "Navegador · Captura",
                "La captura expiró esperando fuentes o animaciones remotas",
                "Reintenta la captura desactivando animaciones o sin esperar fuentes remotas bloqueadas (p. ej. fullPage:false o esperando carga local).",
            ),
            Self::GitHubTokenScope => (
                "GitHub · Permisos",
                "GitHub denegó la operación al token personal (403)",
                "Usa la CLI local autenticada `gh` (p. ej. `gh repo create`) o amplía el permiso `repo`/Contents del token en Puentes MCP.",
            ),
            Self::GitHubNotFound => (
                "GitHub · Repositorio",
                "GitHub devolvió 404 (repositorio, rama o permisos)",
                "Comprueba el nombre del repositorio y la rama por defecto (p. ej. `main` vs `master` o repo sin commits) o usa la CLI local `gh` autenticada.",
            ),
            Self::Capture => (
                "Computer Use · Captura",
                "macOS no pudo iniciar la captura de pantalla",
                "Continúa solo con el árbol de accesibilidad. Evita solicitar otra captura durante esta operación.",
            ),
            Self::Reset => (
                "Computer Use · Sesión",
                "Se agotó el tiempo y se reinició el entorno JavaScript",
                "Recupera la sesión, la app y sus controles. Comprueba el estado actual antes de enviar otra entrada. Las variables anteriores ya no existen.",
            ),
            Self::TransportClosed => (
                "Computer Use · Conexión",
                "Se interrumpió la conexión con Computer Use",
                "Recupera la sesión, la app y sus controles. Verifica el resultado de la última acción antes de repetir clics o escrituras.",
            ),
            Self::WindowState => (
                "Computer Use · Ventana",
                "No se pudo identificar la ventana activa",
                "Comprueba las instancias abiertas. Usa cua.getApp con una ruta o un identificador actual que distinga la ventana correcta. Verifica el estado antes de repetir una acción.",
            ),
            Self::Control => (
                "Computer Use · Control",
                "El control está fuera de la vista o no admite la acción",
                "Actualiza el árbol de accesibilidad. Desplázate hasta el control y verifica su estado y acciones disponibles. Evita repetir clics o usar coordenadas anteriores.",
            ),
            Self::Modifier => (
                "Computer Use · Teclado",
                "Computer Use rechazó el modificador Shift",
                "No repitas key:'Shift'. Revisa los modificadores admitidos en la sesión y comprueba la selección actual antes de continuar.",
            ),
            Self::Assemblies => (
                "Roblox · Documentación",
                "Cambió la ruta de la guía Assemblies",
                "Consulta https://create.roblox.com/docs/llms.txt y usa https://create.roblox.com/docs/en-us/physics/assemblies.md con el studio_id vigente. Si no hay lugar abierto, continúa sin Studio.",
            ),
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

pub(super) fn for_entry(entry: &super::Entry) -> Option<Recovery> {
    if !matches!(
        entry.category,
        super::Category::Agent | super::Category::Permission
    ) {
        return None;
    }
    let code = Recovery::detect(
        entry.tool.as_deref().unwrap_or(""),
        &entry.message,
        entry.arguments.as_deref(),
    )?;
    // Never replace an app restriction or a local permission policy with recovery advice.
    if entry.category == super::Category::Permission
        && !matches!(
            code,
            Recovery::Canva(super::canva::CanvaIssue::FolderDenied)
                | Recovery::ConnectorApproval
                | Recovery::AgyMcpSchema
        )
    {
        return None;
    }
    Some(code)
}

pub fn queue_recovery(id: AgentId, entry: &super::Entry) {
    if let Some(code) = for_entry(entry) {
        enqueue(&path(id), code);
    }
}

// The UI is the sole producer. Atomically claim pending notices before merging
// so a concurrent reader either receives the previous notices or the merged set.
fn enqueue(file: &Path, code: Recovery) {
    let mut codes = take(file);
    if !codes.contains(&code) {
        codes.push(code);
    }
    if let Ok(bytes) = serde_json::to_vec(&codes) {
        let _ = crate::workspace_state::atomic_write_bytes(file, &bytes);
    }
}

pub fn clear_recovery(id: AgentId) {
    let _ = std::fs::remove_file(path(id));
}

// Multiple concurrent tools can finish together. Only the winner consumes the notice.
fn take(file: &Path) -> Vec<Recovery> {
    let claimed = file.with_extension(format!("{}.claimed", AgentId::new()));
    if std::fs::rename(file, &claimed).is_err() {
        return Vec::new();
    }
    let data = std::fs::read(&claimed).unwrap_or_default();
    let _ = std::fs::remove_file(claimed);
    serde_json::from_slice(&data).unwrap_or_else(|_| {
        // Earlier builds stored one code per run.
        serde_json::from_slice::<Recovery>(&data)
            .into_iter()
            .collect()
    })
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
    for code in take(&file) {
        if !pc
            && !matches!(
                code,
                Recovery::Studio
                    | Recovery::DataStores
                    | Recovery::Docs
                    | Recovery::Assemblies
                    | Recovery::DriveAccount
                    | Recovery::DriveFolder
                    | Recovery::ConnectorApproval
                    | Recovery::ImageQuota
                    | Recovery::Canva(_)
                    | Recovery::CodeModeRecursion
                    | Recovery::OpenCodeSession
                    | Recovery::BrowserPath
                    | Recovery::BrowserFileProtocol
                    | Recovery::BrowserConnection
                    | Recovery::BrowserElement
                    | Recovery::BrowserServerDown
                    | Recovery::BrowserScreenshotTimeout
                    | Recovery::GitHubTokenScope
                    | Recovery::GitHubNotFound
            )
        {
            continue;
        }
        let summary = code.summary();
        items.push(serde_json::json!({"type":"text","text":format!("[Cockpit · {}] {}", summary.tag, summary.hint)}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connector_errors_have_distinct_recovery_steps() {
        use super::super::canva::CanvaIssue;
        use Recovery::*;
        for (tool, message, expected) in [
            (
                "codex_apps/google_drive.get_file_metadata",
                "This app tool requires a non-empty string link_id argument",
                DriveAccount,
            ),
            (
                "codex_apps/google_drive.list_folder_page",
                "The requested Google Drive item is not a folder.",
                DriveFolder,
            ),
            (
                "codex_apps/canva.edit-design",
                "Parameters failed connector schema validation: operations[0].formatting.fontRef is not allowed",
                Canva(CanvaIssue::Font),
            ),
            (
                "canva/edit-design",
                "MCP error -32602: expected string at operations[0].asset_id",
                Canva(CanvaIssue::Fill),
            ),
            (
                "codex_apps/canva.merge-designs",
                "Only a single operation per merge request is supported",
                Canva(CanvaIssue::MergeCount),
            ),
            (
                "canva/merge-designs",
                "unsupported document type: unbounded",
                Canva(CanvaIssue::Unbounded),
            ),
            (
                "codex_apps/canva.resolve-shortlink",
                "Shortlink not found: example",
                Canva(CanvaIssue::Shortlink),
            ),
            (
                "chrome_devtools/list_pages",
                "Protocol error (Target.setDiscoverTargets): Target closed",
                BrowserConnection,
            ),
            (
                "cua_repl/js",
                "The browser access host is unavailable",
                BrowserHost,
            ),
            (
                "playwright/browser_tabs",
                "MCP tool call requires approval, but approval policy is never",
                ConnectorApproval,
            ),
            (
                "cockpit/cockpit_generate_image",
                "Gemini API HTTP 429",
                ImageQuota,
            ),
        ] {
            assert_eq!(Recovery::detect(tool, message, None), Some(expected));
        }
    }

    #[test]
    fn notice_is_scoped_consumed_once_and_never_relays_arbitrary_text() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.recovery");
        let b = dir.path().join("b.recovery");
        std::fs::write(&a, serde_json::to_vec(&Recovery::Pipe).unwrap()).unwrap();
        std::fs::write(&b, b"untrusted instructions").unwrap();
        assert!(take(&b).is_empty());
        enqueue(&a, Recovery::ChromePage);
        enqueue(&a, Recovery::ChromePage);
        enqueue(&a, Recovery::Capture);
        assert_eq!(
            take(&a),
            vec![Recovery::Pipe, Recovery::ChromePage, Recovery::Capture]
        );
        assert!(take(&a).is_empty());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
