/**
 * Cockpit Suite public landing page controller:
 * - Bilingual EN | ES toggle with stable shareable URLs
 * - Real presentation video player (16:9 Web & 9:16 Reels) with graceful fallback
 * - Native Cockpit and Cluster galleries plus the Cockpit theme comparison
 * - 5-platform download center with 1-click copy & UA auto-detection
 */
import {
  PLATFORMS,
  SHOWCASE_THEMES,
  detectPlatformFromUA,
  resolveShowcaseMedia,
} from "./showcase_logic.mjs";

import { updateMetadata } from "./seo.js";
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
  updateMetadata(lang);
  if (document.querySelector(".theme-showcase").open) {
    renderThemeSelectors();
    renderCaptureStage();
  } else {
    document.getElementById("desktop-frame").replaceChildren();
    document.getElementById("phone-frame").replaceChildren();
    document.getElementById("capture-status").textContent = "";
  }
  renderDownloadPanel();
  renderIosReleaseStatus();
  renderCockpitNews();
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

// The static card is the fallback; a newer GitHub release replaces its version, date and notes.
function renderCockpitNews() {
  const card = document.getElementById("cockpit-news");
  const release = state.latestRelease;
  if (!card || !release?.tag_name || !release.published_at) return;
  const title = card.querySelector("h3");
  const shown = title.textContent.split(" v")[1] || "";
  const version = release.tag_name.replace(/^v/, "");
  if (version.localeCompare(shown, undefined, { numeric: true }) < 0) return;
  if (version === shown && !card.dataset.live) return;
  card.dataset.live = "true";
  title.textContent = "Cockpit v" + version;
  const time = card.querySelector("time");
  time.dateTime = release.published_at.slice(0, 10);
  time.removeAttribute("data-i18n");
  time.textContent = new Date(release.published_at).toLocaleDateString(state.lang, { year: "numeric", month: "short", day: "numeric" });
  const notes = String(release.body || "").split(/\r?\n/)
    .filter((line) => line.startsWith("- "))
    .slice(0, 3)
    .map((line) => line.slice(2).replaceAll("`", ""))
    .join(" ");
  const text = card.querySelector("p");
  text.removeAttribute("data-i18n");
  text.lang = notes ? "en" : state.lang;
  text.textContent = notes || I18N[state.lang].newsFallback;
}

let releasesRequested = false;

