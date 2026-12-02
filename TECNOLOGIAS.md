# Inventario Completo de Tecnologías — Cockpit (`agent-orchestrator`)

Documento recopilatorio de todas las tecnologías, lenguajes, frameworks, librerías, herramientas CLI, infraestructura y puentes MCP utilizados en el ecosistema **Cockpit**.

---

## 1. Aplicación de Escritorio (Rust Workspace)

| Componente | Tecnología / Crate | Versión | Propósito |
|---|---|---|---|
| **Lenguaje base** | Rust (`edition = "2024"`, `resolver = "2"`) | Rust Stable | Rendimiento nativo, concurrencia segura y binario único portable |
| **Motor de UI Nativa** | `gpui-ce` (`gpui`), `gpui_ce_platform`, `gpui_ce_kit`, `gpui_ce_tokio` | `0.3.0` | Interfaz acelerada por GPU (DirectX/Vulkan/Metal) basada en GPUI Community Edition + componentes e íconos Lucide |
| **Runtime Asíncrono** | `tokio` (`rt-multi-thread`, `sync`, `time`, `process`, `io-util`, `macros`, `net`, `fs`) | `1.54` | Ejecución concurrente de subprocesos, red, temporizadores y E/S |
| **Canales concurrentes** | `flume` | `0.12` | Bus de eventos lock-free entre `orchestrator-runtime` y el hilo de GPUI |
| **Serialización** | `serde`, `serde_json` | `1.0` | Persistencia atómica JSON, protocolo NDJSON de agentes y JSON-RPC MCP |
| **Errores y Logs** | `anyhow`, `thiserror`, `tracing`, `tracing-subscriber` | `1.0` / `2.0` / `0.1` / `0.3` | Manejo estructurado de errores y trazas filtrables por entorno |
| **Terminal / PTY** | `portable-pty` | `0.9` | Emulación de pseudoterminales para CLIs y flujos interactivos |
| **Fechas e IDs** | `chrono`, `uuid` (`v4`) | `0.4` / `1.16` | Marcas temporales e identificadores únicos de agentes/hilos |
| **Imágenes y QR** | `image`, `qrcode` | `0.25` / `0.14.1` | Procesamiento de capturas/anotaciones y generación de QR para emparejamiento |
| **Monitor de Sistema** | `sysinfo` (`system`, `disk`) | `0.39.6` | Telemetría en vivo de CPU, RAM y disco (`resource_guard` / `/offload`) |
| **Archivos temporales** | `tempfile`, `url`, `base64` | `3.27` / `2.5` / `0.22` | Escrituras seguras, parsing de URLs y codificación base64 |

### Crates internos del Workspace
- **`crates/core` (`orchestrator-core`)**: Tipos compartidos, parser NDJSON unificado de agentes, parser ANSI y políticas de guardia VPN.
- **`crates/runtime` (`orchestrator-runtime`)**: Runner de CLIs, servidor MCP stdio, enrutador de modelos, servidor/cliente remoto, laboratorios (Matemáticas/Música, Roblox, Blender, Unity, Video), control PC Win32, watchdog y compresión de contexto.
- **`crates/ui` (`orchestrator-ui`)**: Interfaz GPUI completa, bandeja del sistema en Windows, Roblox Explorer en vivo, vista de equipos remotos y anillo de cuotas.

---

## 2. Red, Seguridad, Criptografía y Transporte Remoto

