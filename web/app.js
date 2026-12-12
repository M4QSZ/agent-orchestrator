/**
 * Cockpit Suite public landing page controller:
 * - Bilingual EN | ES toggle (persisted in localStorage, defaults to EN)
 * - Real presentation video player (16:9 Web & 9:16 Reels) with graceful fallback
 * - Native Cockpit and Cluster galleries plus the Cockpit theme comparison
 * - 5-platform download center with 1-click copy & UA auto-detection
 */
import {
  PLATFORMS,
  SHOWCASE_THEMES,
  capturePath,
  detectPlatformFromUA,
  resolveShowcaseMedia,
} from "./showcase_logic.mjs";

import { I18N, bindLanguage, initialLanguage, themeTitle, translatePage } from "./locale.js";
import { setupPlayer } from "./demo.js";
import { setupGallery } from "./gallery.js";

const FALLBACK_THEMES = [
  { id: "cockpit-graphite", name: "Cockpit Graphite", short_name: "Graphite", bg: "#18181c", border: "#2b2b34", primary: "#e8e8ed" },
  { id: "tokyo-night", name: "Tokyo Night", short_name: "Tokyo", bg: "#1a1b26", border: "#323850", primary: "#7aa2f7" },
  { id: "catppuccin-mocha", name: "Catppuccin Mocha", short_name: "Mocha", bg: "#1e1e2e", border: "#3b3d52", primary: "#cba6f7" },
  { id: "rose-pine", name: "Rosé Pine", short_name: "Rosé Pine", bg: "#191724", border: "#373352", primary: "#ebbcba" },
  { id: "everforest-dark", name: "Everforest Dark", short_name: "Everforest", bg: "#2d353b", border: "#4b565c", primary: "#7fbbb3" },
  { id: "paper-light", name: "Paper Light", short_name: "Paper", bg: "#ffffff", border: "#d5dae4", primary: "#18181b" },
];

const state = {
  lang: initialLanguage(),
  viewMode: "both",
  themeId: SHOWCASE_THEMES[0],
  platformId: detectPlatformFromUA(navigator.userAgent),
  iosGuideOpen: false,
  iosIpa: {
    status: "lookup",
    url: PLATFORMS.ios.releaseUrl,
    tag: null,
    latestTag: null,
  },
  themes: FALLBACK_THEMES,
};

function t(key) {
  return I18N[state.lang][key];
}

function findTheme(id) {
  return state.themes.find((item) => item.id === id) || FALLBACK_THEMES[0];
}

function applyI18n(lang) {
  state.lang = lang;
  translatePage(lang);
  const cover = document.querySelector('meta[property="og:image"]');
  cover.content = new URL(capturePath("/images/cockpit-suite.jpg", lang), cover.content).href;
  renderThemeSelectors();
  if (document.querySelector(".theme-showcase").open) renderCaptureStage();
  else {
    document.getElementById("desktop-frame").replaceChildren();
    document.getElementById("phone-frame").replaceChildren();
    document.getElementById("capture-status").textContent = "";
  }
  renderDownloadPanel();
  renderIosReleaseStatus();
  syncNavbarLayout(true);
  window.dispatchEvent(new CustomEvent("cockpit:lang", { detail: state.lang }));
}

function applyStageThemeTokens() {
  const stage = document.getElementById("stage");
  if (!stage) return;
  const th = findTheme(state.themeId);
  stage.style.setProperty("--stage-bg", th.bg);
  stage.style.setProperty("--stage-border", th.border);
  stage.style.setProperty("--stage-accent", th.primary);
}

