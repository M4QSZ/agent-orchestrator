// Pure data model, telemetry parsers, and estimators for Cockpit Performance Dashboard.
// Shared by the browser UI (web/performance.js), local preview API, and Node unit tests.

export const REPORT_SNAPSHOT = {
  versionRange: "v0.1.0 -> v0.2.176",
  latestVersion: "v0.2.176",
  periodStart: "2026-11-28",
  periodEnd: "2026-12-25",
  weekStart: "2026-12-18",
  totalCommits: 428,
  totalTags: 174,
  weekCommits: 100,
  weekReleases: 50,
  platforms: ["Windows", "macOS", "Linux", "Android", "iOS"],
  headlines: [
    {
      id: "kv-cache",
      value: "92.7%",
      delta: "4.36B tok",
      tone: "ok",
      label: { es: "Acierto en KV-Cache", en: "KV-Cache hit rate" },
      detail: {
        es: "4,363M tokens reutilizados en 3,028 eventos (91.1% en 7d)",
        en: "4,363M cached tokens across 3,028 events (91.1% over 7d)",
      },
    },
    {
      id: "mcp-ram",
      value: "-81%",
      delta: "360 -> 66.5 MB",
      tone: "ok",
      label: { es: "RAM en puentes MCP", en: "MCP bridge memory" },
      detail: {
        es: "De 32 procesos cockpit-mcp a 9 (19.7 MB privados) + 7 exec",
        en: "Down from 32 cockpit-mcp processes to 9 (19.7 MB private) + 7 exec",
      },
    },
    {
      id: "cli-comp",
      value: "99.2%",
      delta: "6.31M tok",
      tone: "ok",
      label: { es: "Compresión determinista", en: "Deterministic compression" },
      detail: {
        es: "25.43 MB reducidos a 206.1 KB entre shims CLI, dedup y skeleton",
        en: "25.43 MB reduced to 206.1 KB across CLI shims, dedup and skeleton",
      },
    },
    {
      id: "ui-stalls",
      value: "0",
      delta: "vs 11,458 ms",
      tone: "ok",
      label: { es: "Bloqueos UI en sesión activa", en: "UI stalls in active session" },
      detail: {
        es: "Ticker único 125 ms, trust asíncrono y persistencia SQLite WAL",
        en: "Unified 125 ms ticker, async trust and SQLite WAL persistence",
      },
    },
  ],
  beforeAfter: [
    {
      id: "ui-ram",
      category: "runtime",
      label: { es: "RAM UI principal (Cockpit.exe)", en: "Main UI memory (Cockpit.exe)" },
      beforeText: "259.5 MB / 64 hilos",
      beforeTextEn: "259.5 MB / 64 threads",
      afterText: "188.7 MB (151.4 WS) / 52 hilos",
      afterTextEn: "188.7 MB (151.4 WS) / 52 threads",
      delta: "-27% RAM",
      beforeNum: 259.5,
      afterNum: 188.7,
    },
    {
      id: "mcp-ram",
      category: "runtime",
      label: { es: "RAM procesos puente MCP", en: "MCP bridge processes memory" },
      beforeText: "32 procesos (~360 MB WS)",
      beforeTextEn: "32 processes (~360 MB WS)",
      afterText: "9 mcp (66.5 MB WS) + 7 exec (4.4 MB)",
      afterTextEn: "9 mcp (66.5 MB WS) + 7 exec (4.4 MB)",
      delta: "-81% WS",
      beforeNum: 360,
      afterNum: 66.5,
    },
    {
      id: "shim-bin",
      category: "runtime",
      label: { es: "Tamaño binario auxiliar (shim / exec)", en: "Helper binary size (shim / exec)" },
      beforeText: "28.01 MB (cockpit-mcp como stub)",
      beforeTextEn: "28.01 MB (cockpit-mcp as stub)",
      afterText: "0.40 MB shim / 0.33 MB exec",
      afterTextEn: "0.40 MB shim / 0.33 MB exec",
      delta: "-98.6%",
      beforeNum: 28.01,
      afterNum: 0.4,
    },
    {
      id: "ui-redraws",
      category: "ui",
      label: { es: "Redraws UI por cada 10 s en streaming", en: "UI redraws per 10 s while streaming" },
      beforeText: "280-442 / 10s (picos 18,179 ms)",
      beforeTextEn: "280-442 / 10s (18,179 ms spikes)",
      afterText: "~80 / 10s (ticker 125 ms + coalescing)",
      afterTextEn: "~80 / 10s (125 ms ticker + coalescing)",
      delta: "-78% redraws",
      beforeNum: 360,
      afterNum: 80,
    },
    {
      id: "disk-updates",
      category: "disk",
      label: { es: "Residuos OTA en updates/", en: "OTA leftovers in updates/" },
      beforeText: "245.36 MB acumulados",
      beforeTextEn: "245.36 MB accumulated",
      afterText: "0.15 MB (purga automática 60 s)",
      afterTextEn: "0.15 MB (auto-purge after 60 s)",
      delta: "-99.9%",
      beforeNum: 245.36,
      afterNum: 0.15,
    },
    {
      id: "disk-usage-log",
      category: "disk",
      label: { es: "Tamaño de usage_events.jsonl", en: "usage_events.jsonl log size" },
      beforeText: "5.70 MB sin rotación",
      beforeTextEn: "5.70 MB unrotated",
      afterText: "0.81 MB (rotación y WAL activo)",
      afterTextEn: "0.81 MB (rotation and WAL active)",
      delta: "-86%",
      beforeNum: 5.7,
      afterNum: 0.81,
    },
    {
      id: "mobile-latency",
      category: "mobile",
      label: { es: "Latencia móvil <-> PC (LAN / 4G)", en: "Mobile <-> PC latency (LAN / 4G)" },
      beforeText: "Hasta 20,000 ms + probe LAN 1,800 ms",
      beforeTextEn: "Up to 20,000 ms + 1,800 ms LAN probe",
      afterText: "5-25 ms LAN / 40-150 ms 4G (flume)",
      afterTextEn: "5-25 ms LAN / 40-150 ms 4G (flume)",
      delta: "~100x menor",
      deltaEn: "~100x lower",
      beforeNum: 1800,
      afterNum: 20,
    },
  ],
  tokenBreakdown: {
    kvOverallPct: 92.7,
    kv7dPct: 91.1,
    cachedTokens: 4363655444,
    uncachedInputTokens: 341900177,
    cachedTokens7d: 2916768201,
    eventsTotal: 3028,
    events7d: 510,
    schemaTaxReductionPct: 90,
    codeModeToolsCount: 2,
    codeModeMaxTokens: 350,
    promptFixes: [
      {
        id: "math-music-fp",
        saved: "~350 tok / chat",
        label: { es: "Falso positivo [Math-Music-Lab-Ready] eliminado", en: "Removed [Math-Music-Lab-Ready] false positive" },
        detail: { es: "Se inyectaba en 100% de Turno 1 sin relación con música o mates", en: "Was injected on 100% of Turn 1 chats outside math or music" },
      },
      {
        id: "prefix-order",
        saved: "92.7% hit",
        label: { es: "Orden canónico STATIC -> DYNAMIC -> USER_REQUEST", en: "Canonical STATIC -> DYNAMIC -> USER_REQUEST order" },
        detail: { es: "Evita romper el prefijo KV-cache entre turnos consecutivos", en: "Prevents KV-cache prefix invalidation across consecutive turns" },
      },
      {
        id: "spill-codemode",
        saved: "0% pérdida",
        savedEn: "0% loss",
        label: { es: "@spill:<id> sin pérdida en Code Mode", en: "Lossless @spill:<id> in Code Mode" },
        detail: { es: "Reemplaza el truncado duro de 8 KB y deduplica [Parallel sessions]", en: "Replaces hard 8 KB truncation and deduplicates [Parallel sessions]" },
      },
      {
        id: "remote-marker",
        saved: "~15 tok / turno",
        savedEn: "~15 tok / turn",
        label: { es: "Sin prefijo [Android · <uuid>] en prompts", en: "No [Android · <uuid>] marker in prompts" },
        detail: { es: "Deduplicación O(1) en memoria en lugar de contaminar el prompt", en: "In-memory O(1) deduplication instead of injecting markers" },
      },
      {
        id: "fs-graph",
        saved: "$0 / 0 tok",
        label: { es: "fs_graph, fs_fast_context, fs_skeleton y fs_read_range", en: "fs_graph, fs_fast_context, fs_skeleton and fs_read_range" },
        detail: { es: "Grafo de imports + Git co-change en Rust puro sin inflar tools/list", en: "Import graph + Git co-change in pure Rust with zero tools/list bloat" },
      },
    ],
    compressionSources: [
      {
        source: "cli_shim",
        runs: 68,
        rawBytes: 25269604,
        keptBytes: 203190,
        tokensSaved: 6266630,
        note: { es: "git, cargo, npm, go, ruff, eslint, mypy, pyright, biome", en: "git, cargo, npm, go, ruff, eslint, mypy, pyright, biome" },
      },
      {
        source: "read_dedup",
        runs: 6,
        rawBytes: 130988,
        keptBytes: 660,
        tokensSaved: 32580,
        note: { es: "Evita reenviar rangos de archivo ya presentes en contexto", en: "Skips resending file ranges already present in context" },
      },
      {
        source: "fs_skeleton",
        runs: 2,
        rawBytes: 27003,
        keptBytes: 2266,
        tokensSaved: 6184,
        note: { es: "Solo firmas y estructura de símbolos en 20+ lenguajes", en: "Signatures and symbol outlines across 20+ languages" },
      },
    ],
  },
  phases: [
    {
      id: "phase-1",
      range: "2026-11-28 -> 2026-12-08",
      tags: "v0.1.0 -> v0.2.5",
      title: { es: "Fundación y motor base", en: "Foundation and core engine" },
      summary: {
        es: "Lanzamiento Rust + GPUI CE 0.3.0, compact_context Nivel A+B, cli_filter, code_intel, loop_guard, split_store + bg_persist, Relay 4G ckpt2 y fix de deadlocks/freezes de arranque en macOS.",
        en: "Rust + GPUI CE 0.3.0 launch, Level A+B compact_context, cli_filter, code_intel, loop_guard, split_store + bg_persist, ckpt2 4G relay and macOS startup freeze fixes.",
      },
      commits: ["b2e0530", "f4774dc", "c0eff53", "eb34a64", "a63dfed", "822f02a", "19d5bec"],
    },
    {
      id: "phase-2",
      range: "2026-12-09 -> 2026-12-13",
      tags: "v0.2.6 -> v0.2.109",
      title: { es: "GPU Liquid Glass, aislamiento de frames y escala multi-OS", en: "GPU Liquid Glass, frame isolation and multi-OS scale" },
      summary: {
        es: "Empaquetado nativo iOS .ipa, aislamiento de ticks GPU/audio, caché Retina thumb_cache.rs, thinking_ripple zero-alloc, sistema unificado Soft Duotone y aceleración de first paint.",
        en: "Native iOS .ipa packaging, isolated GPU/audio ticks, Retina thumb_cache.rs, zero-alloc thinking_ripple, unified Soft Duotone system and faster first paint.",
      },
      commits: ["15de4f9", "57b2383", "e0a01e5", "7bee616", "b02ebe1", "684500d", "b6c9486", "c3cbc2a"],
    },
    {
      id: "phase-3",
      range: "2026-12-14 -> 2026-12-17",
      tags: "v0.2.110 -> v0.2.125",
      title: { es: "Cloudflare Code Mode y Zero-Spawn MCP", en: "Cloudflare Code Mode and Zero-Spawn MCP" },
      summary: {
        es: "Code Mode (cockpit_search + cockpit_execute, >90% menos schema tax), COCKPIT_MCP_GATE zero-spawn, binario headless cockpit-mcp, stickiness KV-cache y puentes Auto-Lean.",
        en: "Code Mode (cockpit_search + cockpit_execute, >90% less schema tax), COCKPIT_MCP_GATE zero-spawn, headless cockpit-mcp binary, KV-cache stickiness and Auto-Lean bridges.",
      },
      commits: ["bbcfb49", "38b054a", "c67e8cc", "ca245ac"],
    },
    {
      id: "phase-4",
      range: "2026-12-18 -> 2026-12-25",
      tags: "v0.2.126 -> v0.2.176",
      title: { es: "Auditoría profunda, fs_graph, shims 0.4 MB y latencia sub-50 ms", en: "Deep audit, fs_graph, 0.4 MB shims and sub-50 ms latency" },
      summary: {
        es: "SQLite WAL-only, shims nativos de 0.40 MB (99.2% compresión), fs_graph en Rust, orden estricto KV-cache (92.7%), canal flume + long-poll móvil, ticker único 125 ms y logos/animaciones nativas en Android e iOS.",
        en: "WAL-only SQLite, 0.40 MB native shims (99.2% compression), Rust fs_graph, strict KV-cache ordering (92.7%), flume channel + mobile long-poll, unified 125 ms ticker and native brand/motion on Android and iOS.",
      },
      commits: ["cfef01d", "ce45f62", "601327a", "22d1191", "fd4acd0", "HEAD"],
    },
  ],
  weeklyCommits: [
    {
      date: "2026-12-25",
      commit: "HEAD",
      tag: "v0.2.176",
      area: "mobile",
      es: "Ticker único 125 ms (sin timer duplicado de timeline), coalescing 66/50 ms, trust asíncrono, eliminación de [Android · <uuid>], logos IA reales y animaciones Cockpit en Android e iOS.",
      en: "Unified 125 ms ticker (no duplicate timeline timer), 66/50 ms coalescing, async trust, [Android · <uuid>] removal, real AI brand logos and Cockpit motion on Android and iOS.",
    },
    {
      date: "2026-12-25",
      commit: "fd4acd0",
      tag: "v0.2.175",
      area: "mobile",
      es: "Fix de compilación Android/iOS para release verde en las 5 plataformas.",
      en: "Android/iOS build fix achieving green releases across all 5 platforms.",
    },
    {
      date: "2026-12-25",
      commit: "22d1191",
      tag: "v0.2.174",
      area: "tokens",
      es: "Crate cockpit-cli-shims (0.40 MB / 0.33 MB), fs_graph en Rust puro ($0), orden STATIC -> DYNAMIC -> USER_REQUEST, canal flume + long-poll /v1/state?wait=0..10 y shims go/eslint/ruff/mypy/pyright/biome.",
      en: "Lightweight cockpit-cli-shims crate (0.40 MB / 0.33 MB), pure-Rust fs_graph ($0), STATIC -> DYNAMIC -> USER_REQUEST ordering, flume + /v1/state?wait=0..10 long-poll and extra linters/build shims.",
    },
    {
      date: "2026-12-25",
      commit: "601327a",
      tag: "v0.2.173",
      area: "tokens",
      es: "Predictivo bilingüe EN/ES en Desktop/Android/iOS (archivos recientes, aislamiento por proyecto, gating count >= 2) y blindaje de cockpit_diff_radar + Suite-IPC.",
      en: "Bilingual EN/ES predictor across Desktop/Android/iOS (recent files, project isolation, count >= 2 gating) and hardened cockpit_diff_radar + Suite-IPC.",
    },
    {
      date: "2026-12-25",
      commit: "ce45f62",
      tag: "v0.2.172",
      area: "perf",
      es: "Sync atómica OTA de cockpit-mcp y cockpit-shim.exe, fix FILE_TYPE_DISK en PowerShell 5.1 (reactiva compresión 99.2%) y purga automática de updates/v* tras 60 s.",
      en: "Atomic OTA sync for cockpit-mcp and cockpit-shim.exe, PowerShell 5.1 FILE_TYPE_DISK fix (restoring 99.2% compression) and 60 s auto-purge of updates/v*.",
    },
    {
      date: "2026-12-24",
      commit: "cfef01d",
      tag: "v0.2.170",
      area: "perf",
      es: "Pase cross-platform: SQLite WAL-only, VPN dormido 15 min, wake-lock refcounted, diffs StyledText (1 div/línea), purga automática de logs, fin del falso positivo [Math-Music-Lab] (-350 tok/chat) y @spill:<id> sin pérdida.",
      en: "Cross-platform pass: WAL-only SQLite, 15 min idle VPN monitor, refcounted wake-lock, StyledText diffs (1 div/line), log auto-cleanup, [Math-Music-Lab] leak fix (-350 tok/chat) and lossless @spill:<id>.",
    },
    {
      date: "2026-12-24",
      commit: "8663563",
      tag: "v0.2.168",
      area: "perf",
      es: "Ajuste fino de RAM/CPU/disco y failover multi-salto de subagentes.",
      en: "RAM/CPU/disk tuning and multi-hop subagent failover.",
    },
    {
      date: "2026-12-24",
      commit: "e202d0b",
      tag: "v0.2.167",
      area: "perf",
      es: "Predicciones zero-freeze, panel responsive con auto-colapso y Guiar sin pérdida.",
      en: "Zero-freeze predictions, auto-collapsing responsive panel and lossless Steer.",
    },
    {
      date: "2026-12-24",
      commit: "e63c72b",
      tag: "v0.2.166",
      area: "tokens",
      es: "Pools HTTP compartidos, gzip y long-poll /v1/events, esfuerzo adaptativo y soporte Anthropic 1h KV-cache.",
      en: "Shared HTTP pools, gzip and /v1/events long-poll, adaptive effort and Anthropic 1h KV-cache support.",
    },
    {
      date: "2026-12-24",
      commit: "a92e8bf",
      tag: "v0.2.165",
      area: "perf",
      es: "Pase cross-OS (Desktop + Android + iOS) de rendimiento y optimización de tokens.",
      en: "Cross-OS (Desktop + Android + iOS) performance and token optimization pass.",
    },
    {
      date: "2026-12-24",
      commit: "b314c79",
      tag: "v0.2.163",
      area: "perf",
      es: "Reducción de RAM, aceleración de UI/runtime y mejoras del chat predictivo.",
      en: "Lower RAM footprint, faster UI/runtime and predictive chat upgrades.",
    },
    {
      date: "2026-12-24",
      commit: "13f25bb",
      tag: "v0.2.160",
      area: "tokens",
      es: "IPC nativo cockpit_suite_live y supresión de redundancia MCP en Suite-IPC.",
      en: "Native cockpit_suite_live IPC and removal of redundant MCP hints.",
    },
    {
      date: "2026-12-24",
      commit: "6948bca",
      tag: "v0.2.159",
      area: "perf",
      es: "Empaquetado de binario headless cockpit-mcp y endurecimiento de CLI shims.",
      en: "Headless cockpit-mcp binary packaging and CLI shim hardening.",
    },
    {
      date: "2026-12-24",
      commit: "ad319ed",
      tag: "v0.2.158",
      area: "perf",
      es: "Optimización integral de I/O del runtime, cachés, despacho MCP y persistencia UI.",
      en: "Runtime I/O, caches, MCP dispatch and UI persistence overhaul.",
    },
    {
      date: "2026-12-23",
      commit: "aa0cc12",
      tag: "v0.2.157",
      area: "tokens",
      es: "Optimización de daemon/UI y corrección de stop-2x3 / KV-cache.",
      en: "Daemon/UI optimization and stop-2x3 / KV-cache fix.",
    },
    {
      date: "2026-12-21",
      commit: "e3fa223",
      tag: "v0.2.154",
      area: "tokens",
      es: "Unificación de descubrimiento/sync de skills y hints MCP compactos por motor.",
      en: "Unified skill discovery/sync and compact per-engine MCP hints.",
    },
    {
      date: "2026-12-20",
      commit: "de6636f",
      tag: "v0.2.148",
      area: "perf",
      es: "Estabiliza animaciones UI/tray/anillos y corta stalls durante streaming.",
      en: "Stabilizes UI/tray/ring animations and cuts streaming stalls.",
    },
    {
      date: "2026-12-20",
      commit: "bbe569b",
      tag: "v0.2.145",
      area: "tokens",
      es: "Perfil MCP read-only consciente del modo de espacio y auditoría de sesiones.",
      en: "Space-aware read-only MCP profile and session auditing.",
    },
    {
      date: "2026-12-19",
      commit: "a739d77",
      tag: "v0.2.138",
      area: "tokens",
      es: "Reduce chatter de polling y overhead de prompts de continuación en Modo Persistente.",
      en: "Cuts polling chatter and continuation prompt overhead in Persistent Mode.",
    },
    {
      date: "2026-12-19",
      commit: "a96a4af",
      tag: "v0.2.133",
      area: "perf",
      es: "Elimina freeze de arranque en Windows/macOS/Linux.",
      en: "Eliminates startup freeze across Windows, macOS and Linux.",
    },
    {
      date: "2026-12-19",
      commit: "c56af5e",
      tag: "v0.2.129",
      area: "perf",
      es: "Elimina congelamientos al cerrar/actualizar app y añade hub VPN por CLI.",
      en: "Removes close/update freezes and adds CLI VPN hub.",
    },
    {
      date: "2026-12-19",
      commit: "24b2d61",
      tag: "v0.2.127",
      area: "perf",
      es: "Persistencia de workspace no bloqueante (bg_persist), SQLite y subagentes Code Mode.",
      en: "Non-blocking workspace persistence (bg_persist), SQLite and Code Mode subagents.",
    },
  ],
};

