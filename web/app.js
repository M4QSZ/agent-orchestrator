/**
 * Cockpit public landing page controller:
 * - Bilingual EN | ES toggle (persisted in localStorage, defaults to EN)
 * - Real presentation video player (16:9 Web & 9:16 Reels) with graceful fallback
 * - 100% REAL Desktop GPUI + Mobile UI showcase synced with /theme-tokens.json (18 real themes)
 * - 5-platform download center with 1-click copy & UA auto-detection
 */
import {
  PLATFORMS,
  SHOWCASE_THEMES,
  detectPlatformFromUA,
  resolveShowcaseMedia,
} from "./showcase_logic.mjs";

const LANG_KEY = "cockpit_web_lang_v1";

const I18N = {
  en: {
    title: "Cockpit | Native AI workspace",
    skip: "Skip to content",
    nav: "Main navigation",
    language: "Language",
    showcase: "Showcase",
    studios: "Studios",
    pricing: "Pricing",
    download: "Download",
    headline1: "Multi-AI Workspace.",
    headline2: "1 Native Rust App.",
    headline3: "Zero Electron.",
    intro: "Unify Claude, Codex, Antigravity, OpenCode, local Ollama models and any custom API in one workspace. Code by speaking and continue on your phone.",
    watch: "Watch demo",
    presentation: "Product walkthrough",
    formats: "Video format",
    reelsDownload: "Download Reels",
    videoLabel: "Cockpit presentation video",
    heroAlt: "Cockpit native desktop workspace",
    videoUnavailable: "Video unavailable. Showing a desktop capture.",
    captureHeading: "Inside Cockpit",
    captureIntro: "Explore the real native desktop and mobile clients side by side across themes.",
    devices: "Device view",
    both: "PC + Phone",
    desktop: "Desktop (PC)",
    phone: "Phone (4G/Wi-Fi)",
    simple: "Simple Mode",
    caption: "Real captures of the native Rust + GPUI desktop and the mobile client, using synthetic demo workspaces.",
    featured: "Featured captures",
    palette: "All 18 themes",
    coreHeading: "A native core. Optional studios.",
    coreIntro: "Start with your AI workspace. Connect the studios you use.",
    core1: "Multi-AI orchestration",
    desc1: "Work across Claude Code, Codex CLI, Antigravity, OpenCode, Ollama, LM Studio, OpenRouter or any custom API. Code hands-free with Live Voice, 9 LSPs and token-saving MCP tools.",
    spec1: "BYOK + Local LLMs · 18 themes · WCAG AAA · Live Voice",
    core2: "Encrypted mobile control",
    desc2: "Pair the Kotlin Android app, SwiftUI iOS app or mobile web PWA. Switch between your local network and the Cloudflare Relay on 4G with AES-256-GCM encryption.",
    core3: "Canva Editable Template Studio 2026",
    desc3: "Build from 20 parametric archetypes. Import and polish .pptx decks, compare before and after, remove backgrounds and vectorize SVGs with up to five colors. Edit live through Canva MCP.",
    core4: "WhatsApp Business 2026",
    desc4: "Connect Meta Cloud API v23 with Coexistence and a 24/7 relay webhook. Search messages with SQLite FTS5 and transcribe voice notes with Whisper. Prompt-injection checks and human review keep replies under your control.",
    core5: "Roblox Studio & Blender 3D",
    desc5: "Inspect the live Roblox Studio Explorer, audit layouts and track changes during play. Use the $0 Blender pipeline to check topology, rig characters and prepare assets for export.",
    core6: "Math, Music & Video Lab",
    desc6: "Verify proofs in Lean 4 and solve with Z3/SymPy. Master audio in LUFS, convert audio to MIDI, connect your DAW and edit video with FFmpeg keyframes & cut lists.",
    observatory: "Local observatory",
    observatoryText: "Inspect model latency, token usage, edits and mobile relay health.",
    example: "Explore sample data",
    downloadTitle: "Get Cockpit",
    downloadIntro: "Install the native desktop app or pair a mobile client.",
    platform: "Operating system",
    install: "Install command",
    copy: "Copy",
    copied: "Copied",
    macNote: "If Gatekeeper blocks the app in /Applications, run",
    cask: "Homebrew Cask template",
    releases: "All releases",
    plansTitle: "Local is free. Cloud is optional.",
    plansIntro: "Bring your own accounts and API keys. Add managed 4G relay or Live Voice minutes when you need them.",
    downloadBtn: (name) => `Download for ${name}`,
    sourceBtn: (name) => `Open ${name} guide`,
    fallbackStatus: "Showing fallback Windows capture.",
    platformNotes: {
      windows: "Windows 10/11 (x64) · Native Rust + GPUI (DirectX) · Portable ZIP or 1-command PowerShell installer.",
      macos: "macOS Apple Silicon (ARM64) · Native Rust + GPUI (Metal) · Draggable .dmg with ad-hoc signature + CLI.",
      linux: "Linux x86_64 (Wayland / X11) · Native Rust + GPUI (Vulkan) · Tarball or 1-command installer.",
      android: "Android 8.0+ · Native Kotlin companion with AES-256-GCM LAN/4G sync & Live Voice.",
      ios: "iOS 16+ · Native SwiftUI + CryptoKit project, plus zero-install Mobile Web PWA over LAN or 4G.",
    },
  },
  es: {
    title: "Cockpit | Espacio nativo multi-IA",
    skip: "Ir al contenido",
    nav: "Navegación principal",
    language: "Idioma",
    showcase: "Vista real",
    studios: "Estudios",
    pricing: "Planes",
    download: "Descargar",
    headline1: "Espacio Multi-IA.",
    headline2: "1 App en Rust.",
    headline3: "Cero Electron.",
    intro: "Unifica Claude, Codex, Antigravity, OpenCode, modelos locales Ollama y cualquier API propia en un solo espacio. Programa hablando y sigue desde tu teléfono.",
    watch: "Ver presentación",
    presentation: "Video de presentación",
    formats: "Formato de video",
    reelsDownload: "Descargar Reels",
    videoLabel: "Video de presentación de Cockpit",
    heroAlt: "Espacio nativo de Cockpit en escritorio",
    videoUnavailable: "Video no disponible. Mostrando captura de escritorio.",
    captureHeading: "Cockpit por dentro",
    captureIntro: "Explora la app nativa de escritorio y el cliente móvil reales lado a lado en distintos estilos.",
    devices: "Vista de dispositivo",
    both: "PC + Teléfono",
    desktop: "Escritorio (PC)",
    phone: "Teléfono (4G/Wi-Fi)",
    simple: "Modo Sencillo",
    caption: "Capturas reales de la app nativa Rust + GPUI y del cliente móvil usando perfiles de demostración sintéticos.",
    featured: "Capturas por estilo",
    palette: "Los 18 temas reales",
    coreHeading: "Un núcleo nativo. Estudios opcionales.",
    coreIntro: "Empieza con tu espacio multi-IA. Activa solo los estudios que necesites.",
    core1: "Orquestación multi-IA",
    desc1: "Trabaja con Claude Code, Codex CLI, Antigravity, OpenCode, Ollama, LM Studio, OpenRouter o cualquier API propia. Programa hablando con Voz en Vivo, 9 LSPs y herramientas MCP que ahorran tokens.",
    spec1: "APIs propias + LLMs locales · 18 temas · WCAG AAA · Voz en vivo",
    core2: "Control móvil cifrado",
    desc2: "Empareja la app nativa Android (Kotlin), iOS (SwiftUI) o PWA móvil. Cambia entre Wi-Fi local y Cloudflare Relay por 4G con cifrado AES-256-GCM.",
    core3: "Canva Editable Template Studio 2026",
    desc3: "Crea desde 20 arquetipos paramétricos. Importa y pule archivos .pptx, compara antes y después, recorta fondos y vectoriza logos SVG de hasta 5 colores. Edita en vivo con Canva MCP.",
    core4: "WhatsApp Business 2026",
    desc4: "Conecta Meta Cloud API v23 con Coexistence y webhook 24/7 en tu Relay. Busca chats con SQLite FTS5 y transcribe notas de voz con Whisper. Escáner anti-inyección y aprobación humana obligatoria.",
    core5: "Roblox Studio y Blender 3D",
    desc5: "Inspecciona el Explorer de Roblox Studio en vivo, audita interfaces y valida durante Play. Usa el pipeline Blender a $0 para topología, rig R15 y exportación lista para juego.",
    core6: "Matemáticas, Música y Video",
    desc6: "Verifica pruebas en Lean 4 y resuelve con Z3/SymPy. Masteriza audio en LUFS, convierte audio a MIDI, conecta tu DAW y edita video con keyframes y listas de corte FFmpeg.",
    observatory: "Observatorio local",
    observatoryText: "Inspecciona latencia por modelo, consumo de tokens, diffs y salud del relay móvil.",
    example: "Ver datos de ejemplo",
    downloadTitle: "Descargar Cockpit",
    downloadIntro: "Instala la app nativa de escritorio o vincula tu teléfono en menos de 2 minutos.",
    platform: "Sistema operativo",
    install: "Comando de instalación",
    copy: "Copiar",
    copied: "Copiado",
    macNote: "Si Gatekeeper bloquea la app en /Applications, ejecuta",
    cask: "Plantilla Homebrew Cask",
    releases: "Todas las versiones",
    plansTitle: "Local es gratis. La nube es opcional.",
    plansIntro: "Usa tus propias cuentas y API keys. Añade relay 4G gestionado o minutos de Voz en Vivo solo cuando los necesites.",
    downloadBtn: (name) => `Descargar para ${name}`,
    sourceBtn: (name) => `Ver guía para ${name}`,
    fallbackStatus: "Mostrando captura base de Windows.",
    platformNotes: {
      windows: "Windows 10/11 (x64) · Nativo Rust + GPUI (DirectX) · ZIP portable o instalador PowerShell en 1 comando.",
      macos: "macOS Apple Silicon (ARM64) · Nativo Rust + GPUI (Metal) · .dmg arrastrable con firma ad-hoc + CLI.",
      linux: "Linux x86_64 (Wayland / X11) · Nativo Rust + GPUI (Vulkan) · Tarball o instalador en 1 comando.",
      android: "Android 8.0+ · App nativa Kotlin con sincronización E2EE AES-256-GCM por LAN/4G y Voz en vivo.",
      ios: "iOS 16+ · Proyecto nativo SwiftUI + CryptoKit más PWA móvil sin instalación por LAN o 4G.",
    },
  },
};

