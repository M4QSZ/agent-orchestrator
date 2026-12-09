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
    iosTitle: "Cockpit on iPhone and iPad",
    iosIntro: "Install the native app for free or connect over Wi-Fi from Safari.",
    iosSafariTitle: "Use Safari over Wi-Fi",
    iosStepNetwork: "Connect your iPhone or iPad and the computer to the same network. Keep the computer awake with Cockpit running.",
    iosStepDesktop: "On the computer, open Devices → This device. Generate a QR code if prompted, then expand Advanced network to find the Wi-Fi address.",
    iosStepAddress: "Open your computer’s Wi-Fi address in Safari, for example",
    iosStepHome: "For a Home Screen icon, tap Share → Add to Home Screen. Turn on Open as Web App if shown, tap Add, then open Cockpit from the new icon.",
    iosStepPair: "Enter the 8-digit code shown on the computer and tap Pair. If the code has expired (120 seconds), generate a new one.",
    iosRelayTitle: "Away from home",
    iosRelay: "In Devices → This device, select Enable 4G on the computer. Use the managed relay with Cockpit Cloud/Pro or configure your own Cloudflare Worker in Advanced network. Once it’s ready, copy the full HTTPS link, open it in Safari, and pair with a new code.",
    iosNativeTitle: "Install the native app",
    iosNative: "You need iOS or iPadOS 16 or later, a Windows PC or Mac, a USB cable, and your free Apple Account. Cockpit is installed directly on your device using Sideloadly.",
    iosIpa: "Download Cockpit for iOS (.ipa)",
    iosReleaseLink: "Check available downloads",
    iosIpaLookup: "Look for Cockpit-iOS.ipa in the downloads. The Xcode and Safari guides below also work without this file.",
    iosIpaPending: "The latest release does not have an iOS download yet. You can install with Xcode on a Mac or connect using Safari today.",
    iosSideloadly: "Download Sideloadly",
    iosSideloadSetup: "On Windows, install the iTunes and iCloud versions linked on its download page. Download Cockpit-iOS.ipa to the same computer.",
    iosSideloadConnect: "Plug in and unlock your iPhone or iPad. Tap Trust if asked. In Sideloadly, select your device, drag in Cockpit-iOS.ipa, enter your Apple Account, and click Start.",
    iosSideloadTrust: "On your iPhone or iPad, open Settings → Privacy & Security → Developer Mode. Turn it on, restart, and confirm. If asked to trust the developer, go to Settings → General → VPN & Device Management and trust the account you used.",
    iosNativePair: "Open Cockpit on the computer you want to control. Go to Devices → This device → Generate QR. Open Cockpit on your iPhone or iPad and scan that QR while both devices are on the same Wi-Fi.",
    iosRenew: "Your free signature lasts 7 days. Enable automatic refresh in Sideloadly and let the computer see your device over USB or Wi-Fi sync before it expires. You can also run the installation again using the same account.",
    iosXcodeTitle: "Install with Xcode on a Mac",
    iosXcodeDownload: "Download the Cockpit source",
    iosXcodeSetup: "Unzip it. On your Mac, install Xcode and Homebrew. Run these commands in Terminal from the extracted folder.",
    iosXcodeSign: "In Xcode, add your Apple Account under Settings → Accounts. Select the CockpitMobile target, open Signing & Capabilities, enable Automatically manage signing, and select your Personal Team. If Xcode says the bundle identifier is already taken, choose a unique one.",
    iosXcodeRun: "Connect your device, select it in Xcode, enable Developer Mode when prompted, and click Run (▶). To renew the app after 7 days, run it on the device again from Xcode.",
    iosAppleLink: "Apple’s Safari guide",
    iosAppleUrl: "https://support.apple.com/guide/iphone/iphea86e5236/ios",
    iosArtifact: "iPhone and iPad",
    fallbackStatus: "Showing fallback Windows capture.",
    platformNotes: {
      windows: "Windows 10/11 (x64) · Native Rust + GPUI (DirectX) · Portable ZIP or 1-command PowerShell installer.",
      macos: "macOS Apple Silicon (ARM64) · Native Rust + GPUI (Metal) · Draggable .dmg with ad-hoc signature + CLI.",
      linux: "Linux x86_64 (Wayland / X11) · Native Rust + GPUI (Vulkan) · Tarball or 1-command installer.",
      android: "Android 8.0+ · Native Kotlin companion with AES-256-GCM LAN/4G sync & Live Voice.",
      ios: "Install the native app using a free Apple Account or connect right away from Safari.",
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
    iosTitle: "Cockpit en iPhone y iPad",
    iosIntro: "Instala la app nativa gratis o conéctate por Wi-Fi desde Safari.",
    iosSafariTitle: "Usar Safari por Wi-Fi",
    iosStepNetwork: "Conecta el iPhone o iPad y el ordenador a la misma red. Mantén el ordenador encendido, sin suspender y con Cockpit abierto.",
    iosStepDesktop: "En el ordenador, abre Equipos → Este equipo. Si aparece el botón Generar QR, púlsalo. Abre Red avanzada para ver la dirección Wi-Fi.",
    iosStepAddress: "Abre en Safari la dirección Wi-Fi de tu ordenador, por ejemplo",
    iosStepHome: "Para añadir un icono, toca Compartir → Añadir a pantalla de inicio. Activa Abrir como app web si aparece, toca Añadir y abre Cockpit desde el icono.",
    iosStepPair: "Escribe el código de 8 dígitos que muestra el ordenador y toca Emparejar. Si el código caducó (120 segundos), genera uno nuevo.",
    iosRelayTitle: "Fuera de casa",
    iosRelay: "En Equipos → Este equipo, pulsa Activar 4G en el ordenador. Usa el relay administrado con Cockpit Cloud/Pro o configura tu propio Cloudflare Worker en Red avanzada. Cuando esté listo, pulsa Copiar enlace, ábrelo en Safari y empareja con un código nuevo.",
    iosNativeTitle: "Instalar la app nativa",
    iosNative: "Necesitas iOS o iPadOS 16 o posterior, un PC con Windows o un Mac, un cable USB y tu cuenta de Apple gratuita. Sideloadly instala Cockpit directamente en tu dispositivo.",
    iosIpa: "Descargar Cockpit para iOS (.ipa)",
    iosReleaseLink: "Consultar las descargas disponibles",
    iosIpaLookup: "Busca Cockpit-iOS.ipa en las descargas. Las guías de Xcode y Safari de abajo funcionan sin este archivo.",
    iosIpaPending: "La última versión todavía no tiene un archivo de instalación para iOS. Ya puedes instalar con Xcode en un Mac o conectarte desde Safari.",
    iosSideloadly: "Descarga Sideloadly",
    iosSideloadSetup: "En Windows, instala las versiones de iTunes y iCloud que enlaza su página de descargas. Descarga Cockpit-iOS.ipa en el mismo ordenador.",
    iosSideloadConnect: "Conecta y desbloquea el iPhone o iPad. Toca Confiar si aparece la pregunta. En Sideloadly, selecciona tu dispositivo, arrastra Cockpit-iOS.ipa, escribe tu cuenta de Apple y pulsa Start.",
    iosSideloadTrust: "En el iPhone o iPad, abre Ajustes → Privacidad y seguridad → Modo de desarrollador. Actívalo, reinicia y confirma. Si el dispositivo pide confiar en el desarrollador, ve a Ajustes → General → VPN y gestión de dispositivos y pulsa Confiar en la cuenta que usaste.",
    iosNativePair: "Abre Cockpit en el ordenador que quieras controlar. Entra en Equipos → Este equipo → Generar QR. Abre Cockpit en tu iPhone o iPad y escanea el QR con ambos dispositivos en la misma Wi-Fi.",
    iosRenew: "La firma gratuita dura 7 días. Activa la renovación automática en Sideloadly y conecta el dispositivo al ordenador por USB o mediante sincronización por Wi-Fi antes de que venza. También puedes repetir la instalación con la misma cuenta.",
    iosXcodeTitle: "Instalar con Xcode en un Mac",
    iosXcodeDownload: "Descarga el código de Cockpit",
    iosXcodeSetup: "Descomprime el archivo. En el Mac, instala Xcode y Homebrew. Abre Terminal desde la carpeta descomprimida y ejecuta estos comandos.",
    iosXcodeSign: "En Xcode, añade tu cuenta de Apple en Settings → Accounts. Selecciona el target CockpitMobile, abre Signing & Capabilities, activa Automatically manage signing y selecciona tu Personal Team. Si el identificador del paquete ya está ocupado, elige uno propio.",
    iosXcodeRun: "Conecta tu dispositivo, selecciónalo en Xcode, activa Modo de desarrollador si te lo pide y pulsa Run (▶). Para renovar la app pasados 7 días, vuelve a ejecutarla en el dispositivo desde Xcode.",
    iosAppleLink: "Guía de Safari de Apple",
    iosAppleUrl: "https://support.apple.com/es-mx/guide/iphone/iphea86e5236/ios",
    iosArtifact: "iPhone y iPad",
    fallbackStatus: "Mostrando captura base de Windows.",
    platformNotes: {
      windows: "Windows 10/11 (x64) · Nativo Rust + GPUI (DirectX) · ZIP portable o instalador PowerShell en 1 comando.",
      macos: "macOS Apple Silicon (ARM64) · Nativo Rust + GPUI (Metal) · .dmg arrastrable con firma ad-hoc + CLI.",
      linux: "Linux x86_64 (Wayland / X11) · Nativo Rust + GPUI (Vulkan) · Tarball o instalador en 1 comando.",
      android: "Android 8.0+ · App nativa Kotlin con sincronización E2EE AES-256-GCM por LAN/4G y Voz en vivo.",
      ios: "Instala la app nativa con una cuenta de Apple gratuita o conéctate al momento desde Safari.",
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
  iosGuideOpen: false,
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
      if (pl.id === "ios") btn.setAttribute("aria-controls", "ios");
      btn.addEventListener("click", () => {
        state.platformId = pl.id;
        state.iosGuideOpen = pl.id === "ios";
        if (!state.iosGuideOpen && getIosGuideTarget()) {
          history.replaceState(history.state, "", "#descargar");
        }
        renderDownloadPanel();
        if (state.iosGuideOpen) {
          const guide = document.getElementById("ios");
          guide?.focus({ preventScroll: true });
          guide?.scrollIntoView();
        }
      });
      return btn;
    }),
  );
}

