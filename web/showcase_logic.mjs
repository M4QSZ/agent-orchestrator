/**
 * Lógica pura del escaparate interactivo y centro de descargas de Cockpit.
 * Desacoplada del DOM para poder probarse con `node:test` de forma determinista.
 */

export const SCENARIOS = {
  code: {
    id: "code",
    project: "agent-orchestrator",
    title: "Optimizar servidor remoto E2EE",
    tokensLabel: "48.2k tok",
    modelLabel: "Auto · gpt-6-luna",
    usagePct: 78,
    mobileStatus: "Mi PC · Wi-Fi local",
    showExplorerPill: false,
    robloxOpenDefault: false,
    turns: [
      {
        role: "user",
        text: "Endurece GET /v1/attachment contra path traversal y reemplaza los lock().unwrap() del servidor remoto.",
      },
      {
        role: "assistant",
        model: "Auto · gpt-6-luna",
        thinking: "Verificando routes_get.rs, types.rs y rutas permitidas en app_data_dir()… 3 pasos",
        text: "Validación añadida en `routes_get.rs`: ahora se rechazan componentes `..`, se canoniza la ruta y solo se sirven adjuntos dentro de `app_data_dir()`, `temp_dir()` o el snapshot activo.",
        codeLang: "rust",
        code: `pub(super) fn lock_state(&self) -> MutexGuard<'_, RemoteState> {\n    self.0.lock().unwrap_or_else(|e| e.into_inner())\n}`,
        files: ["crates/runtime/src/remote_server/routes_get.rs", "crates/runtime/src/remote_server/types.rs"],
        diffSummary: "+38 -11 · 2 archivos",
      },
      {
        role: "user",
        text: "Añade tests unitarios para rutas `..` y symlinks fuera de la raíz permitida.",
      },
      {
        role: "assistant",
        model: "Auto · gpt-6-luna",
        thinking: "Ejecutando cargo test -p orchestrator-runtime remote_server… 2 pasos",
        text: "Añadidos 4 tests en `routes_get.rs`: todos pasan en **0.18s** verificando rechazo `403` ante `../` y symlinks externos.",
        files: ["crates/runtime/src/remote_server/routes_get.rs"],
        diffSummary: "+42 -0 · 4/4 tests OK",
      },
      {
        role: "user",
        text: "Registra también el RTT de LAN vs Relay 4G en la telemetría local.",
      },
      {
        role: "assistant",
        model: "Auto · gpt-6-luna",
        thinking: "Actualizando telemetry/types.rs y summary.rs… 2 pasos",
        text: "Instrumentado `MobileTransport` con `lan_rtt_ms`, `relay_rtt_ms` y failovers E2EE sin enviar ningún prompt fuera del equipo.",
        files: ["crates/runtime/src/telemetry/types.rs"],
        diffSummary: "+29 -4 · Telemetría 2.0",
      },
    ],
  },
  roblox: {
    id: "roblox",
    project: "obby-studio",
    title: "Auditar RemoteEvent + Playtest",
    tokensLabel: "19.4k tok",
    modelLabel: "Auto · claude-sonnet-5-5",
    usagePct: 84,
    mobileStatus: "Mi PC · Wi-Fi local",
    showExplorerPill: true,
    robloxOpenDefault: true,
    turns: [
      {
        role: "user",
        text: "Revisa `game.ServerScriptService.ShopHandler [Script]` con el auditor de 14 reglas y corrige fugas en Heartbeat.",
      },
      {
        role: "assistant",
        model: "Auto · claude-sonnet-5-5",
        thinking: "Leyendo jerarquía desde Explorer ($0) y ejecutando cockpit_roblox_audit… 4 pasos",
        text: "Detectados 2 problemas: falta validación `typeof(amount) == 'number'` + NaN guard en `BuyItem` y una conexión `RunService.Heartbeat` sin `:Disconnect()` al salir el jugador.",
        codeLang: "luau",
        code: `if typeof(amount) ~= "number" or amount ~= amount or amount <= 0 then\n    return\nend`,
        files: ["src/server/ShopHandler.server.luau"],
        diffSummary: "+24 -6 · 1 archivo",
      },
      {
        role: "user",
        text: "Añade rate-limit por jugador en `BuyItem` y valida con `lune` headless.",
      },
      {
        role: "assistant",
        model: "Auto · claude-sonnet-5-5",
        thinking: "Ejecutando cockpit_roblox_audit(action:'lune')… 2 pasos",
        text: "Rate-limit de **0.35s** añadido por `UserId` con limpieza en `PlayerRemoving`. Auditoría 14/14 en verde.",
        files: ["src/server/ShopHandler.server.luau"],
        diffSummary: "+19 -2 · 14/14 reglas OK",
      },
    ],
  },
  blender: {
    id: "blender",
    project: "cyber-props-3d",
    title: "Generar + optimizar mascota <10k tris",
    tokensLabel: "14.1k tok",
    modelLabel: "Auto · gemini-4-hydrogen",
    usagePct: 91,
    mobileStatus: "Mi PC · Relay 4G E2EE",
    showExplorerPill: false,
    robloxOpenDefault: false,
    turns: [
      {
        role: "user",
        text: "Pasa el concepto a malla 3D Tier A, limpia islas flotantes, genera LOD0/1/2 y Cage Atlas Y+ para Roblox.",
      },
      {
        role: "assistant",
        model: "Auto · gemini-4-hydrogen",
        thinking: "cloud_image_to_3d (--min-tier A) -> polish Blender headless -> cage_atlas… 5 pasos",
        text: "Malla base generada en Tier A (`Hunyuan3D`), decimada a **8,420 tris** con origen en `Z=0`, UVs empacados en 1 `SurfaceAppearance` OpenGL Y+ y ojos Neon separados.",
        codeLang: "bash",
        code: `uv run scripts/blender/cloud_image_to_3d.py --min-tier A --max-tris 10000`,
        files: ["exports/pet_hero_lod0.fbx", "exports/pet_hero_atlas.png"],
        diffSummary: "8,420 tris · 1 atlas PBR",
      },
      {
        role: "user",
        text: "Saca un contact-sheet 2x3 para revisar la topología y normales.",
      },
      {
        role: "assistant",
        model: "Auto · gemini-4-hydrogen",
        thinking: "cockpit_blender_audit(action:'contact_sheet')… 2 pasos",
        text: "Contact-sheet generado con 0 caras invertidas, 0 islas flotantes y escala exacta de 1.8 studs.",
        files: ["exports/pet_contact_sheet.png"],
        diffSummary: "Topología verificada",
      },
    ],
  },
  lab: {
    id: "lab",
    project: "math-music-lab",
    title: "Lean 4 + análisis LUFS y acordes",
    tokensLabel: "22.8k tok",
    modelLabel: "Auto · claude-opus-5-5",
    usagePct: 72,
    mobileStatus: "Mi PC · Wi-Fi local",
    showExplorerPill: false,
    robloxOpenDefault: false,
    turns: [
      {
        role: "user",
        text: "Verifica el lema en Lean 4 sin `sorry` y mide LUFS + True Peak de `mix_final.wav`.",
      },
      {
        role: "assistant",
        model: "Auto · claude-opus-5-5",
        thinking: "novelty_radar (Loogle) -> lean_verify (#print axioms) -> music_analyze… 3 pasos",
        text: "Prueba verificada con 0 axiomas espurios (`propext`, `Quot.sound`). En `mix_final.wav`: **-13.8 LUFS integrados**, True Peak **-1.1 dBTP**, tonalidad **Re menor (124 BPM)** sin clipping.",
        codeLang: "lean",
        code: `theorem sum_sq_nonneg (a b : ℝ) : 0 ≤ a^2 + b^2 := by positivity`,
        files: ["Proofs/Bounds.lean", "audio/mix_final.wav"],
        diffSummary: "0 sorry · -13.8 LUFS",
      },
      {
        role: "user",
        text: "Aplica mastering a -14 LUFS objetivo y exporta la partitura en LilyPond.",
      },
      {
        role: "assistant",
        model: "Auto · claude-opus-5-5",
        thinking: "music_master (Pedalboard) -> music_score (LilyPond)… 2 pasos",
        text: "Masterizado a **-14.0 LUFS / -1.0 dBTP** y partitura exportada en `scores/theme_dm.pdf`.",
        files: ["audio/mix_master.wav", "scores/theme_dm.pdf"],
        diffSummary: "-14.0 LUFS · PDF listo",
      },
    ],
  },
};

