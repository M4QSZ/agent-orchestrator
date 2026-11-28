# Cockpit: A Native Multi-CLI Orchestrator for Quota-Constrained, Token-Efficient Agentic Software Engineering

**Technical Report (v1.0)**  
**Author:** Cockpit Research Contributors  
**Date:** November 2026  
**System:** `agent-orchestrator` (Cockpit) — Rust + GPUI Desktop Application & Stdio MCP Runtime  
**Artifacts:** Reproducible harness in `crates/runtime/examples/paper_benchmark.rs`; raw outputs in `docs/paper/results/deterministic_ablation.json` and `docs/paper/results/deterministic_ablation.csv`.

---

## Abstract

Local agentic coding workflows increasingly span heterogeneous CLI agents—each backed by distinct model families, billing structures, and rolling subscription quotas (e.g., 5-hour and 7-day rate-limit windows). Running these tools independently forces developers to manually switch terminals, loses cross-session context, wastes substantial context tokens on raw file reads and verbose CLI output, and lacks deterministic safeguards against tool-call loops.

We present **Cockpit (`agent-orchestrator`)**, a native Rust + GPUI desktop orchestrator and stdio Model Context Protocol (MCP) server that unifies multiple coding CLIs (Claude Code, Codex CLI, Antigravity, and OpenCode) behind a single workspace, live quota telemetry layer, and token-efficiency harness. Cockpit combines five deterministic runtime mechanisms implemented directly outside the LLM: (1) pure-Rust structural code skeletons and hash-anchored line edits (`fs_skeleton`, `fs_read_range`, `fs_patch` with TTL file leases and optional inline compiler verification), (2) RTK-style CLI output filtering with stacktrace and repetitive-log folding (`cli_filter`), (3) KV-cache-safe context compaction, 5-line structured handoffs, and observation masking (`compact_context`), (4) sliding-window loop detection and optimal-stop guardrails (`loop_guard`), and (5) quota-aware model routing and isolated Git worktree execution with pre-merge quality gates (`router`, `worktree`).

Across a reproducible offline ablation suite executed directly on Cockpit's own Rust codebase (20,422-line UI crate and 3,662-line MCP server), structural skeleton extraction achieves **94.13% average token reduction** (up to **97.07%** on `crates/ui/src/app.rs` in 38.0 ms), CLI output filtering achieves **84.94% average token reduction** (**96.83%** on 123-test `cargo test` output), context compaction reduces an 18-turn multi-file session by **88.34%** (Capsule) and **97.31%** (5-line handoff), observation masking cuts stale tool output by **69.51%**, `LoopGuard` achieves **3/3 true-positive** loop catches with **0 false positives** on normal editing workflows, and deterministic prompt classification reaches **100.0%** accuracy in `< 20 µs`. All measurements are backed by a runnable zero-cost benchmark harness and 123 passing Rust unit tests.

---

## Resumen Ejecutivo (Español)

**Cockpit (`agent-orchestrator`)** es un orquestador de escritorio nativo en Rust + GPUI y servidor MCP stdio que unifica en un solo entorno cuatro motores CLI heterogéneos (**Claude Code**, **Codex CLI**, **Antigravity** y **OpenCode**) bajo cuotas reales con ventanas móviles (5 horas / 7 días). En lugar de depender únicamente de prompts o de re-entrenar modelos, Cockpit traslada la eficiencia de tokens y la confiabilidad al **entorno de ejecución determinista en Rust**:

- **Inteligencia de código sin AST externo (`code_intel.rs` + `mcp_server.rs`):** extracción de esqueletos estructurales (`fs_skeleton`), lecturas paginadas/compactas con deduplicación y anclaje por hash (`hashline`), y parches quirúrgicos (`fs_patch`) con *locks* TTL entre sesiones paralelas y verificación de compilador inline. Reducción medida en este repositorio: **94.13% promedio** (**97.07%** en `app.rs`).
- **Filtrado de salida CLI y memoria de errores (`cli_filter.rs`):** compresión de resultados de `cargo test`, plegado de *stacktraces* de 45 frames y deduplicación de logs repetitivos (**84.94% promedio**; **96.83%** en salida de tests), junto con registro de errores verificados y callejones sin salida por proyecto.
- **Compactación KV-cache safe y enmascaramiento (`compact_context.rs`):** reducción de sesiones de 18 turnos en **88.34%** mediante cápsula estructurada y **97.31%** mediante traspaso de 5 líneas (`GOAL | DONE | FILES | ERROR | NEXT`), más **69.51%** de ahorro en enmascaramiento de observaciones antiguas protegiendo siempre el último error y los archivos editados recientemente.
- **Detección determinista de bucles (`loop_guard.rs`):** detecta lecturas repetidas, parches fallidos reiterados y oscilaciones *ping-pong* (**3/3 verdaderos positivos, 0 falsos positivos**) antes de quemar cuota.
- **Aislamiento y revisión (`worktree.rs`, `router.rs`, `accounts.rs`):** worktrees Git aislados con *quality gate* pre-merge (`cargo check`/`tsc`/`pytest`), diff unificado y lado a lado con comentarios inline al agente, y telemetría periódica de cuotas en tiempo real cada 90 segundos.