function parseJsonLines(text) {
  if (!text || typeof text !== "string") return [];
  const rows = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line[0] !== "{") continue;
    try {
      rows.push(JSON.parse(line));
    } catch {
      // Ignore partial or malformed lines.
    }
  }
  return rows;
}

export function summarizeUsageJsonl(text, nowEpochSec = Math.floor(Date.now() / 1000)) {
  const rows = parseJsonLines(text);
  const cutoff7d = nowEpochSec - 7 * 86400;
  let totalInput = 0;
  let totalCache = 0;
  let totalOutput = 0;
  let totalThinking = 0;
  let totalCostUsd = 0;
  let events7d = 0;
  let input7d = 0;
  let cache7d = 0;
  const byModel = new Map();

  for (const r of rows) {
    const inp = Math.max(0, Number(r.input) || 0);
    const cache = Math.max(0, Number(r.cache) || 0);
    const out = Math.max(0, Number(r.output) || 0);
    const think = Math.max(0, Number(r.thinking) || 0);
    const cost = Math.max(0, Number(r.api_cost_usd) || 0);
    const ts = Number(r.ts_utc) || 0;

    totalInput += inp;
    totalCache += cache;
    totalOutput += out;
    totalThinking += think;
    totalCostUsd += cost;

    if (ts >= cutoff7d) {
      events7d += 1;
      input7d += inp;
      cache7d += cache;
    }

    const key = String(r.model_key || "Unknown").replace(/\u00C2\u00B7/g, "·");
    const acc = byModel.get(key) || { model: key, events: 0, input: 0, cache: 0, output: 0, costUsd: 0 };
    acc.events += 1;
    acc.input += inp;
    acc.cache += cache;
    acc.output += out;
    acc.costUsd += cost;
    byModel.set(key, acc);
  }

  const denomAll = totalInput + totalCache;
  const denom7d = input7d + cache7d;
  const models = [...byModel.values()]
    .map(m => ({
      ...m,
      hitPct: m.input + m.cache > 0 ? (m.cache / (m.input + m.cache)) * 100 : 0,
    }))
    .sort((a, b) => (b.cache + b.input) - (a.cache + a.input))
    .slice(0, 8);

  return {
    events: rows.length,
    events7d,
    totalInput,
    totalCache,
    totalOutput,
    totalThinking,
    totalCostUsd,
    hitPct: denomAll > 0 ? (totalCache / denomAll) * 100 : 0,
    hitPct7d: denom7d > 0 ? (cache7d / denom7d) * 100 : 0,
    models,
  };
}