export const SHOWCASE_THEMES = Object.freeze([
  "cockpit-graphite", "tokyo-night", "catppuccin-mocha",
  "rose-pine", "everforest-dark", "paper-light",
]);

// Locale-neutral artwork (SVGs, pets) never passes through this resolver.
export function capturePath(path, lang) {
  return lang === "en" && path
    ? path.replace(/^\/(images|previews)\/(?!en\/)/, "/$1/en/")
    : path;
}

export function resolveShowcaseMedia(themeId = SHOWCASE_THEMES[0], viewMode = "both", lang = "es") {
  const id = SHOWCASE_THEMES.includes(themeId) ? themeId : SHOWCASE_THEMES[0];
  const local = path => capturePath(path, lang);
  const mode = ["desktop", "phone", "simple"].includes(viewMode) ? viewMode : "both";
  return {
    desktop: mode === "phone" ? null : local(`/images/desktop-${mode === "simple" ? "simple-mode" : id}.jpg`),
    mobile: mode === "both" || mode === "phone" ? local(`/images/mobile-${id}.png`) : null,
    desktopFallback: local("/images/desktop-tokyo-night.jpg"),
    mobileFallback: local("/images/mobile-cockpit-graphite.png"),
  };
}

const repository = "https://github.com/M4QSZ/agent-orchestrator";
const scripts = "https://raw.githubusercontent.com/M4QSZ/agent-orchestrator/main/scripts";
const unixInstall = `curl -fsSL ${scripts}/install.sh | sh`;

