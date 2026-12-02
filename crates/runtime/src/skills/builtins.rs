//! Skills integradas de Cockpit disponibles en todos los motores sin ocupar disco
//! (pueden sobrescribirse creando un `SKILL.md` con el mismo nombre en `%LOCALAPPDATA%/agent-orchestrator/skills/`).

use std::path::PathBuf;

use super::SkillInfo;

const CLI_ANYTHING_BODY: &str = r#"# CLI-Anything (App GUI -> CLI JSON para agentes)

Usa este flujo cuando necesites controlar una aplicación de escritorio local sin API nativa ni MCP en vivo (p. ej. GIMP, OBS, Audacity, Inkscape, LibreOffice, Kdenlive, Shotcut, Blender batch).

> **Regla Cockpit:** NO reemplaces puentes MCP en vivo que ya funcionan mejor en Cockpit (`roblox-studio`, `blender` live + `cockpit_blender_audit`, `chrome-devtools`, `cockpit`). Usa `cli-anything` para apps locales sin puente live o automatizaciones batch a `$0` tokens.

## Pasos
1. **Revisar si ya existe wrapper listo:**
   - Comprueba en PATH si ya existe `cli-anything-<app>` o si `cli-anything-hub` (`pip install cli-anything-hub`) ya ofrece un harness probado para esa app.
2. **Construir harness CLI estructurado (`cli-anything-<app>`):**
   - Envuelve la interfaz real de la app (CLI nativo, socket/WebSocket local como OBS, UNO/soffice, Script-Fu/Python-Fu, mod-script-pipe, etc.) en un paquete Python ligero con subcomandos claros (`inspect`, `run`, `export`, etc.).
   - **Salida determinista:** soporta `--json` en cada subcomando (stdout = solo JSON válido; logs/diagnóstico solo a `stderr`; exit code `0` éxito / `!=0` error con `{ "ok": false, "error": "..." }`).
   - **Sin ventanas cmd ni clics frágiles:** evita automatización por coordenadas de pantalla salvo último recurso.
3. **Instalar y probar (smoke test):**
   - Instala como comando reproducible (`pip install -e .` o wrapper en `~/.local/bin`) y verifica `cli-anything-<app> --help` + al menos 1 comando real con `--json`.
4. **Registrar Skill reusable (`0` tokens de schema en reposo):**
   - Llama `cockpit_save_skill(name: "<app>-cli", description: "...", instructions: "...")` documentando los subcomandos exactos `--json` y ejemplos de uso.
   - A partir de ahí, Cockpit detectará automáticamente `cli-anything-<app>` cuando el usuario mencione `<app>` en cualquier motor (Claude, Codex, Antigravity, OpenCode).
"#;

const MCP_BUILDER_BODY: &str = r#"# MCP Builder (Crear y registrar un servidor MCP limpio en Cockpit)

Usa este flujo cuando necesites exponer una API, base de datos o servicio interactivo con estado como servidor **Model Context Protocol (MCP)** utilizable desde Claude, Codex, Antigravity y OpenCode.

## Pasos
1. **Elegir stack y estructura:**
   - **Python (`FastMCP` / `mcp`)** para integraciones rápidas de datos, scripts o APIs REST.
   - **TypeScript (`@modelcontextprotocol/sdk`)** si el proyecto ya es Node/TS o requiere SDK JS oficial.
2. **Diseño de herramientas orientado a agentes (bajo consumo de tokens):**
   - Agrupa operaciones relacionadas por recurso/acción (`action: "list"|"get"|"create"`) en lugar de crear 30 tools microscópicas que inflan el prompt.
   - Descripciones cortas y exactas (`<=160` chars), tipos estrictos, valores por defecto sensatos y errores accionables.
   - Marca herramientas de solo lectura con `readOnlyHint: true` cuando el SDK lo soporte.
3. **Higiene crítica de transporte `stdio`:**
   - **NUNCA** escribas logs ni `print()`/`console.log()` a `stdout` (corrompe JSON-RPC); envía todo diagnóstico a `stderr`.
   - En Windows evita ventanas cmd visibles al lanzar subprocesos.
   - Valida secretos/tokens por variables de entorno (`env`), nunca hardcodeados.
4. **Verificación obligatoria antes de registrar:**
   - Ejecuta un test de humo JSON-RPC real (`initialize` -> `tools/list` -> 1 llamada real a una tool) confirmando respuesta limpia y salida sin basura en `stdout`.
5. **Auto-registro en Cockpit:**
   - Registra el servidor con `cockpit_add_connection(name, kind: "stdio", command_or_url, args, env, description)`.
   - Si Antigravity está en uso, ejecuta `cockpit_sync_antigravity` para dejarlo sincronizado.
   - Informa al usuario el nombre del puente creado y que estará activo desde el siguiente turno (y activable/desactivable con solo pedirlo).
"#;

pub(super) fn builtin_skills() -> Vec<SkillInfo> {
    vec![
        SkillInfo {
            name: "cli-anything".into(),
            description: "Convertir apps de escritorio en CLIs JSON + SKILL.md (HKUDS/CLI-Anything, 0 tokens en reposo).".into(),
            path: PathBuf::new(),
            source: "Cockpit",
        },
        SkillInfo {
            name: "mcp-builder".into(),
            description: "Crear, probar y registrar un servidor MCP (Python FastMCP o TS SDK) en Cockpit.".into(),
            path: PathBuf::new(),
            source: "Cockpit",
        },
    ]
}

pub(super) fn builtin_skill_body(name: &str) -> Option<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "cli-anything" => Some(CLI_ANYTHING_BODY),
        "mcp-builder" => Some(MCP_BUILDER_BODY),
        _ => None,
    }
}
