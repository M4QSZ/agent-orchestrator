//! Skills integradas de flujo de equipo, PRs, revisión multi-modelo y continuidad
//! (`catch-up`, `full-send`, `full-stop`, `council`, `sol-loop`, `takeover`, `babysit-pr`,
//! `file-pr`, `leaving-pr-comments`, `modernize`).
//! 100% multiplataforma (Windows, macOS, Linux) y multi-motor (Claude, Codex, AGY, OpenCode).

pub(super) const CATCH_UP_BODY: &str = r#"# Catch-Up (Retomar Cualquier Proyecto o Hilo en 10s · Código y No-Código)

Usa este flujo al volver a un proyecto, rama, PR o conversación tras `/clear`, días parado o cambio de equipo/PC.

## 1. Reconstruir el estado real desde el disco (NO adivines)
- **Si es un repositorio Git:** ejecuta en 1 paso `git status -sb`, `git log -n 8 --oneline`, `git stash list` y revisa si hay PR abierto (`gh pr view` si `gh` está disponible).
- **Tareas y memoria de Cockpit (`$0`):** consulta `cockpit_tasks(action:'get')`, `.cockpit/tasks.jsonl` y `cockpit_memory(action:'search')` para ver acuerdos, bloqueos y archivos clave.
- **Si es proyecto NO-código (negocio, diseño, clientes, estudio):** revisa notas recientes (`cockpit_personal`), bandeja/borradores (`cockpit_whatsapp` / `gmail`), agenda (`gcalendar`) y últimos archivos modificados en la carpeta activa.

## 2. Limpieza y verificación rápida
- Detecta trabajo obsoleto, archivos sin commitear o tareas que ya quedaron resueltas en `main` / entregas previas.
- No re-ejecutes trabajo ya terminado en disco.

## 3. Entrega (formato ultracompacto)
1. **Dónde nos quedamos:** 3–5 viñetas con hechos verificados (commits/archivos/entregables).
2. **Pendientes y bloqueos:** lista priorizada con el estado exacto.
3. **Siguiente paso recomendado:** 1 acción concreta lista para ejecutar de inmediato.
"#;

pub(super) const FULL_SEND_BODY: &str = r#"# Full Send (Entrega Autónoma End-to-End · Prueba -> Review -> PR -> CI -> Merge)

Usa este flujo cuando el usuario quiera delegar un cambio completo de principio a fin sin supervisar cada paso (compatible con Windows, macOS y Linux en cualquier motor).

## 1. Propiedad total hasta el merge
1. **Implementar y probar:** completa el cambio y verifica con evidencia real (`cockpit_rts`, `cargo test` / suite del proyecto, lint y build verde tras el último edit).
2. **Auto-revisión y riesgo:** corre `cockpit_diff_radar` y resuelve bugs reales, logs temporales (`__COCKPIT_PROBE__`), secretos o regresiones antes de abrir PR.
3. **Segunda opinión (`sol-loop` / `council`):** si el cambio toca múltiples archivos o lógica crítica, delega una revisión `read_only:true` a otro motor/modelo vía `cockpit_delegate_agent` y corrige defectos genuinos (sin scope creep).
4. **Abrir PR limpio (`file-pr`):** revisa si ya existe PR en la rama (`gh pr view`); si no, crea uno conciso centrado en el problema y la prueba ejecutada (`gh pr create`).
5. **Vigilar CI y reviews (`babysit-pr`):** monitorea checks con `gh pr checks` / `cockpit_timer` (nunca bucles `sleep`), responde comentarios con atribución (`leaving-pr-comments`) y corrige fallos reales.
6. **Merge limpio:** cuando CI esté verde y comentarios críticos resueltos, fusiona respetando la estrategia del repo (`gh pr merge --squash` o la configurada) y reporta el *ship receipt* (PR URL, commit, tests).

## Freno de seguridad
- Si un check bloquea por credenciales faltantes, decisión de negocio ambigua o conflicto destructivo, **detente** y deja el PR listo reportando el bloqueo exacto.
"#;

pub(super) const FULL_STOP_BODY: &str = r#"# Full Stop (Entrega Autónoma Completa · Detenerse con PR Listo Sin Mergear)

Ejecuta exactamente el mismo estándar riguroso de `full-send` (implementación -> pruebas reales -> `cockpit_diff_radar` -> revisión multi-modelo -> `gh pr create` -> monitoreo de CI y comentarios), **PERO detente antes de hacer merge**.

