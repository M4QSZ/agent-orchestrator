# Comprobaciones locales de MCP

Cockpit puede revisar solicitudes antes de enviarlas y mostrar una indicación cuando falla un conector. Conserva el error original. Las indicaciones usan texto fijo y se limitan a la ejecución afectada. Cockpit no vuelve a enviar la acción por su cuenta.

## Comprobar que el cliente reconoce el puente

Con una compilación local, ejecuta `python3 scripts/check-mcp-client.py target/release-fast/orchestrator-ui --codex`. En Windows añade `.exe` al nombre del binario. La opción `--codex` requiere una CLI que admita `debug prompt-input`. La prueba crea un directorio temporal, exige que se cargue el servidor de Cockpit y comprueba una lectura ficticia sin enviar mensajes a un modelo. Si un MCP opcional falla al arrancar, el cliente puede continuar sin sus herramientas.

La prueba cubre [descubrimiento](https://modelcontextprotocol.io/specification/2026-07-28/server/discover), inicialización anterior y búsquedas por nombre exacto. La caché del catálogo guarda esquemas de herramientas por perfil de acceso. No almacena consultas, credenciales ni resultados de herramientas. La mediana que muestra el script solo mide las búsquedas locales.

## Puentes opcionales

Selecciona los servicios necesarios en Puentes MCP. Usa `bridges` para indicar al subagente los identificadores que debe cargar. Incluye `cockpit` si también necesita leer archivos locales. Para una revisión local breve, `read_only: true` con `lean: true` conserva las herramientas de lectura sin solicitar otros servidores.

| Servicio | ID | Conexión |
| --- | --- | --- |
| [Firecrawl](https://docs.firecrawl.dev/mcp-server/keyless) | `firecrawl` | Búsqueda y extracción de páginas públicas con límites diarios. No enviar contenido privado ni enlaces con claves. |
| [Perplexity](https://github.com/perplexityai/modelcontextprotocol) | `perplexity` | Servidor de la API. La autorización de la cuenta y el saldo se gestionan con el proveedor. |
| [PostHog](https://posthog.com/docs/model-context-protocol) | `posthog` | El login de Cockpit solicita permisos de lectura para consultar paneles, errores y métricas. No instala telemetría. |
| [Composio Connect](https://docs.composio.dev/docs/composio-connect) | `composio` | Autoriza el servidor y cada aplicación que quieras conectar. |
| Chrome DevTools y Playwright | `chrome-devtools`, `playwright` | En el escritorio, usa primero Chrome principal con depuración disponible. Chrome Trabajo usa el puerto local 9223. Sin conexión compartida cada herramienta conserva un perfil independiente. |

También puedes verificar el acceso al proveedor con `cockpit-mcp --mcp-auth-check posthog`. Cambia `posthog` por `perplexity` o `composio` para los otros dos servicios. Este comando consulta metadatos públicos y comprueba si existe una credencial local. No registra aplicaciones ni prueba el acceso a la cuenta. Para autorizar, ejecuta `cockpit-mcp --mcp-login posthog` y revisa la solicitud en el navegador. No incluyas claves en el comando.

Si el cliente ya usa un servidor propio, comprueba qué conexiones están habilitadas allí. Un servidor registrado por la CLI puede aparecer aunque Cockpit haya omitido los puentes opcionales. Las herramientas del navegador solo comparten pestañas cuando usan la misma conexión.

## Probar el chat web

Ejecuta `node scripts/check-web-client.mjs` y abre las dos direcciones locales que imprime el proceso. Las páginas comprueban la interfaz en español e inglés contra un servidor ficticio en memoria. El título indica el resultado. Los detalles aparecen en `window.webCheck`. Al terminar, cierra las dos pestañas de prueba y detén el servidor. Los ensayos de voz comprueban las descripciones de disponibilidad y los avisos de la interfaz. Los permisos de audio nativos y la lectura con tecnologías de asistencia requieren pruebas independientes.

Para comprobar el servidor real de Cockpit, ejecuta `cargo test --locked -p orchestrator-runtime browser_chat_round_trip`. La prueba usa un puerto aleatorio de `127.0.0.1` y una carpeta de datos temporal. Verifica el emparejamiento, las revisiones HTTP, la entrega única de un mensaje repetido, el acuse de recibo y la revocación al desconectar. La respuesta del agente es ficticia.

Para repetir el recorrido desde un navegador en macOS o Linux, ejecuta `COCKPIT_TEST_WEB_BROWSER=1 cargo test --locked -p orchestrator-runtime browser_chat_round_trip -- --nocapture`. Abre la dirección local que imprime la prueba con `?lang=es` o `?lang=en`. En los siguientes 120 segundos, usa el código temporal, envía `QA`, comprueba que aparece `QA OK` y elige Desconectar PC en el menú de chats. El servidor de prueba solo admite las rutas del recorrido y termina al desconectar.

## Revisar una edición de Canva

La herramienta `cockpit_canva_studio` admite `action: "validate_edit"`. Coloca los argumentos propuestos para `edit-design` en `edit`. Esta llamada local no abre ni modifica diseños.

```json
{
  "action": "validate_edit",
  "edit": {
    "transaction_id": "example",
    "page_index": 1,
    "operations": [
      {"type": "replace_text", "locator_id": "page-element", "text": "Example"}
    ]
  }
}
```

El resultado `ok: true` solo indica que se cumplieron las comprobaciones de campos conocidas. El conector determina las operaciones vigentes, la validez de la transacción, los identificadores y los permisos. Usa `read-design` con el identificador del diseño y la transacción actual para revisar el borrador. Muestra la vista previa y pide aprobación antes de guardar.

Para cambiar una imagen, usa los campos locator_id, asset_type, alt_text y asset_id directamente en update_fill. Para títulos usa update_title con title y sin page_id. Verifica page_index desde 1. El validador rechaza variantes de fuente que el conector ya rechazó.

Para revisar una combinación, usa cockpit_canva_studio con action igual a validate_merge y los argumentos propuestos en merge. Puedes incluir document_types fuera de merge con el tipo confirmado de cada diseño por ID. Una operación insert_pages puede incluir varias páginas de un origen. El servidor actualmente admite una operación por solicitud y rechaza pizarras sin páginas. Comprueba la numeración tras cada cambio.

## Llamadas directas de Codex

Cuando Codex llama a otro servidor MCP directamente, la herramienta local de validación solo interviene si se invoca. Para comprobar estas llamadas automáticamente, una compilación compatible de Cockpit ofrece `--mcp-guard`. Recibe un evento JSON por entrada estándar. Nunca aprueba ni ejecuta acciones. No guarda los argumentos ni llama a servicios externos.

Ejemplo para [hooks de Codex](https://learn.chatgpt.com/docs/hooks). Sustituye la ruta por el ejecutable verificado que admita `--mcp-guard`. Antes de habilitarlo, revisa las definiciones en `/hooks`. Conserva las demás entradas de la configuración y limita el ámbito a los proyectos donde se necesite.

```json
{
  "hooks": {
    "PreToolUse": [{
      "matcher": "^mcp__((canva__|codex_apps__canva[._])(edit[-_]design|merge[-_]designs)|codex_apps__google_drive[._].*|chrome[-_]devtools__upload_file|[Rr]oblox[-_][Ss]tudio__.*)$",
      "hooks": [{"type":"command","command":"\"/path/to/orchestrator-ui\" --mcp-guard","timeout":5}]
    }],
    "PostToolUse": [{
      "matcher": "^mcp__((canva__|codex_apps__canva[._])(edit[-_]design|merge[-_]designs|resolve[-_]shortlink|move[-_]item[-_]to[-_]folder)|codex_apps__google_drive[._].*|playwright__browser_tabs|chrome[-_]devtools__.*|cua_repl__js|[Rr]oblox[-_][Ss]tudio__.*)$",
      "hooks": [{"type":"command","command":"\"/path/to/orchestrator-ui\" --mcp-guard","timeout":5}]
    }]
  }
}
```

- `PreToolUse` comprueba que las llamadas de Google Drive incluyan un `link_id` no vacío. También rechaza errores de campos conocidos, dos rutas antiguas de documentación de Roblox y solicitudes de Studio sin identificador. El listado de instancias siempre puede consultarse.
- `PostToolUse` responde a resultados MCP con `isError: true`. Por ejemplo, ante una pestaña cerrada indica cómo identificar la pestaña correcta y volver a consultar sus controles. Si una carpeta deniega el acceso, pide detener los movimientos.
- El ejecutable limita la entrada a 8 MiB. Un evento inválido, una versión incompatible, un hook desactivado o una llamada que no pasa por esos eventos pueden dejar la solicitud sin revisar. Un fallo del hook no garantiza que Codex detenga la acción.
- Con o sin hooks, los errores registrados por Cockpit siguen visibles en el diagnóstico. Si el agente vuelve a llamar al puente de Cockpit durante esa ejecución, el puente adjunta las indicaciones pendientes compatibles con los permisos de la sesión.

## Prueba local sin credenciales

Desde la raíz del repositorio con una compilación `release-fast` reciente, esta prueba debe devolver `permissionDecision: "deny"` por tratarse de una edición vacía.

```sh
printf '%s\n' '{"hook_event_name":"PreToolUse","tool_name":"mcp__canva__edit-design","tool_input":{"transaction_id":"fixture","operations":[]}}' | target/release-fast/orchestrator-ui --mcp-guard
```
