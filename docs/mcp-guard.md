# Comprobaciones locales de MCP

Cockpit puede revisar solicitudes antes de enviarlas y mostrar una indicación cuando falla un conector. Conserva el error original. Las indicaciones usan texto fijo y se limitan a la ejecución afectada. Cockpit no vuelve a enviar la acción por su cuenta.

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

## Llamadas directas de Codex

Cuando Codex llama a otro servidor MCP directamente, la herramienta local de validación solo interviene si se invoca. Para comprobar estas llamadas automáticamente, una compilación compatible de Cockpit ofrece `--mcp-guard`. Recibe un evento JSON por entrada estándar. Nunca aprueba ni ejecuta acciones. No guarda los argumentos ni llama a servicios externos.

Ejemplo para [hooks de Codex](https://learn.chatgpt.com/docs/hooks). Sustituye la ruta por el ejecutable verificado que admita `--mcp-guard`. Antes de habilitarlo, revisa las definiciones en `/hooks`. Conserva las demás entradas de la configuración y limita el ámbito a los proyectos donde se necesite.

```json
{
  "hooks": {
    "PreToolUse": [{
      "matcher": "^mcp__(canva__edit[-_]design|chrome[-_]devtools__upload_file|[Rr]oblox[-_][Ss]tudio__.*)$",
      "hooks": [{"type":"command","command":"\"/path/to/orchestrator-ui\" --mcp-guard","timeout":5}]
    }],
    "PostToolUse": [{
      "matcher": "^mcp__(canva__(edit[-_]design|move[-_]item[-_]to[-_]folder)|chrome[-_]devtools__.*|cua_repl__js|[Rr]oblox[-_][Ss]tudio__.*)$",
      "hooks": [{"type":"command","command":"\"/path/to/orchestrator-ui\" --mcp-guard","timeout":5}]
    }]
  }
}
```

- `PreToolUse` rechaza errores de campos conocidos, dos rutas antiguas de documentación de Roblox y solicitudes de Studio sin identificador. El listado de instancias siempre puede consultarse.
- `PostToolUse` responde a resultados MCP con `isError: true`. Por ejemplo, ante una pestaña cerrada indica cómo identificar la pestaña correcta y volver a consultar sus controles. Si una carpeta deniega el acceso, pide detener los movimientos.
- El ejecutable limita la entrada a 8 MiB. Un evento inválido, una versión incompatible, un hook desactivado o una llamada que no pasa por esos eventos pueden dejar la solicitud sin revisar. Un fallo del hook no garantiza que Codex detenga la acción.
- Con o sin hooks, los errores registrados por Cockpit siguen visibles en el diagnóstico. Si el agente vuelve a llamar al puente de Cockpit durante esa ejecución, el puente adjunta las indicaciones pendientes compatibles con los permisos de la sesión.

## Prueba local sin credenciales

Desde la raíz del repositorio con una compilación `release-fast` reciente, esta prueba debe devolver `permissionDecision: "deny"` por tratarse de una edición vacía.

```sh
printf '%s\n' '{"hook_event_name":"PreToolUse","tool_name":"mcp__canva__edit-design","tool_input":{"transaction_id":"fixture","operations":[]}}' | target/release-fast/orchestrator-ui --mcp-guard
```
