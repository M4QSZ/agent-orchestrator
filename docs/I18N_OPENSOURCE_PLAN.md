# Cockpit — Plan de Modo Inglés (`ES` / `EN`) y Lanzamiento Open Source

Objetivo: ofrecer **inglés nativo por defecto** para publicación open source en GitHub manteniendo **español completo** seleccionable en 1 clic (y por voz/chat vía `cockpit_settings`), sin duplicar layouts ni añadir dependencias pesadas.

---

## 1. Arquitectura i18n ultraligera (0 dependencias, compile-time safe)

- **Preferencia persistida en `crates/runtime/src/app_settings.rs`:**
  - Nuevo campo `ui_language: UiLanguage` (`Auto` | `En` | `Es`, default `En` para builds open-source o `Auto` detectando `LANG` / Win32 `GetUserDefaultUILanguage`).
  - Exponer `"ui_language": "en" | "es"` en la tool MCP `cockpit_settings` para cambiar idioma pidiéndolo en el chat o por Live Voice.
- **Módulo `crates/ui/src/i18n.rs` (< 120 líneas) + tablas por área (`i18n_composer.rs`, `i18n_modals.rs`, `i18n_panels.rs`):**
  - Helper simple y cero-alocación para textos estáticos:
    ```rust
    #[inline]
    pub const fn tr(lang: UiLanguage, en: &'static str, es: &'static str) -> &'static str {
        match lang {
            UiLanguage::En => en,
            UiLanguage::Es => es,
        }
    }
    ```
  - Ventajas:
    - Cero archivos JSON/FTL externos que puedan romperse al empaquetar `Cockpit.exe` / `.dmg` / `.AppImage`.
    - Compilación instantánea y 0 MB extra de RAM.
    - Imposible dejar una clave sin traducción (el compilador exige ambos argumentos `(en, es)`).

---

## 2. Fases de migración (orden de mayor visibilidad primero)

### Fase 1 — Infraestructura + Barra principal (1 sesión)
- Añadir `UiLanguage` en `crates/runtime/src/app_settings.rs` + selector rápido **EN / ES** en **Ajustes** y en `cockpit_settings`.
- Traducir toda la superficie siempre visible:
  - `crates/ui/src/app/header.rs` & `header_panel_menu.rs`
  - `crates/ui/src/app/composer.rs`, `composer_banners.rs`, `composer_popovers.rs`
  - `crates/ui/src/app/live_voice_ui.rs`, `live_voice_banner.rs`, `live_voice_settings.rs`
  - `crates/ui/src/app/sidebar.rs`, `sidebar_projects.rs`, `sidebar_footer.rs`, `sidebar_footer_menu.rs`
  - `crates/ui/src/app/welcome_hero.rs` & `onboarding_modal.rs`

### Fase 2 — Modales y paneles (1 sesión)
- `crates/ui/src/app/modals_bridges.rs` + descripciones en `crates/runtime/src/bridges/catalog.rs` (`name_en`/`desc_en` o tabla espejo).
- `crates/ui/src/app/model_picker*.rs`, `usage_modal*.rs`, `bug_modal*.rs`, `theme_modal.rs`, `profile_modal.rs`, `extras_overlay.rs`.
- `crates/ui/src/app/changes_panel*.rs`, `subagent_panel.rs`, `account_panel.rs`, `remote_view/`, `roblox_explorer_view/`.

### Fase 3 — Mensajes de runtime, diagnósticos y slash commands (1 sesión)
- `crates/runtime/src/diagnostics/report.rs` (etiquetas y hints humanizados en EN/ES).
- `crates/runtime/src/slash.rs` y `crates/ui/src/app/slash_commands.rs` (alias bilingües: `/diagnostico` ↔ `/diagnostics`, `/modo-juego` ↔ `/game-mode`).
- Prompts internos del sistema (`crates/runtime/src/bridges/hints.rs` y `router/`): mantener instrucciones de sistema en **inglés técnico conciso** (ahorra ~15–25% tokens BPE en todos los modelos) respondiendo siempre en el idioma del usuario.

### Fase 4 — Higiene Open Source (antes de hacer público el repo)
1. **Documentación pública en inglés:** `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`, `LICENSE-MIT` + `LICENSE-APACHE` (coincidiendo con `Cargo.toml`: `MIT OR Apache-2.0`), moviendo guías en español a `docs/es/`.
2. **Auditoría de secretos y rutas personales:**
   - Verificar con `cockpit_security_scan` + `git grep` que no queden rutas locales (`C:\Users\...`), emails personales, tokens, ni proyectos privados en código, tests, `web/` o `docs/`.
   - Confirmar que Live Voice, Gemini API, Groq, OpenRouter y todos los puentes MCP sean 100% **BYOK** (0 claves embebidas).
3. **CI multiplataforma (`.github/workflows/ci.yml`):**
   - Matrix Windows (`msvc`), macOS (`aarch64`/`x86_64`), Linux (`ubuntu-latest` con `libasound2-dev` para `cpal` + deps de GPUI).
   - `cargo test --workspace` + check de límite de líneas + test de rasterizado SVG (`bridge_icons` + `usage_ring`).
4. **Release automatizado:**
   - Tag `v0.1.0` con binarios firmados/empaquetados (`Cockpit-Setup.exe`, `.dmg`, `.AppImage`) y notas de lanzamiento en inglés.

---

## 3. Verificación antes de marcar 100% bilingüe
- Test automatizado en `crates/ui` que valida que con `UiLanguage::En` no aparezcan cadenas residuales en español en menús principales, onboarding ni Live Voice.
- Captura visual de verificación en ambos modos (`En` + `Es`, tema oscuro + tema claro).
