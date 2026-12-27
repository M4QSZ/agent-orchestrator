# Cockpit (`agent-orchestrator`) — Guía rápida para IAs y Auto-edición

## 1. Qué es Cockpit y cómo funciona (en simple)
Aplicación de escritorio multiplataforma (Windows, macOS y Linux) en Rust + GPUI CE 0.3.0 que unifica en un solo chat a **Claude Code**, **Codex CLI**, **Antigravity (`agy`)**, **OpenCode (`v2.3.0`)** y proveedores locales/API universales.

- **Ruta del código fuente:** raíz de este repositorio (`agent-orchestrator`)
- **Binario release:** `target/release/orchestrator-ui` (`.exe` en Windows)
- **Datos persistidos:** directorio de datos local del usuario (`%LOCALAPPDATA%\agent-orchestrator\` en Windows, `$XDG_STATE_HOME/agent-orchestrator/` o `~/.local/state/agent-orchestrator/` en Linux, `~/Library/Application Support/agent-orchestrator/` en macOS; la rama beta usa el sufijo `-beta`)

### Mapa exacto de carpetas y módulos
- `crates/core/src/agent/`: Parser unificado NDJSON (`Claude`, `Codex`, `Antigravity`, `OpenCode`) -> `ThinkingDelta`, `FileTouched`, `MarkdownDelta`, `ToolActivity`, `Usage`.
- `crates/runtime/src/agent_runner/`: Lanza CLIs sin ventanas cmd visibles en Windows (`0x0800_0000`), resuelve `.cmd -> .exe/.js`, soporte Unix/macOS (`~/.local/bin`, `/opt/homebrew/bin`) y detección de límites fatales.
- `crates/runtime/src/accounts/`: Inspecciona cuentas y cuotas locales vía CLIs oficiales y JSONL locales (Claude `~/.claude`, Codex `.codex` `5h/7d`, OpenCode `stats --json` 7d, `agy models` + `usage_stats.json`).
- `crates/runtime/src/models/`: Auto-descubrimiento live de modelos (`agy models`, `~/.codex/models_cache.json`, `opencode models`, alias Claude) + modelos custom (`custom-models.json`, `discovered-models.json`).
- `crates/runtime/src/router/`: Modo Automático (`recommend_model`), ranking de subagentes (`recommend_subagent_matrix`, `pick_auto_subagent` con `classify_prompt_calibrated`) y Comparativa Real (`run_live_benchmark_suite` -> `benchmarks.json`).
- `crates/runtime/src/workspace_state/`: Persistencia atómica tras cierre o apagón (`composer_draft.txt`, `workspace_state.json` con multi-proyectos y cola `En fila`, auto-reanudación 1 min tras fin de límite).
- `crates/runtime/src/bridges/`: Puentes MCP (`cockpit`, `roblox-studio`, `blender`, `unity-mcp`, `lean-lsp-mcp`, `reaper-mcp`, `fl-studio-mcp`, custom), sync `opencode.jsonc`, wrapping `--exec-hidden` en Windows y detección de raíz del repo (`detect_cockpit_repo_root`).
- `crates/runtime/src/evolve_lab/`: Laboratorio de **Matemáticas y Música** (`cockpit_evolve`: bitácora `.cockpit/lab_log.jsonl`, `novelty_radar` OEIS+arXiv+Mathlib Loogle, `math_solve`, `sat_solve`, `audio_to_midi`, `music_render`, `music_analyze`, `music_score`, `visual_feedback`, `faust_dsp` y `playbook`).
- `crates/runtime/src/mcp_server/`: Servidor MCP stdio integrado (`cockpit_app_status`, `cockpit_tool_search`, `cockpit_batch`, `cockpit_decide`, `cockpit_benchmark_models`, `cockpit_self_rebuild`, `cockpit_delegate_agent`, `cockpit_evolve`, `cockpit_list_connections`, `fs_tree`/`fs_search`/`fs_skeleton`/`fs_read_range`/`fs_patch`, `pc_*`; soporta `COCKPIT_MCP_MODE=full|lazy|code` y `LoopGuard`).
- `crates/runtime/src/cli_filter/`, `code_intel/`, `loop_guard/`, `compact_context/`: Filtro determinista de salidas CLI + stacktrace folding, `fs_skeleton`/repomap en Rust puro, detector de bucles/early-abort y compactación KV-cache safe + handoff 5 líneas.
- `crates/runtime/src/remote_server/` y `crates/runtime/src/browser_open.rs`: API remota `/v1/*` (Wi-Fi/LAN + Relay HTTPS 4G + cliente web PWA / Android / iOS), apertura nativa de URLs en navegador y cliente escritorio → escritorio (`remote_client/`, `crates/ui/src/remote_view/`).
- `crates/runtime/src/roblox_explorer/` y `crates/ui/src/roblox_explorer_view/`: **Roblox Studio Explorer en vivo (`$0`)** vía cliente MCP stdio persistente (`StudioMCP --stdio`), panel derecho (`Edit`/`Client`/`Server`), edición directa (`Edit $0`), Watchlist en vivo (`Play` `Client`/`Server`), UI Layout Audit (`$0`) y drag-and-drop al composer.
- `crates/ui/src/catalog.rs`, `crates/ui/src/tray.rs`, `crates/ui/src/tray_unix.rs`: Catálogo + instancia única multiplataforma + bandeja sistema en Windows y F11 pantalla completa.
- `crates/ui/src/app/`: Interfaz GPUI modular (chats, proyectos agrupados, Modo Auto, Comparativa Real, selector de modelos, apartado `Usos`, barra lateral y paneles derechos).

---

## 2. Qué IA usar en cada momento (Guía práctica)
Antes de elegir o delegar, llama a **`cockpit_app_status`** para ver las cuentas conectadas y cuotas reales del usuario:

| Cuándo usarla | Motor / Modelo recomendado | Costo / Notas |
|---|---|---|
| Lectura rápida, resúmenes, búsquedas, tareas simples | **OpenCode Zen Gratis**: `opencode/deepseek-v4.1-flash-free`, `opencode/big-pickle`, `opencode/beam-free` | **GRATIS** ($0) |
| Modelo grande gratis para análisis complejo sin gastar cuota de pago | **OpenRouter Free**: `openrouter/nvidia/nemotron-3-ultra-550b-a55b:free`, `openrouter/openrouter/free` | **GRATIS** ($0) |
| Alternativa gratuita si Copilot está conectado | **GitHub Copilot Free**: `github-copilot/gpt-5-mini`, `gpt-4.1` (`0x`) | **GRATIS 0x** |
| Edición multi-archivo, tests y refactors | **Codex CLI** (`gpt-6.2-sol` / `gpt-6-luna`) o **Claude Code** (`claude-sonnet-5-5`) | Según plan conectado |
| Arquitectura difícil, diseño GPUI complejo, depuración profunda | **Claude Code** (`claude-opus-5-5` / `claude-sonnet-5-5`) o **Codex CLI** (`gpt-6.2-astra`) | Vigilar ventana 5h/7d |
| Análisis multimodal, contexto largo, tareas rápidas Google | **Antigravity (`agy`)**: `gemini-4-neon` / `gemini-3.8-flash` | Cuenta conectada |

**IMPORTANTE — Evitar por defecto:**
- `opencode-go/*`: solo usar si el usuario activó explícitamente una suscripción OpenCode Go.
- `groq/qwen/qwen3.8-27b`: **NO usar** (límite 7,000 ITPM falla con tool prompts).

---

## 3. Cheat-Sheet de Herramientas MCP y Comandos `/slash` (Úsalos Primero)

### Code Mode MCP (2 tools: `search -> execute`, -90%+ tokens en `tools/list`)
- **Activar:** `COCKPIT_MCP_PROFILE=codemode` (alias `2tool`/`cloudflare`) o `cockpit_settings(mcp_profile:"codemode")`.
- **Flujo:** 1) `cockpit_search(query?, category?, limit?, detail?)` → tabla TSV ultra-compacta (`cat\tname\targs\tdesc`; usa `detail:true` solo para 1 schema exacto). 2) `cockpit_execute(ops:[{tool,args,id?}], format:"tsv"|"md", continue_on_error?, summary_only?)` → encadena múltiples ops en **1 round-trip** referenciando salidas previas (`$0.result.id`, `$prev`, `$id.field`; sin `execute` anidado).
- **Ops más frecuentes (sin gastar `search`):** `fs_fast_context` (buscar símbolos), `fs_read_range` (leer líneas/símbolo), `fs_patch` (editar/crear archivo), `fs_search` / `fs_skeleton`, `cockpit_app_status` (cuotas), `cockpit_tasks` (checklist), `cockpit_settings` (ajustes/reglas), `cockpit_self_rebuild` (test/build).

Todas las herramientas corren a **`$0` / `0` GPU** en Windows, macOS y Linux. Llama `cockpit_tool_search(summary_only:true)` (o `cockpit_search()` en `codemode`) para ver el catálogo completo:

| Área | Herramientas MCP clave | Cuándo usarlas |
|---|---|---|
| **Código y Búsqueda** | `fs_fast_context`, `fs_skeleton` (20+ langs incl. Luau/Go/C++), `fs_graph` (`hubs`/`path`/`neighbors` sobre imports reales + `cochange`), `fs_read_range(symbol/compact/focus_query/hashline)`, `fs_patch(symbol/verify:true)`, `cockpit_memory(code_search)`, `cockpit_docs_lookup`, `cockpit_lsp`, `cockpit_cartridge` | Buscar 1–16 símbolos en paralelo (`$0`), navegar dependencias/caminos entre archivos (`$0`), leer/reemplazar símbolos exactos (`-65%` tokens), búsqueda semántica híbrida, consultar API exacta instalada y tipos/refs LSP. |
| **Debug, Tests y Review** | `cockpit_rts`, `cockpit_debug_probes`, `cockpit_diff_radar`, `cockpit_retrace`, `cockpit_compiled_flow`, `cockpit_style_profile` | Correr solo tests del módulo tocado, inyectar/limpiar logs `__COCKPIT_PROBE__`, priorizar hunks riesgosos (`RADAR`), blind review `$0` y flujos deterministas a 0 tokens. |
| **Matemáticas y Música (`cockpit_evolve`)** | `cockpit_evolve` (`playbook`/`novelty_radar`/`lean_verify`/`math_solve`/`sat_solve`/`audio_to_midi`/`music_render`/`midi_humanize`/`music_analyze`/`music_master`/`stem_separate`/`music_score`/`audio_preview`/`visual_feedback`/`faust_dsp`/`map_elites`/`best`/`log`) | OEIS+arXiv+Loogle+LeanSearch, Lean 4 + `#print axioms`, Z3/SymPy/CaDiCaL/OR-Tools/FLINT/CVXPY/PySR, Basic Pitch/pYIN, FluidSynth, Librosa MIR LUFS, Pedalboard/Matchering, Demucs, LilyPond y Faust DSP. |
| **Roblox Studio** | **Roblox Explorer UI (`$0`, `Edit` + Watchlist `Play` + `UI Audit`)** + `roblox-studio` + `cockpit_roblox_audit` (`deps_graph`/`ui_audit`/`perf_check`/`audit`/`toolchain`/`lune`/`rojo`/`level_gen`/`vfx_flipbook`/`sfx_variants`/`pack_sprites`) + `/verify-play` | Panel derecho **Explorer** en vivo (`Edit`/`Client`/`Server`), grafo de dependencias/Remotes huérfanos (`deps_graph`), auditoría UI sin screenshots (`ui_audit`), perf/memoria (`perf_check` + `@rbx/LibMP`), auditor 14-reglas y bucle `/verify-play`. |
| **Blender 3D** | `blender` + `cockpit_blender_audit` (`ensure_mcp`/`pbr_fetch`/`art_style`/`plan_3d`/`colab_3d`/`checkpoint`/`undo`/`spawn_kit`/`mesh_op`/`place_relative`/`scene_measure`/`quad_view`/`topology_xray`/`audit`/`polish`/`cage_atlas`/`layout_fix`/`lods`/`setup_ik`/`retarget_r15`/`contact_sheet`/`articulate`) | Pipeline 3D completo, caché PBR CC0 Poly Haven, cloud image-to-3D (`scripts/blender/cloud_image_to_3d.py`), validación de mallas, LODs, rig R15 + IK y articulaciones. |
| **Canva Studio (Plantillas)** | `cockpit_canva_studio` (`presets`/`extract_style`/`scaffold_pack`/`build_pptx`/`audit`/`contact_sheet`/`resize_pack`/`rebrand`/`svg_pack`/`generate_background`/`sales_kit`/`upload_plan`) + `/canva` + preset `canva-studio` | Packs `.pptx` editables en Canva Free/Pro, clonar estilo desde capturas, Magic Resize `$0`, rebrand 1-clic, stickers `.svg` (`<=5` colores), fondos procedurales, kit de venta (mockup + PDF) y subida vía Chrome Trabajo / Canva MCP. |
| **Video (Media Studio)** | `cockpit_video_keyframes`, `cockpit_video_edit` | Extraer keyframes `ffmpeg` con timestamps + subtítulos `.srt`/`.ass` (`10×–50×` menos tokens) y edición no destructiva `cut_list.json`. |
| **Control PC** | `pc_ui_tree` → `pc_act` → `pc_screenshot(low, diff_prev:true)` | En Windows inspecciona controles Win32 (`0` vision tokens) + clic/teclado; en macOS/Linux ofrece capturas nativas, ventanas y `launch_app`. |
| **Ofimática, Navegador Trabajo y Diseño** | **Chrome Trabajo** (`browser-work-profile` / CDP `127.0.0.1:9223`, sin `--autoConnect` ni popups, apto 4G) + `google-workspace`, `google-cli`, `gmail-autoauth`, `excel`, `word`, `powerpoint`, `pdf-mcp`, `markitdown`, `libreoffice`, `ms365`, `notion`, `canva`, `figma`, `godot-mcp` | Usa el perfil persistente de trabajo (botón `Abrir Chrome` en Puentes MCP) para Gmail/Drive/CVs/portales sin popups en PC; activa los MCPs de Ofimática/Diseño/Godot en 1 clic desde **Puentes MCP**. |
| **Multi-PC, Sync y Guard** | `cockpit_offload`, `cockpit_skills_sync`, `cockpit_security_scan`, `cockpit_self_rebuild` | Derivar trabajos pesados a cualquier equipo emparejado en **EQUIPOS** (Windows/Linux/macOS), sincronizar `/skills`+reglas por Git, detectar prompt-injection y recompilar Cockpit. |

**Comandos `/slash` nativos del chat:** `/trust`, `/terminal`, `/preview`, `/canva`, `/spec <feature>`, `/verify-play [objetivo]`, `/fork [N]`, `/radar`, `/offload <tarea>`, `/sync-skills push|pull`, `/undo`, `/compact`, `/recover [horas]`, `/learn <regla>`, `/diagnostico`.

---

## 4. Verificación instantánea y Auto-edición segura desde Cockpit
1. **Ver estado vivo de Cockpit y cuotas:** llama al tool MCP **`cockpit_app_status`**.
2. **Editar archivos con mínimos tokens:** usa `fs_fast_context` -> `fs_read_range` -> `fs_patch`.
3. **Verificar cambios sin cerrar la app:**
   - Llama **`cockpit_self_rebuild { "apply_and_restart": false }`** (`cargo test` + `cargo check -p orchestrator-ui`).
   - O manual: `cargo test -p orchestrator-core -p orchestrator-runtime --lib` y `cargo check -p orchestrator-ui`.
4. **Compilar `--release` y relanzar Cockpit actualizado:**
   - Llama **`cockpit_self_rebuild { "apply_and_restart": true }`**.

## 5. Reglas técnicas críticas (no romper)
- **Tamaño del código para todos los agentes y subagentes:** apunta a 150 líneas por archivo. Al superar 150 revisa la cohesión. Al superar 300 separa responsabilidades independientes. Para superar 500 explica en un comentario de las primeras 30 líneas por qué la separación perjudicaría al módulo. Usa el prefijo `cockpit-size:` seguido de una razón técnica de al menos 5 palabras y 24 caracteres. No compactes código para cumplir. Aplica el criterio también al editar archivos existentes y al usar herramientas externas a `fs_patch`.
- **Windows:** Cero ventanas cmd visibles (`creation_flags(0x0800_0000)` en todo `Command` externo).
- **Multiplataforma:** Mantener soporte limpio para Windows, macOS y Linux en rutas, fuentes (`crate::theme::MONO_FONT`), audio, anti-sleep y bloqueo de instancia única.
- **OpenCode v2.3.0:** `opencode run` usa `--format json --print-logs --log-level error --title cockpit --auto`.
- **Seguridad:** Nunca sondear puertos internos no documentados de Antigravity. Respetar `.cockpit/arch.json` y `hooks::check_swe_guardrails`.
