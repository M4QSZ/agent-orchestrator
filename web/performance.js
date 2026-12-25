import {
  REPORT_SNAPSHOT,
  estimateMonthlySavings,
  formatBytes,
  formatCompactNumber,
  formatPct,
  summarizeStallsJsonl,
  summarizeTelemetryJsonl,
  summarizeUsageJsonl,
} from "./performance_logic.mjs";

const LANG_KEY = "cockpit_web_lang_v1";
const THEME_KEY = "cockpit_perf_theme_v1";

const STRINGS = {
  es: {
    skip: "Saltar al contenido",
    nav: "Navegación",
    navHome: "Inicio",
    navPerf: "Rendimiento",
    language: "Idioma",
    themeToLight: "Tema claro",
    themeToDark: "Tema oscuro",
    pageTitle: "Rendimiento y ahorro de tokens",
    pageSub: "Métricas reales de producción medidas en Windows, macOS, Linux, Android e iOS, junto con lectura local en vivo de tu equipo.",
    tabListLabel: "Secciones de rendimiento",
    tabOverview: "Resumen",
    tabTokens: "Tokens y caché",
    tabRuntime: "Sistema y UI",
    tabTimeline: "Evolución",
    tabLive: "Este PC",
    beforeAfterTitle: "Antes frente a v0.2.176",
    beforeAfterSub: "Comparativa escalada sobre baseline auditado en producción.",
    beforeTag: "Antes",
    afterTag: "Ahora",
    tokenImpactTitle: "Impacto en tokens y caché",
    tokenImpactSub: "Reutilización de prefijo KV-Cache y compresión determinista en local.",
    kvGlobalLabel: "KV-Cache global (3,028 eventos)",
    cachedLabel: "Cacheados",
    uncachedLabel: "Sin caché",
    kv7dLabel: "Últimos 7 días",
    schemaTaxTitle: "Impuesto de esquemas MCP (Code Mode)",
    schemaTaxSub: "Solo 2 herramientas en tools/list (<=350 tokens) frente a decenas de miles en modo full.",
    compressionTableTitle: "Compresión determinista medida",
    compressionTableSub: "25.43 MB de salida cruda filtrados a 206.1 KB antes de entrar al contexto del modelo.",
    capCompression: "Ahorro real por fuente (telemetry.jsonl)",
    colSource: "Fuente",
    colRuns: "Ejecuciones",
    colBytes: "Bytes crudos -> conservados",
    colSaved: "Tokens ahorrados",
    hygieneTitle: "Higiene de prompts y navegación $0",
    hygieneSub: "Cambios estructurales que mantienen el prefijo estable y reducen el schema tax MCP.",
    estimatorTitle: "Calculadora de ahorro mensual",
    estimatorSub: "Ajusta tu volumen diario para estimar tokens cacheados, compresión CLI y ahorro aproximado frente a entrada sin caché ($3 / 1M tok).",
    estTurns: "Turnos por día",
    estCli: "Comandos CLI por día (git, cargo, npm)",
    estPrompt: "Contexto medio por turno (tokens)",
    estHit: "Tasa KV-Cache",
    estOutKv: "Tokens cacheados / mes",
    estOutCli: "Tokens comprimidos CLI / mes",
    estOutSchema: "Schema tax evitado / mes",
    estOutUsd: "Ahorro estimado / mes",
    runtimeTableTitle: "Auditoría completa de CPU, RAM, disco y latencia",
    runtimeTableSub: "Comparación directa entre el baseline auditado y el estado actual en v0.2.175 y v0.2.176.",
    capRuntime: "Métricas verificadas en producción",
    colMetric: "Métrica",
    colBefore: "Antes (baseline)",
    colAfter: "Ahora (v0.2.176)",
    colImprovement: "Mejora",
    desktopArchTitle: "Arquitectura fluida en escritorio",
    desktopArchBody: "Un único SharedAnimTicker a 125 ms gobierna spinners, ondas y barras sin timers duplicados. El coalescing de eventos (66/50 ms) y la comprobación asíncrona de confianza del workspace mantienen el hilo principal libre de bloqueos en Windows, macOS y Linux.",
    mobileLatencyTitle: "Sincronización móvil sin polling ocioso",
    mobileLatencyBody: "Android e iOS despiertan al instante vía canal flume y long-poll en /v1/state?wait=0..10 y /v1/events?wait=25. El resultado pasa de esperas de hasta 20 s a 5-25 ms en Wi-Fi local y 40-150 ms en 4G.",
    phasesTitle: "Cuatro fases desde v0.1.0 hasta v0.2.176",
    phasesSub: "428 commits y 174 tags publicados entre el 28 de noviembre y el 25 de diciembre de 2026.",
    weeklyTitle: "Hitos de la última semana (v0.2.126 -> v0.2.176)",
    weeklySub: "Filtra por área o busca por palabra clave, commit o versión.",
    filterArea: "Filtrar por área",
    areaAll: "Todo",
    areaPerf: "Rendimiento",
    areaTokens: "Tokens",
    areaMobile: "Móvil",
    searchCommits: "Buscar en historial",
    searchPlaceholder: "Buscar commit, tag o mejora...",
    capWeekly: "Commits verificados de rendimiento, tokens y móvil",
    colTag: "Versión",
    colDate: "Fecha",
    colCommit: "Commit",
    colArea: "Área",
    colChange: "Mejora concreta",
    noMatches: "Sin coincidencias para este filtro.",
    autoRefresh: "Auto-actualizar (10 s)",
    refreshNow: "Actualizar",
    loadFilesBtn: "Cargar JSONL locales",
    liveChecking: "Comprobando telemetría local en este equipo...",
    liveConnected: "Conectado a tu carpeta local de Cockpit",
    liveStaticHint: "Modo estático: inicia npm run dev en tu PC para lectura en vivo o selecciona tus archivos JSONL locales (se procesan en el navegador sin subir nada).",
    liveLoadedFiles: "Archivos locales analizados en el navegador (sin envío a servidor).",
    liveJankTitle: "Redraws y tiempo de frame recientes (ui_jank)",
    liveJankSub: "Últimas muestras registradas por Cockpit en telemetry.jsonl.",
    liveDiskTitle: "Estado de disco y bloqueos",
    liveDiskSub: "Tamaño actual en la carpeta de datos local y stalls registrados.",
    capLiveModels: "Desglose de KV-Cache por modelo (usage_events.jsonl)",
    colModel: "Modelo",
    colEvents: "Eventos",
    colCached: "Tokens cacheados",
    colHitRate: "KV-Cache hit",
    liveNoData: "Sin datos locales cargados todavía. Abre en local (npm run dev) o selecciona usage_events.jsonl / telemetry.jsonl.",
    liveCpuRam: "CPU y RAM del sistema",
    liveKvHit: "KV-Cache real local",
    liveCompSaved: "Compresión registrada",
    liveTools: "Herramientas MCP / CLI",
    liveNoJank: "Sin muestras ui_jank recientes.",
    footerSource: "Fuente: docs/PERFORMANCE_AND_TOKEN_SAVINGS_REPORT.md y telemetría local de Cockpit.",
    pageDocTitle: "Cockpit · Panel de rendimiento y ahorro de tokens",
  },
  en: {
    skip: "Skip to content",
    nav: "Navigation",
    navHome: "Home",
    navPerf: "Performance",
    language: "Language",
    themeToLight: "Light theme",
    themeToDark: "Dark theme",
    pageTitle: "Performance and token savings",
    pageSub: "Measured production metrics across Windows, macOS, Linux, Android and iOS, paired with live local telemetry from your machine.",
    tabListLabel: "Performance sections",
    tabOverview: "Overview",
    tabTokens: "Tokens & cache",
    tabRuntime: "Runtime & UI",
    tabTimeline: "Timeline",
    tabLive: "This PC",
    beforeAfterTitle: "Baseline vs v0.2.176",
    beforeAfterSub: "Scaled comparison against audited production baselines.",
    beforeTag: "Before",
    afterTag: "Now",
    tokenImpactTitle: "Token and cache efficiency",
    tokenImpactSub: "KV-Cache prefix reuse and local deterministic compression.",
    kvGlobalLabel: "Overall KV-Cache (3,028 events)",
    cachedLabel: "Cached",
    uncachedLabel: "Uncached",
    kv7dLabel: "Last 7 days",
    schemaTaxTitle: "MCP schema tax (Code Mode)",
    schemaTaxSub: "Only 2 tools in tools/list (<=350 tokens) compared to tens of thousands in full mode.",
    compressionTableTitle: "Measured deterministic compression",
    compressionTableSub: "25.43 MB of raw output reduced to 206.1 KB before entering model context.",
    capCompression: "Verified savings by source (telemetry.jsonl)",
    colSource: "Source",
    colRuns: "Runs",
    colBytes: "Raw -> kept bytes",
    colSaved: "Tokens saved",
    hygieneTitle: "Prompt hygiene and $0 navigation",
    hygieneSub: "Structural fixes that preserve prefix caching and eliminate MCP schema bloat.",
    estimatorTitle: "Monthly savings estimator",
    estimatorSub: "Adjust your daily workload to estimate cached tokens, CLI compression and approximate savings versus uncached input ($3 / 1M tok).",
    estTurns: "Turns per day",
    estCli: "CLI runs per day (git, cargo, npm)",
    estPrompt: "Average context per turn (tokens)",
    estHit: "KV-Cache hit rate",
    estOutKv: "Cached tokens / month",
    estOutCli: "CLI compressed tokens / month",
    estOutSchema: "Schema tax avoided / month",
    estOutUsd: "Estimated savings / month",
    runtimeTableTitle: "Full CPU, RAM, disk and latency audit",
    runtimeTableSub: "Direct comparison between audited baseline and current v0.2.175 / v0.2.176 releases.",
    capRuntime: "Production verified metrics",
    colMetric: "Metric",
    colBefore: "Before (baseline)",
    colAfter: "Now (v0.2.176)",
    colImprovement: "Improvement",
    desktopArchTitle: "Smooth desktop main thread",
    desktopArchBody: "A single 125 ms SharedAnimTicker drives spinners, ripples and bars without duplicate timers. Event coalescing (66/50 ms) and async workspace trust checks keep the main thread free of stalls on Windows, macOS and Linux.",
    mobileLatencyTitle: "Real-time mobile sync with zero idle polling",
    mobileLatencyBody: "Android and iOS wake immediately via a flume channel and long-polling on /v1/state?wait=0..10 and /v1/events?wait=25, cutting waits from up to 20 s down to 5-25 ms on LAN and 40-150 ms on 4G.",
    phasesTitle: "Four phases from v0.1.0 to v0.2.176",
    phasesSub: "428 commits and 174 tags shipped between Nov 28 and Dec 25, 2026.",
    weeklyTitle: "Last week highlights (v0.2.126 -> v0.2.176)",
    weeklySub: "Filter by area or search by keyword, commit or version.",
    filterArea: "Filter by area",
    areaAll: "All",
    areaPerf: "Performance",
    areaTokens: "Tokens",
    areaMobile: "Mobile",
    searchCommits: "Search timeline",
    searchPlaceholder: "Search commit, tag or improvement...",
    capWeekly: "Verified performance, token and mobile commits",
    colTag: "Version",
    colDate: "Date",
    colCommit: "Commit",
    colArea: "Area",
    colChange: "Concrete improvement",
    noMatches: "No commits match this filter.",
    autoRefresh: "Auto-refresh (10 s)",
    refreshNow: "Refresh",
    loadFilesBtn: "Load local JSONL",
    liveChecking: "Checking local telemetry on this PC...",
    liveConnected: "Connected to your local Cockpit data directory",
    liveStaticHint: "Static mode: run npm run dev on your PC for live telemetry, or select local JSONL files (parsed locally in your browser with zero uploads).",
    liveLoadedFiles: "Local files parsed directly in browser (zero network upload).",
    liveJankTitle: "Recent redraws and frame times (ui_jank)",
    liveJankSub: "Latest samples recorded by Cockpit in telemetry.jsonl.",
    liveDiskTitle: "Disk footprint and stalls",
    liveDiskSub: "Current local data directory sizes and recorded UI stalls.",
    capLiveModels: "KV-Cache breakdown by model (usage_events.jsonl)",
    colModel: "Model",
    colEvents: "Events",
    colCached: "Cached tokens",
    colHitRate: "KV-Cache hit",
    liveNoData: "No local telemetry loaded yet. Open via local npm run dev or pick usage_events.jsonl / telemetry.jsonl.",
    liveCpuRam: "System CPU and RAM",
    liveKvHit: "Local live KV-Cache",
    liveCompSaved: "Recorded compression",
    liveTools: "MCP / CLI tool runs",
    liveNoJank: "No recent ui_jank samples.",
    footerSource: "Source: docs/PERFORMANCE_AND_TOKEN_SAVINGS_REPORT.md and local Cockpit telemetry.",
    pageDocTitle: "Cockpit · Performance and token savings",
  },
};