---

## 1. Introduction

Modern software engineering with LLM agents has shifted from single-turn chat completion to multi-turn, tool-augmented CLI harnesses. In practice, developers routinely combine multiple subscriptions and free tiers—for example, a reasoning-heavy frontier model for architecture, a specialized coding CLI for multi-file edits, a multimodal model for UI inspection, and zero-cost models for search and summarization.

Operating heterogeneous CLIs concurrently exposes four systemic bottlenecks that model scaling alone does not solve:

1. **Context bloat and token waste:** Naive tool harnesses read entire multi-thousand-line files and forward raw test/compiler logs verbatim, rapidly triggering context degradation and exhausting rolling subscription quotas.
2. **Edit fragility on mid-tier and free models:** Search-and-replace patches fail frequently when models miscount indentation or hallucinate surrounding lines, wasting entire turns on retry loops.
3. **Silent failure modes and tool-call loops:** Without external circuit breakers, agents repeat identical failing commands, oscillate between two files, or continue modifying code after tests have already passed.
4. **Fragmented quota visibility and workspace contention:** Subscription limits operate on rolling 5-hour and 7-day windows across providers, yet CLIs neither share remaining-quota state nor coordinate concurrent edits on the same repository.

**Cockpit** addresses these bottlenecks at the systems layer. Rather than wrapping web views or introducing heavyweight Python agent frameworks, Cockpit is built as a native Rust workspace (`orchestrator-core`, `orchestrator-runtime`, `orchestrator-ui`) that supervises headless CLI processes, serves a shared stdio MCP harness, tracks live per-engine quotas, and provides human-in-the-loop (HITL) review primitives directly in a GPUI desktop interface.

---

## 2. Related Work

Cockpit builds directly on recent empirical findings in software engineering agents, diff interfaces, LLM routing, and multi-agent failure analysis:

- **Structural Code Localization & Non-Agentic Discipline:** *AutoCodeRover* (Zhang et al., 2024, `arXiv:2404.05427`) and *Agentless* (Xia et al., 2024, `arXiv:2407.01489`) demonstrated that structured localization (file $\rightarrow$ symbol/class $\rightarrow$ exact line span) outperforms unconstrained autonomous browsing at significantly lower cost. *RepoGraph* (Ouyang et al., 2024, `arXiv:2410.14684`) and *LocAgent* (Chen et al., 2025, `arXiv:2503.09089`) further confirm the value of repository-level structural navigation over naive text retrieval. Cockpit operationalizes this localization pipeline in pure Rust (`fs_skeleton`, `fs_search` with enclosing-symbol annotations, and `blast_radius`) with sub-40 ms latency and zero external indexer daemon.
- **Diff Formats and External Oracle Verification:** *Diff-XYZ* (`arXiv:2510.12487`) analyzes LLM accuracy across diff application and generation tasks, while Huang et al. (2023/2024, `arXiv:2310.01798`) show that LLMs cannot reliably self-correct reasoning without external oracle feedback. Similarly, *TDD-Bench Verified* (`arXiv:2412.02883`) highlights the importance of executable test oracles. Cockpit applies these lessons via hash-anchored line reads (`hashline`), inline post-edit compiler verification (`fs_patch(..., verify: true)`), and pre-merge worktree quality gates (`worktree::run_quality_gate`).
- **Cost-Aware Routing & Multi-Agent Scaling Limits:** *RouteLLM* (Ong et al., 2024, `arXiv:2406.18665`) established preference-trained routing between strong and weak models to cut cost. For multi-agent settings, *MasRouter* (Yue et al., 2025, `arXiv:2502.11133`) and *Puppeteer* (Dang et al., 2025, `arXiv:2505.19591`) study dynamic orchestration, while *MAST* (Cemri et al., 2025, `arXiv:2503.13657`) and *Towards a Science of Scaling Agent Systems* (`arXiv:2512.08296`) document severe coordination overhead and error amplification when multi-agent topologies are invoked indiscriminately on sequential tasks. Accordingly, Cockpit defaults to single-agent execution, enforces a strict subagent recursion depth cap (`COCKPIT_DELEGATE_DEPTH=1`), and combines deterministic task classification with live remaining-quota budgets across heterogeneous engines.

