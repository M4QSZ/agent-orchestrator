# Tiers operativos de Cockpit

## Comparativa real por especialidad (cuentas activas, nov 2026)

Solo modelos con cuenta/plan real activo (**Antigravity Google**, **Codex Plus**, **Claude Pro**, **OpenCode Zen gratis**). Los endpoints externos sin API activa (`openrouter/*`, `groq/*`, `google/*`, `opencode-go/*`) están excluidos de `auto`.

| Especialidad | 1ª opción (Auto) | 2ª opción / Respaldo | Evidencia real (benchmarks 2026) |
|---|---|---|---|
| **Código · Revisión / Auditoría / Pulido** | **Gemini 4 Neon** (AGY) | **Claude Opus 5.5** / **Sonnet 5.5** | Neon ~65.2% y Opus 5.5 ~65.8% en Terminal-Bench 4.1; Neon destaca en sweeps multi-archivo 1M ctx. |
| **Código · Creación / Features nuevas** | **Gemini 4 Hydrogen** (AGY) | **GPT-6.2 Sol** (Codex) / **Sonnet 5.5** | Hydrogen rápido con 1M ctx; GPT-6.2 Sol ~61.5% Terminal-Bench 4.1 con -20% tokens de salida. |
| **3D / CAD / Blender / Roblox / Geometría** | **GPT-6.2 Astra** (Codex) | **Claude Opus 5.5** / **GPT-6.1 Terra** | Astra **#1 en AA-3D (Elo 1318)** y ~95.9% BenchCAD; Opus 5.5 líder en lógica espacial estructurada sin bugs. |
| **Edición / Refactor quirúrgico** | **Claude Opus 5.5** / **Gemini 4 Neon** | **GPT-6.2 Sol** / **Claude Sonnet 5.5** | Opus 5.5 y Neon lideran ediciones multi-archivo precisas; Sol/Sonnet para cambios rápidos. |
| **Visión / UI / Capturas de pantalla** | **Gemini 4 Neon** (AGY) | **GPT-6.1 Terra** (Codex) | Neon multimodal nativo 1M ctx; Terra optimizado para comprensión visual (MMMU-Pro) y computer use. |
| **Creación / Edición de imágenes** | **Subagente `image-generator`** (AGY) | *(CLIs de código no generan imágenes)* | Codex, Claude Code y OpenCode son texto/código; imágenes raster solo vía `image-generator` (o API Imagen activa). |
| **Búsqueda en línea / Info rápida (NO código)** | **Gemini 3.8 Flash** / **OpenCode Zen gratis** | **Claude Haiku 5.5** | Bloqueados en `auto` para código (`ModelRole::InfoOnly`); solo consultas, resúmenes y búsquedas sin código. |

> **Por qué se quitó `nemotron-3-ultra-550b` de Auto:** dependía de OpenRouter `:free` (API externa inestable) y en **Terminal-Bench 4.0** sacó **0.5%** (no apto para ingeniería de software real).

## Fuentes gratuitas de APIs externas (estado nov 2026)

| Proveedor | API gratis directa | Modelos / Notas |
|---|---|---|
| **Zhipu AI (GLM / Z.AI)** | **Sí** | `glm-4-flash`, `glm-4.7-flash`, `glm-5.3-flash` ($0, compatible OpenAI/Anthropic, sin tarjeta, no entrena con datos free). |
| **Qwen (Alibaba Model Studio)** | **Sí (cuota inicial)** | Cuota gratis de bienvenida para Qwen3.6/3.8; también en NVIDIA NIM y OpenRouter `:free`. |
| **NVIDIA NIM (`build.nvidia.com`)** | **Sí (~1,000 créditos / ~40 RPM)** | 100+ modelos open-weights (DeepSeek, Qwen, GLM, Llama, Nemotron) sin tarjeta; efímero/no entrena. |
| **Cerebras Inference** | **Sí (developer tier)** | Ultra rápido (`gpt-oss-120b`, Llama), límites RPM/tokens diarios; no entrena con datos. |
| **OpenCode Zen Gratis** | **Sí (ya activo en Cockpit)** | `opencode/deepseek-v4.1-flash-free`, `opencode/glm-5.3-flash-free`, `opencode/big-pickle`, `opencode/beam-free`. |
| **Google AI Studio** | **Sí** | Gemini Flash 1M ctx gratis (ojo: free tier puede usarse para entrenamiento). |
| **Mistral (La Plateforme)** | **Sí (Experiment)** | Cuota experimental amplia, **pero usa prompts para entrenar** (no usar en código privado). |
| **OpenRouter (`:free`)** | **Sí** | Decenas de modelos `:free` bajo 1 API (rate-limited). |
| **DeepSeek directo** | **No permanente** | Usar vía OpenCode Zen (`deepseek-v4.1-flash-free`), NVIDIA NIM u OpenRouter `:free`. |
| **Kimi (Moonshot AI)** | **No** | API requiere recarga mínima ($1); solo el chat web `kimi.ai` es gratis. |
| **GitHub Models** | **Retirado / redirigido** | Cambió en mid-2026; usar GitHub Copilot Free 0x (`gpt-5-mini`, `gpt-4.1`) si Copilot está conectado. |