| Tecnología | Implementación / Crate | Uso en Cockpit |
|---|---|---|
| **HTTP/1.1 Server** | `hyper` (`1.12`), `hyper-util` (`0.1.21`), `http-body-util` (`0.1`) | API remota `/v1/*` en puerto `47823` (loopback y Wi-Fi/LAN privada) |
| **Autenticación HMAC** | `hmac` (`0.12`), `sha2` (`0.10`) | Tokens Bearer firmados + verificación OTP en tiempo constante |
| **Cifrado E2EE (Mesh)** | `aes-gcm` (`0.10.3`) | Cifrado autenticado AES-256-GCM para el relay ciego Cockpit Mesh |
| **VPN aislada por App** | `wgproxyrs` (`0.3.0`) | Proxy WireGuard por aplicación (Proton VPN / túnel aislado sin afectar al sistema) |
| **P2P directo (Opcional)** | `iroh` (`1.5`, feature `p2p-iroh`) | Conectividad peer-to-peer directa entre nodos Cockpit |
| **Cloudflare Relay** | Cloudflare Workers + Durable Objects (`scripts/relay-worker/worker.js`) | Relay ciego (`RelayRoom`) para emparejamiento/sincronización 4G sin abrir puertos |
| **Cliente Web embebido** | HTML5 + CSS3 + Vanilla JS (`crates/runtime/src/web_client.html`) | Acceso desde navegador web con emparejamiento OTP y polling con ETag |
| **Observatorio Web** | HTML + JS (`docs/cockpit-observatory.html`, generado con `scripts/build_observatory.py`) | Panel analítico de benchmarks y compresión de tokens |

---

## 3. Aplicación Móvil Android

| Tecnología | Versión / Artefacto | Propósito |
|---|---|---|
| **Lenguaje** | Kotlin (`org.jetbrains.kotlin.android`) | `2.2.20` (JVM Toolchain 17) |
| **Android Gradle Plugin** | `com.android.application` | `8.13.1` (`compileSdk 36`, `minSdk 26`, `targetSdk 34`) |
| **Escáner QR nativo** | Google Play Services Code Scanner (`play-services-code-scanner:16.1.0`) | Emparejamiento rápido escaneando el QR generado por Cockpit Desktop |
| **Descubrimiento LAN** | UDP Discovery (`LanDiscovery.kt`, puerto `47824`) | Detección automática de PCs Cockpit en la misma red Wi-Fi |
| **Cifrado y Almacenamiento** | `MeshCrypto.kt`, `PrivateStore.kt` | Cifrado AES-GCM y almacenamiento seguro de tokens/claves locales |

---

## 4. Motores de IA y Proveedores Soportados

| Motor / Plataforma | Integración | Uso principal |
|---|---|---|
| **Claude Code** | Subproceso CLI NDJSON + Hooks + OAuth telemetry | Arquitectura compleja, diseño GPUI y depuración profunda |
| **Codex CLI (OpenAI)** | Subproceso CLI NDJSON + caché `~/.codex/models_cache.json` | Refactors multi-archivo, Rust y ejecución de tests |
| **Antigravity (`agy`)** | Subproceso CLI + MCP (`agy mcp add`) | Modelos Gemini, contexto largo y análisis multimodal |
| **OpenCode (`v2.3.0`)** | Subproceso CLI (`opencode run --format json`) | Modelos gratuitos Zen, OpenRouter Free y GitHub Copilot |
| **APIs Directas (HTTPS via `curl`)** | Gemini API (`generativelanguage.googleapis.com`), OpenAI Decisions, OpenRouter/TypeSafe Jev, Gmail API | Clasificador calibrado de tareas (`cockpit_decide`), planificación y chat directo |

---

## 5. Ecosistema Python, Media, 3D y Laboratorios (`uv`)

Ejecutado bajo demanda con **`uv` (`uv run --with`)** para mantener el ejecutable principal ligero (0 MB extra en el `.exe`):

### 5.1 Media Studio (Pipeline opcional de Video, Audio y Animación)
Configurable vía `COCKPIT_MEDIA_STUDIO_DIR` o `media-studio/scripts/pyproject.toml` (Python `>=3.11`):
- **Video y edición**: `ffmpeg`, `auto-editor >= 29.3.1`, `pillow >= 11.0.0`
- **Voz y Subtítulos**: `edge-tts >= 7.0.0`, `faster-whisper >= 1.1.0` (`.srt` / `.ass`)
- **Animación matemática/editorial**: `manim >= 0.18.0`
- **Red y Gemini**: `httpx >= 28.0` (`>=0.28.0`), `google-genai >= 1.0.0`