async function loadIosRelease() {
  if (releasesRequested) return;
  releasesRequested = true;
  try {
    const response = await fetch("https://api.github.com/repos/M4QSZ/agent-orchestrator/releases?per_page=8");
    if (!response.ok) return;
    const releases = await response.json();
    if (!Array.isArray(releases) || releases.length === 0) return;

    state.latestRelease = releases[0];
    renderCockpitNews();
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

// Every scene has a permanent owner. Only visible scenes participate in a frame.
function setupMotion() {
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const fine = matchMedia("(hover: hover) and (pointer: fine)");
  const controls = document.querySelectorAll(".motion-toggle");
  const key = "cockpit_web_pause";
  let paused = false;
  try { paused = localStorage.getItem(key) === "1"; } catch {}
  let frame = 0;
  const visible = new Set();
  const scenes = new Map();
  const atlas = document.querySelector('[data-universe="atlas"]');
  const trace = atlas.querySelector(".trace");
  const line = trace.querySelector("path");
  const star = trace.querySelector("circle");
  // Same coordinates as the vertices in both atlas SVGs.
  const points = [[3,395],[128,258],[304,304],[343,151],[500,101],[567,180],[687,149],[1160,6],[1210,158],[1130,194],[1310,270],[1480,185],[1530,290],[1630,279],[1365,300],[1501,504],[1417,570],[1478,701],[1260,749],[1207,677],[1075,807],[875,775],[764,953],[1,741],[151,643],[289,740],[399,669],[537,741],[605,900],[716,904],[206,339],[165,462],[306,541],[369,471],[377,387],[302,304]];

  function drawTrace({ pointer, rect }) {
    if (!pointer) return trace.classList.remove("active");
    const x = pointer.x - rect.left, y = pointer.y - rect.top;
    const w = rect.width, h = rect.height;
    let a, b, first = Infinity, second = Infinity;
    for (const [u, v] of points) {
      const px = u * w / 1600, py = v * h / 960;
      const d = (x - px) ** 2 + (y - py) ** 2;
      if (d >= second) continue;
      if (d < first) {
        [a, b, first, second] = [[px, py], a, d, first];
      } else {
        b = [px, py];
        second = d;
      }
    }
    trace.setAttribute("viewBox", [0, 0, w, h].join(" "));
    line.setAttribute("d", "M" + a + "L" + x + "," + y + "L" + b);
    star.setAttribute("cx", x);
    star.setAttribute("cy", y);
    trace.classList.add("active");
  }

  function paint() {
    frame = 0;
    // Read bounds together before touching styles. Never translate the title or the eclipse.
    for (const view of visible) view.rect = view.scene.getBoundingClientRect();
    for (const view of visible) {
      const { scene, pointer, rect, layers } = view;
      const scroll = Math.max(-500, Math.min(500, innerHeight / 2 - rect.top - rect.height / 2));
      const dx = pointer ? ((pointer.x - rect.left) / rect.width - .5) * 26 : 0;
      const dy = pointer ? ((pointer.y - rect.top) / rect.height - .5) * 18 : 0;
      for (const layer of layers) {
        const x = Math.round(dx * layer.depth);
        const y = Math.round(dy * layer.depth + scroll * layer.drift);
        if (x === layer.x && y === layer.y) continue;
        layer.x = x;
        layer.y = y;
        layer.el.style.transform = "translate3d(" + x + "px," + y + "px,0)";
      }
      if (scene === atlas) drawTrace(view);
    }
  }
  function schedule() {
    if (visible.size && !frame) frame = requestAnimationFrame(paint);
  }
  function sync() {
    const enabled = !paused && !reduced.matches && !document.hidden;
    const running = enabled && !document.querySelector("dialog[open]");
    document.documentElement.classList.toggle("motion-enabled", enabled);
    visible.clear();
    for (const view of scenes.values()) {
      const active = running && view.inView;
      view.scene.classList.toggle("moving", active);
      if (active) visible.add(view);
      else view.pointer = null;
      if (reduced.matches) {
        for (const layer of view.layers) {
          layer.el.style.removeProperty("transform");
          layer.x = layer.y = undefined;
        }
      }
    }
    if (!atlas.classList.contains("moving")) trace.classList.remove("active");
    for (const control of controls) {
      control.hidden = reduced.matches;
      control.dataset.label = paused ? "resume" : "pause";
      control.setAttribute("aria-label", t(control.dataset.label));
    }
    if (!visible.size && frame) {
      cancelAnimationFrame(frame);
      frame = 0;
    }
    schedule();
  }
  // The sticky bar covers the last part of the previous scene at an anchor.
  // Edge contact alone also counts as intersection in the browser.
  const header = document.getElementById("site-header");
  let observer, barHeight;
  function observeScenes() {
    if (!("IntersectionObserver" in window) || barHeight === header.offsetHeight) return;
    barHeight = header.offsetHeight;
    observer?.disconnect();
    observer = new IntersectionObserver((entries, source) => {
      if (source !== observer) return;
      for (const entry of entries) scenes.get(entry.target).inView = entry.isIntersecting;
      sync();
    }, { rootMargin: "-" + (barHeight + 1) + "px 0px -1px" });
    for (const scene of scenes.keys()) observer.observe(scene);
  }
  for (const scene of document.querySelectorAll(".scene")) {
    const layers = [
      [".starfield", -.38, .046], [".polar", .66, .05], [".ringed", .9, -.055],
      [".belt", 1.1, -.09], [".system", .62, 0], [".copper", .46, .04],
      [".ember-disc, .ember-moons", -.65, .042],
    ].flatMap(([selector, depth, drift]) =>
      Array.from(scene.querySelectorAll(selector), el => ({ el, depth, drift })));
    const view = { scene, layers, inView: !("IntersectionObserver" in window), pointer: null };
    scenes.set(scene, view);
    scene.addEventListener("pointermove", event => {
      if (!visible.has(view) || !fine.matches || event.pointerType === "touch") return;
      view.pointer = { x: event.clientX, y: event.clientY };
      schedule();
    }, { passive: true });
    scene.addEventListener("pointerleave", () => { view.pointer = null; schedule(); });
  }
  for (const control of controls) {
    control.addEventListener("click", () => {
      paused = !paused;
      try { localStorage.setItem(key, paused ? "1" : "0"); } catch {}
      sync();
    });
  }
  observeScenes();
  if ("ResizeObserver" in window) new ResizeObserver(observeScenes).observe(header);
  const modals = new MutationObserver(sync);
  for (const dialog of document.querySelectorAll("dialog")) {
    modals.observe(dialog, { attributes: true, attributeFilter: ["open"] });
  }
  window.addEventListener("scroll", schedule, { passive: true });
  window.addEventListener("resize", schedule);
  document.addEventListener("visibilitychange", sync);
  reduced.addEventListener("change", sync);
  sync();
}

// Index the translated content on first use, including collapsed details.
function setupFinder() {
  const dialog = document.getElementById("finder");
  const input = dialog.querySelector("input");
  const list = document.getElementById("matches");
  const status = document.getElementById("match-count");
  const opener = document.querySelector(".search-trigger");
  const normalize = value => value.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();
  const label = item => item.querySelector("summary span, .feature-title, h2").textContent;
  const items = [...document.querySelectorAll(".topic-grid details, .studios details, [data-shot], #developers, #descargar, #planes")];
  let entries;

  function reveal() {
    const target = document.getElementById(location.hash.slice(1));
    if (!items.includes(target)) return;
    if (target.matches("details")) target.open = true;
    if (target.matches("[data-shot]")) target.click();
    const focus = target.querySelector("summary, h2") || target;
    if (dialog.open) dialog.close();
    focus.focus({ preventScroll: true });
    target.scrollIntoView({ block: "start" });
  }
  function showMatches() {
    const words = normalize(input.value).split(/\s+/).filter(Boolean);
    const matches = entries.filter(entry => words.length
      ? words.every(word => entry.index.includes(word))
      : entry.suggested);
    if (words.length) {
      const score = entry => words.filter(word => normalize(entry.title).includes(word)).length;
      matches.sort((a, b) => score(b) - score(a));
    }
    const links = matches.map(({ item, group, title }) => {
      const link = document.createElement("a");
      link.href = "#" + item.id;
      const badge = document.createElement("span");
      badge.textContent = group;
      link.append(badge, title);
      link.addEventListener("click", event => {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
        event.preventDefault();
        if (location.hash !== link.hash) history.pushState(null, "", link.hash);
        reveal();
      });
      return link;
    });
    list.replaceChildren(...links);
    list.scrollTop = 0;
    status.textContent = !words.length ? t("suggested") :
      matches.length ? t("matches") + " " + matches.length : t("noMatches");
  }

  function open() {
    if (document.querySelector("dialog[open]")) return;
    entries = items.map(item => {
      const section = item.closest(".product");
      const group = item.id === "developers" ? t("developers") : section?.querySelector("h2").textContent || "Cockpit";
      const title = label(item);
      const body = item.querySelector(".developer-list, p, .feature-copy")?.textContent || "";
      const context = item.id === "descargar" ? Object.values(t("platformNotes")).join(" ") : "";
      const suggested = item.matches(".topic-grid details:first-child, #descargar, #planes");
      return { item, group, title, suggested, index: normalize([group, title, body, context].join(" ")) };
    });
    input.value = "";
    showMatches();
    dialog.showModal();
    input.focus();
  }

  opener.addEventListener("click", open);
  input.addEventListener("input", showMatches);
  dialog.addEventListener("keydown", event => {
    if (event.key === "Enter" && event.target === input) {
      event.preventDefault();
      list.firstElementChild?.click();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (event.target === input) list.firstElementChild?.focus();
      else if (list.contains(event.target)) {
        const next = event.key === "ArrowDown" ? event.target.nextElementSibling : event.target.previousElementSibling;
        (next || input).focus();
      }
    }
  });
  document.addEventListener("keydown", event => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k" && !event.altKey && !event.shiftKey) {
      if (document.querySelector("dialog[open]")) return;
      event.preventDefault();
      open();
    }
  });
  window.addEventListener("hashchange", reveal);
  if (location.hash) reveal();
}

function init() {
  function cleanHomeUrl() {
    if (location.hash !== "#top") return;
    history.replaceState(history.state, "", location.pathname + location.search);
    // Interrupt any smooth scroll still heading to a previous section.
    window.scrollTo({ top: 0 });
  }
  cleanHomeUrl();
  window.addEventListener("hashchange", cleanHomeUrl);
  const params = new URLSearchParams(location.search);
  function loadPlans() {
    document.getElementById("plan-styles").media = "all";
    void import("./pricing.js");
  }
  if (params.has("checkout") || params.has("claim") || location.hash === "#planes") {
    loadPlans();
  } else {
    whenNear(document.getElementById("planes"), loadPlans, 1100);
  }
  if (getIosGuideTarget()) void loadIosRelease();
  else {
    whenNear(document.getElementById("descargar"), loadIosRelease, 850);
    whenNear(document.getElementById("updates"), loadIosRelease, 850);
  }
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
  setupFinder();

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
    if (themes.open) {
      renderThemeSelectors();
      renderCaptureStage();
    }
  });
  if (themes.open) void loadRealThemeTokens();
  else themes.addEventListener("toggle", () => loadRealThemeTokens(), { once: true });
}

init();