---

Comprobación de referencia (noviembre 2026, UTC-4). En **Usos → Costo-beneficio por tarea** se puede ordenar el catálogo completo por lectura, código, razonamiento o visión/contexto. El panel, Auto y la delegación usan la misma puntuación. [Panel y catálogo](../crates/ui/src/app.rs), [router](../crates/runtime/src/router.rs).

La instantánea tenía **111 rutas concretas**. El catálogo estático tenía 38 y la caché de descubrimiento, 100. La unión por motor e ID incluía 84 rutas de OpenCode, 10 de Codex, 9 de Antigravity y 8 de Claude. Entre ellas había 35 rutas de OpenCode Go inactivas. La lista incluye IDs de catálogo, alias y rutas descubiertas. La disponibilidad de cada ID se evalúa por separado. [Catálogo](../crates/ui/src/catalog.rs), [descubrimiento](../crates/runtime/src/models.rs), datos locales `discovered-models.json`.

## Cómo leer el ranking

| Tier | Significado en la tarea seleccionada |
|---|---|
| S | Hasta 8 puntos del mejor, con al menos 3 observaciones locales y 75% de intentos completados. |
| A | Hasta 15 puntos del mejor. Incluye candidatos fuertes con evidencia aún parcial. |
| B | Hasta 30 puntos del mejor. Alternativa según la tarea y el costo. |
| C | A más de 30 puntos del mejor. Reserva para casos específicos. |
| Sin puesto | Ruta excluida de Auto. El panel indica la causa, por ejemplo cuota, acceso, suscripción o tarifa sin verificar. |

Los puntos combinan un perfil de capacidad estimado, costo, saldo conocido, historial de ejecución y latencia cuando importa. La cuota desconocida tiene peso neutro. Las observaciones están separadas por motor e ID exacto. El historial mezcla turnos de distinta dificultad y un microtest, así que informa de fiabilidad operativa. Un benchmark científico de calidad requeriría tareas y oráculos iguales. [Puntuación y registro](../crates/runtime/src/router.rs).

## DeepSeek y Nemotron