const FALLBACK_THEMES = [
  { id: "cockpit-graphite", name: "Cockpit Graphite", short_name: "Graphite", bg: "#18181c", border: "#2b2b34", primary: "#e8e8ed" },
  { id: "tokyo-night", name: "Tokyo Night", short_name: "Tokyo", bg: "#1a1b26", border: "#323850", primary: "#7aa2f7" },
  { id: "catppuccin-mocha", name: "Catppuccin Mocha", short_name: "Mocha", bg: "#1e1e2e", border: "#3b3d52", primary: "#cba6f7" },
  { id: "rose-pine", name: "Rosé Pine", short_name: "Rosé Pine", bg: "#191724", border: "#373352", primary: "#ebbcba" },
  { id: "everforest-dark", name: "Everforest Dark", short_name: "Everforest", bg: "#2d353b", border: "#4b565c", primary: "#7fbbb3" },
  { id: "paper-light", name: "Paper Light", short_name: "Paper", bg: "#ffffff", border: "#d5dae4", primary: "#18181b" },
];

const state = {
  lang: (() => {
    try {
      const saved = localStorage.getItem(LANG_KEY);
      if (saved === "en" || saved === "es") return saved;
    } catch {}
    return "en";
  })(),
  viewMode: "both",
  themeId: SHOWCASE_THEMES[0],
  videoFormat: "16x9",
  platformId: detectPlatformFromUA(navigator.userAgent),
  themes: FALLBACK_THEMES,
};

