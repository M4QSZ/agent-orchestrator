# Arquitectura de Optimización de Tokens y Abstracciones de Harness para Orquestadores Multi-CLI de Escritorio (Cockpit)

**Documento Técnico / Whitepaper de Ingeniería**  
**Proyecto:** Cockpit (`agent-orchestrator` — Rust Edition 2024 + GPUI CE 0.3.0, Windows)  
**Fecha:** Noviembre 2026  
**Restricción fundamental:** Optimización **100% externa a los pesos del modelo** (*black-box LLM harness*), compatible con múltiples CLIs heterogéneos (`Claude Code`, `Codex CLI`, `Antigravity/agy`, `OpenCode v2.3.0`), compilación rápida en Windows MSVC y cero ventanas `cmd` visibles (`creation_flags(0x0800_0000)`).

---

## Resumen Ejecutivo (Abstract)

Los agentes de ingeniería de software basados en LLMs sufren un crecimiento cuadrático $O(N^2)$ en consumo de tokens debido a cinco causas estructurales: (1) impuesto de esquemas de herramientas MCP (*schema tax*), (2) lecturas masivas de archivos completos (67%–76% del presupuesto), (3) acumulación sin poda de observaciones de terminal/herramientas (~84% de la ventana), (4) invalidación accidental del *KV Prompt Cache* del proveedor, y (5) colisiones o bucles de reintento entre sesiones paralelas.

Este documento sintetiza evidencia empírica de **11 ecosistemas industriales** (Google, Anthropic, OpenAI, Microsoft, Cursor, xAI, Cloudflare, DeepSeek, Moonshot/Kimi, Zhipu/GLM, Alibaba/Qwen), **20+ artículos científicos** (Princeton, UC Berkeley, Stanford, CMU, UIUC, JetBrains/TUM, UT Austin, ZJUNLP, Tsinghua, Rutgers, Clemson) y **9 proyectos open-source clave** (con matriz explícita de autores y licencias), traduciéndolos a **8 abstracciones implementables en Rust puro** para Cockpit junto con la auditoría de fugas ya detectadas en su código fuente actual.

---

## 1. Taxonomía del Desperdicio de Tokens y Fugas Auditadas en Cockpit

### 1.1 Evidencia cuantitativa de la literatura
* **Lectura de archivos:** Los agentes de código gastan **67%–76%** de sus tokens leyendo código fuente (*LaMR*, `arXiv:2605.15315`).
* **Observaciones del entorno:** Las salidas de shell, tests y lecturas representan **~84%** del contexto acumulado (*The Complexity Trap*, `arXiv:2508.21433`).
* **Impuesto MCP:** Exponer decenas o miles de definiciones JSON de herramientas consume de **15K a 1.17M tokens** antes del primer turno (Anthropic; Cloudflare Code Mode).
* **Penalización por sobre-compresión:** Comprimir ciegamente a `0.33×` puede aumentar la latencia **+20% a +80%** por bucles de re-lectura (*Beyond Token Savings*, `arXiv:2609.32961`).
* **Fallo de coordinación multi-agente:** Pares de agentes SOTA sufren una **caída promedio del 30%** en tasa de éxito al colaborar sin contratos deterministas (*CooperBench*, `arXiv:2601.13295`).

### 1.2 Fugas reales auditadas en el código actual de Cockpit
| Severidad | Ubicación exacta | Fuga observada | Impacto directo |
| :--- | :--- | :--- | :--- |
| **Crítica** | `crates/ui/src/app.rs:365-374, 1518-1523` | `AgentEvent::Usage` acumula tokens de todas las tool calls internas con `u.turns += 1` (una sola vez al final). `context_rebase` divide por `1`, cruza `260K` (`NearWindow`) y borra `resume_id` (`app.rs:340`). | Destrucción falsa del **KV-cache** y cold-starts repetidos. |
| **Crítica** | `crates/ui/src/app.rs:3072-3086`, `agent_runner.rs:1119-1134, 1223-1258`, `bridges.rs:342-380` | `COCKPIT_REMOTE_RUN` no fuerza `lean_mcp = true` (`app.rs:3076`). OpenCode v2.3.0 ignora `OPENCODE_CONFIG_CONTENT` y `agy` lee el config MCP global. | Carga innecesaria de todos los bridges MCP en remoto y subagentes. |
| **Alta** | `crates/ui/src/app.rs:2986-2996`, `agent_runner.rs:1069-1076` | `coordination::context` y `router::coordinator_context()` se re-inyectan incluso en `--resume`. `clamp_prompt(..., 20_000)` trunca directivas finales (`caveman_mode`, `token_saving_bridge_hint`) si `@ruta`/skills llenan 20K. | Re-envío redundante y pérdida de instrucciones de ahorro. |
| **Media** | `crates/runtime/src/agent_runner.rs:567-572, 618-622` | Si un subagente no emite `MarkdownDelta`, `run_delegated_subagent` devuelve hasta 80 líneas de JSON crudo (`raw.join("\n")`) al padre. | Inyección de ruido JSON en el hilo coordinador. |
| **Media** | `crates/runtime/src/compact_context.rs:77-138`, `app.rs:354` | Solo se conserva `modified_files.last()` en `HistoryTurn`; no hay *Observation Masking* selectivo. | Pérdida de trazabilidad de ediciones multi-archivo al compactar. |

