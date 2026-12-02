/**
 * Controlador interactivo de la web de descarga y mockups fieles (PC + Teléfono) de Cockpit.
 */

import {
  SCENARIOS,
  PLATFORMS,
  detectPlatformFromUA,
  buildSimulatedReply,
  validateBetaEmail,
  extractTimelineNodes,
} from "./showcase_logic.mjs";

const PROVIDER_SVGS = {
  openai: `<svg viewBox="0 0 24 24" aria-hidden="true"><path fill-rule="evenodd" d="M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z"/></svg>`,
  claude: `<svg viewBox="0 0 24 24" aria-hidden="true"><path fill-rule="evenodd" d="M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z"/></svg>`,
  gemini: `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20.616 10.835a14.147 14.147 0 01-4.45-3.001 14.111 14.111 0 01-3.678-6.452.503.503 0 00-.975 0 14.134 14.134 0 01-3.679 6.452 14.155 14.155 0 01-4.45 3.001c-.65.28-1.318.505-2.002.678a.502.502 0 000 .975c.684.172 1.35.397 2.002.677a14.147 14.147 0 014.45 3.001 14.112 14.112 0 013.679 6.453.502.502 0 00.975 0c.172-.685.397-1.351.677-2.003a14.145 14.145 0 013.001-4.45 14.113 14.113 0 016.453-3.678.503.503 0 000-.975 13.245 13.245 0 01-2.003-.678z"/></svg>`,
};

function providerMeta(modelLabel = "") {
  const m = String(modelLabel).toLowerCase();
  if (m.includes("claude")) return { svg: PROVIDER_SVGS.claude, engine: "Claude" };
  if (m.includes("gemini") || m.includes("antigravity")) return { svg: PROVIDER_SVGS.gemini, engine: "Antigravity" };
  return { svg: PROVIDER_SVGS.openai, engine: "Codex" };
}

const PERMISSIONS = ["Editar", "Lectura", "Turbo"];

const state = {
  view: "real",
  simpleMode: false,
  scenarioId: "code",
  explorerOpen: false,
  timelineOpen: true,
  activeTimelineIdx: 0,
  panelsMenuOpen: false,
  permIndex: 0,
  gameMode: false,
  voiceRecording: false,
  sidebarCollapsed: false,
  mobileDrawerOpen: false,
  activePlatform: detectPlatformFromUA(navigator.userAgent),
  customTurnsByScenario: {},
};

function currentTurns() {
  const base = SCENARIOS[state.scenarioId].turns;
  const extra = state.customTurnsByScenario[state.scenarioId] || [];
  return [...base, ...extra];
}

function escapeHtml(str) {
  return String(str)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function formatInlineSafe(str) {
  return escapeHtml(str)
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/`([^`]+)`/g, '<code class="inline-code">$1</code>');
}

function renderTimeline() {
  const rail = document.getElementById("pc-timeline-rail");
  if (!rail) return;
  const nodes = extractTimelineNodes(currentTurns());
  const visible = !state.simpleMode && state.timelineOpen && nodes.length > 0;
  rail.hidden = !visible;
  if (!visible) return;
  const activeIdx = Math.min(state.activeTimelineIdx, nodes.length - 1);
  rail.innerHTML = nodes
    .map((n, i) => {
      const active = i === activeIdx ? " active" : "";
      const tip = `#${n.ordinal} de ${nodes.length} · ${n.snippet}`;
      return `<button type="button" class="pc-tl-tick-btn${active}" data-tl-turn="${n.turnIndex}" data-tl-pos="${i}" aria-label="Ir al turno ${n.ordinal}"><span class="pc-tl-bar"></span><span class="pc-tl-tooltip">${escapeHtml(tip)}</span></button>`;
    })
    .join("");
}