export function summarizeTelemetryJsonl(text) {
  const rows = parseJsonLines(text);
  const bySource = new Map();
  let totalRawBytes = 0;
  let totalKeptBytes = 0;
  let totalTokensSaved = 0;
  let savingRuns = 0;
  let toolRuns = 0;
  let toolOk = 0;
  const toolLatencies = [];
  const jankSamples = [];

  for (const r of rows) {
    if (r.kind === "token_saving") {
      const src = String(r.source || "other");
      const raw = Math.max(0, Number(r.raw_bytes) || 0);
      const kept = Math.max(0, Number(r.kept_bytes) || 0);
      const saved = Math.max(0, Number(r.est_tokens_saved) || 0);
      savingRuns += 1;
      totalRawBytes += raw;
      totalKeptBytes += kept;
      totalTokensSaved += saved;
      const acc = bySource.get(src) || { source: src, runs: 0, rawBytes: 0, keptBytes: 0, tokensSaved: 0 };
      acc.runs += 1;
      acc.rawBytes += raw;
      acc.keptBytes += kept;
      acc.tokensSaved += saved;
      bySource.set(src, acc);
    } else if (r.kind === "ui_jank") {
      jankSamples.push({
        ts: Number(r.ts_utc) || 0,
        slowFrames: Number(r.slow_frames) || 0,
        maxFrameMs: Number(r.max_frame_ms) || 0,
        redraws10s: Number(r.redraws_10s) || 0,
      });
    } else if (r.kind === "tool_run") {
      toolRuns += 1;
      if (r.ok !== false) toolOk += 1;
      const lat = Number(r.latency_ms);
      if (Number.isFinite(lat) && lat >= 0) toolLatencies.push(lat);
    }
  }

  toolLatencies.sort((a, b) => a - b);
  const medianToolMs = toolLatencies.length ? toolLatencies[Math.floor(toolLatencies.length / 2)] : 0;
  const recentJank = jankSamples.slice(-40);
  const avgRedraws10s = recentJank.length
    ? recentJank.reduce((sum, s) => sum + s.redraws10s, 0) / recentJank.length
    : 0;
  const maxFrameMsRecent = recentJank.length
    ? Math.max(...recentJank.map(s => s.maxFrameMs))
    : 0;

  return {
    savingRuns,
    totalRawBytes,
    totalKeptBytes,
    totalTokensSaved,
    compressionPct: totalRawBytes > 0 ? ((totalRawBytes - totalKeptBytes) / totalRawBytes) * 100 : 0,
    sources: [...bySource.values()].sort((a, b) => b.tokensSaved - a.tokensSaved),
    toolRuns,
    toolOkPct: toolRuns > 0 ? (toolOk / toolRuns) * 100 : 0,
    medianToolMs,
    jankCount: jankSamples.length,
    avgRedraws10s,
    maxFrameMsRecent,
    recentJank,
  };
}