---

## 2. Estado del Arte Industrial (Laboratorios Occidente y Oriente)

### 2.1 Ecosistema Occidental
1. **Cloudflare — MCP Code Mode (`search` + `execute`):**
   * Reemplaza ~2,500 endpoints (~1.17M tokens) por **2 primitivas** (`search()` bajo demanda + `execute()` en sandbox), reduciendo el footprint a **~1,000 tokens (~99.9% menos)** y ejecutando bucles/filtros en **1 solo turno**.
2. **Anthropic — Claude Code & Advanced Tool Use:**
   * **Tool Search (`defer_loading: true`):** Reduce hasta **85%** el costo base de esquemas y sube la precisión de selección de ~49% a ~74–88%.
   * **Programmatic Tool Calling (PTC):** Filtra resultados intermedios en código antes de volver al LLM (**~37%** menos tokens facturados en flujos multi-tool).
   * **Tool Clearing (`clear_tool_uses_20250919`):** Purga `tool_result` antiguos sin re-resumir ni invalidar el prefijo estático de Prompt Caching (hasta **90%** de descuento).
3. **OpenAI — `openai/codex` (`codex-rs`, Apache-2.0):**
   * **`codex-apply-patch`:** Gramática de parches multi-archivo validada en Rust antes de escribir a disco (evita reescrituras completas).
   * **Prefix Stability + `configuration_update`:** Orden canónico estricto (`system -> sandbox -> tools -> env -> history -> tail`) para sostener hasta **95%** de descuento en Prompt Caching.
4. **Google — `google-gemini/gemini-cli` & ADK (Apache-2.0):**
   * `ContextCacheConfig` (hasta **90%** descuento), `tools.truncateToolOutputThreshold` (head/tail automático en stdout), `/compress` y **`loopDetection`** determinista sobre llamadas repetitivas fallidas.
5. **Microsoft — `LLMLingua`, `AutoGen` / `Magentic-One`, `GraphRAG` (MIT):**
   * **Magentic-One Dual-Loop:** Separa `TaskLedger` (plan/hechos estables) y `ProgressLedger` (paso actual y estancamiento) para delegar sin arrastrar transcripts completos.
   * **LLMLingua-2:** Clasificación binaria por token con encoder bidireccional (3×–8× compresión, portable a Rust vía ONNX `ort` si se requiriera para RAG largo).
6. **Cursor (Anysphere, Propietario):**
   * **Merkle Tree Indexing:** Hashes recursivos por archivo/directorio para re-indexar en microsegundos solo ramas modificadas.
   * **Shadow Workspace** (verificación aislada antes de tocar el árbol activo) y **Fast Apply / Speculative Edits** (~1,000 tok/s).
7. **xAI / Grok (`xai-org/grok-build`, Apache-2.0):**
   * **Cache Affinity Routing:** Headers estables `x-grok-conv-id` / `prompt_cache_key` para fijar afinidad de KV-cache (~75% descuento en entrada cacheada) y soporte **ACP (Agent Client Protocol)**.

### 2.2 Ecosistema Oriental
1. **DeepSeek — Context Caching on Disk & V3.2/V4:**
   * Regla **"Stable Prefix, Dynamic Tail"** desde el token 0 (**90%–99%** descuento); telemetría `prompt_cache_hit_tokens` / `prompt_cache_miss_tokens`.
   * **Higiene de `reasoning_content`:** Conservar `reasoning_content` íntegro durante bucles activos de tools (evita `HTTP 400` y preserva cache) y podar en su lugar outputs de terminal.
2. **Moonshot AI / Kimi — Mooncake (`arXiv:2407.00079`, Apache-2.0) & Kimi Code (`MIT`):**
   * **Mooncake:** KV-cache desagregado con *Early Rejection* predictivo (+59% a +498% throughput en trazas reales). Inspiración directa para penalizar cambios de modelo que rompan caché caliente en `router.rs`.
   * **Kimi Code:** Plegado visual/lógico de bloques largos y *clamping* dinámico de `max_tokens` según ventana restante.
3. **Zhipu AI / GLM — `AutoGLM` (`Apache-2.0`) & GLM-5 (`MIT`):**
   * **Desacoplamiento Planificador ↔ Ejecutor** y **`Preserved Thinking` (`clear_thinking: false`)** para mantener prefijos idénticos byte a byte entre turnos largos.