function renderPcFeed(scrollToBottom = false) {
  const feed = document.getElementById("pc-feed");
  if (!feed) return;
  const turns = currentTurns();
  feed.innerHTML = turns
    .map((t, idx) => {
      if (t.role === "user") {
        return `<div class="pc-user-row" data-turn-idx="${idx}"><div class="pc-user-bubble">${formatInlineSafe(t.text)}</div></div>`;
      }
      const codeHtml = t.code
        ? `<div class="pc-code-box"><div class="pc-code-top"><span>${escapeHtml(t.codeLang || "code")}</span><button type="button" class="pc-icon-btn copy-code-btn" data-code="${escapeHtml(t.code)}" aria-label="Copiar bloque de código">Copiar</button></div><pre><code>${escapeHtml(t.code)}</code></pre></div>`
        : "";
      const thinkHtml =
        !state.simpleMode && t.thinking
          ? `<button type="button" class="pc-think-row" data-think-idx="${idx}" aria-expanded="false">▸ ${escapeHtml(t.thinking)}</button><div class="pc-think-detail" data-think-body="${idx}" hidden>Traza verificada en modo local-first · 0 tokens desperdiciados en capturas innecesarias.</div>`
          : "";
      const filesList = (t.files || []).map(escapeHtml).join(" · ");
      const apartadosCount = (t.files ? t.files.length : 0) + (t.thinking ? 1 : 0) + (t.code ? 1 : 0);
      const copyIcon = `<svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>`;
      const layersIcon = `<svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="14" height="14" rx="2"/><path d="M7 21h12a2 2 0 0 0 2-2V7"/></svg>`;
      const actionsHtml = !state.simpleMode
        ? `<div class="pc-ai-actions"><button type="button" class="pc-ai-act-btn copy-turn-btn" data-turn-text="${escapeHtml(t.text)}">${copyIcon}<span>Copiar</span></button>${apartadosCount > 0 ? `<button type="button" class="pc-ai-act-btn pill apartados-btn" data-apartados-idx="${idx}" aria-expanded="false">${layersIcon}<span>Apartados (${apartadosCount})</span></button>` : ""}<span class="pc-ai-act-btn" aria-hidden="true">···</span></div>`
        : "";
      const filesHtml =
        !state.simpleMode && t.diffSummary
          ? `<div class="pc-diff-foot" data-apartados-body="${idx}" hidden><span class="mono">${escapeHtml(t.diffSummary)}</span><span>${filesList}</span></div>`
          : "";
      const prov = providerMeta(t.model);
      return `<article class="pc-ai-turn" data-turn-idx="${idx}"><div class="pc-ai-head"><span class="pc-provider-icon">${prov.svg}</span><span>${escapeHtml(prov.engine)}</span></div>${thinkHtml}<div>${formatInlineSafe(t.text)}</div>${codeHtml}${actionsHtml}${filesHtml}</article>`;
    })
    .join("");
  feed.scrollTop = scrollToBottom ? feed.scrollHeight : 0;
  renderTimeline();
}

function renderMobileFeed(scrollToBottom = false) {
  const feed = document.getElementById("mob-chat");
  if (!feed) return;
  const turns = currentTurns();
  feed.innerHTML = turns
    .map((t) => {
      if (t.role === "user") {
        return `<div class="mob-user-row"><div class="mob-user-bubble">${formatInlineSafe(t.text)}</div></div>`;
      }
      const thinkHtml =
        !state.simpleMode && t.thinking
          ? `<div class="mob-think-chip">▸ ${escapeHtml(t.thinking)}</div>`
          : "";
      const codeHtml = t.code
        ? `<pre class="mob-code"><code>${escapeHtml(t.code)}</code></pre>`
        : "";
      return `<article class="mob-ai-card"><div class="mob-ai-model">✦ ${escapeHtml(t.model)}</div>${thinkHtml}<div>${formatInlineSafe(t.text)}</div>${codeHtml}</article>`;
    })
    .join("");
  feed.scrollTop = scrollToBottom ? feed.scrollHeight : 0;
}