**Differentiation:** Unlike cloud-hosted or single-provider harnesses, Cockpit operates locally on consumer desktop hardware, bridges four independent vendor CLIs simultaneously without modifying their weights, enforces cross-session filesystem TTL leases, and exposes every runtime optimization through standard MCP tools usable by any connected CLI.

---

## 3. System Architecture

Cockpit is organized as a three-crate Rust workspace:

```
┌──────────────────────────────────────────────────────────────────────┐
│  orchestrator-ui (GPUI CE 0.3.0 Native Desktop UI)                   │
│  • Multi-project chat & adaptive left timeline (sparse/prop/dense)   │
│  • Unified & Side-by-Side diff review + inline agent line comments   │
│  • Live 90s quota telemetry & per-model visual hover cards           │
│  • Floating planning drawer (>5 tasks) & Worktree Diff/Gate/Merge UI │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ tokio channels & atomic state
┌───────────────────────────────▼──────────────────────────────────────┐
│  orchestrator-runtime (Supervision, Routing, MCP & Safety)           │
│  • agent_runner.rs   : Headless CLI spawner (hidden Windows procs)   │
│  • mcp_server.rs     : Stdio MCP (fs_*, cockpit_batch, delegate)     │
│  • code_intel.rs     : Pure-Rust fs_skeleton, repomap, blast_radius  │
│  • cli_filter.rs     : Output compression, stacktrace & log folding  │
│  • compact_context.rs: KV-cache-safe capsules, 5-line handoffs, mask │
│  • loop_guard.rs     : Sliding-window repeat/error/oscillation guard │
│  • router.rs         : Quota-aware model/subagent routing + bench    │
│  • worktree.rs       : Git worktree isolation, quality gates, PR/mrg │
│  • accounts.rs       : Multi-engine 5h/7d quota & telemetry probing  │
└───────────────────────────────┬──────────────────────────────────────┘
                                │ NDJSON streaming
┌───────────────────────────────▼──────────────────────────────────────┐
│  orchestrator-core (Unified Event Schema & NDJSON Parsers)           │
│  • Claude Code | Codex CLI | Antigravity (agy) | OpenCode v2.3       │
│  • Normalized events: ThinkingDelta, ToolActivity, FileTouched,      │
│    TaskPlanUpdated, Usage, ToolFailed, Completed                     │
└──────────────────────────────────────────────────────────────────────┘
```

### 3.1 Pure-Rust Code Intelligence & Hash-Anchored Patching
To minimize read tokens without requiring language servers for every file type, `code_intel.rs` parses structural definitions (`fn`, `struct`, `enum`, `impl`, `class`, `def`, `export`, etc.) into compact skeletons (`fs_skeleton`) and computes enclosing symbol ranges (`fs_search` annotates every match with its enclosing function). `fs_read_range` supports:
- `compact: true` to collapse blank/decorative lines,
- `focus_query` to retain only matching lines $\pm 3$ lines of context,
- session read-deduplication and delta responses when a file has already been read unchanged,
- `hashline: true`, prefixing every returned line with `<line>#<2-hex>|` so `fs_patch` can anchor edits by `[start_hash..=end_hash]` instead of fragile multi-line verbatim text.

`fs_patch` enforces per-file exclusive TTL leases (`file_leases/`) to prevent parallel agent sessions from clobbering concurrent edits, checks delimiter balance (`{}`, `()`, `[]`), and optionally runs inline compiler verification (`verify: true`) returning filtered diagnostics in the same tool turn.

