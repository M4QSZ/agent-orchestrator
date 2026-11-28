# Privacidad y Telemetría Transparente en Cockpit

Cockpit es **Local-First**: puedes usar todas las funciones de escritorio y el emparejamiento por QR/Wi-Fi **sin crear cuenta y sin compartir ningún dato**.

Si decides ayudar a mejorar Cockpit, eliges explícitamente qué compartir mediante **dos interruptores independientes** (ambos **apagados por defecto** hasta que los actives) y puedes inspeccionar el **JSON exacto** antes de que salga de tu PC en **Tu perfil y sesión → Privacidad** o durante la bienvenida inicial.

---

## 1. Qué NUNCA sale de tu PC (Línea roja absoluta)

Jamás recopilamos ni enviamos:
- Tus prompts, mensajes, respuestas de IA ni cadenas de pensamiento (*thinking*).
- Código fuente, diffs, archivos adjuntos ni capturas de pantalla.
- Rutas locales de tu disco (`C:\Users\...`, `/home/...`), nombres de carpetas, repositorios o ramas Git.
- Variables de entorno, claves API, cookies ni tokens de tus proveedores de IA.
- Gasto en dinero ni vinculación entre tu cuenta opcional y tus métricas anónimas de telemetría.

---

## 2. Qué puedes elegir compartir (100% opcional)

### A. Reportes de crashes y fallos CLI (`share_crash_reports`)
Nos ayuda a detectar y corregir errores reales rápido:
- Versión de Cockpit, sistema operativo (`windows`/`linux`/`macos`), arquitectura (`x86_64`/`aarch64`) y rango aproximado de RAM (`8`/`16`/`32` GB).
- Identificador aleatorio local (`install_hash`, generado en tu PC y **desvinculado de tu cuenta**).
- Contadores agregados de fallos técnicos por: `engine` (`AGY`, `Claude`, `Codex`, `OpenCode`), categoría (`Agent`, `Delegation`, `Permission`, `Supabase`), tipo clasificado (`watchdog`, `mcp_timeout`, `quota`, `context`, etc.) y `exit_code`.
- **Nunca** incluye mensajes crudos con rutas, argumentos ni prompts.

### B. Métricas anónimas de uso, rendimiento y tokens (`share_usage_metrics`)
Nos ayuda a calibrar el **Modo Automático**, optimizar velocidad y medir el ahorro real de tokens:
- Identificador aleatorio local truncado (`ih`, 16 hex / 8 bytes binarios, **nunca ligado a tu correo o cuenta** y purgado automáticamente a los 2 días).
- Bitmask compacto de funciones usadas (`fm`, 4 bytes: `modo_simple`, `modo_auto`, `relay_4g`, `roblox_explorer`, `worktrees`, etc.).
- Salud y latencia media de herramientas MCP integradas (`th`: tupla `[tool, ok, fail, avg_ms]`).
- Conteo de frames lentos de interfaz (`jk`).
- **Deltas anónimos de tokens por `(engine, model_id)`** (`mt`: solo los cambios nuevos desde el último envío — `input`, `output`, `cache`, turnos, `ttft_ms`, `% cache hit`) y ahorros de filtros locales (`ts`: `cli_filter`, `fs_read_range`, compactación).
- **Almacenamiento mínimo (`rollup` diario):** el servidor agrega los deltas directamente en contadores diarios (`cockpit_metrics.daily_*`) sin guardar filas crudas por usuario, y purga hashes temporales cada 2 días.

---

## 3. Sesión Cockpit opcional (unir PCs y teléfonos sin QR)

- **Sin cuenta:** Cockpit funciona 100% local; conectas tu teléfono o laptop escaneando un QR o ingresando el código de 8 dígitos.
- **Con cuenta opcional (Google, GitHub, Discord, Apple o Email):**
  - Autenticación gestionada con **Supabase Auth** (PKCE en navegador o código OTP/contraseña por correo).
  - La tabla `user_devices` está protegida con **Row-Level Security (RLS)** estricto: únicamente tu sesión autenticada puede ver, actualizar o borrar tus propios dispositivos.
  - Solo guarda metadatos de conexión (`device_name`, `platform`, `lan_origin`, `relay_origin`, última conexión y un código OTP efímero de 2 minutos para emparejar automáticamente sin escanear QR).
  - Una vez emparejados tus dispositivos, todo el tráfico entre PC y teléfono va cifrado extremo a extremo (**Cockpit Mesh AES-256-GCM**) sobre Wi-Fi local o tu Cloudflare Relay; **Supabase nunca ve chats ni código**.