function renderMockups(scrollToBottom = false) {
  const sc = SCENARIOS[state.scenarioId];
  const stage = document.getElementById("stage-grid");
  const isReal = state.view === "real";
  if (stage) {
    stage.dataset.view = state.view;
    stage.hidden = isReal;
  }
  const capture = document.getElementById("real-capture");
  if (capture) capture.hidden = !isReal;
  const demoNote = document.getElementById("interactive-demo-note");
  if (demoNote) demoNote.hidden = isReal;
  document.querySelectorAll("[data-scenario-btn], [data-mode-btn]").forEach((button) => {
    button.closest(".seg-group").hidden = isReal;
  });

  // PC Sidebar & Header
  const pcSidebar = document.getElementById("pc-sidebar");
  if (pcSidebar) pcSidebar.classList.toggle("collapsed", state.sidebarCollapsed);

  const projEl = document.getElementById("pc-breadcrumb-proj");
  const titleEl = document.getElementById("pc-breadcrumb-title");
  const tokEl = document.getElementById("pc-header-tokens");
  const expBtn = document.getElementById("pc-explorer-toggle");
  const expPanel = document.getElementById("pc-explorer-panel");
  const panelsBtn = document.getElementById("pc-panels-btn");
  const panelsMenu = document.getElementById("pc-panels-menu");
  const panelsDot = document.getElementById("pc-panels-dot");
  const tlBadge = document.getElementById("pc-menu-timeline-badge");
  const expBadge = document.getElementById("pc-menu-explorer-badge");
  const quotaBadge = document.getElementById("pc-menu-quota-badge");
  const pcProControls = document.querySelectorAll("[data-pc-pro-only]");
  const pcAccSub = document.getElementById("pc-account-sub");

  if (projEl) projEl.textContent = sc.project;
  if (titleEl) titleEl.textContent = sc.title;
  if (tokEl) tokEl.textContent = sc.tokensLabel;
  if (pcAccSub) pcAccSub.textContent = state.simpleMode ? "Modo sencillo" : "Codex CLI · Conectado";

  pcProControls.forEach((el) => {
    el.hidden = state.simpleMode;
  });

  // Real Cockpit behavior: Explorer pill is ONLY shown in Roblox projects (or when explicitly opened)
  const showExplorerPill = !state.simpleMode && (Boolean(sc.showExplorerPill) || state.explorerOpen);
  const showExplorerPanel = !state.simpleMode && state.explorerOpen;
  if (expPanel) expPanel.hidden = !showExplorerPanel;
  if (expBtn) {
    expBtn.hidden = !showExplorerPill;
    expBtn.classList.toggle("active", showExplorerPanel);
    expBtn.setAttribute("aria-pressed", String(showExplorerPanel));
  }

  if (panelsMenu) panelsMenu.hidden = state.simpleMode || !state.panelsMenuOpen;
  if (panelsBtn) panelsBtn.setAttribute("aria-expanded", String(!state.simpleMode && state.panelsMenuOpen));
  if (panelsDot) panelsDot.hidden = !(state.timelineOpen || showExplorerPanel);
  if (tlBadge) {
    tlBadge.textContent = state.timelineOpen ? "Activo" : "Off";
    tlBadge.classList.toggle("on", state.timelineOpen);
  }
  if (expBadge) {
    expBadge.textContent = showExplorerPanel ? "Activo" : "Off";
    expBadge.classList.toggle("on", showExplorerPanel);
  }

  // Composer dynamic controls (Model · Permissions · Game Mode · Usage Ring)
  const modelIcon = document.getElementById("pc-model-icon");
  const modelLabel = document.getElementById("pc-model-label");
  const permLabel = document.getElementById("pc-perm-label");
  const gmBtn = document.getElementById("pc-gamemode-btn");
  const gmLabel = document.getElementById("pc-gamemode-label");
  const voiceBtn = document.getElementById("pc-voice-btn");
  const usagePct = document.getElementById("pc-usage-pct");
  const usageArc = document.getElementById("pc-usage-arc");

  const pct = sc.usagePct || 78;
  if (modelIcon) modelIcon.innerHTML = providerMeta(sc.modelLabel).svg;
  if (modelLabel) modelLabel.textContent = String(sc.modelLabel || "").replace(/^Auto\s*·\s*/, "");
  if (permLabel) permLabel.textContent = PERMISSIONS[state.permIndex];
  if (gmBtn) gmBtn.setAttribute("aria-pressed", String(state.gameMode));
  if (gmLabel) gmLabel.textContent = state.gameMode ? "Modo Juego · Equipo remoto" : "Modo Juego";
  if (voiceBtn) voiceBtn.classList.toggle("recording", state.voiceRecording);
  if (usagePct) usagePct.textContent = "Uso";
  if (quotaBadge) quotaBadge.textContent = `${pct}%`;
  if (usageArc) usageArc.setAttribute("stroke-dashoffset", String(Math.round(44 * (1 - pct / 100))));

  document.querySelectorAll("[data-scenario-thread]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.scenarioThread === state.scenarioId);
  });
  document.querySelectorAll("[data-project-group]").forEach((grp) => {
    grp.classList.toggle("active", grp.dataset.projectGroup === state.scenarioId);
  });

  // Mobile TopBar, Drawer & Composer
  const mobTitle = document.getElementById("mob-title");
  const mobSub = document.getElementById("mob-sub");
  const mobInput = document.getElementById("mob-input");
  const mobPerm = document.getElementById("mob-perm-pill");
  const mobDrawer = document.getElementById("mob-drawer-backdrop");
  const mobDrawerMode = document.getElementById("mob-drawer-mode");

  if (mobTitle) mobTitle.textContent = sc.title;
  if (mobSub) mobSub.textContent = sc.mobileStatus;
  if (mobInput) {
    mobInput.placeholder = state.simpleMode
      ? "Escribe o dicta a tu PC…"
      : "Guiar en vivo o escribir prompt…";
  }
  if (mobPerm) {
    mobPerm.hidden = state.simpleMode;
    mobPerm.textContent = PERMISSIONS[state.permIndex];
  }
  if (mobDrawer) mobDrawer.hidden = !state.mobileDrawerOpen;
  if (mobDrawerMode) {
    mobDrawerMode.textContent = state.simpleMode ? "Cambiar a Modo Pro" : "Cambiar a Modo Sencillo";
  }

  renderPcFeed(scrollToBottom);
  renderMobileFeed(scrollToBottom);
}

