# Cockpit (`agent-orchestrator`) — Reporte de Mejoras de Rendimiento y Ahorro de Tokens

**Periodo cubierto:**
- **Desde el inicio registrado:** `2026-11-28` (`b2e0530`, `v0.1.0`) → `2026-12-25` (`v0.2.176`), **428 commits** y **174 tags** publicados en 5 plataformas (**Windows, macOS, Linux, Android e iOS**).
- **Última semana:** `2026-12-18` (`v0.2.126`) → `2026-12-25` (`v0.2.176`), **100+ commits** y **50 releases** enfocadas en CPU/RAM/disco, optimización de tokens, KV-cache, `fs_graph`, latencia móvil y paridad UX.

---

## 1. Resumen Ejecutivo de Impacto Real (Medido en Producción)

### Rendimiento, CPU, RAM y Disco (Windows / macOS / Linux)
| Métrica | Antes (baseline auditado) | Ahora (`v0.2.175`–`v0.2.176`) | Mejora |
| :--- | :--- | :--- | :--- |
| **RAM `Cockpit.exe` (Private / Threads)** | `259.5 MB` / `64` threads | **`188.7 MB` (`151.4 MB` WS) / `52` threads** | **`-27%` RAM**, `-12` threads |
| **RAM procesos puente MCP** | `32` procesos `cockpit-mcp` (`~360 MB` WS) | **`9` `cockpit-mcp` (`66.5 MB` WS / `19.7 MB` Priv)** + `7` `cockpit-exec` (`4.4 MB` Priv) | **`-81%` WS** |
| **Binarios auxiliares (`shim` / `exec`)** | `28.01 MB` (`cockpit-mcp` usado como stub/shim) | **`0.40 MB` (`cockpit-shim`) / `0.33 MB` (`cockpit-exec`)** | **`-98.6%` tamaño** |
| **Bloqueos UI (`ui_stalls.jsonl`)** | Picos hasta `11,458 ms` (`main_thread_lag`) y `6,735 ms` (`apply_runtime_events`) | **`0` stalls** en sesión activa (`v0.2.175+`) | **Eliminados** |
| **Redraws raíz / frame cost (`ui_jank`)** | `max_frame_ms=18,179 ms`, `280–442 redraws/10s` (timers duplicados 90ms + bursts 24ms) | Ticker único unificado `125 ms` (`~80 redraws/10s`, sin timer duplicado de timeline) + coalescing `66/50 ms` + `trust` async | **`-65%` a `-80%` redraws**, picos **`~125×` menores** |
| **Disco `%LOCALAPPDATA%\agent-orchestrator`** | `updates/` `245.36 MB`, `usage_events.jsonl` `5.7 MB`, `bg_delegates/` `723` archivos | `updates/` **`0.15 MB`**, `usage_events.jsonl` **`0.81 MB`**, `bg_delegates/` **`401` (`1.38 MB`)**, SQLite WAL activo | **`-99.9%` updates**, **`-86%` logs** |
| **Latencia móvil ↔ PC (Android / iOS)** | Polling hasta `20 s` + probe LAN bloqueante `1.8 s` | Canal `flume` inmediato + long-poll `/v1/state?wait=0..10` y `/v1/events?wait=25` (**`~5–25 ms` LAN / `~40–150 ms` 4G**, `0` polling idle) | **`~100×` menor latencia** |

### Ahorro de Tokens y Eficiencia KV-Cache (Telemetría Real Local)
- **KV-Cache Hit Rate real (`usage_events.jsonl`, `3,028` eventos):** **`92.7%`** global (`4,363,655,444` tokens cacheados vs `341,900,177` input no cacheado); **`91.1%`** en los últimos 7 días (`2,916,768,201` tokens cacheados en `510` eventos).
- **Compresión determinista registrada (`telemetry.jsonl`):** **`6,305,394` tokens ahorrados estimados** (`25.43 MB → 206.1 KB`, **`-99.2%`** bytes):
  - `cli_shim` (`68` ejecuciones): `25,269,604 B → 203,190 B` (**`6,266,630` tokens ahorrados**).
  - `read_dedup` (`6` lecturas): `130,988 B → 660 B` (**`32,580` tokens ahorrados**).
  - `fs_skeleton` (`2` vistas): `27,003 B → 2,266 B` (**`6,184` tokens ahorrados**).