function t(key) {
  const dict = I18N[state.lang] || I18N.en;
  return dict[key] ?? I18N.en[key] ?? key;
}

function findTheme(id) {
  return state.themes.find((item) => item.id === id) || FALLBACK_THEMES[0];
}

function applyI18n() {
  document.documentElement.lang = state.lang;
  document.title = t("title");
  document.querySelectorAll("[data-i18n]").forEach((el) => {
    const val = t(el.dataset.i18n);
    if (typeof val === "string") el.textContent = val;
  });
  document.querySelectorAll("[data-label]").forEach((el) => {
    const val = t(el.dataset.label);
    if (typeof val === "string") el.setAttribute("aria-label", val);
  });
  document.querySelectorAll("[data-alt]").forEach((el) => {
    const val = t(el.dataset.alt);
    if (typeof val === "string") el.setAttribute("alt", val);
  });
  document.querySelectorAll("[data-lang]").forEach((btn) => {
    btn.setAttribute("aria-pressed", String(btn.dataset.lang === state.lang));
  });
  renderDownloadPanel();
  renderVideoFormat();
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
  const media = resolveShowcaseMedia(state.themeId, state.viewMode);
  const th = findTheme(state.themeId);
  if (statusEl) statusEl.textContent = "";

  if (media.desktop) {
    desktopBox.hidden = false;
    const img = document.createElement("img");
    img.src = media.desktop;
    img.alt = `Cockpit Desktop (${state.viewMode === "simple" ? "Simple Mode" : th.name})`;
    img.loading = "eager";
    img.decoding = "async";
    img.onerror = () => {
      if (!img.dataset.fallbackUsed) {
        img.dataset.fallbackUsed = "1";
        img.src = media.desktopFallback;
        if (statusEl) statusEl.textContent = t("fallbackStatus");
      }
    };
    desktopBox.replaceChildren(img);
  } else {
    desktopBox.hidden = true;
    desktopBox.replaceChildren();
  }

  if (media.mobile) {
    phoneBox.hidden = false;
    const img = document.createElement("img");
    img.src = media.mobile;
    img.alt = `Cockpit Mobile Client (${th.name})`;
    img.loading = "eager";
    img.decoding = "async";
    img.onerror = () => {
      if (!img.dataset.fallbackUsed) {
        img.dataset.fallbackUsed = "1";
        img.src = media.mobileFallback;
      }
    };
    phoneBox.replaceChildren(img);
  } else {
    phoneBox.hidden = true;
    phoneBox.replaceChildren();
  }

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
        li.title = `${th.name}${th.tag ? ` · ${th.tag}` : ""}`;
        li.style.setProperty("--dot", th.primary);
        li.style.setProperty("--base", th.bg);
        return li;
      }),
    );
  }
}

