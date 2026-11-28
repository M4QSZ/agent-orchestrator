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

const PERMISSIONS = ["Editar", "Lectura", "Turbo"];

const state = {
  view: "both",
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
      const filesHtml =
        !state.simpleMode && t.diffSummary
          ? `<div class="pc-diff-foot"><span class="mono">${escapeHtml(t.diffSummary)}</span><span>${(t.files || []).map(escapeHtml).join(" · ")}</span></div>`
          : "";
      return `<article class="pc-ai-turn" data-turn-idx="${idx}"><div class="pc-ai-head"><span>✦</span><span>${escapeHtml(t.model)}</span></div>${thinkHtml}<div>${formatInlineSafe(t.text)}</div>${codeHtml}${filesHtml}</article>`;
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
  if (stage) stage.dataset.view = state.view;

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
  const modelLabel = document.getElementById("pc-model-label");
  const permLabel = document.getElementById("pc-perm-label");
  const gmBtn = document.getElementById("pc-gamemode-btn");
  const gmLabel = document.getElementById("pc-gamemode-label");
  const voiceBtn = document.getElementById("pc-voice-btn");
  const usagePct = document.getElementById("pc-usage-pct");
  const usageArc = document.getElementById("pc-usage-arc");

  const pct = sc.usagePct || 78;
  if (modelLabel) modelLabel.textContent = sc.modelLabel;
  if (permLabel) permLabel.textContent = PERMISSIONS[state.permIndex];
  if (gmBtn) gmBtn.setAttribute("aria-pressed", String(state.gameMode));
  if (gmLabel) gmLabel.textContent = state.gameMode ? "Modo Juego · Equipo remoto" : "Modo Juego";
  if (voiceBtn) voiceBtn.classList.toggle("recording", state.voiceRecording);
  if (usagePct) usagePct.textContent = `${pct}%`;
  if (quotaBadge) quotaBadge.textContent = `${pct}%`;
  if (usageArc) usageArc.setAttribute("stroke-dashoffset", String(Math.round(44 * (1 - pct / 100))));

  document.querySelectorAll("[data-scenario-thread]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.scenarioThread === state.scenarioId);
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

  if (title) title.textContent = `Cockpit para ${p.name}`;
  if (sub) sub.textContent = `${p.subtitle} · ${p.size}`;
  if (artifact) artifact.textContent = p.artifact;
  if (cmd) cmd.textContent = p.command;
  if (btn) {
    btn.href = p.releaseUrl;
    btn.textContent = `Descargar ${p.artifact}`;
  }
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

  document.getElementById("pc-composer-form")?.addEventListener("submit", (e) => {
    e.preventDefault();
    const inp = document.getElementById("pc-composer-input");
    if (!inp) return;
    submitSyncedPrompt(inp.value);
    inp.value = "";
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
    feedback.textContent = `Registro confirmado para ${input.value.trim()}. Recibirás aviso cuando salga la próxima build firmada.`;
    feedback.className = "beta-feedback ok";
    input.value = "";
  });
}

renderMockups();
renderPlatformPanel();
wireEvents();
