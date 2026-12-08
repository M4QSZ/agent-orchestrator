# Configuración de Supabase (Cuenta opcional + Telemetría transparente)

Cockpit usa una **arquitectura híbrida `$0`**:
- **Supabase (Free Tier · 50k MAU + 500 MB Postgres):** Login opcional (**Google, GitHub, Discord, Apple, Email código 6 dígitos / Magic Link, Contraseña**), directorio privado de tus equipos (`user_devices` con RLS estricto) y telemetría/crashes anónimos (`telemetry_reports`, `crash_reports`).
- **Cloudflare Worker (`scripts/relay-worker`):** Túnel 4G E2EE en tiempo real (`cockpit-relay.<cuenta>.workers.dev`).

## Proyecto Supabase (self-hosted / propio)

En el repositorio público no se incluye ningún proyecto ni clave de Supabase hardcodeada. Configura tu propio proyecto gratis en **Perfil › Cuenta Cloud** o mediante variables de entorno `COCKPIT_SUPABASE_URL` y `COCKPIT_SUPABASE_KEY` (Publishable Key `sb_publishable_...`):

- **Project URL:** `https://<tu-proyecto>.supabase.co`
- **OAuth Callback URL (para pegar en Google Cloud / GitHub OAuth / Discord / Apple):**
  `https://<tu-proyecto>.supabase.co/auth/v1/callback`
- **Tablas, Rollups y RLS aplicadas:**
  - `user_devices` (RLS estricto dueño; OTPs expirados limpiados y dispositivos inactivos > 90 días purgados automáticamente).
  - **Telemetría ultracompacta v2 (`public.telemetry_ingest` 0-filas -> trigger privado `cockpit_metrics.daily_*`):** cada cliente envía solo deltas nuevos (~200–450 bytes en tuplas posicionales + bitmask 4 B) y Postgres los suma directamente en rollups diarios (0 filas crudas por usuario, ~300× menos almacenamiento; ~5–15 MB/año incluso con decenas de miles de usuarios).
  - **Autolimpieza diaria integrada (sin cron externo):** purga `seen_installs` > 2 días, herramientas/crashes > 180 días, rollups anuales > 365 días y filas legadas `crash_reports`/`telemetry_reports` > 14 días.
  - Vistas analíticas solo para SQL Editor (`v_crash_summary`, `v_model_token_summary`, `v_tokens_saved_summary`, `v_app_adoption_daily`, `v_tool_health_summary`, `v_storage_footprint`).
- **Redirect URLs activas en Supabase Auth:** `http://127.0.0.1:*/auth/callback`, `http://localhost:*/auth/callback`, `cockpit://auth/callback`.

## Paso a paso (activar proveedores OAuth extra o usar tu propio proyecto)

1. **Crear proyecto gratis** en [supabase.com](https://supabase.com/dashboard) (Free Tier).
2. **Ejecutar las migraciones SQL:**
   - Abre **SQL Editor** en tu proyecto Supabase.
   - Ejecuta primero [`supabase/migrations/20261127000001_cockpit_auth_devices_telemetry.sql`](migrations/20261127000001_cockpit_auth_devices_telemetry.sql), después [`supabase/migrations/20261127000002_compact_rollup_telemetry.sql`](migrations/20261127000002_compact_rollup_telemetry.sql) y por último [`supabase/migrations/20261207000001_user_bug_reports.sql`](migrations/20261207000001_user_bug_reports.sql).
   - Esto crea `user_devices`, el esquema privado `cockpit_metrics` con rollups diarios + autolimpieza, la tabla 0-filas `public.telemetry_ingest` (trigger `BEFORE INSERT -> NULL`, cero warnings en Security Advisor), `public.bug_reports` (insert-only para el botón «Enviar reporte») y las vistas analíticas.
3. **Configurar Auth URLs (para Desktop + Android):**
   - Ve a **Authentication → URL Configuration → Redirect URLs** y agrega:
     - `http://127.0.0.1:*/auth/callback`
     - `http://localhost:*/auth/callback`
     - `cockpit://auth/callback`
4. **Activar proveedores de Login (Authentication → Sign In / Providers):**
   - **Email** (activado por defecto): soporta **Contraseña** y **Código de 6 dígitos / Magic Link** (ideal para Modo Simple).
   - **Google** (recomendado para Modo Simple): pega tu Client ID & Secret de Google Cloud Console.
   - **GitHub** (recomendado para desarrolladores): pega tu OAuth App Client ID & Secret de GitHub.
   - **Discord / Apple** (opcionales): actívalos si deseas mostrarlos también; Cockpit ya tiene el flujo PKCE listo para todos.
5. **Conectar tu proyecto a Cockpit (sin recompilar o compilando por defecto):**
   - Copia desde **Project Settings → API Keys**:
     - **Project URL:** `https://<ref>.supabase.co`
     - **Publishable Key (`sb_publishable_...`)** *(nunca uses la `secret` / `service_role` key en el cliente)*.
   - **Sin recompilar:** abre Cockpit → **Tu perfil y sesión** → **Configurar servidor Supabase** y pega la URL + Publishable Key (se guarda en `cloud_config.json` y se sincroniza automáticamente con tu teléfono emparejado).
   - **Compilado por defecto para tus builds/releases:** exporta `COCKPIT_SUPABASE_URL` y `COCKPIT_SUPABASE_KEY` antes de `cargo build --release`.

## Consultas útiles en SQL Editor (solo dueño)
```sql
select * from public.v_app_adoption_daily limit 30;
select * from public.v_model_token_summary limit 30;
select * from public.v_tool_health_summary limit 30;
select * from public.v_tokens_saved_summary;
select * from public.v_crash_summary limit 30;
select * from public.v_recent_bug_reports limit 30;
select * from public.v_storage_footprint;
```

## Recibir reportes de bugs al instante (Database Webhook en 1 minuto)
Para que cada clic en **«Enviar reporte»** (`Ctrl+Shift+E`) te llegue al instante sin montar servidor:
1. En tu proyecto Supabase ve a **Database → Webhooks → Create a new hook**.
2. Tabla: `public.bug_reports`, Evento: **Insert**.
3. Pega la URL de tu **Discord Webhook**, bot de **Telegram**, **Make/Zapier/n8n** o **Edge Function** de correo/WhatsApp.
   - El payload incluye `record.reporter_note`, `record.summary`, `record.report_text` (ya redactado de secretos), `record.app_version`, `record.os` y `record.model`.

## Evitar pausa por inactividad (Free Tier 7 días)
Supabase Free pausa proyectos tras 7 días sin tráfico. Con usuarios activos nunca pausa; si lo tienes solo en pruebas personales, basta un ping semanal automático (`GET <SUPABASE_URL>/rest/v1/` con header `apikey: <PUBLISHABLE_KEY>`).
