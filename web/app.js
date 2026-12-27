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
import { setupCleanHomeUrl, setupHeaderScroll, setupResponsiveNavbar, syncNavbarLayout } from "./navigation.js";
import { setupMotion } from "./motion.js";
import { setupFinder } from "./finder.js";
import { loadIosRelease, renderCockpitNews } from "./releases.js";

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
  renderCockpitNews(state);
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
  setupHeaderScroll();
}

function init() {
  setupCleanHomeUrl();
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
  const loadReleases = () => loadIosRelease(state, { renderDownloadPanel, renderIosReleaseStatus });
  if (getIosGuideTarget()) void loadReleases();
  else {
    whenNear(document.getElementById("descargar"), loadReleases, 850);
    whenNear(document.getElementById("updates"), loadReleases, 850);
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
  setupMotion(t);
  setupFinder(t);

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