let currentLang = detectLanguage();
let currentArea = "all";
let currentQuery = "";
let livePayload = null;
let liveSourceMode = "checking"; // checking | api | files | static
let liveTimer = null;

function detectLanguage() {
  const param = new URLSearchParams(location.search).get("lang");
  if (param === "es" || param === "en") return param;
  try {
    const saved = localStorage.getItem(LANG_KEY);
    if (saved === "es" || saved === "en") return saved;
  } catch {
    // Ignore storage errors.
  }
  return (navigator.language || "es").toLowerCase().startsWith("en") ? "en" : "es";
}

function t(key) {
  return STRINGS[currentLang][key] ?? STRINGS.es[key] ?? key;
}

function el(tag, attrs = {}, children = []) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v == null) continue;
    if (k === "className") node.className = v;
    else if (k === "text") node.textContent = v;
    else node.setAttribute(k, String(v));
  }
  for (const child of children) {
    if (child == null) continue;
    node.append(typeof child === "string" ? document.createTextNode(child) : child);
  }
  return node;
}

/* Theme management following modern-web-guidance dark-mode */
const darkMedia = window.matchMedia("(prefers-color-scheme: dark)");

function effectiveTheme() {
  const explicit = document.documentElement.dataset.theme;
  if (explicit === "dark" || explicit === "light") return explicit;
  return darkMedia.matches ? "dark" : "light";
}