function renderDownloadPanel() {
  const pl = PLATFORMS[state.platformId] || PLATFORMS.windows;
  const isIos = pl.id === "ios";
  const artifactEl = document.getElementById("artifact");
  const noteEl = document.getElementById("platform-note");
  const cmdEl = document.getElementById("install-command");
  const copyBtn = document.getElementById("copy-command");
  const macExtra = document.getElementById("mac-extra");
  const linkEl = document.getElementById("artifact-link");
  const installBlock = document.getElementById("install-block");
  const iosGuide = document.getElementById("ios");
  const appleGuideLink = document.getElementById("ios-apple-link");

  document.querySelectorAll("[data-platform-id]").forEach((btn) => {
    btn.setAttribute("aria-pressed", String(btn.dataset.platformId === pl.id));
    if (btn.dataset.platformId === "ios") {
      btn.setAttribute("aria-expanded", String(state.iosGuideOpen));
    }
  });
  if (artifactEl) artifactEl.textContent = isIos ? t("iosArtifact") : `${pl.name} · ${pl.artifact}`;
  if (noteEl) {
    const notes = t("platformNotes");
    noteEl.textContent = (notes && notes[pl.id]) || "";
  }
  if (cmdEl) cmdEl.textContent = pl.command;
  if (copyBtn) copyBtn.textContent = t("copy");
  if (macExtra) macExtra.hidden = pl.id !== "macos";
  if (installBlock) installBlock.hidden = isIos;
  if (linkEl) {
    linkEl.hidden = isIos;
    linkEl.href = pl.releaseUrl;
    linkEl.textContent = t("downloadBtn")(pl.name);
  }
  if (iosGuide) iosGuide.hidden = !state.iosGuideOpen;
  if (appleGuideLink) appleGuideLink.href = t("iosAppleUrl");
}