function renderPlatformPanel() {
  const p = PLATFORMS[state.activePlatform] || PLATFORMS.windows;
  document.querySelectorAll("[data-os-tab]").forEach((btn) => {
    btn.setAttribute("aria-selected", String(btn.dataset.osTab === p.id));
  });
  const title = document.getElementById("dl-platform-title");
  const sub = document.getElementById("dl-platform-sub");
  const artifact = document.getElementById("dl-artifact");
  const cmd = document.getElementById("dl-command");
  const notes = document.getElementById("dl-notes");
  const btn = document.getElementById("dl-primary-link");
  const allReleases = document.getElementById("dl-all-releases-link");

  if (title) title.textContent = `Cockpit para ${p.name}`;
  if (sub) sub.textContent = `${p.subtitle} · ${p.size}`;
  if (artifact) artifact.textContent = p.artifact;
  if (cmd) cmd.textContent = p.command;
  if (btn) {
    btn.href = p.releaseUrl;
    btn.textContent = p.downloadLabel || `Descargar ${p.artifact}`;
  }
  if (allReleases) allReleases.href = p.allReleasesUrl;
  if (notes) {
    notes.innerHTML = p.notes.map((n) => `<li>${escapeHtml(n)}</li>`).join("");
  }
}

function submitSyncedPrompt(rawText) {
  const text = String(rawText || "").trim();
  if (!text) return;
  const reply = buildSimulatedReply(text, state.scenarioId);
  if (!reply) return;
  const list = state.customTurnsByScenario[state.scenarioId] || [];
  list.push({ role: "user", text }, reply);
  state.customTurnsByScenario[state.scenarioId] = list;
  state.activeTimelineIdx = extractTimelineNodes(currentTurns()).length - 1;
  renderPcFeed(true);
  renderMobileFeed(true);
}

function selectScenario(nextId) {
  state.scenarioId = nextId;
  state.explorerOpen = Boolean(SCENARIOS[nextId].robloxOpenDefault);
  state.activeTimelineIdx = 0;
  state.panelsMenuOpen = false;
  state.mobileDrawerOpen = false;
  document.querySelectorAll("[data-scenario-btn]").forEach((b) => {
    b.setAttribute("aria-pressed", String(b.dataset.scenarioBtn === nextId));
  });
  renderMockups(false);
}