function renderCaptureStage() {
  const stage = document.getElementById("stage");
  const desktopBox = document.getElementById("desktop-frame");
  const phoneBox = document.getElementById("phone-frame");
  const statusEl = document.getElementById("capture-status");
  if (!stage || !desktopBox || !phoneBox) return;

  stage.dataset.mode = state.viewMode;
  applyStageThemeTokens();
  const media = resolveShowcaseMedia(state.themeId, state.viewMode, state.lang);
  const th = findTheme(state.themeId);
  if (statusEl) statusEl.textContent = "";

  function show(box, path, fallback, label, name, fallbackId) {
    box.hidden = !path;
    box.replaceChildren();
    if (!path) return;
    const img = document.createElement("img");
    img.alt = label + " · " + name;
    img.decoding = "async";
    img.onerror = () => {
      if (box.firstChild !== img) return;
      if (img.getAttribute("src") !== fallback) {
        img.alt = label + " · " + findTheme(fallbackId).name;
        img.src = fallback;
        if (statusEl && !stage.querySelector(".missing")) statusEl.textContent = t("fallbackStatus");
      } else {
        box.classList.add("missing");
        img.hidden = true;
        if (statusEl) statusEl.textContent = t("themeMissing");
      }
    };
    box.append(img);
    img.src = path;
  }
  desktopBox.classList.remove("missing");
  phoneBox.classList.remove("missing");
  show(desktopBox, media.desktop, media.desktopFallback, t("desktopAlt"),
    state.viewMode === "simple" ? t("simple") : th.name, "tokyo-night");
  show(phoneBox, media.mobile, media.mobileFallback, t("mobileAlt"), th.name, "cockpit-graphite");

  document.querySelectorAll("[data-view]").forEach((btn) => {
    btn.setAttribute("aria-pressed", String(btn.dataset.view === state.viewMode));
  });
  document.querySelectorAll("[data-theme-id]").forEach((btn) => {
    btn.setAttribute("aria-pressed", String(btn.dataset.themeId === state.themeId));
  });
}

function renderThemeSelectors() {
  const featuredEl = document.getElementById("featured-themes");
  const paletteEl = document.getElementById("palette");
  if (featuredEl) {
    featuredEl.replaceChildren(
      ...SHOWCASE_THEMES.map((id) => {
        const th = findTheme(id);
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "theme-choice";
        btn.dataset.themeId = id;
        btn.setAttribute("aria-pressed", String(id === state.themeId));
        const dot = document.createElement("span");
        dot.className = "theme-dot";
        dot.style.setProperty("--dot", th.primary);
        const lbl = document.createElement("span");
        lbl.textContent = th.short_name || th.name;
        btn.append(dot, lbl);
        btn.addEventListener("click", () => {
          state.themeId = id;
          if (state.viewMode === "simple") state.viewMode = "both";
          renderCaptureStage();
        });
        return btn;
      }),
    );
  }
  if (paletteEl) {
    paletteEl.replaceChildren(
      ...state.themes.map((th) => {
        const li = document.createElement("li");
        li.title = themeTitle(th, state.lang);
        li.setAttribute("aria-label", li.title);
        li.style.setProperty("--dot", th.primary);
        li.style.setProperty("--base", th.bg);
        return li;
      }),
    );
  }
}

function renderPlatformTabs() {
  const container = document.getElementById("platforms");
  if (!container) return;
  container.replaceChildren(
    ...Object.values(PLATFORMS).map((pl) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.dataset.platformId = pl.id;
      btn.textContent = pl.name;
      btn.addEventListener("click", () => {
        state.platformId = pl.id;
        if (pl.id !== "ios") {
          setIosGuideOpen(false);
        } else {
          renderDownloadPanel();
        }
      });
      return btn;
    }),
  );
}

function setIosGuideOpen(open, { scroll = false } = {}) {
  state.iosGuideOpen = Boolean(open) && state.platformId === "ios";
  if (!state.iosGuideOpen && getIosGuideTarget()) {
    history.replaceState(history.state, "", "#descargar");
  }
  renderDownloadPanel();
  if (state.iosGuideOpen && scroll) {
    const guide = document.getElementById("ios");
    guide?.focus({ preventScroll: true });
    guide?.scrollIntoView();
  }
}