function syncThemeUi() {
  const mode = effectiveTheme();
  const btn = document.getElementById("theme-toggle");
  if (!btn) return;
  btn.textContent = mode === "dark" ? t("themeToLight") : t("themeToDark");
  btn.setAttribute("aria-pressed", String(mode === "light"));
}

function initTheme() {
  try {
    const saved = localStorage.getItem(THEME_KEY);
    if (saved === "dark" || saved === "light") {
      document.documentElement.dataset.theme = saved;
    }
  } catch {
    // Ignore storage errors.
  }
  syncThemeUi();
  darkMedia.addEventListener("change", syncThemeUi);
  document.getElementById("theme-toggle")?.addEventListener("click", () => {
    const next = effectiveTheme() === "dark" ? "light" : "dark";
    document.documentElement.dataset.theme = next;
    try {
      localStorage.setItem(THEME_KEY, next);
    } catch {
      // Ignore storage errors.
    }
    syncThemeUi();
  });
}

/* Tabs following modern-web-guidance tabs (focusgroup + hidden=until-found + beforematch) */
function initTabs() {
  const tablist = document.getElementById("dashboard-tabs");
  if (!tablist) return;
  const tabs = [...tablist.querySelectorAll('[role="tab"]')];
  const panels = tabs.map(tab => document.getElementById(tab.dataset.panel)).filter(Boolean);

  function selectTab(targetTab, { moveFocus = false } = {}) {
    for (const tab of tabs) {
      const selected = tab === targetTab;
      tab.setAttribute("aria-selected", String(selected));
      tab.toggleAttribute("focusgroupstart", selected);
      tab.tabIndex = selected ? 0 : -1;
      const panel = document.getElementById(tab.dataset.panel);
      if (panel) {
        if (selected) {
          panel.removeAttribute("hidden");
          panel.tabIndex = 0;
        } else {
          panel.hidden = "until-found";
          panel.removeAttribute("tabindex");
        }
      }
    }
    if (moveFocus) targetTab.focus();
    targetTab.scrollIntoView({ block: "nearest", inline: "nearest", container: "nearest" });
    if (targetTab.id === "tab-live" && liveSourceMode === "checking") {
      refreshLiveMetrics();
    }
  }

  for (const tab of tabs) {
    tab.addEventListener("click", () => selectTab(tab));
    tab.addEventListener("keydown", event => {
      const idx = tabs.indexOf(tab);
      let nextIdx = -1;
      if (event.key === "ArrowRight") nextIdx = (idx + 1) % tabs.length;
      else if (event.key === "ArrowLeft") nextIdx = (idx - 1 + tabs.length) % tabs.length;
      else if (event.key === "Home") nextIdx = 0;
      else if (event.key === "End") nextIdx = tabs.length - 1;
      if (nextIdx >= 0) {
        event.preventDefault();
        selectTab(tabs[nextIdx], { moveFocus: true });
      }
    });
  }

  // Reveal matching tab when browser Find-in-page hits hidden="until-found" content.
  for (const panel of panels) {
    panel.addEventListener("beforematch", () => {
      const owner = tabs.find(tab => tab.dataset.panel === panel.id);
      if (owner) selectTab(owner);
    });
  }

  // Fallback scroll edge fades when CSS scroll-driven animations are unavailable.
  if (!CSS.supports("animation-timeline", "scroll()")) {
    tablist.classList.add("fallback-fade");
    const first = tabs[0];
    const last = tabs[tabs.length - 1];
    if (first && last) {
      const observer = new IntersectionObserver(
        entries => {
          for (const { target, intersectionRatio } of entries) {
            tablist.classList.toggle(
              target === first ? "more-start" : "more-end",
              intersectionRatio < 1
            );
          }
        },
        { root: tablist, threshold: 1, rootMargin: "1px" }
      );
      observer.observe(first);
      observer.observe(last);
    }
  }

  // Set initial roving tabindex cleanly.
  const initial = tabs.find(tab => tab.getAttribute("aria-selected") === "true") || tabs[0];
  if (initial) selectTab(initial);
}