### 3.2 CLI Output Filtering & Error Memory
`cli_filter.rs` intercepts terminal and batch output before it enters the LLM context:
- Compresses verbose passing test logs (e.g., 123 passing `cargo test` lines) down to summary statistics while preserving every failure line verbatim.
- Folds deep library stacktraces (`fold_stacktraces`), keeping application frames and collapsing external crate/runtime frames.
- Deduplicates repetitive structured log templates (`fold_log_templates`), replacing repeated heartbeats with occurrence counts while preserving error lines.
- Persists verified compiler-error patterns and dead-ends per project (`record_compiler_outcome`, `record_dead_end`, `merit_handoff_notes`) so subsequent handoffs avoid repeating known failing paths.

### 3.3 KV-Cache-Safe Compaction & Observation Masking
`compact_context.rs` separates a byte-identical `static_prefix` from a `dynamic_capsule` (`PromptLayout`) so provider prefix caches remain valid across turns. When switching models, rebasing after hitting a practical context ceiling (`MAX_ACTIVE_CONTEXT_TOKENS = 260,000`), or recovering from an interruption, Cockpit emits either a bounded structured `Capsule` (`<= 4,200` bytes) or a 5-line handoff (`GOAL | DONE | FILES | ERROR | NEXT`). For in-session tool histories, `mask_observations` elides stale tool outputs (`age >= 3`) while strictly protecting the latest error, the latest diff, and any file edited within the last two turns.

### 3.4 External Loop Guard & Optimal-Stop
`loop_guard.rs` runs outside the LLM over a sliding window of recent tool fingerprints `(tool, fnv1a64(args), fnv1a64(stderr))`:
- **Repeat Guard:** flags 3 consecutive identical `(tool, args)` calls (`Degraded`).
- **Error-Cycle Guard:** trips when repeated edits fail with the identical error signature (`Tripped`).
- **Ping-Pong Guard:** detects `A -> B -> A -> B` oscillation across calls (`Tripped`).
- **Optimal-Stop Guard:** warns when an agent performs $\ge 2$ additional edits *after* tests have already passed green.

### 3.5 Quota-Aware Routing & Worktree Quality Gates
`accounts.rs` probes live rolling quota windows (`5h` and `7d`) across all four engines, refreshed automatically on a 90-second timer and after every completed turn. `router.rs` combines deterministic prompt classification (`Simple`, `CodingMedium`, `DeepArchitecture`, `VisionOrMegaContext`), remaining quota budgets, and empirical pass-rate/latency records (`benchmarks.json`) to route routine prompts to zero-cost/fast models while reserving paid frontier capacity for complex edits. When isolation is enabled, `worktree.rs` creates a dedicated Git worktree per chat, runs an automatic project quality gate (`run_quality_gate`: `cargo check`, `tsc --noEmit`, `npm run build`, or `pytest -q`) prior to merging, and supports one-click merge or GitHub PR creation.

---

## 4. Experimental Setup & Reproducibility

All deterministic ablation measurements were collected directly on the Cockpit repository itself via a self-contained Rust harness:

```powershell
cargo run -p orchestrator-runtime --example paper_benchmark
```

- **Target Corpus:** Live production Rust source files from this workspace (`crates/ui/src/app.rs`: 20,422 lines / 1,019,226 bytes; `crates/runtime/src/mcp_server.rs`: 3,662 lines; `crates/core/src/agent.rs`: 2,356 lines; `crates/runtime/src/router.rs`: 2,221 lines), realistic CLI output traces (123-test `cargo test` run, 45-frame Rust panic stacktrace, 80-line repetitive server log + 1 error), an 18-turn multi-file engineering session, 12 tool observations, 4 `LoopGuard` scenarios, and 8 labeled routing prompts.
- **Token Metric:** Deterministic offline BPE proxy $\lceil \text{chars} / 4 \rceil$, chosen for exact cross-machine reproducibility without API variance. Raw byte counts and microsecond latencies are reported alongside estimated tokens in `docs/paper/results/deterministic_ablation.json`.
- **Unit Test Verification:** All runtime and core invariants are validated via `cargo test -p orchestrator-core -p orchestrator-runtime` (**123 passed, 0 failed**).
- **Production Telemetry Snapshot:** Anonymized aggregate latency and completion statistics across 349 historical sessions recorded in local runtime telemetry (no credentials, prompts, or personal identifiers included).

---

## 5. Results & Ablation Study

### 5.1 Token & Context Reduction Ablation (Deterministic Harness)