function renderDownloadPanel() {
  const pl = PLATFORMS[state.platformId] || PLATFORMS.windows;
  const isIos = pl.id === "ios";
  const isMobile = isIos || pl.id === "android";
  const artifactEl = document.getElementById("artifact");
  const noteEl = document.getElementById("platform-note");
  const cmdEl = document.getElementById("install-command");
  const copyBtn = document.getElementById("copy-command");
  const macExtra = document.getElementById("mac-extra");
  const linkEl = document.getElementById("artifact-link");
  const iosToggle = document.getElementById("ios-guide-toggle");
  const installBlock = document.getElementById("install-block");
  const iosGuide = document.getElementById("ios");
  const appleGuideLink = document.getElementById("ios-apple-link");

  if (!isIos && state.iosGuideOpen) state.iosGuideOpen = false;

  document.querySelectorAll("[data-platform-id]").forEach((btn) => {
    btn.setAttribute("aria-pressed", String(btn.dataset.platformId === pl.id));
  });
  if (artifactEl) artifactEl.textContent = `${pl.name} · ${pl.artifact}`;
  if (noteEl) {
    const notes = t("platformNotes");
    noteEl.textContent = (notes && notes[pl.id]) || "";
  }
  if (cmdEl) cmdEl.textContent = pl.command;
  if (copyBtn) copyBtn.textContent = t("copy");
  if (macExtra) macExtra.hidden = pl.id !== "macos";
  if (installBlock) installBlock.hidden = isMobile;
  if (linkEl) {
    linkEl.hidden = false;
    const resolved = state.platformReleases?.[pl.id];
    linkEl.href = isIos ? state.iosIpa.url : (resolved?.url || pl.releaseUrl);
    const tagSuffix = !isIos && resolved?.tag ? ` (${resolved.tag})` : "";
    linkEl.textContent = isIos ? t("iosIpa") : `${t("downloadBtn")(pl.name)}${tagSuffix}`;
  }
  if (iosToggle) {
    iosToggle.hidden = !isIos;
    iosToggle.setAttribute("aria-expanded", String(state.iosGuideOpen));
    iosToggle.textContent = state.iosGuideOpen ? t("iosCloseGuide") : t("iosOpenGuide");
  }
  if (iosGuide) iosGuide.hidden = !state.iosGuideOpen;
  if (appleGuideLink) appleGuideLink.href = t("iosAppleUrl");
}

function getIosGuideTarget() {
  const id = window.location.hash.slice(1);
  if (!id) return null;
  const target = document.getElementById(id);
  return target?.closest("#ios") ? target : null;
}

function openIosGuideFromHash() {
  const target = getIosGuideTarget();
  if (!target) return;
  if (!state.iosGuideOpen) {
    state.platformId = "ios";
    state.iosGuideOpen = true;
    renderDownloadPanel();
  }
  if (target instanceof HTMLDetailsElement) target.open = true;
  target.scrollIntoView();
}

function renderIosReleaseStatus() {
  const download = document.getElementById("ios-ipa");
  const status = document.getElementById("ios-ipa-status");
  if (!download || !status) return;

  download.hidden = false;
  download.href = state.iosIpa.url;

  if (state.iosIpa.status === "ready") {
    status.dataset.state = "ready";
    status.textContent =
      state.iosIpa.latestTag && state.iosIpa.latestTag !== state.iosIpa.tag
        ? t("iosIpaReadyPrev")(state.iosIpa.tag, state.iosIpa.latestTag)
        : t("iosIpaReady")(state.iosIpa.tag);
  } else if (state.iosIpa.status === "building") {
    status.dataset.state = "building";
    status.textContent = t("iosIpaBuilding")(state.iosIpa.latestTag || t("latest"));
  } else {
    status.dataset.state = "lookup";
    status.textContent = t("iosIpaLookup");
  }

  if (state.platformId === "ios") {
    const linkEl = document.getElementById("artifact-link");
    if (linkEl) linkEl.href = state.iosIpa.url;
  }
}

async function loadRealThemeTokens() {
  try {
    const res = await fetch("/theme-tokens.json");
    if (!res.ok) return;
    const data = await res.json();
    if (Array.isArray(data.themes) && data.themes.length > 0) {
      state.themes = data.themes;
      renderThemeSelectors();
      applyStageThemeTokens();
    }
  } catch {}
}

async function loadIosRelease() {
  try {
    const response = await fetch("https://api.github.com/repos/M4QSZ/agent-orchestrator/releases?per_page=8");
    if (!response.ok) return;
    const releases = await response.json();
    if (!Array.isArray(releases) || releases.length === 0) return;

    const latestTag = releases[0]?.tag_name || null;
    state.platformReleases = {};
    for (const [pid, pl] of Object.entries(PLATFORMS)) {
      for (const rel of releases) {
        if (!Array.isArray(rel?.assets)) continue;
        const match = rel.assets.find((asset) => asset.name === pl.artifact && asset.state === "uploaded");
        if (match?.browser_download_url) {
          state.platformReleases[pid] = { url: match.browser_download_url, tag: rel.tag_name };
          break;
        }
      }
    }
    renderDownloadPanel();

    for (const rel of releases) {
      if (!Array.isArray(rel?.assets)) continue;
      const ipa = rel.assets.find((asset) => asset.name === "Cockpit-iOS.ipa" && asset.state === "uploaded");
      if (ipa?.browser_download_url) {
        state.iosIpa = {
          status: "ready",
          url: ipa.browser_download_url,
          tag: rel.tag_name,
          latestTag,
        };
        renderIosReleaseStatus();
        return;
      }
    }

    state.iosIpa = {
      status: "building",
      url: releases[0]?.html_url || "https://github.com/M4QSZ/agent-orchestrator/releases/latest",
      tag: null,
      latestTag,
    };
    renderIosReleaseStatus();
  } catch {
    // Keep the direct latest/download/Cockpit-iOS.ipa URL usable if GitHub's API is unavailable.
  }
}