/* Set responsive-table CSS custom properties for mobile stacked headers */
function syncResponsiveTableLabels() {
  const tables = [
    ["table-compression", [t("colSource"), t("colRuns"), t("colBytes"), t("colSaved")]],
    ["table-runtime", [t("colMetric"), t("colBefore"), t("colAfter"), t("colImprovement")]],
    ["table-weekly", [t("colTag"), t("colDate"), t("colCommit"), t("colArea"), t("colChange")]],
    ["table-live-models", [t("colModel"), t("colEvents"), t("colCached"), t("colHitRate")]],
  ];
  for (const [id, labels] of tables) {
    const table = document.getElementById(id);
    if (!table) continue;
    labels.forEach((label, index) => {
      table.style.setProperty(`--label-${index + 1}`, JSON.stringify(label));
    });
  }
}

function renderOverview() {
  const kpiBox = document.getElementById("overview-kpis");
  if (kpiBox) {
    kpiBox.replaceChildren(
      ...REPORT_SNAPSHOT.headlines.map(item =>
        el("div", { className: "kpi-cell" }, [
          el("span", { className: "kpi-label", text: item.label[currentLang] }),
          el("div", { className: "kpi-value-row" }, [
            el("span", { className: "kpi-value num", text: item.value }),
            el("span", { className: "kpi-delta num", text: item.delta }),
          ]),
          el("p", { className: "kpi-detail", text: item.detail[currentLang] }),
        ])
      )
    );
  }

  const barsBox = document.getElementById("overview-bars");
  if (barsBox) {
    barsBox.replaceChildren(
      ...REPORT_SNAPSHOT.beforeAfter.map(row => {
        const afterPct = Math.max(1.5, Math.min(100, (row.afterNum / row.beforeNum) * 100));
        const beforeText = currentLang === "en" ? row.beforeTextEn : row.beforeText;
        const afterText = currentLang === "en" ? row.afterTextEn : row.afterText;
        const deltaText = currentLang === "en" && row.deltaEn ? row.deltaEn : row.delta;
        return el("div", { className: "compare-item" }, [
          el("div", { className: "compare-top" }, [
            el("span", { className: "compare-name", text: row.label[currentLang] }),
            el("span", { className: "compare-delta num", text: deltaText }),
          ]),
          el("div", { className: "bar-pair" }, [
            el("div", { className: "bar-row" }, [
              el("span", { className: "bar-tag", text: t("beforeTag") }),
              el("div", { className: "bar-track" }, [
                el("div", { className: "bar-fill before", style: "width:100%" }),
              ]),
              el("span", { className: "bar-val num", text: beforeText }),
            ]),
            el("div", { className: "bar-row" }, [
              el("span", { className: "bar-tag", text: t("afterTag") }),
              el("div", { className: "bar-track" }, [
                el("div", { className: "bar-fill after", style: `width:${afterPct.toFixed(1)}%` }),
              ]),
              el("span", { className: "bar-val num", text: afterText }),
            ]),
          ]),
        ]);
      })
    );
  }

  const tb = REPORT_SNAPSHOT.tokenBreakdown;
  const kvLegend = document.getElementById("kv-legend");
  if (kvLegend) {
    kvLegend.replaceChildren(
      el("span", { className: "legend-item" }, [
        el("span", { className: "swatch ok", "aria-hidden": "true" }),
        `${t("cachedLabel")}: ${formatCompactNumber(tb.cachedTokens)}`,
      ]),
      el("span", { className: "legend-item" }, [
        el("span", { className: "swatch accent", "aria-hidden": "true" }),
        `${t("uncachedLabel")}: ${formatCompactNumber(tb.uncachedInputTokens)}`,
      ]),
      el("span", { className: "legend-item", text: `${t("kv7dLabel")}: ${formatPct(tb.kv7dPct)}` })
    );
  }

  const compBox = document.getElementById("overview-compression");
  if (compBox) {
    const rows = [
      el("div", { className: "fact-row" }, [
        el("span", { className: "fact-title", text: t("schemaTaxTitle") }),
        el("span", { className: "fact-stat num", text: `>${tb.schemaTaxReductionPct}%` }),
        el("span", { className: "fact-sub", text: t("schemaTaxSub") }),
      ]),
      ...tb.compressionSources.map(src => {
        const pct = ((src.rawBytes - src.keptBytes) / src.rawBytes) * 100;
        return el("div", { className: "fact-row" }, [
          el("span", { className: "fact-title mono", text: `${src.source} (${src.runs}x)` }),
          el("span", { className: "fact-stat num", text: `-${formatPct(pct)} · ${formatCompactNumber(src.tokensSaved)} tok` }),
          el("span", { className: "fact-sub num", text: `${formatBytes(src.rawBytes)} -> ${formatBytes(src.keptBytes)} · ${src.note[currentLang]}` }),
        ]);
      }),
    ];
    compBox.replaceChildren(...rows);
  }
}