4. **Alibaba Qwen — `QwenLM/qwen-code` (`Apache-2.0`), `ReSum` & `MemAgent`:**
   * **Dual-Model Compaction (`model.compactionModel`):** Usar un modelo barato/`$0` exclusivamente para resumir/compactar historial, sin gastar cuota del modelo principal.
   * **Truncamiento en origen** preservando pares `tool_call + tool_result` intactos y diagnóstico `/context detail` + `% cache hit`.
   * **`ReSum` (`arXiv:2509.13313`)** y **`MemAgent` (`arXiv:2507.02259`, ICLR 2026 Oral):** Buffer de memoria fija sobrescribible que extrapola hasta 3.5M tokens sin degradación.

---

## 3. Fundamento Científico (Papers 2024–2026)

| Área | Paper / Institución | Referencia | Hallazgo cuantitativo clave |
| :--- | :--- | :--- | :--- |
| **ACI** | *SWE-agent* (Princeton) | `arXiv:2405.15793` (NeurIPS 2024) | 12.5% SWE-bench, 87.7% HumanEvalFix; interfaces acotadas con números de línea y lint pre-commit superan shells POSIX crudos. |
| **Pipeline** | *Agentless* (UIUC) | `arXiv:2407.01489` (2024) | 32.0% SWE-bench Lite a **$0.70/instancia** con pipeline determinista Localize→Repair→Verify sin loop abierto. |
| **Acciones** | *CodeAct* (UIUC / Apple) | `arXiv:2402.01030` (ICML 2024) | Acciones ejecutables en código logran hasta **+20%** éxito frente a llamadas JSON paso a paso. |
| **Multi-Agente** | *CooperBench* (Stanford / SAP) | `arXiv:2601.13295` (2026) | **-30%** éxito en equipos de agentes; 42% fallos de expectativa y 32% de compromiso -> exige contratos/leases deterministas. |
| **Memoria OS** | *MemGPT* & *Sleep-time Compute* (UC Berkeley / Letta) | `arXiv:2310.08560`, `arXiv:2504.13171` (2025) | DMR 32.1%→92.5%; *Sleep-time compute* reduce cómputo en inferencia **~5×** y amortiza costo **2.5×**. |
| **Memoria Grafo** | *A-MEM* (Rutgers / Ant) | `arXiv:2502.12110` (NeurIPS 2025) | Notas tipo Zettelkasten con links evolutivos: **85%–93%** menos tokens (~1,200 tok/op) y +80% relativo en razonamiento temporal. |
| **Folding** | *Context-Folding* (ByteDance / CMU / Stanford) | `arXiv:2510.11967` (ICML 2026) | `branch`/`return` mantiene igual o mejor SWE-bench con ventana activa **10× menor** (32K vs >327K). |
| **Masking** | *The Complexity Trap* (JetBrains / TUM) | `arXiv:2508.21433` (2025) | *Observation Masking* determinista ahorra **52%** de costo y supera en **+2.6%** a resumir con LLM. |
| **KV-Cache** | *TokenPilot* (ZJUNLP) | `arXiv:2606.17016` (EMNLP 2026) | Compactación estable en prefijo + evicción por ciclo de vida ahorra **56%–87%** de costo facturado. |
| **Poda Código** | *LaMR* (Clemson / ASU / UA) | `arXiv:2605.15315` (2026) | Separa evidencia semántica de soporte AST: **-31%** tokens multi-turno y +3.5 EM. |
| **Guardrail** | *Beyond Token Savings* (UT Austin) | `arXiv:2609.32961` (2026) | Comprimir mal sube latencia **+20%–80%**; *Tool-Result Clearing* logra 0.57× tokens, 0.79× latencia, 0.71× costo. |
| **Output** | *Chain of Draft (CoD)* (Zoom) & *TALE* (NJU/Rutgers/UMass) | `arXiv:2502.18600`, `arXiv:2412.18547` | CoD usa hasta **7.6%–20%** tokens de CoT; TALE-EP reduce output **67%–69%** con <3% caída. |
| **Routing** | *FrugalGPT* (Stanford) & *RouteLLM* (Berkeley/LMSYS) | `arXiv:2305.05176`, `arXiv:2406.18665` | Cascadas/routing ahorran **72%–98%** en costo reteniendo ~95% calidad. |
| **Grafos** | *RepoGraph* (UIUC/Tencent) & *CodexGraph* (NUS/Alibaba) | `arXiv:2410.14684` (ICLR 2025), `arXiv:2408.03910` (NAACL 2025) | Subgrafos *k*-hop (`Def/Ref/Call`) suben tasa de éxito **+32.8%** relativo sin leer archivos completos. |
| **CPG+MCP** | *Code Property Graphs + MCP* (`codebadger`) | `arXiv:2603.24837` (ICSE W. 2026) | Exponer *program slicing* tras primitivas MCP evita queries complejas y volcados de archivos. |

