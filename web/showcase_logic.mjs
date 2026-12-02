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

export const PLATFORMS = {
  windows: {
    id: "windows",
    name: "Windows",
    subtitle: "Windows 10 / 11 (x64)",
    artifact: "Cockpit-windows-x86_64.zip",
    size: "Binario nativo Rust + GPUI",
    releaseUrl: "https://github.com/M4QSZ/agent-orchestrator/releases",
    downloadLabel: "Ver versiones para Windows",
    allReleasesUrl: "https://github.com/M4QSZ/agent-orchestrator/releases",
    command: "git clone https://github.com/M4QSZ/agent-orchestrator.git && cd agent-orchestrator && cargo build --release -p orchestrator-ui",
    notes: [
      "Incluye bandeja del sistema (^), instancia única y cero ventanas cmd visibles.",
      "Compatible con Roblox Studio Explorer en vivo, Blender MCP y control de PC nativo.",
    ],
  },
  macos: {
    id: "macos",
    name: "macOS",
    subtitle: "Apple Silicon (arm64) e Intel",
    artifact: "Cockpit-macos-arm64.tar.gz",
    size: "App bundle nativo (.app) + Metal",
    releaseUrl: "https://github.com/M4QSZ/agent-orchestrator/releases",
    downloadLabel: "Ver versiones para macOS",
    allReleasesUrl: "https://github.com/M4QSZ/agent-orchestrator/releases",
    command: "bash scripts/setup-macos.sh",
    notes: [
      "Crea ~/Applications/Cockpit.app con permisos de micrófono y red local.",
      "Antisuspensión nativa con caffeinate, voz con afplay/sox e instancia única.",
    ],
  },
  linux: {
    id: "linux",
    name: "Linux",
    subtitle: "Ubuntu / Debian / Arch / Fedora (Wayland y X11)",
    artifact: "Cockpit-linux-x86_64.tar.gz",
    size: "Binario nativo Rust + Vulkan/Wayland",
    releaseUrl: "https://github.com/M4QSZ/agent-orchestrator/releases",
    downloadLabel: "Ver versiones para Linux",
    allReleasesUrl: "https://github.com/M4QSZ/agent-orchestrator/releases",
    command: "bash scripts/setup-linux.sh",
    notes: [
      "Instala dependencias Vulkan/Wayland/X11, escritorio .desktop y servicio remoto.",
      "Incluye captura nativa (grim/scrot), audio (arecord/paplay) y bloqueo de instancia única.",
    ],
  },
  android: {
    id: "android",
    name: "Android",
    subtitle: "Android 8.0+ (Kotlin + Jetpack Compose)",
    artifact: "CockpitMobile-release.apk",
    downloadLabel: "Ver versiones para Android",
    size: "App nativa Kotlin · 0 dependencias cloud",
    releaseUrl: "https://github.com/M4QSZ/agent-orchestrator/releases/latest",
    allReleasesUrl: "https://github.com/M4QSZ/agent-orchestrator/releases",
    command: "cd android && ./gradlew assembleRelease",
    notes: [
      "Cifrado AES-256-GCM E2EE, escaneo QR, cambio automático Wi-Fi ↔ 4G y voz nativa.",
      "Incluye modo IA directa en el teléfono (OpenRouter / Gemini) sin encender el PC.",
    ],
  },
  ios: {
    id: "ios",
    name: "iOS",
    subtitle: "iOS 16+ (Swift 5.9 + SwiftUI + CryptoKit)",
    artifact: "CockpitMobile.xcodeproj (XcodeGen)",
    downloadLabel: "Ver proyecto iOS",
    size: "App nativa SwiftUI · 0 dependencias externas",
    releaseUrl: "https://github.com/M4QSZ/agent-orchestrator/tree/main/ios",
    allReleasesUrl: "https://github.com/M4QSZ/agent-orchestrator/releases",
    command: "cd ios && brew install xcodegen && xcodegen generate && open CockpitMobile.xcodeproj",
    notes: [
      "Paridad 1:1 con Android: Keychain, CryptoKit AES-GCM, LAN UDP, QR y dictado SFSpeechRecognizer.",
      "Verificada automáticamente en GitHub Actions sobre macos-latest.",
    ],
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