### 5.2 Laboratorio de Matemáticas y Música (`evolve_lab`)
- **Matemáticas y Verificación**: `z3-solver`, `python-sat` (CaDiCaL 195 + DRAT), `sympy`, `numpy`, `scipy`, `networkx`, `pysr` (SymbolicRegression.jl), OR-Tools CP-SAT, FLINT + mpmath, CVXPY + HiGHS, Lean 4 + Mathlib.
- **APIs científicas públicas ($0)**: OEIS API, arXiv API, Loogle / Mathlib4, LeanSearch.
- **Audio, MIR y Síntesis**: `librosa`, `soundfile`, `midiutil`, `music21`, `basic-pitch`, `pedalboard`, `matchering`, `FluidSynth`, `LilyPond`, `Faust DSP` / `DawDreamer`, `HTDemucs`.

### 5.3 Blender 3D, Roblox y Unity
- **Blender 3D**: Scripts Python headless (`asset_polish_roblox.py`, `cloud_image_to_3d.py`) + caché PBR nativa en Rust (`crates/runtime/src/blender_audit/pbr.rs`), Google Colab (`triposr_colab.ipynb`), modelos Image-to-3D cloud (`Hunyuan3D-2.1`, `TRELLIS.2`, `TripoSG`, `SF3D`, `InstantMesh`, `TripoSR`).
- **Roblox**: `StudioMCP.exe --stdio` (Explorer en vivo), `Rojo`, `Rokit`, `Selene`, `StyLua`, `Lune`, `Luau`.
- **Unity 6**: Auditor estático de C#, inspección de `manifest.json` (URP/HDRP/Built-in, Input System, UniTask, Animancer, VContainer, R3, NGO/FishNet), ejecución headless `-batchmode -nographics -runTests`.

---

## 6. Protocolo MCP y Puentes Externos

- **Servidor MCP propio (`orchestrator-ui --mcp-bridge`)**: Transporte stdio JSON-RPC con modos `full`, `lazy` y `code`, `LoopGuard` y herramientas `fs_*`, `cockpit_*` y `pc_*`.
- **Puentes MCP integrados (`bridges`)**: `cockpit`, `roblox-studio`, `blender`, `unity-mcp`, `lean-lsp-mcp`, `reaper-mcp`, `fl-studio-mcp`, `ableton-mcp`, `suno-mcp`, `supercollider-mcp` y puentes personalizados.

---

## 7. APIs de Sistema Operativo, Empaquetado y CI/CD

| Área | Tecnología | Archivo / Uso |
|---|---|---|
| **Windows Native APIs** | FFI `shell32`, `user32` (`SetCurrentProcessExplicitAppUserModelID`, `LoadImageW`, `EnumThreadWindows`, bandeja del sistema, `CREATE_NO_WINDOW = 0x0800_0000`, UI Automation) | `crates/ui/src/windows_shell.rs`, `tray.rs`, `pc_control.rs`, `pc_overlay.rs` |
| **Instalador Windows** | Inno Setup 6 (`iscc`) + `winget` | `scripts/installer.iss`, `scripts/build-installer.ps1` |
| **Auto-actualización** | Nativo en Rust (`--apply-update`) | `crates/runtime/src/updater/self_update.rs` |
| **Soporte Linux** | Bash (`setup-linux.sh`) | `scripts/setup-linux.sh` |
| **CI/CD y Releases** | GitHub Actions (`windows-latest`, `dtolnay/rust-toolchain`, `Swatinem/rust-cache`, `softprops/action-gh-release`) | `.github/workflows/release.yml` |
| **Caché de compilación Rust** | `sccache` (detección automática en `RUSTC_WRAPPER`) | `crates/runtime/src/offload/` |