export function summarizeStallsJsonl(text, nowMs = Date.now()) {
  const rows = parseJsonLines(text);
  const cutoff24h = nowMs - 86400 * 1000;
  let maxStallMs = 0;
  let last24h = 0;
  for (const r of rows) {
    const ms = Math.max(0, Number(r.stall_ms) || 0);
    if (ms > maxStallMs) maxStallMs = ms;
    const parsedTs = Date.parse(String(r.ts || ""));
    if (Number.isFinite(parsedTs) && parsedTs >= cutoff24h) last24h += 1;
  }
  return {
    total: rows.length,
    last24h,
    maxStallMs,
    recent: rows.slice(-6).reverse().map(r => ({
      ts: String(r.ts || ""),
      source: String(r.source || "unknown"),
      stallMs: Math.max(0, Number(r.stall_ms) || 0),
      runningThreads: Number(r.running_threads) || 0,
    })),
  };
}

export function estimateMonthlySavings({
  turnsPerDay = 60,
  cliRunsPerDay = 25,
  avgPromptTokens = 18000,
  cacheHitPct = 92,
}) {
  const days = 30;
  const turns = Math.max(1, Number(turnsPerDay) || 1);
  const cli = Math.max(0, Number(cliRunsPerDay) || 0);
  const prompt = Math.max(1000, Number(avgPromptTokens) || 1000);
  const hit = Math.min(98, Math.max(0, Number(cacheHitPct) || 0)) / 100;

  // Code Mode avoids ~14,500 tokens of full MCP tool schema tax per fresh context (~12% of turns).
  const freshContextsPerMonth = Math.max(1, Math.round(turns * days * 0.12));
  const schemaTaxSaved = freshContextsPerMonth * 14500;

  // Conservative 12,000 tokens saved per compressed CLI run (production average was ~92k).
  const cliTokensSaved = cli * days * 12000;

  // KV-Cache reuse across monthly input volume.
  const monthlyInputVolume = turns * days * prompt;
  const kvTokensCached = Math.round(monthlyInputVolume * hit);

  // Reference savings assuming $3 / 1M uncached input and 90% cached discount.
  const inputSavingsUsd = ((schemaTaxSaved + cliTokensSaved) / 1_000_000) * 3.0 + (kvTokensCached / 1_000_000) * 2.7;

  return {
    monthlyTurns: turns * days,
    schemaTaxSaved,
    cliTokensSaved,
    kvTokensCached,
    totalTokensAvoidedOrCached: schemaTaxSaved + cliTokensSaved + kvTokensCached,
    estimatedMonthlyUsd: inputSavingsUsd,
  };
}

export function formatCompactNumber(value) {
  const n = Number(value) || 0;
  const abs = Math.abs(n);
  if (abs >= 1e9) return (n / 1e9).toFixed(2) + "B";
  if (abs >= 1e6) return (n / 1e6).toFixed(2) + "M";
  if (abs >= 1e3) return (n / 1e3).toFixed(1) + "k";
  return String(Math.round(n));
}

export function formatBytes(bytes) {
  const b = Math.max(0, Number(bytes) || 0);
  if (b >= 1024 * 1024 * 1024) return (b / (1024 * 1024 * 1024)).toFixed(2) + " GB";
  if (b >= 1024 * 1024) return (b / (1024 * 1024)).toFixed(2) + " MB";
  if (b >= 1024) return (b / 1024).toFixed(1) + " KB";
  return Math.round(b) + " B";
}

export function formatPct(value, digits = 1) {
  const n = Number(value);
  if (!Number.isFinite(n)) return "0.0%";
  return n.toFixed(digits) + "%";
}