---

## 4. Ecosistema Open-Source, Crates Rust y Cumplimiento de Licencias

| Proyecto / Crate | Autor / Org | Licencia exacta | Regla de uso / atribución en Cockpit |
| :--- | :--- | :--- | :--- |
| **`BurntSushi/ripgrep` (`ignore`)** | Andrew Gallant | **Unlicense OR MIT** | Integrable directo en `crates/runtime` para `fs_tree`/`fs_search` paralelo respetando `.gitignore` sin subprocesos `cmd`. |
| **`mitsuhiko/similar`** | Armin Ronacher | **Apache-2.0** | Integrable directo (conservar aviso Apache-2.0); diffs Myers/Patience/Histogram en Rust puro para `fs_patch` y GPUI. |
| **`openai/codex` (`codex-apply-patch`)** | OpenAI | **Apache-2.0** | Integrable/adaptable con atribución Apache-2.0; parches multi-archivo anclados por contexto. |
| **`Aider-AI/aider`** | Paul Gauthier | **Apache-2.0** | Portar patrones `RepoMap` (PageRank acotado a ~1k tokens) y `udiff` con atribución Apache-2.0. |
| **`cline/cline`** | Cline Bot Inc. | **Apache-2.0** | Portar patrón *Shadow Git Checkpoints* (`%LOCALAPPDATA%`) y guardas `.gitignore` en runtime (atribución Apache-2.0). |
| **`All-Hands-AI/OpenHands`** | All Hands AI | **MIT** (core/SDK) | Portar `EventStream` + `ObservationMasking` + skills por trigger (atribución MIT). |
| **`rtk-ai/rtk`** | RTK AI Labs | **Dual:** `rtk-oss` **Apache-2.0** / `engine/` **BUSL-1.1** | Usar **solo lógica clean-room o `rtk-oss` (Apache-2.0)**; NO copiar código de `engine/`/`proxy/` (BUSL-1.1). |
| **`zed-industries/zed`** | Zed Industries, Inc. | `gpui`: **Apache-2.0** / core editor: **GPL-3.0-or-later** | **NO copiar código del editor GPL-3.0**; adoptar solo el patrón arquitectónico *clean-room* (`BufferSnapshot` inmutable + `BufferDiff` incremental) para no bloquear GPUI. |
| **`QwenLM/qwen-code` & `google-gemini/gemini-cli`** | Alibaba / Google | **Apache-2.0** | Portar patrones `compactionModel`, `/context detail`, `loopDetection` y `truncateToolOutputThreshold` (atribución Apache-2.0). |

---

## 5. Arquitectura Propuesta para Cockpit (8 Abstracciones en Rust Puro)

```mermaid
flowchart LR
    U["Usuario / Sesión GPUI"] --> PL["1. PrefixCacheLayout (Prefijo Inmutable)"]
    PL --> OM["2. ObservationMasker + ContextFrameStack"]
    OM --> TR["8. TieredRouter (docs/MODEL_TIERS.md)"]
    TR --> CLI["CLIs (Claude / Codex / AGY / OpenCode)"]
    CLI <--> MCP["3. LazyMcpCatalog + BatchActionPipeline"]
    MCP --> CI["5. MerkleRepoIndex + PureRustSkeletonizer + ReadDedup"]
    MCP --> CF["4. CommandAwareCliFilter (RTK clean-room)"]
    MCP --> WL["6. WorkspaceLeaseTable + ShadowGitCheckpoint"]
    CLI --> LG["7. LoopCircuitBreaker + StreamDegenerationGuard"]
    LG --> U
```

### Detalle técnico de las 8 abstracciones (0 dependencias C/C++ pesadas)

1. **`PrefixCacheLayout` + `CacheHitTelemetry` (`crates/runtime/src/compact_context.rs`, `crates/core/src/agent.rs`, `crates/ui/src/app.rs`):**
   * Separar `[ImmutableStaticPrefix | AppendOnlyTurns | VolatileTail]`. Jamás inyectar timestamps, cuotas o `coordination::context` al inicio ni en `--resume`.
   * Corregir `Usage` multi-step (`last_step_context`) para eliminar los falsos `NearWindow` que hoy destruyen `resume_id`.
   * Parsear `prompt_cache_hit_tokens` / `cache_read_input_tokens` y exponer `% cache hit` + desglose `/context detail` en la UI.

2. **`ObservationMasker` + `ContextFrameStack` (`compact_context.rs`, `agent_runner.rs`):**
   * Enmascarar determinísticamente `ToolResult` con antigüedad $\ge 3$ turnos (ahorro ~52% sin llamadas LLM), preservando intactos el último error, `git diff` y archivos en edición activa (*Beyond Token Savings* guardrail).
   * Patrón *Branch-and-Fold* en `cockpit_delegate_agent`: los subagentes corren exploración ruidosa en ventana efímera y devuelven solo un artefacto plegado (`GOAL | FILES | DIFF_STAT | VERIFICATION`, $\le 500$ tokens), eliminando la fuga actual de 80 líneas de JSON crudo (`agent_runner.rs:567-572, 618-622`).

