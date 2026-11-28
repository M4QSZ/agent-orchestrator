# Cockpit desde el escritorio y Android

La aplicación de escritorio y el motor de ejecución usan Rust. La app Android usa Kotlin y se conecta al motor del equipo emparejado. Puede guardar varios equipos, cambiar entre ellos, abrir chats existentes, enviar prompts, ver respuestas y solicitar una parada. La bandeja de Android conserva los prompts pendientes para ese equipo y los reenvía cuando está accesible.

## Emparejar un equipo

1. Conecta el equipo y el teléfono al mismo Wi-Fi (o activa el **Relay 4G** integrado en **Equipos › Red avanzada** para usarlo fuera de casa). Puede ser una PC, una laptop o un equipo remoto que tenga Cockpit, el proyecto y los CLIs autorizados.
2. En Cockpit para escritorio, abre **Equipos** al pie de la barra izquierda. Cockpit genera automáticamente el código QR y el código de 8 dígitos (caduca en 120 segundos) con la dirección Wi-Fi/LAN local y, si lo activaste, el enlace HTTPS del Relay 4G.
3. En Android/iOS, abre **Equipos → Escanear QR** y confirma el nombre del equipo. Si el escáner no está disponible, usa **Introducir código manual** con la dirección y los ocho dígitos que aparecen en Cockpit. Repite el emparejamiento en cada equipo y selecciona uno al enviar. Para desconectar los dispositivos, usa **Revocar dispositivos** en el escritorio.

Los turnos móviles usan el perfil de solo lectura por defecto (o permisos completos si marcas **Equipo de confianza**) y cifrado extremo a extremo Cockpit Mesh (AES-256-GCM). Si el equipo se apaga, el chat queda en él y los prompts aún sin entregar se guardan en el teléfono. El estado, las credenciales y las sesiones nativas de los proveedores son locales a cada equipo.

## Controlar otra PC con Cockpit (escritorio → escritorio)

Puedes manejar una laptop u otra PC (Windows, macOS o Linux) desde el Cockpit de esta PC, con la misma API que usan Android e iOS.

1. En la PC que quieres controlar, abre **Equipos › Este equipo** y deja visible el código de 8 dígitos (en la misma red Wi-Fi o con Relay 4G activo).
2. Si quieres elegir permisos desde la otra PC, pulsa **Equipo de confianza: Sí** antes de copiar el código. Sin eso, el equipo emparejado ejecuta en solo lectura.
3. En esta PC abre **Equipos › Añadir equipo**. Selecciona el equipo detectado en Wi-Fi o pega su dirección (`http://192.168.x.x:47823` o `https://…workers.dev/n/…`) y el código de 8 dígitos, que caduca en 120 s. Pulsa **Emparejar**.
4. La PC aparece en la barra izquierda (sección **EQUIPOS**) con un punto verde si está en línea. Al abrirla ves sus chats por proyecto en vivo. Puedes enviar prompts a un chat existente, crear un chat nuevo en uno de sus proyectos y detener la ejecución.

El token se guarda solo en esta PC (`remote_peers.json` en la carpeta de datos de Cockpit) y caduca a los 30 días. **Quitar** lo borra de esta PC. Para invalidarlo en el otro equipo usa **Revocar dispositivos** allí. Los chats creados en remoto quedan en la PC remota y se marcan con `[Cockpit remoto · id]`.

API añadida (compatible con Android): `GET /v1/hello` para comprobar conexión y confianza. `/v1/pair` acepta `"client":"desktop"`. `/v1/prompt` acepta `project` (chat nuevo) y `profile`. El servidor descarta `profile` si el equipo no es de confianza.

## Uso diario y coste