let lastNavbarWidth = 0;

function isPopoverOpen(el) {
  try {
    return el.matches(":popover-open");
  } catch {
    return el.classList.contains(":popover-open");
  }
}

function syncNavbarLayout(force = false) {
  const header = document.getElementById("site-header");
  const inner = header?.querySelector(".topbar-inner");
  const menu = document.getElementById("site-menu");
  const menuBtn = header?.querySelector(".menu-button");
  if (!header || !inner || !menu) return;

  const width = inner.clientWidth;
  const wasWide = header.classList.contains("is-wide");
  if (!force && (width === lastNavbarWidth || (!wasWide && width < lastNavbarWidth))) {
    lastNavbarWidth = width;
    return;
  }
  lastNavbarWidth = width;

  const wasOpen = !wasWide && menu.hasAttribute("popover") && isPopoverOpen(menu);
  header.classList.add("is-measuring", "is-wide");
  menu.removeAttribute("popover");
  const fitsWide = inner.scrollWidth <= inner.clientWidth + 1;

  if (!fitsWide) {
    header.classList.remove("is-wide");
    menu.setAttribute("popover", "auto");
    if (wasOpen && typeof menu.showPopover === "function") {
      try { menu.showPopover(); } catch {}
    }
  } else if (menuBtn) {
    menuBtn.setAttribute("aria-expanded", "false");
  }

  requestAnimationFrame(() => header.classList.remove("is-measuring"));
}

function setupResponsiveNavbar() {
  const header = document.getElementById("site-header");
  const menu = document.getElementById("site-menu");
  const menuBtn = header?.querySelector(".menu-button");
  if (!header || !menu) return;

  // Graceful local fallback for older browsers without native Popover API (no external CDN polyfill).
  if (!Object.hasOwn(HTMLElement.prototype, "popover") && menuBtn) {
    menuBtn.addEventListener("click", () => {
      if (!menu.hasAttribute("popover")) return;
      const open = menu.classList.toggle(":popover-open");
      menuBtn.setAttribute("aria-expanded", String(open));
    });
  }

  menu.addEventListener("toggle", (event) => {
    if (menuBtn) menuBtn.setAttribute("aria-expanded", String(event.newState === "open"));
  });

  menu.querySelectorAll("a[href^='#']").forEach((link) => {
    link.addEventListener("click", () => {
      if (menu.hasAttribute("popover") && isPopoverOpen(menu)) {
        if (typeof menu.hidePopover === "function") {
          menu.hidePopover();
        } else {
          menu.classList.remove(":popover-open");
          if (menuBtn) menuBtn.setAttribute("aria-expanded", "false");
        }
      }
    });
  });

  if (typeof ResizeObserver !== "undefined") {
    const ro = new ResizeObserver(() => syncNavbarLayout(false));
    ro.observe(header);
    ro.observe(header.querySelector(".topbar-inner"));
  }
  document.fonts.ready.then(() => syncNavbarLayout(true));
  window.addEventListener("resize", () => syncNavbarLayout(false));
  syncNavbarLayout(true);
}

// Native lazy loading can prefetch more than a screen ahead on mobile.
function whenNear(element, run, margin = 260) {
  if (!("IntersectionObserver" in window)) return run();
  const observer = new IntersectionObserver(entries => {
    if (!entries.some(entry => entry.isIntersecting)) return;
    observer.disconnect();
    run();
  }, { rootMargin: margin + "px 0px" });
  observer.observe(element);
}