## Reglas obligatorias
- **NUNCA ejecutes `gh pr merge` ni fusiones a `main`.**
- Deja el PR abierto, actualizado con la rama base, con CI en verde y sin comentarios críticos sin atender.
- Entrega al final: enlace del PR, resumen en 3–5 viñetas, resultado exacto de tests/CI y si hay algún punto que el equipo deba revisar antes de aprobar.
"#;

pub(super) const COUNCIL_BODY: &str = r#"# Council (Revisión Adversarial Multi-Modelo con Consenso · Equipo Cockpit)

Usa este flujo para auditar arquitectura, cambios críticos o decisiones importantes combinando 2–3 modelos distintos en paralelo antes de aprobar o mergear.

## Pasos (Multi-motor Cockpit)
1. **Limpia lo obvio primero:** corrige fallos conocidos, corre tests y verifica `git diff` antes de convocar al council (no desperdicies revisores en errores triviales).
2. **Consulta modelos disponibles:** llama `cockpit_app_status` para elegir 2–3 revisores de motores/familias distintas disponibles en el equipo (ej. Claude + Codex + Antigravity o modelo gratis OpenRouter/OpenCode; nunca `opencode-go/*` ni `groq/qwen3.8-27b`).
3. **Lanza revisores en paralelo (`read_only:true`):** usa `cockpit_delegate_agent(background:true, read_only:true)` dando a cada revisor el objetivo, archivos/diff exactos y foco (correctitud/bugs, seguridad/edge-cases, simplicidad/mantenibilidad).
4. **Sintetiza y actúa por evidencia:**
   - Agrupa hallazgos por severidad (Bloqueante / Importante / Menor) y descarta ruido estilístico o falsos positivos verificando el código real.
   - Aplica los fixes mínimos para los hallazgos reales, vuelve a correr pruebas y confirma consenso antes de cerrar.
"#;

pub(super) const SOL_LOOP_BODY: &str = r#"# Sol Loop (Bucle Iterativo de Crítica con Segundo Modelo · Cero Scope Creep)

Usa este flujo para endurecer un cambio de código antes o después de abrir PR mediante rondas cortas de crítica con un segundo modelo.

## Protocolo (máximo 3 rondas)
1. **Base limpia:** asegúrate de tener `git diff` claro y tests en verde antes de pedir revisión.
2. **Lanza revisor crítico distinto al autor:** consulta `cockpit_app_status` y delega en `read_only:true` vía `cockpit_delegate_agent` a un modelo fuerte diferente (ej. Codex Sol/Astra si escribe Claude/AGY, o Claude Sonnet/Opus si escribe Codex) pidiendo **solo defectos reales, edge cases, carreras o regresiones**.
3. **Filtra y corrige mínimo:** valida cada hallazgo contra el código real. Aplica el parche más pequeño posible solo para bugs confirmados (rechaza refactors fuera de alcance).
4. **Re-verifica y corta:** corre los tests tras los fixes; repite como máximo hasta 3 rondas o hasta que el revisor reporte 0 defectos bloqueantes.
"#;

pub(super) const TAKEOVER_BODY: &str = r#"# Takeover (Tomar Control de una Rama, PR o Hilo Abandonado con Crédito)

Usa este flujo al heredar un PR viejo, rama a medias o hilo de otro compañero/agente.

## Reglas de relevo limpio
1. **Audita la verdad, no la narrativa:** lee el objetivo original, el `git diff` contra `main`, comentarios previos y tests actuales. No defiendas código defectuoso solo porque ya estaba escrito.
2. **Sincroniza y evalúa vigencia:** trae lo último de `origin/main` y confirma si el enfoque sigue encajando con la arquitectura actual.
3. **Preserva autoría del equipo:** conserva el historial o añade `Co-Authored-By:` del autor original cuando aplique.
4. **Termina y verifica:** cierra los huecos pendientes, añade tests de regresión, corre la suite completa y documenta claramente qué se conservó y qué se cambió.
"#;

pub(super) const BABYSIT_PR_BODY: &str = r#"# Babysit PR (Monitoreo de CI, Checks y Review Bots sin Bucles Bloqueantes)

Usa este flujo para vigilar un Pull Request activo hasta dejarlo verde y listo para revisión/merge en Windows, macOS o Linux.