function getIosGuideTarget() {
  const target = document.getElementById(window.location.hash.slice(1));
  return target?.closest("#ios") ? target : null;
}

function openIosGuideFromHash() {
  const target = getIosGuideTarget();
  if (!target || state.iosGuideOpen) return;
  state.platformId = "ios";
  state.iosGuideOpen = true;
  renderDownloadPanel();
  target.scrollIntoView();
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
  const download = document.getElementById("ios-ipa");
  const releases = document.getElementById("ios-release-link");
  const status = document.getElementById("ios-ipa-status");
  if (!download || !releases || !status) return;

  try {
    const response = await fetch("https://api.github.com/repos/M4QSZ/agent-orchestrator/releases/latest");
    if (!response.ok) return;
    const release = await response.json();
    if (!Array.isArray(release.assets)) return;
    const available = release.assets.some((asset) => asset.name === "Cockpit-iOS.ipa" && asset.state === "uploaded");
    download.hidden = !available;
    releases.hidden = available;
    status.hidden = available;
    if (!available) {
      status.dataset.i18n = "iosIpaPending";
      status.textContent = t("iosIpaPending");
    }
  } catch {
    // The releases link remains usable if GitHub's API is unavailable.
  }
}

function init() {
  void loadIosRelease();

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
  openIosGuideFromHash();
  window.addEventListener("hashchange", openIosGuideFromHash);
  renderCaptureStage();
  renderVideoFormat();
  loadRealThemeTokens();
}

init();