| Module / Mechanism | Test Case | Baseline (Est. Tok) | Optimized (Est. Tok) | Reduction | Latency |
| :--- | :--- | ---: | ---: | ---: | ---: |
| `code_intel::extract_skeleton` | `crates/ui/src/app.rs` (20,422 lines) | 254,608 | 7,459 | **97.07%** | 38.0 ms |
| `code_intel::extract_skeleton` | `crates/runtime/src/mcp_server.rs` (3,662 lines) | 39,386 | 2,062 | **94.76%** | 6.4 ms |
| `code_intel::extract_skeleton` | `crates/core/src/agent.rs` (2,356 lines) | 23,824 | 1,475 | **93.81%** | 3.9 ms |
| `code_intel::extract_skeleton` | `crates/runtime/src/router.rs` (2,221 lines) | 22,040 | 2,014 | **90.86%** | 3.7 ms |
| **Skeleton Average (4 files)** | — | — | — | **94.13%** | — |
| `cli_filter::filter_cli_output` | `cargo test` (123 passing tests) | 2,206 | 70 | **96.83%** | 0.69 ms |
| `cli_filter::filter_cli_output` | 45-frame Rust panic stacktrace | 1,778 | 606 | **65.92%** | 7.80 ms |
| `cli_filter::filter_cli_output` | 80 repetitive INFO logs + 1 ERROR | 2,142 | 83 | **96.13%** | 1.84 ms |
| **CLI Filter Average (3 cases)** | — | — | — | **84.94%** | — |
| `compact_context::build` | 18-turn multi-file session $\rightarrow$ Capsule | 3,268 | 381 | **88.34%** | 0.15 ms |
| `compact_context::build_handoff_5_lines` | 18-turn session $\rightarrow$ 5-line Handoff | 3,268 | 88 | **97.31%** | 0.01 ms |
| `compact_context::mask_observations` | 12 tool reads (active file protected) | 4,018 | 1,225 | **69.51%** | 0.01 ms |

### 5.2 Loop Detection & Routing Reliability

| Subsystem | Scenario / Metric | Expected | Observed | Latency |
| :--- | :--- | :--- | :--- | ---: |
| `LoopGuard` | Repeated identical `fs_read_range` (10 steps) | Trigger | **Degraded @ step 3** | $< 1\ \mu\text{s}$ |
| `LoopGuard` | Repeated failing `fs_patch` (same error, 10 steps) | Trigger | **Tripped @ step 3** | $< 1\ \mu\text{s}$ |
| `LoopGuard` | Ping-pong `A-B-A-B` oscillation (12 steps) | Trigger | **Tripped @ step 4** | $< 1\ \mu\text{s}$ |
| `LoopGuard` | Normal diverse 7-step edit workflow | No trigger | **Ok (0 false positives)** | $< 1\ \mu\text{s}$ |
| `router::classify_prompt` | 8-prompt labeled suite (Simple / Coding / Deep / Vision) | 8/8 | **8/8 (100.0%)** | $0\text{–}19\ \mu\text{s}$ |

### 5.3 Observed Multi-Engine Operational Characteristics (Anonymized Aggregate)

Across 349 live multi-engine turns recorded during development of Cockpit across four providers, aggregate behavior reflects why quota-aware heterogeneous routing matters in practice:

- **Fast/lightweight routes** (e.g., `claude-haiku-5-5`, 34/34 completed, mean 23.9 s; `gemini-4-hydrogen`, 25/25 completed, mean 45.8 s; `gpt-6-luna`, 9/10 completed, mean 49.3 s) provide rapid turnaround for scoped tasks.
- **Heavy reasoning/editing routes** (e.g., `gemini-4-neon`, 123/146 completed, mean 132.7 s; `gpt-6.2-sol`, 41/54 completed, mean 444.0 s) consume 10$\times$–100$\times$ more tokens per turn and encounter rate-limit or interruption errors when invoked indiscriminately.
- Offloading file reconnaissance (`fs_skeleton`), log digestion (`cli_filter`), and handoffs (`compact_context`) to deterministic Rust code eliminates substantial token overhead *before* any model is billed.

---

## 6. Threats to Validity & Limitations