3. **`LazyMcpCatalog` + `BatchActionPipeline` (`crates/runtime/src/mcp_server.rs`, `bridges.rs`):**
   * Implementar `COCKPIT_MCP_MODE=full|lazy|code` (default `lazy` en `depth > 0` y `COCKPIT_REMOTE_RUN`; forzar `lean_mcp: self.lean_mcp || from_remote` en `app.rs:3076`).
   * Exponer `cockpit_tool_search` (BM25/substring en Rust puro) + `cockpit_batch` (pipeline JSON tipado `Vec<BatchStep>` con `serde`, cero dependencias externas) para ejecutar múltiples `fs_*` / `cockpit_*` en **1 solo turno**.
   * Salidas tabulares compactas (TSV/key=value, *Notation Matters*) en vez de `serde_json::to_string_pretty`.
   * Respetar MCPs personales del usuario: `--strict-mcp-config` en Claude **solo** cuando `lean_mcp || depth > 0 || COCKPIT_REMOTE_RUN`.

4. **`CommandAwareCliFilter` (`crates/runtime/src/cli_filter.rs` — nuevo módulo Rust puro):**
   * Reutilizar `crates/core/src/ansi.rs` + reglas *clean-room* tipo `rtk-oss`:
     * `cargo test`/`check`: ocultar `Compiling`, `Downloading`, `test ... ok`; conservar resumen, `error[E...]`, `panicked at`, `failures:` y colapsar warnings duplicados `(xN)`.
     * **Stacktrace Folding:** colapsar frames de `std::`, `core::`, `tokio::`, `node_modules/` dejando solo frames del proyecto.
     * `git status` / `git diff`: cabeceras compactas y recorte head/tail con contador de bytes omitidos.

5. **`MerkleRepoIndex` + `PureRustSkeletonizer` + `ReadDedupCache` (`crates/runtime/src/code_intel.rs` — nuevo módulo):**
   * Traversal con crate **`ignore`** (`Unlicense OR MIT`) + hashes Merkle (`sha2` ya está en `crates/runtime/Cargo.toml`) para detectar solo archivos cambiados.
   * **`fs_skeleton` en Rust puro:** scanner léxico de firmas (`pub fn`, `fn`, `struct`, `enum`, `trait`, `impl`, `class`, `def`, `export`) + balanceo de llaves/indentación devolviendo `[L12-L45]` sin cuerpos (~150 tokens vs ~5,000), compilando en 0ms extra en Windows MSVC.
   * **Dedup de `fs_read_range`:** caché por `(COCKPIT_THREAD_ID, canonical_path, start..end, mtime)` que devuelve nota de ~15 tokens si el archivo no cambió y no se pasó `force: true`.