function renderTokensPanel() {
  const tb = REPORT_SNAPSHOT.tokenBreakdown;
  const tbody = document.getElementById("tbody-compression");
  if (tbody) {
    tbody.replaceChildren(
      ...tb.compressionSources.map(src => {
        const pct = ((src.rawBytes - src.keptBytes) / src.rawBytes) * 100;
        return el("tr", {}, [
          el("th", { scope: "row", className: "mono", text: src.source }),
          el("td", { className: "num", text: String(src.runs) }),
          el("td", { className: "num", text: `${formatBytes(src.rawBytes)} -> ${formatBytes(src.keptBytes)} (-${formatPct(pct)})` }),
          el("td", { className: "num status-ok", text: formatCompactNumber(src.tokensSaved) + " tok" }),
        ]);
      })
    );
  }

  const fixes = document.getElementById("prompt-fixes-list");
  if (fixes) {
    fixes.replaceChildren(
      ...tb.promptFixes.map(fix =>
        el("div", { className: "fact-row" }, [
          el("span", { className: "fact-title", text: fix.label[currentLang] }),
          el("span", { className: "fact-stat num", text: currentLang === "en" && fix.savedEn ? fix.savedEn : fix.saved }),
          el("span", { className: "fact-sub", text: fix.detail[currentLang] }),
        ])
      )
    );
  }

  updateEstimator();
}

function updateEstimator() {
  const turnsEl = document.getElementById("est-turns");
  const cliEl = document.getElementById("est-cli");
  const promptEl = document.getElementById("est-prompt");
  const hitEl = document.getElementById("est-hit");
  const outBox = document.getElementById("estimator-output");
  if (!turnsEl || !cliEl || !promptEl || !hitEl || !outBox) return;

  const turnsPerDay = Number(turnsEl.value);
  const cliRunsPerDay = Number(cliEl.value);
  const avgPromptTokens = Number(promptEl.value);
  const cacheHitPct = Number(hitEl.value);

  document.getElementById("est-turns-out").textContent = String(turnsPerDay);
  document.getElementById("est-cli-out").textContent = String(cliRunsPerDay);
  document.getElementById("est-prompt-out").textContent = formatCompactNumber(avgPromptTokens);
  document.getElementById("est-hit-out").textContent = `${cacheHitPct}%`;

  const res = estimateMonthlySavings({ turnsPerDay, cliRunsPerDay, avgPromptTokens, cacheHitPct });
  outBox.replaceChildren(
    el("div", { className: "est-item" }, [
      el("dt", { text: t("estOutKv") }),
      el("dd", { className: "num", text: formatCompactNumber(res.kvTokensCached) }),
    ]),
    el("div", { className: "est-item" }, [
      el("dt", { text: t("estOutCli") }),
      el("dd", { className: "num", text: formatCompactNumber(res.cliTokensSaved) }),
    ]),
    el("div", { className: "est-item" }, [
      el("dt", { text: t("estOutSchema") }),
      el("dd", { className: "num", text: formatCompactNumber(res.schemaTaxSaved) }),
    ]),
    el("div", { className: "est-item" }, [
      el("dt", { text: t("estOutUsd") }),
      el("dd", { className: "num ok", text: `$${res.estimatedMonthlyUsd.toFixed(0)} / mes`.replace("/ mes", currentLang === "en" ? "/ mo" : "/ mes") }),
    ])
  );
}

