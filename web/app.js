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
  detectPlatformFromUA,
  resolveShowcaseMedia,
} from "./showcase_logic.mjs";

const LANG_KEY = "cockpit_web_lang_v1";

const I18N = {
  en: {
    title: "Cockpit Suite | Four apps. One ecosystem.",
    code: "Code",
    headline: "Four apps. One ecosystem.",
    suiteIntro: "From AI-powered development to team collaboration, staff scheduling and restaurant management, Cockpit Suite brings together four native apps built around the way you work.",
    start: "Get Started",
    explore: "Explore the Suite",
    pause: "Pause animations",
    resume: "Resume animations",
    zoom: "Enlarge screenshot",
    close: "Close",
    features: "Feature screenshots",
    empty: "No screenshots available.",
    fallbackDownload: "Go to downloads",
    error: "The screenshot couldn’t load.",
    retry: "Try again",
    demoData: "Demo workspace",
    alternative: "View the next feature",
    cockpitUse: "AI workspace",
    cockpitIntro: "Use Claude Code, Codex and local models in one workspace. Review edits as they happen and pick up the same conversation on your phone.",
    cockpitView0: "Code review",
    cockpitView0Text: "Inspect the files an agent changed, compare the diff and check the test results without leaving the chat.",
    cockpitView1: "Simple mode",
    cockpitView1Text: "Keep the conversation in focus. Switch projects, pick a model and give your assistant the next task.",
    cockpitView2: "Assistants",
    cockpitView2Text: "Meet Pit. Pick a name, a character and a color for each assistant. Each one keeps a separate conversation.",
    cockpitView3: "Mobile",
    cockpitView3Text: "Pair your phone with your desktop to follow a run and send the next instruction over Wi-Fi or a mobile connection.",
    themeDemo: "Compare Cockpit themes on desktop and mobile",
    clusterBuild: "Download Cluster on GitHub",
    restricted: "Cluster downloads require repository access.",
    clusterUse: "Team workspace",
    clusterIntro: "Keep messages, tasks and clients together. See who owns each delivery, what’s due next and how much time the team has logged.",
    clusterView0: "Task board",
    clusterView0Text: "Move tasks from to do to done. Assign an owner, set a due date or start a timer directly on a card.",
    clusterView1: "Timeline",
    clusterView1Text: "See deadlines across projects on a shared timeline. Connect tasks that depend on each other and mark key milestones.",
    clusterView2: "Portfolio",
    clusterView2Text: "Compare progress, billable time and project health before you open a board or share a client view.",
    clusterView3: "Compact view",
    clusterView3Text: "Check task status and due dates on a narrow screen with the same project board.",
    building: "Under construction",
    keplerIntro: "Plan shifts, assign tasks and track hours and time off across your team.",
    tessIntro: "Manage tables, send orders to the kitchen and close the register at the end of service.",
    engineering: "Under the hood",
    nativeTitle: "Built with Rust and GPUI.",
    nativeInfo: "The desktop apps render their interfaces with GPUI. Cockpit turns the output of four coding tools into one stream of events. Cluster stores projects, tasks and messages in SQLite.",
    source: "View Cockpit on GitHub",
    capabilities: "Cockpit integrations",
    updates: "What's new",
    chooseSky: "Choose a universe",
    orbit: "Orbits", aurora: "Aurora", eclipse: "Eclipse", atlas: "Constellations",
    dec11: "Dec 11, 2026",
    dec12: "Dec 12, 2026",
    suiteNews: "The home page loads previews as you scroll. Each app now has its own orbit, with a moon that passes behind its icon.",
    cpNews: "The assistant editor keeps five lines ready for instructions, even in a narrow window. On iOS and Android, Pit and the profile controls share one row.",
    clNews: "Find Pit and the profile controls together in the sidebar. The centered assistant editor keeps the save buttons visible as you scroll.",
    closing: "Your work. Your tools. Your Cockpit.",
    skip: "Skip to content",
    nav: "Main navigation",
    menu: "Menu",
    language: "Language",
    pricing: "Pricing",
    download: "Download",
    watch: "Watch demo",
    videoLabel: "Cockpit presentation video",
    heroAlt: "Cockpit native desktop workspace",
    videoUnavailable: "Video unavailable. Showing a desktop capture.",
    devices: "Device view",
    both: "PC + Phone",
    desktop: "Desktop (PC)",
    phone: "Phone (4G/Wi-Fi)",
    simple: "Simple Mode",
    caption: "Real captures of the native Rust + GPUI desktop and the mobile client, using synthetic demo workspaces.",
    featured: "Featured captures",
    palette: "All 18 themes",
    core1: "Multi-AI orchestration",
    desc1: "Work across Claude Code, Codex CLI, Antigravity, OpenCode, Ollama, LM Studio, OpenRouter or any custom API. Code hands-free with Live Voice, 9 LSPs and token-saving MCP tools.",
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
    copyFail: "Select and copy the command below.",
    macNote: "If Gatekeeper blocks the app in /Applications, run",
    cask: "Homebrew Cask template",
    releases: "All releases",
    plansTitle: "Local is free. Cloud is optional.",
    plansIntro: "Bring your own accounts and API keys. Add managed 4G relay or Live Voice minutes when you need them.",
    downloadBtn: (name) => `Download for ${name}`,
    iosOpenGuide: "Step-by-step iOS guide",
    iosCloseGuide: "Hide iOS guide",
    iosTitle: "Cockpit on iPhone and iPad",
    iosIntro: "We build and publish Cockpit-iOS.ipa automatically on every release. Install it for free in 2 minutes or connect instantly from Safari.",
    iosRecBadge: "Recommended · Native .ipa",
    iosCardNativeTitle: "Sideloadly (Windows / Mac)",
    iosCardNativeDesc: "Free Apple Account, USB install in 2 min, QR scanner, E2EE LAN/4G & Live Voice.",
    iosWirelessBadge: "No PC to refresh",
    iosCardSideStoreTitle: "SideStore / AltStore",
    iosCardSideStoreDesc: "Import Cockpit-iOS.ipa directly from Files on iPhone and refresh over Wi-Fi.",
    iosInstantBadge: "30 sec · Zero install",
    iosCardSafariTitle: "Safari Web App (PWA)",
    iosCardSafariDesc: "Open your PC’s Wi-Fi or 4G Relay URL in Safari and Add to Home Screen.",
    iosNativeTitle: "1. Install Cockpit-iOS.ipa with Sideloadly (Windows or Mac)",
    iosNative: "Requirements: iPhone or iPad (iOS 16+), a Windows PC or Mac, a USB cable, and any free Apple Account (no $99 Developer account needed).",
    iosIpa: "Download Cockpit-iOS.ipa",
    iosReleaseLink: "All releases",
    iosIpaLookup: "Cockpit-iOS.ipa is built automatically by GitHub Actions on every release.",
    iosIpaReady: (tag) => `Ready to download: Cockpit-iOS.ipa (${tag} · built automatically on GitHub Actions).`,
    iosIpaReadyPrev: (ipaTag, latestTag) => `Ready to download: Cockpit-iOS.ipa (${ipaTag}) while ${latestTag} finishes building for iOS.`,
    iosIpaBuilding: (tag) => `Cockpit-iOS.ipa for ${tag} is currently building on GitHub Actions and will attach automatically in a few minutes.`,
    iosSideloadly: "Download Sideloadly",
    iosStep1Head: "Download both files:",
    iosSideloadSetup: "Download Cockpit-iOS.ipa above and install Sideloadly. On Windows, install the web versions of iTunes and iCloud linked on Sideloadly’s page (not the Microsoft Store versions).",
    iosStep2Head: "Install to your device:",
    iosSideloadConnect: "Connect and unlock your iPhone or iPad via USB and tap Trust. Open Sideloadly, select your device, drag in Cockpit-iOS.ipa, enter your free Apple Account, and click Start.",
    iosStep3Head: "Trust & enable Developer Mode (first time only):",
    iosSideloadTrust: "On iPhone/iPad, open Settings → General → VPN & Device Management and trust your Apple Account. Then open Settings → Privacy & Security → Developer Mode, turn it on, and restart.",
    iosStep4Head: "Pair with Cockpit Desktop:",
    iosNativePair: "Open Cockpit on your computer → Devices → This device → Generate QR. Open Cockpit on iPhone/iPad and scan the QR on the same Wi-Fi (or enable 4G Relay for remote access).",
    iosRenew: "7-day renewal tip: Free Apple signatures expire every 7 days. Enable automatic Wi-Fi refresh in Sideloadly so it renews automatically whenever your PC and iPhone share Wi-Fi, or use SideStore below to refresh directly on your phone.",
    iosSideStoreTitle: "Install with SideStore or AltStore (no PC needed to refresh)",
    iosSideStoreIntro: "Already use SideStore or AltStore on your iPhone (for example with LiveContainer or other sideloaded apps)? You can install Cockpit directly from the phone:",
    iosSideStore1: "Download Cockpit-iOS.ipa directly in Safari on your iPhone/iPad (it saves to the Files app).",
    iosSideStore2: "Open SideStore (or AltStore), go to My Apps, tap the + button, and select Cockpit-iOS.ipa.",
    iosSideStore3: "Wait for signing to finish, open Cockpit, and scan the QR code from Devices → This device on your computer.",
    iosSafariTitle: "Use Safari without installing an .ipa (Wi-Fi or 4G)",
    iosStepNetwork: "Connect your iPhone or iPad and the computer to the same network. Keep the computer awake with Cockpit running.",
    iosStepDesktop: "On the computer, open Devices → This device. Generate a QR code if prompted, then expand Advanced network to find the Wi-Fi address.",
    iosStepAddress: "Open your computer’s Wi-Fi address in Safari, for example",
    iosStepHome: "For a Home Screen icon, tap Share → Add to Home Screen. Turn on Open as Web App if shown, tap Add, then open Cockpit from the new icon.",
    iosStepPair: "Enter the 8-digit code shown on the computer and tap Pair. If the code has expired (120 seconds), generate a new one.",
    iosRelay: "Away from home: in Devices → This device, select Enable 4G on the computer (managed relay with Cockpit Cloud/Pro or your own Cloudflare Worker), open the HTTPS link in Safari, and pair with a new code.",
    iosXcodeTitle: "Build from source with Xcode on a Mac",
    iosXcodeDownload: "Download the Cockpit source",
    iosXcodeSetup: "Unzip it. On your Mac, install Xcode and Homebrew. Run these commands in Terminal from the extracted folder.",
    iosXcodeSign: "In Xcode, add your Apple Account under Settings → Accounts. Select the CockpitMobile target, open Signing & Capabilities, enable Automatically manage signing, and select your Personal Team. If Xcode says the bundle identifier is already taken, choose a unique one.",
    iosXcodeRun: "Connect your device, select it in Xcode, enable Developer Mode when prompted, and click Run (▶). To renew the app after 7 days, run it on the device again from Xcode.",
    iosAppleLink: "Apple’s Safari guide",
    iosAppleUrl: "https://support.apple.com/guide/iphone/iphea86e5236/ios",
    fallbackStatus: "Showing fallback Windows capture.",
    platformNotes: {
      windows: "Windows 10/11 (x64) · Native Rust + GPUI (DirectX) · Portable ZIP or 1-command PowerShell installer.",
      macos: "macOS Apple Silicon (ARM64) · Native Rust + GPUI (Metal) · Draggable .dmg with ad-hoc signature + CLI.",
      linux: "Linux x86_64 (Wayland / X11) · Native Rust + GPUI (Vulkan) · Tarball or 1-command installer.",
      android: "Android 8.0+ · Native Kotlin companion with AES-256-GCM LAN/4G sync & Live Voice.",
      ios: "iOS 16+ · Native SwiftUI Cockpit-iOS.ipa (free sideload via Sideloadly/SideStore) or instant Safari PWA.",
    },
  },
  es: {
    title: "Cockpit Suite | Cuatro apps. Un ecosistema.",
    code: "Código",
    headline: "Cuatro apps. Un ecosistema.",
    suiteIntro: "Programa con IA, organiza proyectos en equipo, planifica turnos y gestiona tu restaurante. Cockpit Suite reúne cuatro apps nativas que se adaptan a tu manera de trabajar.",
    start: "Empezar",
    explore: "Explora la suite",
    pause: "Pausar animaciones",
    resume: "Reanudar animaciones",
    zoom: "Ampliar captura",
    close: "Cerrar",
    features: "Capturas de las funciones",
    empty: "No hay capturas disponibles.",
    fallbackDownload: "Ver descargas",
    error: "No se pudo cargar la captura.",
    retry: "Reintentar",
    demoData: "Espacio de demostración",
    alternative: "Ver la siguiente función",
    cockpitUse: "Espacio de IA",
    cockpitIntro: "Usa Claude Code, Codex y modelos locales en un mismo espacio. Revisa los cambios al instante y continúa la conversación desde tu móvil.",
    cockpitView0: "Revisión de código",
    cockpitView0Text: "Revisa los archivos que cambió el agente, compara las diferencias y comprueba los resultados de las pruebas desde el chat.",
    cockpitView1: "Modo sencillo",
    cockpitView1Text: "Concéntrate en la conversación. Cambia de proyecto, elige un modelo y dale al asistente la siguiente tarea.",
    cockpitView2: "Asistentes",
    cockpitView2Text: "Conoce a Pit. Elige el nombre, el personaje y el color de cada asistente. Cada uno conserva su propia conversación.",
    cockpitView3: "Móvil",
    cockpitView3Text: "Vincula el móvil con el ordenador para seguir una tarea y enviar instrucciones por wifi o datos móviles.",
    themeDemo: "Compara los temas de Cockpit en escritorio y móvil",
    clusterBuild: "Descargar Cluster en GitHub",
    restricted: "La descarga de Cluster requiere acceso al repositorio.",
    clusterUse: "Trabajo en equipo",
    clusterIntro: "Reúne mensajes, tareas y clientes en un solo lugar. Consulta quién se encarga de cada entrega, qué vence pronto y cuánto tiempo ha registrado el equipo.",
    clusterView0: "Tablero",
    clusterView0Text: "Arrastra cada tarea de pendiente a hecha. Asigna responsables, fija una fecha o inicia el cronómetro desde la tarjeta.",
    clusterView1: "Cronograma",
    clusterView1Text: "Consulta las fechas de entrega en un cronograma compartido. Conecta las tareas que dependen unas de otras y marca los hitos.",
    clusterView2: "Portafolio",
    clusterView2Text: "Compara el avance, el tiempo facturable y el estado de tus proyectos antes de abrir un tablero o compartir la vista de cliente.",
    clusterView3: "Vista compacta",
    clusterView3Text: "Consulta el estado y las fechas de tus tareas en el mismo tablero desde una pantalla pequeña.",
    building: "En construcción",
    keplerIntro: "Planifica turnos, asigna tareas y lleva el control de las horas y los permisos de tu equipo.",
    tessIntro: "Gestiona mesas, envía comandas a cocina y cierra la caja al terminar el servicio.",
    engineering: "Tecnología",
    nativeTitle: "Desarrolladas con Rust y GPUI.",
    nativeInfo: "Las aplicaciones de escritorio usan GPUI para dibujar su interfaz. Cockpit unifica los eventos de cuatro herramientas de programación. Cluster guarda proyectos, tareas y mensajes en SQLite.",
    source: "Ver Cockpit en GitHub",
    capabilities: "Integraciones de Cockpit",
    updates: "Novedades",
    chooseSky: "Elige un universo",
    orbit: "Órbitas", aurora: "Aurora", eclipse: "Eclipse", atlas: "Constelaciones",
    dec11: "11 dic 2026",
    dec12: "12 dic 2026",
    suiteNews: "La portada carga las vistas previas a medida que avanzas. Cada app tiene su propia órbita, con una luna que pasa por detrás de su icono.",
    cpNews: "El editor reserva cinco líneas para las instrucciones incluso en ventanas estrechas. En iOS y Android, Pit y los controles de perfil comparten una fila.",
    clNews: "Pit y los controles de perfil comparten una fila en la barra lateral. El editor se abre en el centro y los botones para guardar siguen a la vista al desplazarte.",
    closing: "Tu trabajo. Tus herramientas. Tu Cockpit.",
    skip: "Ir al contenido",
    nav: "Navegación principal",
    menu: "Menú",
    language: "Idioma",
    pricing: "Planes",
    download: "Descargar",
    watch: "Ver presentación",
    videoLabel: "Video de presentación de Cockpit",
    heroAlt: "Espacio nativo de Cockpit en escritorio",
    videoUnavailable: "Video no disponible. Mostrando captura de escritorio.",
    devices: "Vista de dispositivo",
    both: "PC + Teléfono",
    desktop: "Escritorio (PC)",
    phone: "Teléfono (4G/Wi-Fi)",
    simple: "Modo Sencillo",
    caption: "Capturas reales de la app nativa Rust + GPUI y del cliente móvil usando perfiles de demostración sintéticos.",
    featured: "Capturas por estilo",
    palette: "Los 18 temas reales",
    core1: "Orquestación multi-IA",
    desc1: "Trabaja con Claude Code, Codex CLI, Antigravity, OpenCode, Ollama, LM Studio, OpenRouter o cualquier API propia. Programa hablando con Voz en Vivo, 9 LSPs y herramientas MCP que ahorran tokens.",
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
    copyFail: "Selecciona y copia el comando de abajo.",
    macNote: "Si Gatekeeper bloquea la app en /Applications, ejecuta",
    cask: "Plantilla Homebrew Cask",
    releases: "Todas las versiones",
    plansTitle: "Local es gratis. La nube es opcional.",
    plansIntro: "Usa tus propias cuentas y API keys. Añade relay 4G gestionado o minutos de Voz en Vivo solo cuando los necesites.",
    downloadBtn: (name) => `Descargar para ${name}`,
    iosOpenGuide: "Guía paso a paso para iOS",
    iosCloseGuide: "Ocultar guía iOS",
    iosTitle: "Cockpit en iPhone y iPad",
    iosIntro: "Compilamos y publicamos Cockpit-iOS.ipa automáticamente en cada release. Instálalo gratis en 2 minutos o conéctate al instante desde Safari.",
    iosRecBadge: "Recomendado · .ipa nativo",
    iosCardNativeTitle: "Sideloadly (Windows / Mac)",
    iosCardNativeDesc: "Apple ID gratis, instalación por USB en 2 min, escáner QR, E2EE LAN/4G y Voz en vivo.",
    iosWirelessBadge: "Sin PC al renovar",
    iosCardSideStoreTitle: "SideStore / AltStore",
    iosCardSideStoreDesc: "Importa Cockpit-iOS.ipa directo desde Archivos en tu iPhone y renueva por Wi-Fi.",
    iosInstantBadge: "30 seg · Sin instalar",
    iosCardSafariTitle: "App web en Safari (PWA)",
    iosCardSafariDesc: "Abre la dirección Wi-Fi o Relay 4G de tu PC en Safari y añade el icono a inicio.",
    iosNativeTitle: "1. Instalar Cockpit-iOS.ipa con Sideloadly (Windows o Mac)",
    iosNative: "Requisitos: iPhone o iPad (iOS 16+), un PC Windows o Mac, cable USB y cualquier cuenta de Apple gratuita (no hace falta cuenta Developer de $99).",
    iosIpa: "Descargar Cockpit-iOS.ipa",
    iosReleaseLink: "Ver todos los releases",
    iosIpaLookup: "Cockpit-iOS.ipa se compila automáticamente en GitHub Actions en cada release.",
    iosIpaReady: (tag) => `Listo para descargar: Cockpit-iOS.ipa (${tag} · compilado automáticamente en GitHub Actions).`,
    iosIpaReadyPrev: (ipaTag, latestTag) => `Listo para descargar: Cockpit-iOS.ipa (${ipaTag}) mientras ${latestTag} termina de compilar para iOS.`,
    iosIpaBuilding: (tag) => `Cockpit-iOS.ipa para ${tag} está compilando en GitHub Actions y se adjuntará automáticamente en unos minutos.`,
    iosSideloadly: "Descargar Sideloadly",
    iosStep1Head: "Descarga ambos archivos:",
    iosSideloadSetup: "Descarga Cockpit-iOS.ipa arriba e instala Sideloadly. En Windows, instala las versiones web de iTunes e iCloud enlazadas en la página de Sideloadly (no las de Microsoft Store).",
    iosStep2Head: "Instala en tu dispositivo:",
    iosSideloadConnect: "Conecta y desbloquea el iPhone o iPad por USB y pulsa Confiar. Abre Sideloadly, elige tu dispositivo, arrastra Cockpit-iOS.ipa, escribe tu cuenta de Apple gratis y pulsa Start.",
    iosStep3Head: "Confía y activa Modo de desarrollador (solo la 1ª vez):",
    iosSideloadTrust: "En tu iPhone/iPad ve a Ajustes → General → VPN y gestión de dispositivos y confía en tu cuenta de Apple. Luego ve a Ajustes → Privacidad y seguridad → Modo de desarrollador, actívalo y reinicia.",
    iosStep4Head: "Empareja con Cockpit de escritorio:",
    iosNativePair: "En Cockpit de tu ordenador ve a Equipos → Este equipo → Generar QR. Abre Cockpit en tu iPhone/iPad y escanea el QR en la misma Wi-Fi (o activa Relay 4G para usarlo fuera de casa).",
    iosRenew: "Renovación cada 7 días: la firma gratuita de Apple dura 7 días. Activa Wi-Fi Refresh en Sideloadly para que se renueve automáticamente al compartir Wi-Fi con tu PC, o usa SideStore abajo para renovar directo en el iPhone.",
    iosSideStoreTitle: "Instalar con SideStore o AltStore (sin PC al renovar)",
    iosSideStoreIntro: "¿Ya usas SideStore o AltStore en tu iPhone (por ejemplo con LiveContainer u otras apps sideloaded)? Puedes instalar Cockpit directo desde el teléfono:",
    iosSideStore1: "Descarga Cockpit-iOS.ipa directo en Safari en tu iPhone/iPad (se guarda en la app Archivos).",
    iosSideStore2: "Abre SideStore (o AltStore), entra en My Apps, pulsa el botón + y elige Cockpit-iOS.ipa.",
    iosSideStore3: "Espera a que termine de firmar, abre Cockpit y escanea el QR desde Equipos → Este equipo en tu ordenador.",
    iosSafariTitle: "Usar Safari sin instalar .ipa (Wi-Fi o 4G)",
    iosStepNetwork: "Conecta el iPhone o iPad y el ordenador a la misma red. Mantén el ordenador encendido, sin suspender y con Cockpit abierto.",
    iosStepDesktop: "En el ordenador, abre Equipos → Este equipo. Si aparece el botón Generar QR, púlsalo. Abre Red avanzada para ver la dirección Wi-Fi.",
    iosStepAddress: "Abre en Safari la dirección Wi-Fi de tu ordenador, por ejemplo",
    iosStepHome: "Para añadir un icono, toca Compartir → Añadir a pantalla de inicio. Activa Abrir como app web si aparece, toca Añadir y abre Cockpit desde el icono.",
    iosStepPair: "Escribe el código de 8 dígitos que muestra el ordenador y toca Emparejar. Si el código caducó (120 segundos), genera uno nuevo.",
    iosRelay: "Fuera de casa: en Equipos → Este equipo pulsa Activar 4G en el ordenador (relay administrado con Cockpit Cloud/Pro o tu propio Cloudflare Worker), abre el enlace HTTPS en Safari y empareja con un código nuevo.",
    iosXcodeTitle: "Compilar desde el código con Xcode en un Mac",
    iosXcodeDownload: "Descarga el código de Cockpit",
    iosXcodeSetup: "Descomprime el archivo. En el Mac, instala Xcode y Homebrew. Abre Terminal desde la carpeta descomprimida y ejecuta estos comandos.",
    iosXcodeSign: "En Xcode, añade tu cuenta de Apple en Settings → Accounts. Selecciona el target CockpitMobile, abre Signing & Capabilities, activa Automatically manage signing y selecciona tu Personal Team. Si el identificador del paquete ya está ocupado, elige uno propio.",
    iosXcodeRun: "Conecta tu dispositivo, selecciónalo en Xcode, activa Modo de desarrollador si te lo pide y pulsa Run (▶). Para renovar la app pasados 7 días, vuelve a ejecutarla en el dispositivo desde Xcode.",
    iosAppleLink: "Guía de Safari de Apple",
    iosAppleUrl: "https://support.apple.com/es-mx/guide/iphone/iphea86e5236/ios",
    fallbackStatus: "Mostrando captura base de Windows.",
    platformNotes: {
      windows: "Windows 10/11 (x64) · Nativo Rust + GPUI (DirectX) · ZIP portable o instalador PowerShell en 1 comando.",
      macos: "macOS Apple Silicon (ARM64) · Nativo Rust + GPUI (Metal) · .dmg arrastrable con firma ad-hoc + CLI.",
      linux: "Linux x86_64 (Wayland / X11) · Nativo Rust + GPUI (Vulkan) · Tarball o instalador en 1 comando.",
      android: "Android 8.0+ · App nativa Kotlin con sincronización E2EE AES-256-GCM por LAN/4G y Voz en vivo.",
      ios: "iOS 16+ · App nativa SwiftUI Cockpit-iOS.ipa (gratis con Sideloadly/SideStore) o PWA en Safari.",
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
  iosIpa: {
    status: "lookup",
    url: PLATFORMS.ios.releaseUrl,
    tag: null,
    latestTag: null,
  },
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
  renderIosReleaseStatus();
  renderVideoFormat();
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
  if (!screen || !video || !document.getElementById("demo").open) return;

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
    const resume = !video.paused;
    video.setAttribute("src", targetSrc);
    video.load();
    if (resume) video.play().catch(() => {});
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
    status.textContent = t("iosIpaBuilding")(state.iosIpa.latestTag || "latest");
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

function setupGallery(gallery) {
  const choices = Array.from(gallery.querySelectorAll("[data-shot]"));
  const group = gallery.querySelector(".feature-list");
  const button = gallery.querySelector(".shot");
  const failure = gallery.querySelector(".media-failure");
  const retry = failure.querySelector("button");
  const note = document.createElement("p");
  note.className = "feature-note";
  note.setAttribute("aria-live", "polite");
  group.append(note);

  let current = choices[0];
  const image = button.querySelector("img");
  function describe() {
    const product = gallery.closest("section").querySelector("h2").textContent;
    const feature = current?.querySelector(".feature-title").textContent;
    note.textContent = current?.querySelector(".feature-copy").textContent || "";
    image.alt = product + (feature ? " · " + feature : "");
    button.setAttribute("aria-label", t("zoom") + " · " + image.alt);
    failure.querySelector("p").textContent = t(current?.dataset.shot ? "error" : "empty");
    retry.textContent = t(current?.dataset.shot ? "retry" : choices.some(item => item.dataset.shot) ? "alternative" : "fallbackDownload");
  }
  function finish(ok) {
    button.setAttribute("aria-busy", "false");
    button.hidden = !ok;
    failure.hidden = ok;
    describe();
  }
  function select(choice, reload = false) {
    current = choice;
    for (const item of choices) item.setAttribute("aria-pressed", String(item === current));
    describe();
    if (!current?.dataset.shot) return finish(false);
    button.hidden = false;
    failure.hidden = true;
    button.setAttribute("aria-busy", "true");
    const path = current.dataset.preview || current.dataset.shot;
    if (reload || image.getAttribute("src") !== path) image.src = path;
    if (image.complete) finish(image.naturalWidth > 0);
  }
  image.addEventListener("load", () => finish(true));
  image.addEventListener("error", () => {
    if (current?.dataset.preview && image.getAttribute("src") === current.dataset.preview) {
      image.src = current.dataset.shot;
    } else finish(false);
  });
  for (const choice of choices) choice.addEventListener("click", () => select(choice));
  retry.addEventListener("click", () => {
    const next = current?.dataset.shot ? current : choices.find(item => item.dataset.shot);
    if (!next) return document.getElementById("descargar").scrollIntoView();
    select(next, true);
    next.focus({ preventScroll: true });
  });
  button.addEventListener("click", () => {
    if (!image.naturalWidth || button.getAttribute("aria-busy") === "true") return;
    const dialog = document.getElementById("viewer");
    dialog.querySelector("h2").textContent = image.alt;
    const magnify = document.createElement("button");
    magnify.type = "button";
    magnify.setAttribute("aria-pressed", "false");
    magnify.setAttribute("aria-label", t("zoom"));
    const full = image.cloneNode();
    full.loading = "eager";
    full.removeAttribute("width");
    full.removeAttribute("height");
    if (current.dataset.preview) {
      const original = new Image();
      const path = current.dataset.shot;
      original.onload = () => { full.src = path; };
      original.src = path;
    }
    magnify.append(full);
    magnify.addEventListener("click", () => {
      const active = magnify.getAttribute("aria-pressed") === "true";
      magnify.setAttribute("aria-pressed", String(!active));
    });
    dialog.querySelector(".enlargement").replaceChildren(magnify);
    dialog.showModal();
  });
  window.addEventListener("cockpit:lang", describe);
  describe();
  whenNear(gallery, () => { if (!image.hasAttribute("src")) select(current); }, 180);
}

function setupTours() {
  document.querySelectorAll(".gallery").forEach(setupGallery);
  const movie = document.getElementById("demo");
  const video = document.getElementById("presentation");
  const watch = document.getElementById("watch-demo");
  function openMovie() {
    if (!movie.open) movie.showModal();
    renderVideoFormat();
    video.play().catch(() => { /* Native controls remain available. */ });
  }
  watch.addEventListener("click", openMovie);
  movie.addEventListener("close", () => {
    video.pause();
    if (location.hash === "#demo") history.replaceState(history.state, "", "#cockpit");
  });
  if (location.hash === "#demo") openMovie();
  window.addEventListener("hashchange", () => {
    if (location.hash === "#demo") openMovie();
    else if (movie.open) movie.close();
  });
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
    document.documentElement.classList.toggle("motion-enabled", enabled);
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
      if (still) { still.src = still.dataset.still; still.hidden = false; }
      if (errEl) errEl.hidden = false;
    });
  }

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

  renderThemeSelectors();
  renderPlatformTabs();
  applyI18n();
  openIosGuideFromHash();
  window.addEventListener("hashchange", openIosGuideFromHash);
  const themes = document.querySelector(".theme-showcase");
  themes.addEventListener("toggle", () => {
    if (themes.open) renderCaptureStage();
  });
  if (themes.open) renderCaptureStage();
  if (themes.open) void loadRealThemeTokens();
  else themes.addEventListener("toggle", () => loadRealThemeTokens(), { once: true });
}

init();