## Reglas clave
1. **Cero bucles `sleep`:** consulta estado con `gh pr view --json statusCheckRollup,reviewDecision,comments,reviews` y `gh pr checks`. Si CI aún corre, programa un recordatorio con `cockpit_timer` (o espera reactiva) en vez de quemar CPU/tokens en polling continuo.
2. **Filtra ruido de bots:** distingue fallos reales de CI/seguridad/bugs frente a nitpicks automáticos irrelevantes.
3. **Corrige con verificación local:** reproduce cada fallo localmente, aplica fix mínimo, corre tests y haz push limpio.
4. **Responde con transparencia:** al comentar en GitHub sigue `leaving-pr-comments` explicando exactamente qué commit resolvió cada punto.
"#;

pub(super) const FILE_PR_BODY: &str = r#"# File PR (Pull Request Conciso y Centrado en el Problema)

Usa este flujo para abrir un Pull Request limpio en equipo vía `gh`.

## Pasos
1. **Evita duplicados:** comprueba con `gh pr view` si la rama ya tiene PR abierto (si existe, actualízalo con `gh pr edit` en lugar de abrir otro).
2. **Revisa el diff contra la rama base:** ejecuta `git diff origin/main...HEAD --stat` (o `cockpit_diff_radar`) para confirmar 0 archivos basura, secretos ni cambios fuera de alcance.
3. **Título y cuerpo útiles para humanos:**
   - Título estilo convencional (`feat:`, `fix:`, `refactor:`) claro y corto.
   - Cuerpo breve: **Problema** (1–2 líneas), **Solución** (decisiones clave, no inventario ciego de archivos) y **Verificación** (comandos y resultados exactos).
4. Crea con `gh pr create` (usa `--draft` si el trabajo aún está en progreso) y devuelve el enlace directo.
"#;

pub(super) const LEAVING_PR_COMMENTS_BODY: &str = r#"# Leaving PR Comments (Atribución Clara en Comentarios de GitHub)

Usa esta regla **siempre** que publiques un comentario o respuesta en un PR o Issue de GitHub en nombre del usuario.

## Formato obligatorio
Antepón siempre este bloque callout al comentario:

```md
> [!NOTE]
> 🤖 **<modelo> responding on behalf of <usuario>**

<comentario real aquí>
```

## Normas de equipo
- Usa el nombre público real del modelo (sin slugs internos confusos) y el handle/nombre real del usuario.
- Sé breve, técnico y constructivo; cita commits o líneas exactas cuando confirmes un fix.
- No publiques comentarios agresivos ni prometas cambios que aún no están verificados.
"#;

pub(super) const MODERNIZE_BODY: &str = r#"# Modernize (Actualizar PRs Antiguos Evaluando Vigencia Real)

Usa este flujo al rebasar o revivir un PR antiguo: **moderniza la idea, no solo la rama**.

## Guardrails
1. **Sincroniza primero:** haz `git fetch origin` y revisa qué cambió en `main` desde que nació la rama.
2. **Valida si sigue teniendo sentido:** si `main` ya resolvió el problema o cambió de arquitectura, dilo antes de forzar un rebase inútil.
3. **Rebase limpio y seguro:** resuelve conflictos respetando las nuevas convenciones de `main`, vuelve a correr tests + lint completos (un rebase sin conflictos NO prueba que siga funcionando) y usa `git push --force-with-lease` (nunca `--force` ciego).
4. **Resume el delta:** explica al equipo qué conflictos se resolvieron y qué pruebas confirman vigencia hoy.
"#;

pub(super) const TEAM_SPECS: &[(&str, &str, &str)] = &[
    (
        "catch-up",
        "Equipo",
        "Retoma rápido un proyecto, rama, PR o hilo (código o negocio): audita git/tareas/notas/WhatsApp y resume estado + bloqueos + siguiente paso.",
    ),
    (
        "full-send",
        "Equipo",
        "Entrega autónoma de punta a punta: implementar, verificar, diff radar, revisión multi-modelo, abrir PR, vigilar CI y mergear.",
    ),
    (
        "full-stop",
        "Equipo",
        "Flujo completo tipo full-send (pruebas, review, PR y CI verde), deteniéndose con el PR listo sin hacer merge.",
    ),
    (
        "council",
        "Equipo",
        "Revisión adversarial en paralelo con 2-3 modelos distintos vía cockpit_delegate_agent (read_only) hasta consenso en defectos reales.",
    ),
    (
        "sol-loop",
        "Equipo",
        "Bucle iterativo de crítica (<=3 rondas) con un segundo modelo vía cockpit_delegate_agent corrigiendo solo bugs reales sin scope creep.",
    ),
    (
        "takeover",
        "Equipo",
        "Tomar control de un PR, rama o hilo heredado auditando desde cero, modernizando y preservando atribución del autor original.",
    ),
    (
        "babysit-pr",
        "Equipo",
        "Vigila CI y review bots de un PR vía gh + cockpit_timer (sin bucles sleep), filtra ruido y corrige fallos reales.",
    ),
    (
        "file-pr",
        "Equipo",
        "Abre o actualiza un PR conciso vía gh centrado en problema, solución y evidencia real de pruebas.",
    ),
    (
        "leaving-pr-comments",
        "Equipo",
        "Regla de equipo para publicar comentarios en GitHub con callout de atribución transparente del modelo en nombre del usuario.",
    ),
    (
        "modernize",
        "Equipo",
        "Actualiza y rebasa PRs antiguos evaluando si la idea sigue vigente frente a main, con tests completos y --force-with-lease.",
    ),
];