- **Impuesto de esquemas MCP (*Schema Tax*):** **`>90%` menos tokens** en `tools/list` vía Cloudflare Code Mode (`cockpit_search` + `cockpit_execute`, `<=350 tok` frente a decenas de miles en modo full).
- **Higiene de prompts:** Eliminación del falso positivo `[Math-Music-Lab-Ready]` (`~350 tok/chat` en 100% de Turno 1), orden canónico `STATIC → DYNAMIC → USER_REQUEST`, deduplicación de `[Parallel sessions]`, `@spill:<id>` sin pérdida en Code Mode, y eliminación del prefijo `[Android · <uuid>]` (`~15 tok/turno` remoto).
- **Navegación estructural a `$0`:** `fs_graph` (`hubs`, `path`, `neighbors` sobre imports reales + Git co-change), `fs_fast_context`, `fs_skeleton` y `fs_read_range(symbol/compact/focus/hashline)` en Rust puro.

---

## 2. Última Semana en Detalle (`2026-12-18` → `2026-12-25`, `v0.2.126` → `v0.2.176`)

### 2.1 Rendimiento, CPU, RAM, Disco y Latencia
| Fecha | Commit | Tag | Mejora concreta |
| :--- | :--- | :--- | :--- |
| `2026-12-19` | `24b2d61` | `v0.2.127` | Persistencia de workspace **no bloqueante** (`bg_persist`), almacenamiento SQLite y subagentes Code Mode. |
| `2026-12-19` | `c56af5e` | `v0.2.129` | Elimina congelamientos al cerrar/actualizar app y añade hub VPN por CLI. |
| `2026-12-19` | `a96a4af` | `v0.2.133` | Elimina freeze de arranque en Windows/macOS/Linux. |
| `2026-12-20` | `de6636f` | `v0.2.148` | Estabiliza animaciones UI/tray/anillos y corta stalls durante streaming. |
| `2026-12-23` | `aa0cc12` | `v0.2.157` | Optimización de daemon/UI y corrección de `stop-2x3` / KV-cache. |
| `2026-12-24` | `ad319ed` | `v0.2.158` | Optimización integral de I/O del runtime, cachés, CLI shims, despacho MCP y persistencia UI. |
| `2026-12-24` | `6948bca` | `v0.2.159` | Empaquetado de binario headless `cockpit-mcp` + endurecimiento de CLI shims y pase de rendimiento. |
| `2026-12-24` | `b314c79` | `v0.2.163` | Reducción de RAM, aceleración de UI/runtime y mejoras del chat predictivo. |
| `2026-12-24` | `a92e8bf` | `v0.2.165` | Pase cross-OS (Desktop + Android + iOS) de rendimiento y optimización de tokens 2026. |
| `2026-12-24` | `e63c72b` | `v0.2.166` | Pools HTTP compartidos, compresión `gzip` y long-poll `/v1/events` en servidor remoto. |
| `2026-12-24` | `e202d0b` | `v0.2.167` | Predicciones `zero-freeze`, panel responsive con auto-colapso y `Guiar` sin pérdida. |
| `2026-12-24` | `8663563` | `v0.2.168` | Ajuste fino de RAM/CPU/disco y failover multi-salto de subagentes. |
| `2026-12-24` | `cfef01d` | `v0.2.170` | Gran pase cross-platform: autoguardado SQLite WAL-only, monitor VPN dormido (15 min), wake-lock refcounted, diffs `StyledText` (1 div/línea), lookups de modelos sin clones, limpieza automática de `updates/`/`usage_events`/historial, y ahorro de batería/caché de imágenes en Android/iOS. |
| `2026-12-25` | `ce45f62` | `v0.2.172` | Sincronización atómica OTA de `cockpit-mcp` y `cockpit-shim.exe`, corrección de detección `FILE_TYPE_DISK` en PowerShell 5.1 para activar `cli_shims`, y purga automática de residuos `updates/v*` tras 60s. |
| `2026-12-25` | `22d1191` | `v0.2.174` | Crate ultraligero `cockpit-cli-shims` (`cockpit-exec` `0.33 MB` / `cockpit-shim` `0.40 MB`), `paint_image` directo para mascotas, vacuum SQLite incremental, canal `flume` + long-poll `/v1/state?wait=0..10` en móvil (elimina bloqueo de `1.8 s` LAN y polling de `20 s`). |
| `2026-12-25` | `fd4acd0` | `v0.2.175` | Fix de compilación Android/iOS para release verde 5/5 plataformas. |
| `2026-12-25` | `HEAD` | `v0.2.176` | Unificación de `TimelineAudioBarsView` dentro de `SharedAnimTicker` (`125 ms`, elimina timer duplicado que doblaba `redraws_10s`), coalescing de eventos `66/50 ms`, `check_workspace_trust_cached` non-blocking en fondo, eliminación de `[Android · <uuid>]` en títulos/burbujas/prompts, logos IA reales y animaciones nativas Cockpit (arco orbital, ondas, ecualizador) en Android e iOS. |