function release(id, name, artifact, command) {
  return { id, name, artifact, command, releaseUrl: `${repository}/releases/latest/download/${artifact}` };
}

export const PLATFORMS = {
  windows: release("windows", "Windows", "Cockpit-windows-x86_64.zip", `irm ${scripts}/install.ps1 | iex`),
  macos: {
    ...release("macos", "macOS", "Cockpit-macos-arm64.dmg", unixInstall),
    caskUrl: `${repository}/blob/main/scripts/homebrew/cockpit.rb`,
    quarantineCommand: "xattr -dr com.apple.quarantine /Applications/Cockpit.app",
  },
  linux: release("linux", "Linux", "Cockpit-linux-x86_64.tar.gz", unixInstall),
  android: release("android", "Android", "Cockpit-android-debug.apk", "cd android && ./gradlew assembleDebug"),
  ios: {
    ...release("ios", "iOS", "Cockpit-iOS.ipa", "cd ios && xcodegen generate"),
  },
};

export function detectPlatformFromUA(userAgent = "") {
  const ua = String(userAgent).toLowerCase();
  if (ua.includes("iphone") || ua.includes("ipad")) return "ios";
  if (ua.includes("android")) return "android";
  if (ua.includes("mac os") || ua.includes("macintosh")) return "macos";
  if (ua.includes("linux")) return "linux";
  return "windows";
}

export function buildSimulatedReply(promptText, scenarioId) {
  const clean = String(promptText || "").trim();
  if (!clean) return null;
  const scenario = SCENARIOS[scenarioId] || SCENARIOS.code;
  const lower = clean.toLowerCase();
  if (lower.includes("roblox") || lower.includes("game.") || lower.includes("luau")) {
    return {
      role: "assistant",
      model: "Auto · claude-sonnet-5-5",
      thinking: "Inspeccionando instancia referenciada desde Explorer ($0)… 2 pasos",
      text: `He revisado "${clean.slice(0, 72)}". Los chequeos de RemoteEvent, rate-limit y desconexión de eventos pasan sin advertencias.`,
      files: ["src/server/GameController.server.luau"],
      diffSummary: "+14 -3 · 1 archivo",
    };
  }
  return {
    role: "assistant",
    model: scenario.modelLabel,
    thinking: "Enrutando en Modo Auto con ahorro KV-cache… 2 pasos",
    text: `Solicitud recibida en PC y sincronizada al móvil en tiempo real: "${clean.slice(0, 96)}".`,
    files: ["workspace_state.json"],
    diffSummary: "Sincronizado LAN · 18 ms",
  };
}

export function validateBetaEmail(email) {
  const v = String(email || "").trim();
  return /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(v);
}

export function extractTimelineNodes(turns) {
  const nodes = [];
  let promptOrdinal = 0;
  for (let i = 0; i < turns.length; i += 1) {
    if (turns[i].role === "user") {
      promptOrdinal += 1;
      const snippet = String(turns[i].text || "").replace(/`/g, "").trim();
      nodes.push({
        turnIndex: i,
        ordinal: promptOrdinal,
        snippet: snippet.length > 56 ? `${snippet.slice(0, 55)}…` : snippet,
      });
    }
  }
  return nodes;
}
