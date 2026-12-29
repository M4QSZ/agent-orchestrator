//! Resúmenes legibles en español y guías de recuperación para cada código `Recovery`.

use super::HumanSummary;
use super::recovery::Recovery;

impl Recovery {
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
            Self::SuiteLiveTimeout => (
                "Suite IPC · Timeout",
                "La app de Cockpit Suite no respondió a tiempo por IPC",
                "La operación pesada (p. ej. dsl/auto_heal) superó el timeout IPC. Comprueba que la app siga responsiva, sube timeout_ms (hasta 300000) o divide el DSL / desactiva auto_heal.",
            ),
            Self::WorkspaceBoundary => (
                "Workspace · Seguridad",
                "fs_patch bloqueó escritura fuera del workspace activo",
                "fs_patch solo permite editar archivos dentro del workspace activo del chat. Abre el proyecto correspondiente o limita los cambios al directorio actual.",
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