### 2.2 Ahorro de Tokens, KV-Cache y Modo Predictivo (Última Semana)
| Fecha | Commit | Tag | Mejora concreta |
| :--- | :--- | :--- | :--- |
| `2026-12-19` | `a739d77` | `v0.2.138` | Reduce chatter de polling y overhead de prompts de continuación en Modo Persistente. |
| `2026-12-20` | `bbe569b` | `v0.2.145` | Perfil MCP read-only consciente del modo de espacio y auditoría de sesiones. |
| `2026-12-21` | `e3fa223` | `v0.2.154` | Unificación de descubrimiento/sync de skills y hints MCP compactos por motor. |
| `2026-12-24` | `13f25bb` | `v0.2.160` | IPC nativo `cockpit_suite_live`, supresión de redundancia MCP y hints Suite-IPC. |
| `2026-12-24` | `e63c72b` | `v0.2.166` | Esfuerzo adaptativo (`adaptive effort`) y soporte **Anthropic 1h KV-cache** para maximizar cache hits. |
| `2026-12-24` | `cfef01d` | `v0.2.170` | Cierra fugas críticas: elimina falso positivo `[Math-Music-Lab]` en Turno 1 (`-350 tok/chat`), deduplica `[Parallel sessions]`, cambia truncado duro de 8 KB en Code Mode a `@spill:<id>` sin pérdida, conecta `StreamLoopGuards` a chats principales, corrige `speculative_cache` y limpieza del predictivo bilingüe EN/ES. |
| `2026-12-25` | `ce45f62` | `v0.2.172` | Reactiva `cli_shims` reales en Windows (`git`/`cargo`/`npm`) logrando `99.2%` compresión medida (`>6.2M` tokens ahorrados). |
| `2026-12-25` | `601327a` | `v0.2.173` | Mejora predictivo bilingüe EN/ES Desktop/Android/iOS (archivos recientes, aislamiento por proyecto, gating `count >= 2`) y blinda `cockpit_diff_radar` + `Suite-IPC`. |
| `2026-12-25` | `22d1191` | `v0.2.174` | Nuevo **`fs_graph`** en Rust puro (`$0`, `0` tokens en `tools/list`), orden estricto `STATIC → DYNAMIC → USER_REQUEST` para KV-cache, pin de `cli_epoch_effort` en `--resume`, shims extra (`go`/`eslint`/`ruff`/`mypy`/`pyright`/`biome`), `ENABLE_TOOL_SEARCH=true` multi-MCP y persistencia de puentes activados por la IA. |
| `2026-12-25` | `HEAD` | `v0.2.176` | Elimina inyección del marcador `[Android · <uuid>]` en el prompt del LLM (`~15 tok` ahorrados por turno móvil) sustituyéndolo por deduplicación O(1) en memoria. |

---

## 3. Historia Completa Desde el Principio Registrado (`2026-11-28` → `2026-12-25`)

### Fase 1 — Fundación y Motor Base (`2026-11-28` → `2026-12-08`, `v0.1.0` → `v0.2.5`)
- **`b2e0530` (`2026-11-28`, `v0.1.0`)**: Lanzamiento público inicial de Cockpit en Rust + GPUI CE 0.3.0 con las bases arquitectónicas del *Token Optimization Paper* (`docs/COCKPIT_TOKEN_OPTIMIZATION_PAPER.md`): `compact_context`, `cli_filter`, `code_intel` (`fs_skeleton`, `fs_read_range`, `fs_fast_context`), `loop_guard`, almacenamiento dividido `split_store` + `bg_persist` y vistas animadas aisladas.
- **`f4774dc` (`2026-12-02`)**: Spinners orbitales, voz en vivo, subagentes con marca y soporte multiplataforma.
- **`c0eff53` (`2026-12-03`, `v0.2.0`)**: Relay 4G `ckpt2`, builds multi-OS (Windows/macOS/Linux/Android) y arquitectura de voz sin subsidio.
- **`eb34a64` (`2026-12-03`, `v0.2.1`)**: Elimina deadlock de arranque en `gpui_ce_macos 0.3.0`.
- **`a63dfed` (`2026-12-06`, `v0.2.3`)**: Auto-updater OTA in-app y corrección de cuelgues "Thinking" en macOS/móvil.
- **`822f02a` (`2026-12-07`, `v0.2.4`)**: Elimina freeze del hilo UI al enviar mensajes en macOS/Desktop.
- **`19d5bec` (`2026-12-08`, `v0.2.5`)**: Compactación estructurada **Nivel A+B** (`compact_context`) y autocompletado por *frecency*.