pub(super) fn canonical_team_name(lower: &str) -> Option<&'static str> {
    match lower {
        "catch-up" | "catchup" | "chat-up" | "chatup" | "ponme-al-dia" | "retomar" => {
            Some("catch-up")
        }
        "full-send" | "fullsend" => Some("full-send"),
        "full-stop" | "fullstop" => Some("full-stop"),
        "council" | "consejo" => Some("council"),
        "sol-loop" | "solloop" => Some("sol-loop"),
        "takeover" | "take-over" | "relevo" => Some("takeover"),
        "babysit-pr" | "babysit" => Some("babysit-pr"),
        "file-pr" | "abrir-pr" => Some("file-pr"),
        "leaving-pr-comments" | "pr-comment" => Some("leaving-pr-comments"),
        "modernize" | "modernizar-pr" => Some("modernize"),
        _ => None,
    }
}

pub(super) fn team_skill_body(canonical: &str) -> Option<&'static str> {
    match canonical {
        "catch-up" => Some(CATCH_UP_BODY),
        "full-send" => Some(FULL_SEND_BODY),
        "full-stop" => Some(FULL_STOP_BODY),
        "council" => Some(COUNCIL_BODY),
        "sol-loop" => Some(SOL_LOOP_BODY),
        "takeover" => Some(TAKEOVER_BODY),
        "babysit-pr" => Some(BABYSIT_PR_BODY),
        "file-pr" => Some(FILE_PR_BODY),
        "leaving-pr-comments" => Some(LEAVING_PR_COMMENTS_BODY),
        "modernize" => Some(MODERNIZE_BODY),
        _ => None,
    }
}

pub(super) fn auto_detect_team_skills(lower: &str, push: &mut impl FnMut(&'static str)) {
    let contains_any = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    let has_word = |w: &str| {
        lower
            .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-' && c != '.')
            .any(|tok| tok == w)
    };

    if contains_any(&[
        "catch up",
        "catch-up",
        "catchup",
        "chat up",
        "chat-up",
        "ponme al día",
        "ponme al dia",
        "ponte al día",
        "ponte al dia",
        "en qué nos quedamos",
        "en que nos quedamos",
        "retoma el proyecto",
    ]) {
        push("catch-up");
    }
    if contains_any(&["full send", "full-send"]) {
        push("full-send");
    }
    if contains_any(&["full stop", "full-stop"]) {
        push("full-stop");
    }
    if has_word("council") || contains_any(&["revisión multi-modelo", "revision multi-modelo"]) {
        push("council");
    }
    if contains_any(&["sol loop", "sol-loop"]) {
        push("sol-loop");
    }
    if contains_any(&[
        "takeover",
        "take over",
        "toma el relevo",
        "heredar este pr",
        "heredar esta rama",
    ]) {
        push("takeover");
    }
    if contains_any(&["babysit", "vigila el pr", "monitorea el pr", "vigilar el pr"]) {
        push("babysit-pr");
    }
    if contains_any(&["file a pr", "file-pr", "abre un pr", "crear un pr", "open a pr"]) {
        push("file-pr");
    }
    if contains_any(&[
        "comenta en el pr",
        "comentar en github",
        "leave a pr comment",
        "responde en el pr",
    ]) {
        push("leaving-pr-comments");
    }
    if contains_any(&[
        "modernize",
        "moderniza este pr",
        "rebasa el pr",
        "rebase pr",
        "actualizar pr antiguo",
    ]) {
        push("modernize");
    }
}