function wireEvents() {
  document.querySelectorAll("[data-view-btn]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.view = btn.dataset.viewBtn;
      document.querySelectorAll("[data-view-btn]").forEach((b) => {
        b.setAttribute("aria-pressed", String(b === btn));
      });
      renderMockups(false);
    });
  });

  document.querySelectorAll("[data-mode-btn]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.simpleMode = btn.dataset.modeBtn === "simple";
      state.panelsMenuOpen = false;
      document.querySelectorAll("[data-mode-btn]").forEach((b) => {
        b.setAttribute("aria-pressed", String(b === btn));
      });
      renderMockups(false);
    });
  });

  document.querySelectorAll("[data-scenario-btn]").forEach((btn) => {
    btn.addEventListener("click", () => selectScenario(btn.dataset.scenarioBtn));
  });

  document.querySelectorAll("[data-scenario-thread]").forEach((btn) => {
    btn.addEventListener("click", () => selectScenario(btn.dataset.scenarioThread));
  });

  document.getElementById("pc-explorer-toggle")?.addEventListener("click", () => {
    state.explorerOpen = !state.explorerOpen;
    renderMockups(false);
  });

  document.getElementById("pc-panels-btn")?.addEventListener("click", (e) => {
    e.stopPropagation();
    state.panelsMenuOpen = !state.panelsMenuOpen;
    renderMockups(false);
  });

  document.getElementById("pc-menu-timeline")?.addEventListener("click", () => {
    state.timelineOpen = !state.timelineOpen;
    state.panelsMenuOpen = false;
    renderMockups(false);
  });

  document.getElementById("pc-menu-explorer")?.addEventListener("click", () => {
    state.explorerOpen = !state.explorerOpen;
    state.panelsMenuOpen = false;
    renderMockups(false);
  });

  document.addEventListener("click", (e) => {
    if (state.panelsMenuOpen && !e.target.closest(".pc-panels-wrap")) {
      state.panelsMenuOpen = false;
      renderMockups(false);
    }
  });

  document.getElementById("pc-timeline-rail")?.addEventListener("click", (e) => {
    const tick = e.target.closest(".pc-tl-tick-btn");
    if (!tick) return;
    const turnIdx = Number(tick.dataset.tlTurn);
    state.activeTimelineIdx = Number(tick.dataset.tlPos) || 0;
    const target = document.querySelector(`#pc-feed [data-turn-idx="${turnIdx}"]`);
    const feed = document.getElementById("pc-feed");
    if (target && feed) {
      feed.scrollTo({ top: Math.max(0, target.offsetTop - 14), behavior: "smooth" });
    }
    renderTimeline();
  });

  document.getElementById("pc-perm-btn")?.addEventListener("click", () => {
    state.permIndex = (state.permIndex + 1) % PERMISSIONS.length;
    renderMockups(false);
  });

  document.getElementById("pc-gamemode-btn")?.addEventListener("click", () => {
    state.gameMode = !state.gameMode;
    renderMockups(false);
  });

  document.getElementById("pc-voice-btn")?.addEventListener("click", () => {
    state.voiceRecording = !state.voiceRecording;
    renderMockups(false);
  });

  document.getElementById("pc-sidebar-collapse")?.addEventListener("click", () => {
    state.sidebarCollapsed = !state.sidebarCollapsed;
    renderMockups(false);
  });

  document.querySelectorAll("[data-roblox-ref]").forEach((nodeBtn) => {
    nodeBtn.addEventListener("click", () => {
      const inp = document.getElementById("pc-composer-input");
      if (!inp) return;
      const ref = nodeBtn.dataset.robloxRef;
      inp.value = inp.value ? `${inp.value} ${ref}` : `Inspecciona ${ref}`;
      inp.focus();
    });
  });

  document.getElementById("pc-feed")?.addEventListener("click", async (e) => {
    const copyBtn = e.target.closest(".copy-code-btn");
    if (copyBtn) {
      try {
        await navigator.clipboard.writeText(copyBtn.dataset.code || "");
      } catch {
        // Fallback visual confirmation
      }
      copyBtn.textContent = "Copiado";
      setTimeout(() => { copyBtn.textContent = "Copiar"; }, 1400);
      return;
    }
    const copyTurnBtn = e.target.closest(".copy-turn-btn");
    if (copyTurnBtn) {
      try {
        await navigator.clipboard.writeText(copyTurnBtn.dataset.turnText || "");
      } catch {
        // Fallback visual confirmation
      }
      copyTurnBtn.textContent = "Copiado";
      setTimeout(() => { copyTurnBtn.textContent = "Copiar"; }, 1400);
      return;
    }
    const apartadosBtn = e.target.closest(".apartados-btn");
    if (apartadosBtn) {
      const idx = apartadosBtn.dataset.apartadosIdx;
      const body = document.querySelector(`[data-apartados-body="${idx}"]`);
      if (body) {
        const nextOpen = body.hidden;
        body.hidden = !nextOpen;
        apartadosBtn.setAttribute("aria-expanded", String(nextOpen));
      }
      return;
    }
    const thinkBtn = e.target.closest(".pc-think-row");
    if (thinkBtn) {
      const idx = thinkBtn.dataset.thinkIdx;
      const body = document.querySelector(`[data-think-body="${idx}"]`);
      if (body) {
        const nextOpen = body.hidden;
        body.hidden = !nextOpen;
        thinkBtn.setAttribute("aria-expanded", String(nextOpen));
      }
    }
  });

  const pcInput = document.getElementById("pc-composer-input");
  const pcForm = document.getElementById("pc-composer-form");
  pcInput?.addEventListener("input", () => {
    pcForm?.classList.toggle("has-text", Boolean(pcInput.value.trim()));
  });
  pcForm?.addEventListener("submit", (e) => {
    e.preventDefault();
    if (!pcInput) return;
    submitSyncedPrompt(pcInput.value);
    pcInput.value = "";
    pcForm.classList.remove("has-text");
  });

  document.getElementById("mob-composer-form")?.addEventListener("submit", (e) => {
    e.preventDefault();
    const inp = document.getElementById("mob-input");
    if (!inp) return;
    submitSyncedPrompt(inp.value);
    inp.value = "";
  });

  document.getElementById("mob-drawer-open")?.addEventListener("click", () => {
    state.mobileDrawerOpen = true;
    renderMockups(false);
  });
  document.getElementById("mob-drawer-close")?.addEventListener("click", () => {
    state.mobileDrawerOpen = false;
    renderMockups(false);
  });
  document.getElementById("mob-drawer-backdrop")?.addEventListener("click", (e) => {
    if (e.target.id === "mob-drawer-backdrop") {
      state.mobileDrawerOpen = false;
      renderMockups(false);
    }
  });
  document.getElementById("mob-drawer-mode")?.addEventListener("click", () => {
    state.simpleMode = !state.simpleMode;
    state.mobileDrawerOpen = false;
    document.querySelectorAll("[data-mode-btn]").forEach((b) => {
      b.setAttribute("aria-pressed", String((b.dataset.modeBtn === "simple") === state.simpleMode));
    });
    renderMockups(false);
  });

  document.querySelectorAll("[data-os-tab]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.activePlatform = btn.dataset.osTab;
      renderPlatformPanel();
    });
  });

  document.getElementById("dl-copy-cmd")?.addEventListener("click", async (e) => {
    const cmd = document.getElementById("dl-command")?.textContent || "";
    try {
      await navigator.clipboard.writeText(cmd);
    } catch {
      // Clipboard fallback handled cleanly by visual confirmation below.
    }
    const el = e.currentTarget;
    el.textContent = "Copiado";
    setTimeout(() => { el.textContent = "Copiar comando"; }, 1600);
  });

  document.getElementById("beta-form")?.addEventListener("submit", (e) => {
    e.preventDefault();
    const input = document.getElementById("beta-email");
    const feedback = document.getElementById("beta-feedback");
    if (!input || !feedback) return;
    if (!validateBetaEmail(input.value)) {
      feedback.textContent = "Introduce un correo válido (por ejemplo nombre@dominio.com).";
      feedback.className = "beta-feedback err";
      return;
    }
    feedback.textContent = "Esta vista previa todavía no registra correos. Consulta GitHub Releases para ver las versiones publicadas.";
    feedback.className = "beta-feedback ok";
    input.value = "";
  });
}

renderMockups();
renderPlatformPanel();
wireEvents();