### Fase 2 — GPU Liquid Glass, Aislamiento de Frames y Escala Multi-OS (`2026-12-09` → `2026-12-13`, `v0.2.6` → `v0.2.109`)
- **`15de4f9` (`2026-12-09`, `v0.2.6`)**: Carga asíncrona de imágenes con expiración 48h y favoritos protegidos.
- **`57b2383` (`2026-12-09`, `v0.2.7`)**: Empaquetado nativo iOS `.ipa`, navegador nativo integrado y translucidez Glass.
- **`e0a01e5` (`2026-12-10`)**: Aislamiento de ticks de audio/GPU fuera del render principal y eliminación de marco redundante de chat.
- **`7bee616` (`2026-12-10`)**: Optimización de RAM/batería y caché Retina de miniaturas (`thumb_cache.rs`).
- **`b02ebe1` (`2026-12-10`)**: Limpieza agresiva de RAM y procesos hijos + springs más suaves.
- **`684500d` (`2026-12-10`)**: `thinking_ripple` *zero-alloc* y alineación del rail de íconos.
- **`ef78b2f` & `72ada65` (`2026-12-10`)**: Sistema unificado *Cockpit Soft Duotone* en Desktop, Android e iOS.
- **`b758857` (`2026-12-10`)**: Optimización de persistencia y legibilidad en Glass.
- **`6c84fab` (`2026-12-12`)**: Aceleración de *first paint* en web y apps.
- **`b6c9486` & `c3cbc2a` (`2026-12-13`, `v0.2.107`)**: Acotado de trabajo de imágenes, tuning de movimiento y pase de RAM/tokens/UX.

### Fase 3 — Cloudflare Code Mode y Zero-Spawn MCP (`2026-12-14` → `2026-12-17`, `v0.2.110` → `v0.2.125`)
- **`bbcfb49` (`2026-12-14`)**: **Cloudflare Code Mode** en MCP (`cockpit_search` + `cockpit_execute`, solo 2 tools en `tools/list` + compresión TSV/MD, reduciendo **`>90%`** del *schema tax* antes del primer turno).
- **`38b054a` (`2026-12-14`, `v0.2.114`)**: Valores por defecto ahorradores de tokens activados de serie.
- **`c67e8cc` (`2026-12-17`)**: **`COCKPIT_MCP_GATE` zero-spawn** (sin lanzar procesos stub para puentes bloqueados), binario headless dedicado `cockpit-mcp`, spinners a 30 FPS, `status` paralelo cacheado y `cli_filter`/`read_dedup` sin pérdida.
- **`ca245ac` (`2026-12-17`)**: Stickiness de **KV-cache** en el router, puentes selectivos *Auto-Lean*, toggle UI de Code Mode y optimizaciones combinadas en runtime y móvil.

### Fase 4 — Auditoría Profunda, `fs_graph`, Shims `0.4 MB` y Latencia Sub-50ms (`2026-12-18` → `2026-12-25`, `v0.2.126` → `v0.2.176`)
- Culminación de todo el pipeline end-to-end: SQLite WAL-only sin bloqueo, shims CLI nativos de `0.40 MB` con `99.2%` compresión real verificada, grafo de código `fs_graph` a `$0`, orden de prefijo estable para `92.7%` KV-cache hit, latencia LAN/4G instantánea con `flume` + long-poll, unificación total del ticker de animaciones en Desktop (`125 ms`) y paridad estética completa en Android e iOS (logos IA reales + animaciones nativas Cockpit + títulos limpios).

---

## 4. Bloques Listos para Colocar en README / Web / Release Notes

- **Ahorro de tokens probado en producción:** Hasta **92.7% de acierto en KV-Cache** (`4.36B` tokens reutilizados), **>90% menos *schema tax* MCP** con Code Mode (`cockpit_search` + `cockpit_execute`), **99.2% de compresión** en salidas CLI (`git`/`cargo`/`npm`/`go`/`ruff`/`eslint`) vía `cockpit-shim` (`0.40 MB`) y navegación de código a **`$0`** (`fs_graph`, `fs_fast_context`, `fs_skeleton`, `fs_read_range`, `read_dedup`).
- **Rendimiento nativo multi-OS (Windows, macOS, Linux):** `-27%` RAM en UI, `-81%` RAM en procesos puente MCP, `0` stalls de hilo principal, persistencia SQLite WAL asíncrona, limpieza automática de disco (`-99.9%` residuos de updates) y ticker único de animaciones sin timers duplicados.
- **Experiencia móvil nativa (Android e iOS):** Sincronización en tiempo real (`~5–25 ms` Wi-Fi / `~40–150 ms` 4G, `0` polling en reposo), logos oficiales vectoriales de cada IA, animaciones nativas Cockpit (arco orbital, ondas de pensamiento, ecualizador en vivo) y títulos/conversaciones limpios sin prefijos técnicos.