const PORTRAIT_MQ = window.matchMedia("(max-width: 680px) and (orientation: portrait)");

function detectVideoFormat() {
  return PORTRAIT_MQ.matches ? "9x16" : "16x9";
}

function renderVideoFormat() {
  const screen = document.querySelector(".screen");
  const video = document.getElementById("presentation");
  const still = document.getElementById("film-still");
  const errEl = document.getElementById("video-error");
  if (!screen || !video) return;

  state.videoFormat = detectVideoFormat();
  screen.dataset.format = state.videoFormat;
  const langSuffix = state.lang === "es" ? "-es" : "";
  const targetSrc =
    state.videoFormat === "9x16"
      ? `/media/cockpit-showcase${langSuffix}-9x16.mp4`
      : `/media/cockpit-showcase${langSuffix}-16x9.mp4`;
  if (state.videoFormat === "9x16") video.removeAttribute("poster");
  else video.setAttribute("poster", `/media/cockpit-showcase${langSuffix}-poster.jpg`);

  if (video.getAttribute("src") !== targetSrc) {
    video.hidden = false;
    if (still) still.hidden = true;
    if (errEl) errEl.hidden = true;
    video.setAttribute("src", targetSrc);
    video.load();
    video.play().catch(() => {});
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
      btn.setAttribute("aria-pressed", String(pl.id === state.platformId));
      btn.addEventListener("click", () => {
        state.platformId = pl.id;
        renderDownloadPanel();
      });
      return btn;
    }),
  );
}

function renderDownloadPanel() {
  const pl = PLATFORMS[state.platformId] || PLATFORMS.windows;
  const artifactEl = document.getElementById("artifact");
  const noteEl = document.getElementById("platform-note");
  const cmdEl = document.getElementById("install-command");
  const copyBtn = document.getElementById("copy-command");
  const macExtra = document.getElementById("mac-extra");
  const linkEl = document.getElementById("artifact-link");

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
  if (linkEl) {
    linkEl.href = pl.releaseUrl;
    const isSourceOnly = pl.id === "ios";
    linkEl.textContent = isSourceOnly ? t("sourceBtn")(pl.name) : t("downloadBtn")(pl.name);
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

function init() {
  document.querySelectorAll("[data-lang]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = btn.dataset.lang === "es" ? "es" : "en";
      state.lang = next;
      try { localStorage.setItem(LANG_KEY, next); } catch {}
      applyI18n();
    });
  });

  document.querySelectorAll("[data-view]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.viewMode = btn.dataset.view || "both";
      renderCaptureStage();
    });
  });

  PORTRAIT_MQ.addEventListener("change", () => renderVideoFormat());

  const video = document.getElementById("presentation");
  const still = document.getElementById("film-still");
  const errEl = document.getElementById("video-error");
  if (video) {
    video.addEventListener("error", () => {
      video.hidden = true;
      if (still) still.hidden = false;
      if (errEl) errEl.hidden = false;
    });
  }

  const watchBtn = document.getElementById("watch-demo");
  if (watchBtn && video) {
    watchBtn.addEventListener("click", () => {
      video.muted = false;
      video.play().catch(() => {
        video.muted = true;
        video.play().catch(() => {});
      });
    });
  }

  const copyBtn = document.getElementById("copy-command");
  if (copyBtn) {
    copyBtn.addEventListener("click", async () => {
      const pl = PLATFORMS[state.platformId] || PLATFORMS.windows;
      try {
        await navigator.clipboard.writeText(pl.command);
        copyBtn.textContent = t("copied");
        setTimeout(() => { copyBtn.textContent = t("copy"); }, 1600);
      } catch {}
    });
  }

  renderThemeSelectors();
  renderPlatformTabs();
  applyI18n();
  renderCaptureStage();
  renderVideoFormat();
  loadRealThemeTokens();
}

init();