function renderRuntimePanel() {
  const tbody = document.getElementById("tbody-runtime");
  if (!tbody) return;
  tbody.replaceChildren(
    ...REPORT_SNAPSHOT.beforeAfter.map(row =>
      el("tr", {}, [
        el("th", { scope: "row", text: row.label[currentLang] }),
        el("td", { className: "num", text: currentLang === "en" ? row.beforeTextEn : row.beforeText }),
        el("td", { className: "num", text: currentLang === "en" ? row.afterTextEn : row.afterText }),
        el("td", { className: "num status-ok", text: currentLang === "en" && row.deltaEn ? row.deltaEn : row.delta }),
      ])
    )
  );
}

function areaLabel(area) {
  if (area === "perf") return t("areaPerf");
  if (area === "tokens") return t("areaTokens");
  if (area === "mobile") return t("areaMobile");
  return area;
}

function renderTimelinePanel() {
  const phasesBox = document.getElementById("phases-grid");
  if (phasesBox) {
    phasesBox.replaceChildren(
      ...REPORT_SNAPSHOT.phases.map(p =>
        el("article", { className: "phase-item" }, [
          el("div", { className: "phase-meta num" }, [
            el("span", { className: "mono", text: p.tags }),
            el("span", { text: p.range }),
          ]),
          el("h3", { text: p.title[currentLang] }),
          el("p", { text: p.summary[currentLang] }),
        ])
      )
    );
  }

  const tbody = document.getElementById("tbody-weekly");
  if (!tbody) return;
  const q = currentQuery.trim().toLowerCase();
  const filtered = REPORT_SNAPSHOT.weeklyCommits.filter(item => {
    if (currentArea !== "all" && item.area !== currentArea) return false;
    if (!q) return true;
    const hay = `${item.tag} ${item.commit} ${item.date} ${item.es} ${item.en}`.toLowerCase();
    return hay.includes(q);
  });

  if (!filtered.length) {
    tbody.replaceChildren(
      el("tr", {}, [
        el("td", { colspan: "5", text: t("noMatches") }),
      ])
    );
    return;
  }

  tbody.replaceChildren(
    ...filtered.map(item =>
      el("tr", {}, [
        el("th", { scope: "row", className: "mono", text: item.tag }),
        el("td", { className: "num", text: item.date }),
        el("td", { className: "mono", text: item.commit }),
        el("td", { text: areaLabel(item.area) }),
        el("td", { text: item[currentLang] }),
      ])
    )
  );
}

function buildSparklineSvg(samples) {
  const ns = "http://www.w3.org/2000/svg";
  const width = 560;
  const height = 148;
  const padX = 12;
  const padY = 16;
  const values = samples.map(s => s.redraws10s);
  const maxVal = Math.max(100, ...values);
  const minVal = 0;

  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.setAttribute("class", "sparkline-svg");
  svg.setAttribute("role", "img");
  const titleEl = document.createElementNS(ns, "title");
  titleEl.textContent = `Redraws/10s: min ${Math.min(...values)}, max ${Math.max(...values)}`;
  svg.append(titleEl);

  // 125ms unified ticker reference line (~80 redraws/10s)
  const refY = height - padY - ((80 - minVal) / (maxVal - minVal)) * (height - padY * 2);
  const refLine = document.createElementNS(ns, "line");
  refLine.setAttribute("x1", String(padX));
  refLine.setAttribute("x2", String(width - padX));
  refLine.setAttribute("y1", refY.toFixed(1));
  refLine.setAttribute("y2", refY.toFixed(1));
  refLine.setAttribute("stroke", "var(--ok)");
  refLine.setAttribute("stroke-dasharray", "4 4");
  refLine.setAttribute("stroke-opacity", "0.65");
  svg.append(refLine);

  const stepX = values.length > 1 ? (width - padX * 2) / (values.length - 1) : 0;
  const pts = values.map((v, i) => {
    const x = padX + i * stepX;
    const y = height - padY - ((v - minVal) / (maxVal - minVal)) * (height - padY * 2);
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });

  const area = document.createElementNS(ns, "polygon");
  area.setAttribute(
    "points",
    `${padX},${height - padY} ${pts.join(" ")} ${(padX + (values.length - 1) * stepX).toFixed(1)},${height - padY}`
  );
  area.setAttribute("fill", "var(--accent-soft)");
  svg.append(area);

  const poly = document.createElementNS(ns, "polyline");
  poly.setAttribute("points", pts.join(" "));
  poly.setAttribute("fill", "none");
  poly.setAttribute("stroke", "var(--accent)");
  poly.setAttribute("stroke-width", "2.2");
  poly.setAttribute("stroke-linejoin", "round");
  poly.setAttribute("stroke-linecap", "round");
  svg.append(poly);

  return svg;
}