function setupTours() {
  const viewer = document.getElementById("viewer");
  for (const gallery of document.querySelectorAll(".gallery")) setupGallery(gallery, viewer, whenNear);
  setupPlayer(
    document.getElementById("demo"),
    document.querySelectorAll("[data-demo]"),
    window.matchMedia("(max-width: 680px) and (orientation: portrait)"),
  );
  document.querySelectorAll("dialog").forEach(dialog => {
    dialog.addEventListener("click", event => {
      if (event.target === dialog) dialog.close();
    });
  });
  const header = document.getElementById("site-header");
  let lastGlass;
  const syncGlass = () => {
    const glass = window.scrollY > 24;
    if (lastGlass === glass) return;
    lastGlass = glass;
    header.classList.toggle("scrolled", glass);
  };
  syncGlass();
  window.addEventListener("scroll", syncGlass, { passive: true });
}

// Decorative scenes share the same motion settings and keep the links still.
function setupUniverses(scene) {
  const key = "cockpit_suite_universe";
  const menu = scene.querySelector(".scene-menu");
  const buttons = [...menu.querySelectorAll("[data-sky]")];
  const trace = scene.querySelector(".trace");
  const points = [[8,27],[19,32],[32,11],[43,16],[75,16],[82,28],[92,19],[94,52],
    [89,59],[92,73],[79,78],[67,84],[55,81],[38,94],[34,77],[25,70],[18,77],[9,67],[10,48]];
  function select(id, save) {
    if (!buttons.some(button => button.dataset.sky === id)) id = "orbit";
    scene.dataset.universe = id;
    trace.classList.remove("active");
    for (const button of buttons) {
      button.setAttribute("aria-pressed", String(button.dataset.sky === id));
    }
    if (save) {
      try { localStorage.setItem(key, id); } catch {}
    }
  }
  let saved;
  try { saved = localStorage.getItem(key); } catch {}
  select(new URLSearchParams(location.search).get("sky") || saved, false);
  for (const button of buttons) button.addEventListener("click", () => select(button.dataset.sky, true));
  menu.hidden = false;
  let pending = 0;
  function connect(event) {
    if (scene.dataset.universe !== "atlas" || !scene.classList.contains("moving")) return;
    if (pending) cancelAnimationFrame(pending);
    pending = requestAnimationFrame(() => draw(event));
  }
  function draw(event) {
    pending = 0;
    if (scene.dataset.universe !== "atlas" || !scene.classList.contains("moving")) return;
    const rect = trace.getBoundingClientRect();
    const x = 100 * (event.clientX - rect.left) / rect.width;
    const y = 100 * (event.clientY - rect.top) / rect.height;
    const distance = ([u,v]) => (x-u)**2 + (y-v)**2;
    let a, b, first = Infinity, second = Infinity;
    for (const point of points) {
      const d = distance(point);
      if (d < first) {
        [a, b, first, second] = [point, a, d, first];
      } else if (d < second) {
        b = point;
        second = d;
      }
    }
    trace.querySelector("path").setAttribute("d", "M" + a + "L" + x + "," + y + "L" + b);
    const star = trace.querySelector("circle");
    star.setAttribute("cx", x);
    star.setAttribute("cy", y);
    trace.classList.add("active");
  }
  scene.addEventListener("pointermove", connect, {passive:true});
  scene.addEventListener("pointerdown", connect, {passive:true});
  scene.addEventListener("pointerleave", () => { cancelAnimationFrame(pending); trace.classList.remove("active"); });
}