- Usa `Auto` para recomendaciones por disponibilidad y dificultad. Usa `Coordinador` y selecciona el modelo principal si la tarea admite subtareas independientes. Mantén el mismo modelo en una conversación activa cuando convenga aprovechar la caché.
- Usa `/run` para ver el historial de la cola y `/run <comando>` para enviar trabajo. Un agente puede llamar `pc_run_command_queued` y `cockpit_terminal_status`, pasando el ID y pocas líneas. `fs_tree`, `fs_search`, `fs_read_range` y `/diff` recortan el contexto que necesita el modelo.
- Para un sitio web, pide un snapshot de accesibilidad de la sección concreta usando `target` y `depth`. Pide texto seleccionado, un error de consola o una captura del área que estás depurando. [Playwright MCP](https://github.com/microsoft/playwright-mcp)
- Usa `/compact` si el coste estimado de reiniciar compensa. Tras un apagón usa **Continuar turno** para aprovechar la sesión nativa cuando siga disponible. Reanudar puede generar consumo adicional.
- Para actualizar Cockpit desde el propio chat, abre su carpeta, solicita la edición y ejecuta `cockpit_self_rebuild` con `apply_and_restart: false`. Puedes pedir luego que aplique la versión verificada. En Windows el script de actualización libera el ejecutable y vuelve a registrar el puente. Inicializa Git en el proyecto que quieras proteger con `/undo` y revisa el plan de restauración antes de confirmarlo.
- Para comparar con la CLI directa, repite la misma tarea y modelo. Compara entrada nueva, caché, salida, uso de subagentes y clasificador, reintentos y pruebas que pasaron. Los presupuestos de suscripción y las APIs de pago se contabilizan por separado.

## Proveedores externos

Las variables se configuran en el equipo que ejecuta Cockpit. La política local evita enviar una solicitud al clasificador si las reglas ya determinan con claridad la ruta. El clasificador, cuando se activa para delegación automática, recibe hasta 600 caracteres de la subtarea. La UI también permite pedir un plan con `/gemini <tarea>`.

| Función | Variables | Uso |
|---|---|---|
| Reglas locales | Predeterminado | Selección por capacidad, dificultad y disponibilidad sin llamada adicional. |
| TypeSafe Jev | `COCKPIT_DECIDER=jev`, `OPENROUTER_API_KEY` | Decisiones cortas por OpenRouter. |
| OpenAI Decisions | `COCKPIT_DECIDER=openai`, `OPENAI_API_KEY` | Clasificación con GPT‑6 Luna. |
| Gemini Decisions | `COCKPIT_DECIDER=google`, `GEMINI_API_KEY` | Clasificación con `gemini-decision-1`. |
| Gemini Flash‑Lite | `GEMINI_API_KEY` | Planificación y comprobaciones propuestas mediante API, independiente de `agy`. |
| Gmail | `COCKPIT_GMAIL_ACCESS_TOKEN` | Token OAuth vigente con `gmail.readonly`. El MCP devuelve hasta cinco asuntos, remitentes y fragmentos. La autorización y renovación del token se gestionan fuera de Cockpit. |
| Otras herramientas | Puentes MCP de Cockpit | Configura los servidores que uses para navegador, archivos, bases de datos, diseño y otros servicios. |

[OpenAI Decisions](https://developers.openai.com/api/docs/guides/decisions) · [Gemini Decisions y DiffusionGemma](https://codelabs.developers.google.com/codelabs/discriminative-models) · [Jev en OpenRouter](https://openrouter.ai/blog/insights/what-is-jev/) · [Permisos de Gmail](https://developers.google.com/workspace/gmail/api/auth/scopes)

## Skills que valen la pena para Roblox

| Prioridad | Skill | Qué debe comprobar |
|---|---|---|
| 1 | `roblox-toolchain` | Usar Rojo para sincronizar y generar el sourcemap. Fijar versiones con Rokit y validar con Luau LSP, StyLua y Selene. Gestionar dependencias con Wally cuando el proyecto ya lo use. |
| 2 | `roblox-playtest` | Usar el MCP oficial de Studio para inspeccionar la escena y probar en servidor y varios clientes. Reportar errores de consola y pasos de reproducción. |
| 3 | `roblox-client-server` | Mantener inventario, progreso y compras bajo autoridad del servidor. Validar entradas, frecuencia y permisos en RemoteEvents del juego propio. |
| 4 | `roblox-data` | Probar DataStore con un entorno aislado. Diseñar migraciones versionadas, guardado con reintentos y manejo de desconexiones. |
| 5 | `roblox-mobile-ui` | Verificar área táctil, área segura, escala, legibilidad, mandos y comportamiento en distintos tamaños con Device Emulator. |
| 6 | `roblox-performance` | Medir con MicroProfiler antes de optimizar. Priorizar física, replicación o scripts usando las métricas observadas. |
| 7 | `roblox-release` | Ejecutar pruebas de lógica con Lune y pruebas de integración en Studio. Mantener publicación y cambios de economía como acciones revisadas. |

[Rojo y herramientas](https://rojo.space/docs/v7/) · [Studio MCP](https://create.roblox.com/docs/ai/accelerated-workflows) · [Pruebas en Studio](https://create.roblox.com/docs/studio/testing-modes) · [MicroProfiler](https://create.roblox.com/docs/performance-optimization/microprofiler)

La política del Coordinador adapta el método de [Harness²](https://github.com/google-research/harness2): propone un plan pequeño, contrasta las alternativas o el resultado con pruebas observables y adopta solo lo que mejora el resultado. Los cambios a prompts, tools y memoria del harness merecen su propia evaluación con tareas repetibles antes de activarlos por defecto.