function renderLivePanel() {
  const statusEl = document.getElementById("live-status");
  const kpiBox = document.getElementById("live-kpis");
  const sparkBox = document.getElementById("live-sparkline-box");
  const diskBox = document.getElementById("live-disk-list");
  const modelsBody = document.getElementById("tbody-live-models");
  if (!statusEl || !kpiBox || !sparkBox || !diskBox || !modelsBody) return;

  if (liveSourceMode === "checking") {
    statusEl.textContent = t("liveChecking");
  } else if (liveSourceMode === "api" && livePayload) {
    const stamp = livePayload.generatedAt ? new Date(livePayload.generatedAt).toLocaleTimeString() : "";
    statusEl.replaceChildren(
      el("strong", { text: t("liveConnected") }),
      ` · ${livePayload.dataDir || "agent-orchestrator"}`,
      stamp ? ` (${stamp})` : ""
    );
  } else if (liveSourceMode === "files") {
    statusEl.replaceChildren(el("strong", { text: t("liveLoadedFiles") }));
  } else {
    statusEl.textContent = t("liveStaticHint");
  }

  if (!livePayload) {
    kpiBox.replaceChildren(
      el("div", { className: "kpi-cell", style: "grid-column: 1 / -1" }, [
        el("p", { className: "kpi-detail", text: t("liveNoData") }),
      ])
    );
    sparkBox.replaceChildren(el("p", { className: "kpi-detail", text: t("liveNoJank") }));
    diskBox.replaceChildren();
    modelsBody.replaceChildren();
    return;
  }

  const res = livePayload.resources || null;
  const usage = livePayload.usage || null;
  const tel = livePayload.telemetry || null;
  const stalls = livePayload.stalls || null;

  const cards = [
    {
      label: t("liveCpuRam"),
      value: res ? `${Number(res.cpu_pct || 0).toFixed(0)}% CPU` : "n/a",
      delta: res ? `${Number(res.ram_used_gb || 0).toFixed(1)} GB RAM` : "",
      detail: res
        ? `RAM ${Number(res.ram_used_pct || 0).toFixed(1)}% · Libre ${Number(res.disk_free_gb || 0).toFixed(1)} GB`
        : "resources.json",
    },
    {
      label: t("liveKvHit"),
      value: usage ? formatPct(usage.hitPct) : "n/a",
      delta: usage ? `${formatCompactNumber(usage.totalCache)} tok` : "",
      detail: usage
        ? `${usage.events} eventos · 7d: ${formatPct(usage.hitPct7d)}`
        : "usage_events.jsonl",
    },
    {
      label: t("liveCompSaved"),
      value: tel ? formatPct(tel.compressionPct) : "n/a",
      delta: tel ? `${formatCompactNumber(tel.totalTokensSaved)} tok` : "",
      detail: tel
        ? `${formatBytes(tel.totalRawBytes)} -> ${formatBytes(tel.totalKeptBytes)} (${tel.savingRuns}x)`
        : "telemetry.jsonl",
    },
    {
      label: t("liveTools"),
      value: tel ? formatCompactNumber(tel.toolRuns) : "n/a",
      delta: tel ? `${tel.medianToolMs} ms med` : "",
      detail: tel ? `OK ${formatPct(tel.toolOkPct)} · ui_stalls 24h: ${stalls ? stalls.last24h : 0}` : "telemetry.jsonl",
    },
  ];

  kpiBox.replaceChildren(
    ...cards.map(c =>
      el("div", { className: "kpi-cell" }, [
        el("span", { className: "kpi-label", text: c.label }),
        el("div", { className: "kpi-value-row" }, [
          el("span", { className: "kpi-value num", text: c.value }),
          el("span", { className: "kpi-delta num", text: c.delta }),
        ]),
        el("p", { className: "kpi-detail num", text: c.detail }),
      ])
    )
  );

  if (tel && tel.recentJank && tel.recentJank.length > 0) {
    const svg = buildSparklineSvg(tel.recentJank);
    const meta = el("div", { className: "sparkline-meta num" }, [
      el("span", { text: `Media redraws/10s: ${tel.avgRedraws10s.toFixed(0)} (meta ~80)` }),
      el("span", { text: `Pico max_frame_ms: ${tel.maxFrameMsRecent} ms` }),
      el("span", { text: `Muestras: ${tel.jankCount}` }),
    ]);
    sparkBox.replaceChildren(svg, meta);
  } else {
    sparkBox.replaceChildren(el("p", { className: "kpi-detail", text: t("liveNoJank") }));
  }

  const diskRows = [];
  if (livePayload.disk) {
    for (const [name, info] of Object.entries(livePayload.disk)) {
      diskRows.push(
        el("div", { className: "fact-row" }, [
          el("span", { className: "fact-title mono", text: name }),
          el("span", { className: "fact-stat num", text: formatBytes(info.bytes || 0) }),
          info.files != null
            ? el("span", { className: "fact-sub num", text: `${info.files} archivos` })
            : null,
        ])
      );
    }
  }
  if (stalls) {
    diskRows.push(
      el("div", { className: "fact-row" }, [
        el("span", { className: "fact-title", text: "ui_stalls.jsonl" }),
        el("span", { className: "fact-stat num", text: `${stalls.last24h} (24h) / ${stalls.total} total` }),
        el("span", { className: "fact-sub num", text: `Máx registrado: ${stalls.maxStallMs} ms` }),
      ])
    );
  }
  diskBox.replaceChildren(...diskRows);

  if (usage && usage.models && usage.models.length > 0) {
    modelsBody.replaceChildren(
      ...usage.models.map(m =>
        el("tr", {}, [
          el("th", { scope: "row", text: m.model }),
          el("td", { className: "num", text: String(m.events) }),
          el("td", { className: "num", text: formatCompactNumber(m.cache) }),
          el("td", { className: "num status-ok", text: formatPct(m.hitPct) }),
        ])
      )
    );
  } else {
    modelsBody.replaceChildren(
      el("tr", {}, [el("td", { colspan: "4", text: t("liveNoData") })])
    );
  }
}