// Write only to the composited layers that changed. The controls, typography
// and other descendants never inherit frame-by-frame CSS variables.
function setupMotion() {
  const scene = document.querySelector(".universe");
  setupUniverses(scene);
  const control = scene.querySelector(".motion-toggle");
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const fine = matchMedia("(hover: hover) and (pointer: fine)");
  const key = "cockpit_web_pause";
  let paused = false;
  try { paused = localStorage.getItem(key) === "1"; } catch {}
  let visible = true;
  let running = false;
  let frame = 0;
  let targetX = 0, targetY = 0;
  const layers = [
    [".starfield", -.38, .15], [".polar", .66, .08], [".ringed", .9, -.055],
    [".belt", 1.4, -.14], [".system", .68, 0], [".copper", .46, .045],
  ].flatMap(([selector, depth, drift]) =>
    Array.from(scene.querySelectorAll(selector), el => ({ el, depth, drift })));
  function paint() {
    frame = 0;
    const scroll = Math.max(0, window.scrollY);
    for (const layer of layers) {
      const x = Math.round(targetX * layer.depth * 2) / 2;
      const y = Math.round((targetY * layer.depth + scroll * layer.drift) * 2) / 2;
      if (x === layer.x && y === layer.y) continue;
      layer.x = x;
      layer.y = y;
      layer.el.style.transform = "translate3d(" + x + "px," + y + "px,0)";
    }
  }
  function schedule() {
    if (running && !frame) frame = requestAnimationFrame(paint);
  }
  function center() {
    targetX = targetY = 0;
    schedule();
  }
  function sync() {
    const enabled = !paused && !reduced.matches;
    running = enabled && visible && !document.hidden;
    document.documentElement.classList.toggle("motion-enabled", enabled && !document.hidden);
    scene.classList.toggle("moving", running);
    control.hidden = reduced.matches;
    control.dataset.label = paused ? "resume" : "pause";
    control.setAttribute("aria-label", t(control.dataset.label));
    if (running) schedule();
    else {
      cancelAnimationFrame(frame);
      frame = 0;
      if (reduced.matches) {
        targetX = targetY = 0;
        for (const layer of layers) {
          layer.el.style.removeProperty("transform");
          layer.x = layer.y = undefined;
        }
      }
    }
  }
  scene.addEventListener("pointermove", event => {
    if (!running || !fine.matches || event.pointerType === "touch") return;
    targetX = (event.clientX / innerWidth - .5) * 32;
    targetY = (event.clientY / innerHeight - .5) * 22;
    schedule();
  });
  scene.addEventListener("pointerleave", center);
  window.addEventListener("scroll", schedule, { passive: true });
  document.addEventListener("visibilitychange", sync);
  reduced.addEventListener("change", sync);
  control.addEventListener("click", () => {
    paused = !paused;
    try { localStorage.setItem(key, paused ? "1" : "0"); } catch {}
    sync();
  });
  sync();
  if (!("IntersectionObserver" in window)) return;
  const view = new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    sync();
  });
  view.observe(scene);

  const reveal = new IntersectionObserver(entries => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      reveal.unobserve(entry.target);
      if (!paused && !reduced.matches) entry.target.classList.add("arrive");
    }
  }, { rootMargin: "0px 0px -4% 0px" });
  for (const el of document.querySelectorAll(".product-head, .gallery, .upcoming article, .native, .updates, footer p")) {
    reveal.observe(el);
  }
}

function init() {
  const params = new URLSearchParams(location.search);
  if (params.has("checkout") || params.has("claim") || location.hash === "#planes") {
    void import("./pricing.js");
  } else {
    whenNear(document.getElementById("planes"), () => import("./pricing.js"), 1100);
  }
  if (getIosGuideTarget()) void loadIosRelease();
  else whenNear(document.getElementById("descargar"), loadIosRelease, 850);
  setupResponsiveNavbar();

  bindLanguage(applyI18n);

  document.querySelectorAll("[data-view]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.viewMode = btn.dataset.view || "both";
      renderCaptureStage();
    });
  });

  renderPlatformTabs();
  applyI18n(state.lang);
  setupTours();
  setupMotion();

  const copyBtn = document.getElementById("copy-command");
  if (copyBtn) {
    copyBtn.addEventListener("click", async () => {
      const pl = PLATFORMS[state.platformId] || PLATFORMS.windows;
      try {
        await navigator.clipboard.writeText(pl.command);
        copyBtn.textContent = t("copied");
        setTimeout(() => { copyBtn.textContent = t("copy"); }, 1600);
      } catch {
        copyBtn.textContent = t("copyFail");
      }
    });
  }

  document.getElementById("ios-guide-toggle")?.addEventListener("click", () => {
    setIosGuideOpen(!state.iosGuideOpen, { scroll: !state.iosGuideOpen });
  });

  document.getElementById("ios-guide-close")?.addEventListener("click", () => {
    setIosGuideOpen(false);
    document.getElementById("ios-guide-toggle")?.focus();
  });

  document.querySelectorAll('.ios-methods-grid a[href^="#"]').forEach((link) => {
    link.addEventListener("click", () => {
      const target = document.getElementById(link.getAttribute("href").slice(1));
      if (target instanceof HTMLDetailsElement) target.open = true;
    });
  });

  openIosGuideFromHash();
  window.addEventListener("hashchange", openIosGuideFromHash);
  const themes = document.querySelector(".theme-showcase");
  themes.addEventListener("toggle", () => {
    if (themes.open) renderCaptureStage();
  });
  if (themes.open) void loadRealThemeTokens();
  else themes.addEventListener("toggle", () => loadRealThemeTokens(), { once: true });
}

init();