6. **`WorkspaceLeaseTable` + `ShadowGitCheckpoint` (`coordination.rs`, `checkpoints.rs`, `worktree.rs`):**
   * Bloqueos deterministas por archivo/módulo entre sesiones paralelas (*CooperBench*) + difusión de `git diff --stat` en el tail dinámico.
   * Checkpoints con *Shadow Git* en `%LOCALAPPDATA%\agent-orchestrator\checkpoints\` (patrón Cline, siempre con `creation_flags(0x0800_0000)`) y opción `isolated_worktree: bool` en subagentes de escritura.

7. **`LoopCircuitBreaker` + `StreamDegenerationGuard` (`crates/runtime/src/loop_guard.rs`, `agent_runner.rs`):**
   * Ventana deslizante sobre `(tool_name, args_hash, stderr_hash)`: 3 repeticiones idénticas -> estado `DEGRADED` (aviso corto) -> `TRIPPED` (abortar antes de quemar cuota).
   * Aborto temprano de stream si `MarkdownDelta`/`ThinkingDelta` repite un bloque $\ge 120$ chars 3 veces consecutivas.

8. **`DualModelCompactor` + `TieredRouter` (`crates/runtime/src/router.rs`):**
   * Cumplimiento estricto de `docs/MODEL_TIERS.md`: modelos `ModelRole::InfoOnly` / `$0` (`opencode/deepseek-v4.1-flash-free`, `gemini-3.8-flash`) **únicamente** para compactación en segundo plano (`compactionModel`), resúmenes *sleep-time* y búsquedas sin código.
   * Código, edición y tests exclusivamente en cuentas activas verificadas (AGY Gemini 4 Neon/Hydrogen, Codex Plus GPT-6.2 Sol/Astra, Claude Pro Opus/Sonnet 5.5).
   * Hints **CoD / TALE-EP** en prefijo estático para tareas simples de consulta/lectura.

---

## 6. Ideas Descartadas Explícitamente (Anti-Patrones en Cockpit / Windows)

1. **`tree-sitter` con múltiples grammars C/C++:** descartado por bloat de compilación MSVC y mantenimiento de bindings; un scanner léxico en Rust puro + `ignore` logra >90% del ROI con 0ms extra de compilación.
2. **Lenguaje embebido (`rhai` / V8 / QuickJS) en `mcp_server.rs`:** descartado frente a `cockpit_batch` tipado en `serde_json` (más seguro, determinista, cero dependencias nuevas).
3. **Enrutar generación/edición de código a modelos gratis (`openrouter/*`, `groq/*`, `opencode-go/*`):** descartado por `docs/MODEL_TIERS.md` (ej. `nemotron-3-ultra-550b`: 0.5% en Terminal-Bench 4.0; `groq/qwen`: límite 7K ITPM; `opencode-go/*`: inactivo).
4. **Código copiado de `zed` core (GPL-3.0) o `rtk/engine` (BUSL-1.1):** descartado por incompatibilidad de licencia con `MIT OR Apache-2.0` del workspace; solo inspiración arquitectónica *clean-room*.
5. **Aplicar `--strict-mcp-config` a turnos normales del usuario:** descartado porque rompería MCPs personales en `~/.claude.json` o `.mcp.json`.
6. **Auto-formatear (`rustfmt`) o enmascarar archivos en edición activa:** descartado porque invalida números de línea y dispara loops de re-lectura (*Beyond Token Savings*).

---

## 7. Hoja de Ruta Priorizada y Protocolo de Verificación

### Orden de ejecución recomendado
1. **Ola 1 (Fugas críticas existentes):** Fix `Usage` multi-step (`app.rs`/`agent.rs`), `lean_mcp` en `COCKPIT_REMOTE_RUN` y aislamiento OpenCode, eliminar re-inyección en `--resume` y truncamiento invertido de `clamp_prompt`, cortar fuga de 80 líneas JSON en `run_delegated_subagent`.
2. **Ola 2 (Ahorro directo en MCP/CLI en Rust puro):** `cli_filter.rs` (RTK clean-room + stacktrace folding), `COCKPIT_MCP_MODE=lazy|code` (`cockpit_tool_search` + `cockpit_batch`), formato compacto TSV/TOON y dedup de `fs_read_range`.
3. **Ola 3 (Inteligencia de código y memoria):** `code_intel.rs` (`ignore` + Merkle + `fs_skeleton`), `ObservationMasker` + `PrefixCacheLayout` en `compact_context.rs`, `loop_guard.rs`.
4. **Ola 4 (Escala multi-agente y telemetría):** `WorkspaceLeaseTable` + `worktree.rs`, `compactionModel` (`InfoOnly`), `/context detail` + `% cache hit` en UI GPUI.

### Verificación obligatoria por ola
* **Tests unitarios deterministas:** `context_rebase` multi-step, `clamp_prompt` preservando directivas, `cli_filter` ($\ge 60\%$ reducción conservando errores), `fs_skeleton` ($\ge 70\%$ reducción con rangos `[L..L]`), `cockpit_batch`, `ReadDedupCache`, `ObservationMasker` preservando prefijo estático byte a byte.
* **Comandos de validación:**
  * `cargo test -p orchestrator-core -p orchestrator-runtime`
  * `cargo check -p orchestrator-ui`
  * `cockpit_self_rebuild { "apply_and_restart": false }`

---

## 8. Referencias Bibliográficas y Repositorios

### Artículos Científicos (arXiv / Conferencias)
* Yang et al. (Princeton), *SWE-agent: Agent-Computer Interfaces Enable Automated Software Engineering*, `arXiv:2405.15793`, NeurIPS 2024.
* Xia et al. (UIUC), *Agentless: Demystifying LLM-based Software Engineering Agents*, `arXiv:2407.01489`, 2024.
* Wang et al. (UIUC / Apple), *Executable Code Actions Elicit Better LLM Agents (CodeAct)*, `arXiv:2402.01030`, ICML 2024.
* Khatua et al. (Stanford / SAP), *CooperBench: Why Coding Agents Cannot be Your Teammates Yet*, `arXiv:2601.13295`, 2026.
* Packer et al. (UC Berkeley), *MemGPT: Towards LLMs as Operating Systems*, `arXiv:2310.08560`, 2023/2024.
* Lin et al. (Letta / UC Berkeley), *Sleep-time Compute: Beyond Inference Scaling at Test-time*, `arXiv:2504.13171`, 2025.
* Xu et al. (Rutgers / Ant), *A-MEM: Agentic Memory for LLM Agents*, `arXiv:2502.12110`, NeurIPS 2025.
* Sun et al. (ByteDance / CMU / Stanford), *Scaling Long-Horizon LLM Agent via Context-Folding*, `arXiv:2510.11967`, ICML 2026.
* Lindenbauer et al. (JetBrains / TUM), *The Complexity Trap: Simple Observation Masking Is as Efficient as LLM Summarization*, `arXiv:2508.21433`, 2025.
* Xu et al. (ZJUNLP), *TokenPilot: Cache-Efficient Context Management for LLM Agents*, `arXiv:2606.17016`, EMNLP 2026.
* Wang et al. (Clemson / ASU / UA), *Context Pruning for Coding Agents via Multi-Rubric Latent Reasoning (LaMR)*, `arXiv:2605.15315`, 2026.
* Satish et al. (UT Austin), *Beyond Token Savings: A Systematic Study of Context Compression in LLM Agents*, `arXiv:2609.32961`, 2026.
* Xu et al. (Zoom AI), *Chain of Draft: Thinking Faster by Writing Less*, `arXiv:2502.18600`, 2025.
* Han et al. (NJU / Rutgers / UMass), *Token-Budget-Aware LLM Reasoning (TALE)*, `arXiv:2412.18547`, ACL Findings 2025.
* Chen, Zaharia, Zou (Stanford), *FrugalGPT*, `arXiv:2305.05176`, 2023.
* Ong et al. (UC Berkeley / LMSYS), *RouteLLM*, `arXiv:2406.18665`, 2024.
* Qin et al. (Moonshot AI / Tsinghua), *Mooncake: A KVCache-centric Disaggregated Architecture*, `arXiv:2407.00079`, 2024.
* Tongyi Lab (Alibaba / Penn State), *ReSum: Unlocking Long-Horizon Search Intelligence via Context Summarization*, `arXiv:2509.13313`, 2025.
* Tsinghua AIR / ByteDance Seed, *MemAgent: Reshaping Long-Context LLM with Multi-Conv RL-based Memory Agent*, `arXiv:2507.02259`, ICLR 2026 Oral.
* Ouyang et al. (UIUC / Tencent), *RepoGraph*, `arXiv:2410.14684`, ICLR 2025.
* Liu et al. (NUS / Alibaba), *CodexGraph*, `arXiv:2408.03910`, NAACL 2025.
* Lekssays, *Bridging Code Property Graphs and Language Models for Program Analysis*, `arXiv:2603.24837`, ICSE Workshop 2026.
* Wang et al. (Beihang / Tsinghua / Huawei), *EfficientEdit*, `arXiv:2506.02780`, 2025.

### Repositorios Open-Source y Fuentes Industriales
* `google-gemini/gemini-cli`, `google/adk-python` — Google (Apache-2.0)
* `openai/codex` (`codex-rs`, `codex-apply-patch`) — OpenAI (Apache-2.0)
* `microsoft/LLMLingua`, `microsoft/autogen`, `microsoft/graphrag` — Microsoft (MIT)
* `xai-org/grok-build` — xAI (Apache-2.0)
* `kvcache-ai/Mooncake` — Moonshot AI / Tsinghua (Apache-2.0)
* `MoonshotAI/kimi-code` — Moonshot AI (MIT)
* `zai-org/Open-AutoGLM` — Zhipu AI / THUDM (Apache-2.0)
* `QwenLM/qwen-code`, `QwenLM/Qwen-Agent` — Alibaba QwenLM (Apache-2.0)
* `Aider-AI/aider` — Paul Gauthier (Apache-2.0)
* `cline/cline` — Cline Bot Inc. (Apache-2.0)
* `All-Hands-AI/OpenHands` — All Hands AI (MIT)
* `BurntSushi/ripgrep` (`ignore` crate) — Andrew Gallant (Unlicense OR MIT)
* `mitsuhiko/similar` — Armin Ronacher (Apache-2.0)
* `rtk-ai/rtk` (`rtk-oss`) — RTK AI Labs (Apache-2.0 en `rtk-oss`; `engine/` BUSL-1.1 excluido)
* `zed-industries/zed` — Zed Industries (`gpui` Apache-2.0; core editor GPL-3.0 solo referencia arquitectónica *clean-room*)
* Cloudflare Engineering (*Code Mode MCP*), Anthropic Engineering (*Effective Context Engineering*, *Advanced Tool Use*), Cursor Engineering (*Merkle Tree Indexing*, *Fast Apply / Shadow Workspace*), DeepSeek API (*Context Caching on Disk*).

---

## 9. Addendum: Capa de Decisión System-1 (estilo Jev), Papers 2026 y Eficiencia Acumulada

### 9.1 Modelos de Decisión System-1 (estilo Jev) + Control Bellman
* **Jev (TypeSafe AI, *RLCD*):** Modelo no-autoregresivo ("System One") que devuelve decisiones tipadas (`Choice`, `Score`, `Noul`) con **confianza calibrada (`0.0..1.0`)** en una sola pasada sin generar prosa/CoT.
* **Abstracción 9 en Cockpit (`crates/runtime/src/decision_gate.rs`):**
  * **Nivel 0 — Bellman State Controller local (0 tokens, <1ms):** Discretiza decisiones recurrentes de estado (¿`fs_skeleton` vs lectura completa? ¿enmascarar por bajo VoI? ¿escalar tras error x3? ¿delegar lectura a `InfoOnly`?) sin llamar al LLM (*Bellman Language Models*, `arXiv:2610.24871`).
  * **Nivel 1 — Gate Calibrado (UCCI / Conformal Gate):** Para decisiones ambiguas (`conf < 0.85`), llamada estructurada mínima (`thinkingBudget: 0`, `max_tokens: 16`) vía `InfoOnly`/Flash-Lite (o API Jev opcional). Si `conf >= 0.85` actúa directo; si no, escala a System-2 respetando `docs/MODEL_TIERS.md`.

### 9.2 Papers Adicionales Incorporados (No incluidos en Sec. 3)
| Área | Paper / Referencia | Hallazgo cuantitativo | Aplicación en Cockpit |
| :--- | :--- | :--- | :--- |
| **MDP Agentes** | *Bellman Language Models* (`arXiv:2610.24871`, Oct 2026) | Hasta **-98%** llamadas LLM en estados recurrentes | `decision_gate.rs` Nivel 0 (controller local) |
| **Calibración** | *UCCI* (2026) & *Conformal LLM Routing* (2025/2026) | **-31%** costo extra sobre routers heurísticos con cota de error $\le \alpha$ | Umbral calibrado (`conf >= 0.85`) en `decision_gate.rs` |
| **Confianza** | *Self-REF* (Apple / Rice, ICML) | Tokens `<CN>`/`<UN>` superan confianza verbalizada | Gate de escalado sin CoT largo |
| **Trayectoria** | *AgentDiet* (`arXiv:2509.23586`, FSE 2026) | **-39.9% a -59.7%** input tokens; **-21% a -36%** costo total | Poda de outputs expirados en `compact_context.rs` |
| **Poda Código** | *SWE-Pruner* (`arXiv:2601.16746`, Ene 2026) | **-23% a -54%** tokens en SWE-Bench con mayor éxito | Parámetro `focus_query` en `fs_read_range` |
| **VoI** | *VOIMCP* (Abr 2026) | Filtra observaciones de bajo *Value of Information* | Puntuación VoI antes de inyectar logs/outputs |

### 9.3 Repositorios Adicionales y Licencias
* **`headroomlabs-ai/headroom`** (**Apache-2.0**) — Patrón **CCR (Compress-Cache-Retrieve)**: masking reversible con `cockpit_retrieve_cached(ref_id)`.
* **`toon-format/toon`** (**MIT**) — Formato **TOON** (jerarquía + tablas CSV): **-30% a -45%** tokens vs JSON en `fs_tree`/`fs_search`/`cockpit_app_status`.
* **`vllm-project/semantic-router`** (**Apache-2.0**) — Plano de control semántico de routing (referencia para `decision_gate.rs` + `router.rs`).
* **`activeing123/mcptoon` & `vidanov/context-compress`** — Compresión por niveles de manifests MCP e instrucciones (0% compresión en código/reglas críticas).
* **`npow/kompact`** (**GPL-3.0** — *solo referencia arquitectónica clean-room, NO copiar código*) — Preservación de schemas de tools bajo compresión agresiva (-40% a -70% tokens).

### 9.4 Comparativa de Eficiencia Estimada (Antes vs. Después)
| Etapa | Tokens/costo relativo (sesión larga multi-turno) | Ahorro acumulado estimado | Qué aporta |
| :--- | :---: | :---: | :--- |
| **0. Baseline Cockpit original (antes de auditoría)** | `1.00×` (100%) | 0% | Falsos `NearWindow` rompiendo KV-cache, JSON crudo 80L, sin filtro CLI, sin `fs_skeleton`, sin masking. |
| **1. Plan previo (Fases 1–6 sin Addendum)** | `~0.24× – 0.35×` | **65% – 76%** | Fix KV-cache + `lean_mcp` + `cli_filter` + `fs_skeleton`/dedup + `ObservationMasker` + `lazy`/`cockpit_batch` + `loop_guard`. |
| **2. Plan pulido 100% (+ Jev/Bellman + CCR + TOON + SWE-Pruner)** | `~0.16× – 0.25×` | **75% – 84%** (**+9–12 pp** extra; **~25–33%** menos sobre el plan previo) | Decisiones recurrentes a 0 tokens (Bellman), triaje calibrado System-1 (Jev/UCCI), cero re-ejecuciones por masking (CCR), -30–45% en tablas MCP (TOON) y lectura focalizada (`focus_query`). |