| Evidencia | DeepSeek V4.1 Flash | Nemotron 3 Ultra 550B |
|---|---|---|
| Ruta inspeccionada | `opencode/deepseek-v4.1-flash-free`, gratuita por tiempo limitado. [OpenCode](https://opencode.ai/docs/console/models/#free-models) | `openrouter/nvidia/nemotron-3-ultra-550b-a55b:free`, endpoint gratuito con condiciones propias. [OpenRouter](https://openrouter.ai/nvidia/nemotron-3-ultra-550b-a55b:free) |
| Evaluación del fabricante | Terminal-Bench 2.1 con OpenCode, 85.0%. DeepSWE 1.1 con OpenCode, 65.5%. Evaluación a esfuerzo máximo. [DeepSeek, README.md](https://huggingface.co/deepseek-ai/DeepSeek-V4.1-Flash/blob/main/README.md#performance-across-agent-scaffolds-deepswe-v11-and-terminal-bench-21-max-reasoning-effort) | Terminal Bench 2.1, 56.4% BF16 y 53.9% NVFP4, según su ficha. [NVIDIA, Model Card](https://build.nvidia.com/nvidia/nemotron-3-ultra-550b-a55b/modelcard) |
| Medición externa común | Terminal-Bench 4.0, 26.8% para Flash Max. | Terminal-Bench 4.0, 0.5% para Ultra Reasoning. |
| Primer corte local | 2/3 intentos completados, 40.7 s de latencia registrada. Un turno canceló la solicitud interactiva de Web Search. | 0/1, 70.3 s registrados, salida `exit None`. Una muestra. |
| Mismo microtest Rust, una ejecución por ruta | Aprobó. **4,087 ms y 7,919 tokens** reportados. | Aprobó. **2,059 ms y 11,347 tokens** reportados. |

En el microtest, DeepSeek usó cerca de 30% menos tokens y Nemotron respondió cerca de dos segundos antes. Una muestra permite comprobar que ambas rutas respondieron. Su rendimiento con carga igual queda **NO VERIFICADO** fuera de esa prueba. Las fichas de fabricante usan configuraciones distintas. [Comparativa de Artificial Analysis](https://artificialanalysis.ai/models/comparisons/deepseek-v4-1-flash-vs-nvidia-nemotron-3-ultra-550b-a55b), [microtest de Cockpit](../crates/runtime/src/router.rs).

## Cuota comprobada

| Ruta o grupo | Evidencia en el momento de la consulta |
|---|---|
| Antigravity Gemini | 69% semanal y 0% en 5 h. Reinicio de 5 h registrado en la ventana local. |
| Claude/GPT vía Antigravity | 49% semanal y 0% en 5 h. Reinicio de 5 h registrado en la ventana local. |
| Gemini 4 Argon vía Antigravity | 78% semanal en la ventana propia. `gemini-4-argon-low` respondió `OK` en una prueba real. |
| Claude CLI | Claude Pro, 100% en 5 h y 0% en la ventana compartida de 7 días. No llegó una ventana separada para Sonnet u Opus. Su saldo específico queda **NO VERIFICADO**. Cockpit limita esa ventana al modelo correspondiente si OAuth la devuelve. |
| Codex CLI | ChatGPT Plus, 92% en 5 h y 53% en 7 días. Se registraron fallos de transporte. La cuota y el acceso se evalúan por separado. |
| OpenCode con Google API | La presencia en el catálogo confirma el ID expuesto. Tarifa y saldo de la cuenta **NO VERIFICADOS**. |

Antigravity se consultó con `agy -p /usage --output-format text`. Claude y Codex se consultaron mediante `cockpit_app_status`. Sonnet en Antigravity y Sonnet en Claude CLI consumen ventanas de sus respectivas cuentas. Estos valores son una instantánea. [Antigravity, documentación de cuotas](https://antigravity.google/docs/cli/commands/usage), [Anthropic, límites de Claude y Claude Code](https://support.anthropic.com/en/articles/11145838-using-claude-code-with-your-max-plan), [Gemini API, tarifas](https://ai.google.dev/gemini-api/docs/pricing), [lectura de cuentas](../crates/runtime/src/accounts.rs).

## Errores del historial

- `Individual quota reached` y el 429 concuerdan con la ventana de 5 h agotada de Antigravity. El porcentaje semanal puede seguir disponible.
- El `HTTP 403` de Codex ocurrió al abrir el transporte. La consulta devolvió cuota disponible. La causa exacta del rechazo es **NO VERIFICADA**.
- `Cancelled a request for input this run cannot answer: Web Search` indica una interacción que el turno headless de OpenCode no pudo contestar. El mismo registro muestra que `webfetch` leyó la URL. La prueba común de Rust completó en DeepSeek.

## Inventario ordenado

Instantánea local de referencia (noviembre 2026). Ordenada por código y pruebas. Cada columna indica posición y tier en su tarea. Las rutas excluidas quedan al final.

| Motor | ID | Lectura | Código | Arquitectura | Visión/contexto | Historial | Estado |
|---|---|---:|---:|---:|---:|---:|---|
| Codex | `gpt-6-luna` | 30 · A | 1 · S | 5 · A | 1 · S | 9/9 | Con historial |
| OpenCode | `github-copilot/gpt-4.1` | 1 · A | 2 · A | 8 · B | 5 · C | — | Provisional |
| OpenCode | `github-copilot/gpt-5.4-nano` | 2 · A | 3 · A | 9 · C | 17 · C | — | Provisional |
| OpenCode | `openrouter/nvidia/nemotron-3-ultra-550b-a55b:free` | 6 · A | 4 · A | 7 · B | 16 · C | 1/2 | Con historial |
| OpenCode | `opencode/nemotron-3.5-super-vl-free` | 7 · A | 5 · A | 10 · C | 3 · B | — | Provisional |
| OpenCode | `openrouter/nvidia/nemotron-3.5-super-vl:free` | 8 · A | 6 · A | 11 · C | 4 · B | — | Provisional |
| OpenCode | `opencode/beam-free` | 3 · A | 7 · A | 16 · C | 20 · C | — | Provisional |
| OpenCode | `opencode/big-pickle` | 4 · A | 8 · A | 17 · C | 21 · C | — | Provisional |
| OpenCode | `opencode/iceman-free` | 5 · A | 9 · A | 18 · C | 22 · C | — | Provisional |
| Codex | `gpt-6.1-sol` | 34 · C | 10 · B | 4 · A | 8 · C | — | Provisional |
| OpenCode | `groq/openai/gpt-oss-120b` | 9 · A | 11 · B | 20 · C | 23 · C | — | Provisional |
| OpenCode | `opencode/flint-40b-free` | 10 · A | 12 · B | 21 · C | 24 · C | — | Provisional |
| OpenCode | `opencode/glm-5.3-flash-free` | 11 · A | 13 · B | 22 · C | 10 · C | — | Provisional |
| OpenCode | `opencode/hy4-flash-free` | 12 · A | 14 · B | 23 · C | 11 · C | — | Provisional |
| OpenCode | `opencode/inkling-2-small-free` | 13 · A | 15 · B | 24 · C | 25 · C | — | Provisional |
| OpenCode | `opencode/longcat-2.5-free` | 14 · A | 16 · B | 25 · C | 26 · C | — | Provisional |
| OpenCode | `opencode/mimo-v2.6-flash-free` | 15 · A | 17 · B | 26 · C | 12 · C | — | Provisional |
| OpenCode | `opencode/nemotron-3.5-lightning-free` | 16 · A | 18 · B | 27 · C | 27 · C | — | Provisional |
| OpenCode | `opencode/tidepool-alpha-free` | 17 · A | 19 · B | 28 · C | 28 · C | — | Provisional |
| OpenCode | `openrouter/baidu/ernie-5.5-flash-preview:free` | 18 · A | 20 · B | 29 · C | 13 · C | — | Provisional |
| OpenCode | `openrouter/cohere/north-mini-code:free` | 19 · A | 21 · B | 30 · C | 29 · C | — | Provisional |
| OpenCode | `openrouter/google/gemma-4-26b-a4b-it:free` | 20 · A | 22 · B | 31 · C | 30 · C | — | Provisional |
| OpenCode | `openrouter/google/gemma-4-31b-it:free` | 21 · A | 23 · B | 32 · C | 31 · C | — | Provisional |
| OpenCode | `openrouter/inclusionai/ling-3.2-flash:free` | 22 · A | 24 · B | 33 · C | 14 · C | — | Provisional |
| OpenCode | `openrouter/liquid/lfm-3-1.7b:free` | 23 · A | 25 · B | 34 · C | 32 · C | — | Provisional |
| OpenCode | `openrouter/nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free` | 24 · A | 26 · B | 35 · C | 33 · C | — | Provisional |
| OpenCode | `openrouter/nvidia/nemotron-3.5-lightning:free` | 25 · A | 27 · B | 36 · C | 34 · C | — | Provisional |
| OpenCode | `openrouter/openrouter/free` | 26 · A | 28 · B | 37 · C | 35 · C | — | Provisional |
| OpenCode | `openrouter/particle-ai/particle-1:free` | 27 · A | 29 · B | 38 · C | 36 · C | — | Provisional |
| OpenCode | `openrouter/recursive/flint-v1.0:free` | 28 · A | 30 · B | 39 · C | 37 · C | — | Provisional |
| OpenCode | `openrouter/thinkingmachines/inkling-2-small:free` | 29 · A | 31 · B | 40 · C | 38 · C | — | Provisional |
| Codex | `gpt-6.1-terra` | 38 · C | 32 · B | 2 · A | 6 · C | — | Provisional |
| Codex | `gpt-6-sol` | 37 · C | 33 · B | 6 · B | 9 · C | — | Provisional |
| Codex | `gpt-5.6-luna` | 32 · B | 34 · B | 13 · C | 18 · C | — | Provisional |
| Codex | `gpt-5.6-sol` | 33 · B | 35 · B | 14 · C | 19 · C | — | Provisional |
| AGY | `gemini-4-argon` | 35 · C | 36 · B | 1 · A | 2 · B | 5/12 | Con historial |
| Codex | `gpt-6-astra` | 40 · C | 37 · B | 3 · A | 7 · C | — | Provisional |
| OpenCode | `opencode/deepseek-v4.1-flash-free` | 31 · B | 38 · B | 19 · C | 15 · C | 3/7 | Con historial |
| Codex | `gpt-5.6-terra` | 36 · C | 39 · B | 15 · C | 40 · C | — | Provisional |
| Codex | `gpt-6.2-astra` | 39 · C | 40 · C | 12 · C | 39 · C | 9/17 | Con historial |
| Codex | `gpt-6.2-sol` | 41 · C | 41 · C | 41 · C | 41 · C | 20/31 | Con historial |
| Claude | `claude-fable-5-2[1m]` | — | — | — | — | — | Cuota agotada o esperando reinicio |
| Claude | `claude-haiku-5-5` | — | — | — | — | — | Cuota agotada o esperando reinicio |
| Claude | `claude-opus-4-8` | — | — | — | — | — | Cuota agotada o esperando reinicio |
| AGY | `claude-opus-5-5` | — | — | — | — | — | Cuota de la ruta agotada o casi agotada |
| Claude | `claude-opus-5-5` | — | — | — | — | 7/7 | Cuota agotada o esperando reinicio |
| AGY | `claude-sonnet-5-5` | — | — | — | — | 1/3 | Cuota de la ruta agotada o casi agotada |
| Claude | `claude-sonnet-5-5` | — | — | — | — | — | Cuota agotada o esperando reinicio |
| AGY | `gemini-3.8-flash` | — | — | — | — | — | Cuota de la ruta agotada o casi agotada |
| AGY | `gemini-4-hydrogen` | — | — | — | — | 17/17 | Cuota de la ruta agotada o casi agotada |
| AGY | `gemini-4-neon` | — | — | — | — | 16/22 | Cuota de la ruta agotada o casi agotada |
| AGY | `gemini-pro-orchestrator-g1-pro` | — | — | — | — | 1/1 | Cuota de la ruta agotada o casi agotada |
| AGY | `gemini-pro-orchestrator-neon` | — | — | — | — | 1/1 | Cuota de la ruta agotada o casi agotada |
| OpenCode | `github-copilot/gpt-5-mini` | — | — | — | — | 0/1 | Modelo no disponible en el último intento · revalidar en Comparativa Real |
| OpenCode | `google/gemini-2.5-pro` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3-flash-preview` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3.1-flash-image` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3.1-flash-lite` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3.1-pro-preview` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3.1-pro-preview-customtools` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3.5-flash` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3.5-flash-lite` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3.6-flash` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3.7-flash` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-3.8-flash` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-4-argon` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-4-carbon` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-4-hydrogen` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-4-neon` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-flash-latest` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| OpenCode | `google/gemini-pro-latest` | — | — | — | — | — | Compra o cuota de API sin verificar · selección manual |
| AGY | `gpt-oss-120b` | — | — | — | — | — | Cuota de la ruta agotada o casi agotada |
| OpenCode | `groq/qwen/qwen3.8-27b` | — | — | — | — | — | Límite de entrada conocido para Cockpit · selección manual |
| Claude | `haiku` | — | — | — | — | — | Cuota agotada o esperando reinicio |
| OpenCode | `opencode-go/beam-free` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/claude-haiku-5-5` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/deepseek-v4-pro` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/deepseek-v4.1-flash` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/gemini-4-argon` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/glm-5.2` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/glm-5.3` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/glm-5.3-flash` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/gpt-5.6-luna` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/gpt-6-luna` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/grok-4.7` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/hy3` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/hy4` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/hy4-flash-free` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/hy4-preview` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/iceman-contributor-free` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/kimi-k2.7-code` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/kimi-k3` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/kimi-k3.1-pro` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/longcat-2.0` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/longcat-2.5-free` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/mimo-v2.5` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/mimo-v2.5-pro` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/mimo-v2.6-flash` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/mimo-v2.6-pro` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/minimax-m3` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/minimax-m3.1-flash` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/muse-spark-1.2-contributor` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/muse-spark-1.3-contributor` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/qwen3.7-max` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/qwen3.7-plus` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/qwen3.8-flash` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/qwen3.8-max` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/qwen4-max` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| OpenCode | `opencode-go/step-5-preview` | — | — | — | — | — | Suscripción OpenCode Go inactiva |
| Claude | `opus` | — | — | — | — | — | Cuota agotada o esperando reinicio |
| Claude | `sonnet` | — | — | — | — | — | Cuota agotada o esperando reinicio |