async function refreshLiveMetrics() {
  try {
    const resp = await fetch("/api/local-metrics", { cache: "no-store" });
    if (!resp.ok) throw new Error("not available");
    const data = await resp.json();
    if (!data || !data.ok) throw new Error("empty");
    livePayload = data;
    liveSourceMode = "api";
  } catch {
    if (liveSourceMode !== "files") {
      liveSourceMode = "static";
    }
  }
  renderLivePanel();
}

async function handleLocalFiles(fileList) {
  if (!fileList || !fileList.length) return;
  const next = {
    ok: true,
    generatedAt: Date.now(),
    resources: livePayload?.resources || null,
    usage: livePayload?.usage || null,
    telemetry: livePayload?.telemetry || null,
    stalls: livePayload?.stalls || null,
    disk: { ...(livePayload?.disk || {}) },
  };
  for (const file of fileList) {
    const text = await file.text();
    const name = file.name.toLowerCase();
    next.disk[file.name] = { bytes: file.size };
    if (name.includes("usage_events")) next.usage = summarizeUsageJsonl(text);
    else if (name.includes("telemetry")) next.telemetry = summarizeTelemetryJsonl(text);
    else if (name.includes("ui_stalls")) next.stalls = summarizeStallsJsonl(text);
    else if (name.includes("resources")) {
      try {
        next.resources = JSON.parse(text);
      } catch {
        // Ignore malformed JSON.
      }
    }
  }
  livePayload = next;
  liveSourceMode = "files";
  renderLivePanel();
}

function applyLanguage(lang) {
  currentLang = lang === "en" ? "en" : "es";
  document.documentElement.lang = currentLang;
  document.title = t("pageDocTitle");
  for (const node of document.querySelectorAll("[data-t]")) {
    const key = node.dataset.t;
    if (STRINGS[currentLang][key]) node.textContent = STRINGS[currentLang][key];
  }
  for (const node of document.querySelectorAll("[data-al]")) {
    const key = node.dataset.al;
    if (STRINGS[currentLang][key]) node.setAttribute("aria-label", STRINGS[currentLang][key]);
  }
  const searchEl = document.getElementById("commit-search");
  if (searchEl) searchEl.placeholder = t("searchPlaceholder");

  for (const btn of document.querySelectorAll("[data-lang]")) {
    btn.setAttribute("aria-pressed", String(btn.dataset.lang === currentLang));
  }

  syncThemeUi();
  syncResponsiveTableLabels();
  renderOverview();
  renderTokensPanel();
  renderRuntimePanel();
  renderTimelinePanel();
  renderLivePanel();
}

function bindControls() {
  for (const btn of document.querySelectorAll("[data-lang]")) {
    btn.addEventListener("click", () => {
      const lang = btn.dataset.lang;
      try {
        localStorage.setItem(LANG_KEY, lang);
      } catch {
        // Ignore storage errors.
      }
      const url = new URL(location.href);
      url.searchParams.set("lang", lang);
      history.replaceState(history.state, "", url);
      applyLanguage(lang);
    });
  }

  for (const id of ["est-turns", "est-cli", "est-prompt", "est-hit"]) {
    document.getElementById(id)?.addEventListener("input", updateEstimator);
  }

  const filterBar = document.getElementById("area-filter");
  filterBar?.addEventListener("click", event => {
    const btn = event.target.closest("button[data-area]");
    if (!btn) return;
    currentArea = btn.dataset.area;
    for (const b of filterBar.querySelectorAll("button[data-area]")) {
      b.setAttribute("aria-pressed", String(b === btn));
    }
    renderTimelinePanel();
  });

  document.getElementById("commit-search")?.addEventListener("input", event => {
    currentQuery = event.target.value || "";
    renderTimelinePanel();
  });

  document.getElementById("live-refresh-btn")?.addEventListener("click", refreshLiveMetrics);
  document.getElementById("live-file-input")?.addEventListener("change", event => {
    handleLocalFiles(event.target.files);
  });

  const autoCheck = document.getElementById("live-autorefresh");
  function syncAutoTimer() {
    if (liveTimer) {
      clearInterval(liveTimer);
      liveTimer = null;
    }
    if (autoCheck?.checked) {
      liveTimer = setInterval(() => {
        if (!document.hidden && liveSourceMode === "api") refreshLiveMetrics();
      }, 10000);
    }
  }
  autoCheck?.addEventListener("change", syncAutoTimer);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && autoCheck?.checked && liveSourceMode === "api") {
      refreshLiveMetrics();
    }
  });
  syncAutoTimer();
}

document.addEventListener("DOMContentLoaded", () => {
  initTheme();
  initTabs();
  bindControls();
  applyLanguage(currentLang);
  refreshLiveMetrics();
});