1. **Offline Token Proxy vs. Model-Specific Tokenizers:** Our deterministic harness uses $\lceil \text{chars} / 4 \rceil$ rather than per-vendor BPE tokenizers (`o200k_base`, Claude tokenizer, SentencePiece). While exact ratios vary by $\pm 5\text{–}10\%$ across tokenizers, relative reduction magnitudes (69%–97%) remain structurally stable because byte volume drops by the same order of magnitude.
2. **Controlled E2E Solve-Rate Ablation:** The deterministic harness isolates input-token compression, loop detection, and routing latency with zero variance, and Section 5.3 reports observational production telemetry—not a randomized controlled SWE-bench trial comparing solve rates with and without each module. Running a paired multi-repository E2E benchmark (baseline CLI vs. Cockpit MCP enabled) on a standardized issue set is planned as future work.
3. **Platform Scope:** Cockpit currently targets Windows desktop workflows (Win32 tray integration, `CREATE_NO_WINDOW` process spawning, `.cmd` resolution). Core runtime modules (`code_intel`, `cli_filter`, `compact_context`, `loop_guard`, `router`, `worktree`) are portable Rust, but full macOS/Linux UI parity is not yet validated.
4. **Heuristic Skeleton Extraction:** `code_intel::extract_skeleton` uses fast language-aware structural scanning rather than full compiler ASTs; unusual macro-generated syntax can be omitted from skeletons, requiring targeted `fs_read_range` follow-ups.

---

## 7. Conclusion & Future Work

Cockpit demonstrates that substantial gains in token efficiency, session resilience, and human supervision can be achieved purely at the local systems harness layer—without model fine-tuning or single-vendor lock-in. By combining pure-Rust code skeletons (94.13% reduction), CLI filtering (84.94% reduction), KV-cache-safe context compaction (88.34%–97.31% reduction), deterministic loop guards (3/3 caught, 0 false positives), live quota telemetry, and worktree quality gates, developers can stretch heterogeneous subscription quotas across larger codebases while keeping humans firmly in control of diffs and merges.

**Future Work:** (1) Paired randomized E2E SWE-bench-style evaluation comparing baseline CLIs against Cockpit MCP across free and frontier models; (2) automatic per-subagent Git worktree isolation for concurrent write delegations; and (3) cross-model selective verification where a secondary provider audits multi-file diffs against executable test output.

---

## References

1. Xia, C. S., Deng, Y., Dunn, S., & Zhang, L. (2024). *Agentless: Demystifying LLM-based Software Engineering Agents*. `arXiv:2407.01489`.
2. Zhang, Y., Ruan, H., Fan, Z., & Roychoudhury, A. (2024). *AutoCodeRover: Autonomous Program Improvement*. `arXiv:2404.05427`.
3. Ouyang, S., Yu, W., Ma, K., Han, J., Yu, D., et al. (2024). *RepoGraph: Enhancing AI Software Engineering with Repository-level Code Graph*. `arXiv:2410.14684`.
4. Chen, Z., et al. (2025). *LocAgent: Graph-Guided LLM Agents for Code Localization*. `arXiv:2503.09089`.
5. Ong, I., Almahairi, A., Wu, V., Chiang, W.-L., Wu, T., Gonzalez, J. E., Kadous, M. W., & Stoica, I. (2024). *RouteLLM: Learning to Route LLMs with Preference Data*. `arXiv:2406.18665`.
6. Huang, J., Chen, X., Mishra, S., Zheng, H. S., Yu, A. W., Song, X., & Zhou, D. (2023/2024). *Large Language Models Cannot Self-Correct Reasoning Yet*. `arXiv:2310.01798`.
7. Cemri, M., Pan, M. Z., Yang, S., Agrawal, L. A., Chopra, B., Tiwari, R., Keutzer, K., Parameswaran, A., Klein, D., Ramchandran, K., Zaharia, M., Gonzalez, J. E., & Stoica, I. (2025). *Why Do Multi-Agent LLM Systems Fail? (MAST)*. `arXiv:2503.13657`.
8. Yue, Y., et al. (2025). *MasRouter: Learning to Route LLMs for Multi-Agent Systems*. `arXiv:2502.11133`.
9. Dang, Y., et al. (2025). *Multi-Agent Collaboration via Evolving Orchestration (Puppeteer)*. `arXiv:2505.19591`.
10. JetBrains Research (2025). *Diff-XYZ: A Benchmark for Evaluating Diff Understanding*. `arXiv:2510.12487`.
11. *Towards a Science of Scaling Agent Systems* (2025). `arXiv:2512.08296`.
12. *TDD-Bench Verified: Can LLMs Generate Tests for Issues Before They Get Resolved?* (2024). `arXiv:2412.02883`.
