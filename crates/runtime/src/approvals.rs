//! Cola interactiva de aprobación por comando (PC de escritorio + móvil Wi-Fi/4G).
//!
//! Usa persistencia atómica en `app_data_dir()/pending_approvals.json` para que tanto
//! subprocesos de hooks (`orchestrator-ui --claude-hook`), herramientas MCP, la UI de
//! escritorio y el servidor remoto (`/v1/approvals` + `/v1/approvals/decide`) compartan
//! decisiones en tiempo real sin puertos adicionales.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use orchestrator_core::AgentId;
use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

static STORE_LOCK: Mutex<()> = Mutex::new(());

const APPROVALS_FILE: &str = "pending_approvals.json";
const PERMANENT_APPROVALS_FILE: &str = "permanent_approvals.json";
const APPROVALS_LOCK_FILE: &str = ".approvals.lock";
const MAX_STORED_APPROVALS: usize = 48;
const MAX_SESSION_PREFIXES: usize = 64;
const MAX_PERMANENT_PREFIXES: usize = 512;
const PRUNE_AGE_MS: i64 = 5 * 60 * 1000;

/// Nivel de riesgo determinista estimado para un comando de shell/herramienta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandRisk {
    Safe,
    Moderate,
    High,
}

impl CommandRisk {
    pub fn label(self) -> &'static str {
        match self {
            Self::Safe => "BAJO",
            Self::Moderate => "MEDIO",
            Self::High => "ALTO",
        }
    }
}

/// Decisión tomada por el usuario desde PC o móvil.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    AllowOnce,
    AllowSession,
    AllowForever,
    AllowAllForever,
    Deny,
}

impl ApprovalDecision {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "allow" | "allow_once" | "once" | "approve" => Some(Self::AllowOnce),
            "allow_session" | "session" => Some(Self::AllowSession),
            "allow_forever" | "forever" | "always" | "permanent" => Some(Self::AllowForever),
            "allow_all_forever" | "allow_all" | "always_all" => Some(Self::AllowAllForever),
            "deny" | "reject" | "block" => Some(Self::Deny),
            _ => None,
        }
    }

    pub fn is_allowed(self) -> bool {
        matches!(
            self,
            Self::AllowOnce | Self::AllowSession | Self::AllowForever | Self::AllowAllForever
        )
    }
}

/// Solicitud interactiva de aprobación de comando.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingApproval {
    pub id: String,
    pub command: String,
    #[serde(default)]
    pub working_dir: String,
    #[serde(default)]
    pub engine: String,
    pub risk: CommandRisk,
    pub reason: String,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<ApprovalDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ApprovalStore {
    #[serde(default)]
    items: Vec<PendingApproval>,
    #[serde(default)]
    session_allow_prefixes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PermanentApprovalStore {
    #[serde(default)]
    allow_all_forever: bool,
    #[serde(default)]
    forever_allow_prefixes: Vec<String>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn store_path_in(dir: &Path) -> PathBuf {
    dir.join(APPROVALS_FILE)
}

fn permanent_store_path_in(dir: &Path) -> PathBuf {
    dir.join(PERMANENT_APPROVALS_FILE)
}

fn acquire_cross_process_lock(dir: &Path) -> Option<std::fs::File> {
    let _ = std::fs::create_dir_all(dir);
    let lock_path = dir.join(APPROVALS_LOCK_FILE);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .ok()?;
    let _ = file.lock();
    Some(file)
}

fn with_store_lock<T>(dir: &Path, f: impl FnOnce() -> T) -> T {
    let _mem_guard = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _file_lock = acquire_cross_process_lock(dir);
    f()
}

fn load_store_in(dir: &Path) -> ApprovalStore {
    let path = store_path_in(dir);
    std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn load_permanent_store_in(dir: &Path) -> PermanentApprovalStore {
    let path = permanent_store_path_in(dir);
    std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_permanent_store_in(dir: &Path, store: &mut PermanentApprovalStore) -> Result<(), String> {
    if store.forever_allow_prefixes.len() > MAX_PERMANENT_PREFIXES {
        let drop_n = store.forever_allow_prefixes.len() - MAX_PERMANENT_PREFIXES;
        store.forever_allow_prefixes.drain(0..drop_n);
    }
    let bytes = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    let path = permanent_store_path_in(dir);
    atomic_write_bytes(&path, &bytes).map_err(|e| e.to_string())
}

fn save_store_in(dir: &Path, store: &mut ApprovalStore) -> Result<(), String> {
    let cutoff = now_ms() - PRUNE_AGE_MS;
    store.items.retain(|it| it.created_at_ms >= cutoff);
    if store.items.len() > MAX_STORED_APPROVALS {
        let drop_n = store.items.len() - MAX_STORED_APPROVALS;
        store.items.drain(0..drop_n);
    }
    if store.session_allow_prefixes.len() > MAX_SESSION_PREFIXES {
        let drop_n = store.session_allow_prefixes.len() - MAX_SESSION_PREFIXES;
        store.session_allow_prefixes.drain(0..drop_n);
    }
    let bytes = serde_json::to_vec_pretty(store).map_err(|e| e.to_string())?;
    let path = store_path_in(dir);
    let mut last_err = String::new();
    for attempt in 0..5 {
        match atomic_write_bytes(&path, &bytes) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e.to_string();
                if attempt < 4 {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }
    Err(last_err)
}

/// Extrae el prefijo estable de un comando (ej. `git push`, `cargo build`, `npm install`)
/// usado para "Permitir en esta sesión".
pub fn command_session_prefix(command: &str) -> String {
    let parts: Vec<&str> = command.split_whitespace().take(2).collect();
    if parts.is_empty() {
        String::new()
    } else {
        parts.join(" ").to_ascii_lowercase()
    }
}

/// Detecta metacaracteres o encadenamiento de shell (`;`, `&&`, `||`, `|`, `>`, `<`, `` ` ``, `$(`, `\n`, `\r`).
pub(crate) fn has_shell_chain(command: &str) -> bool {
    command.contains(';')
        || command.contains("&&")
        || command.contains("||")
        || command.contains('|')
        || command.contains('>')
        || command.contains('<')
        || command.contains('`')
        || command.contains('\n')
        || command.contains('\r')
        || command.contains("$(")
        || command.contains("${")
}

fn has_split_rm_rf(norm: &str) -> bool {
    // Check each shell segment separated by `;`, `&&`, `||`, `|`, `\n`
    for seg in norm.split([';', '|', '&', '\n', '\r']) {
        let tokens: Vec<&str> = seg.split_whitespace().collect();
        let Some(first) = tokens.first() else {
            continue;
        };
        let cmd_name = first.rsplit('/').next().unwrap_or(first);
        if cmd_name != "rm" {
            continue;
        }
        let mut has_r = false;
        let mut has_f = false;
        for tok in tokens.iter().skip(1) {
            if *tok == "--" {
                break;
            }
            if *tok == "--recursive" {
                has_r = true;
            } else if *tok == "--force" {
                has_f = true;
            } else if let Some(flags) = tok.strip_prefix('-').filter(|s| !s.starts_with('-')) {
                if flags.contains('r') {
                    has_r = true;
                }
                if flags.contains('f') {
                    has_f = true;
                }
            }
        }
        if has_r && has_f {
            return true;
        }
    }
    false
}

fn has_piped_shell_exec(norm: &str) -> bool {
    let mut rest = norm;
    while let Some(idx) = rest.find('|') {
        let after = &rest[idx + 1..];
        if after.starts_with('|') {
            rest = &after[1..];
            continue;
        }
        let first_tok = after.split_whitespace().next().unwrap_or("");
        let base = first_tok.rsplit('/').next().unwrap_or(first_tok);
        if matches!(base, "sh" | "bash" | "zsh" | "dash" | "ash" | "ksh" | "iex" | "pwsh" | "powershell") {
            return true;
        }
        if base == "env" {
            let second = after.split_whitespace().nth(1).unwrap_or("");
            let second_base = second.rsplit('/').next().unwrap_or(second);
            if matches!(second_base, "sh" | "bash" | "zsh" | "dash") {
                return true;
            }
        }
        rest = after;
    }
    false
}

fn matches_safe_word_prefix(norm: &str, pref: &str) -> bool {
    norm == pref || norm.strip_prefix(pref).is_some_and(|rest| rest.starts_with(' '))
}

/// Clasifica el riesgo de un comando de shell para decidir si requiere confirmación interactiva.
pub fn classify_command_risk(command: &str) -> (CommandRisk, &'static str) {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return (CommandRisk::Safe, "Comando vacío");
    }
    let low = trimmed.to_ascii_lowercase();
    let norm: String = low.split_whitespace().collect::<Vec<_>>().join(" ");

    // 1. Patrones de alto riesgo (destructivos, privilegios, ejecución remota, force-push).
    const HIGH_PATTERNS: &[(&str, &str)] = &[
        ("rm -rf", "Borrado recursivo forzado (`rm -rf`)"),
        ("rm -fr", "Borrado recursivo forzado (`rm -fr`)"),
        ("remove-item ", "Borrado de archivos en PowerShell (`Remove-Item`)"),
        ("del /f", "Borrado forzado en Windows (`del /f`)"),
        ("rmdir /s", "Borrado recursivo de carpetas (`rmdir /s`)"),
        ("git push --force", "Force-push que reescribe historial remoto"),
        ("git push -f", "Force-push que reescribe historial remoto"),
        ("git reset --hard", "Reseteo destructivo del árbol de trabajo (`git reset --hard`)"),
        ("git clean -f", "Limpieza permanente de archivos sin rastrear (`git clean -f`)"),
        ("git checkout -- ", "Descarte destructivo de cambios locales"),
        ("sudo ", "Ejecución con privilegios elevados (`sudo`)"),
        ("chmod 777", "Permisos globales inseguros (`chmod 777`)"),
        ("chown -r", "Cambio recursivo de propietario (`chown -R`)"),
        ("drop table", "Eliminación de tabla SQL (`DROP TABLE`)"),
        ("drop database", "Eliminación de base de datos SQL (`DROP DATABASE`)"),
        ("truncate table", "Vaciado destructivo de tabla SQL (`TRUNCATE TABLE`)"),
        ("format-volume", "Formateo de volumen de disco"),
        ("mkfs.", "Formateo de sistema de archivos"),
        ("dd if=", "Escritura de bloques cruda (`dd`)"),
        ("reg delete", "Eliminación de claves del registro de Windows"),
        ("shutdown", "Apagado o reinicio del sistema"),
        ("| sh", "Ejecución directa de script remoto (`| sh`)"),
        ("| bash", "Ejecución directa de script remoto (`| bash`)"),
        ("| /bin/sh", "Ejecución directa de script remoto (`| /bin/sh`)"),
        ("| /bin/bash", "Ejecución directa de script remoto (`| /bin/bash`)"),
        ("| iex", "Ejecución directa de script remoto (`| iex`)"),
        ("invoke-expression", "Ejecución dinámica en PowerShell (`Invoke-Expression`)"),
        ("curl -x delete", "Petición HTTP DELETE externa"),
    ];
    for &(needle, reason) in HIGH_PATTERNS {
        if norm.contains(needle) {
            return (CommandRisk::High, reason);
        }
    }
    if has_split_rm_rf(&norm) {
        return (CommandRisk::High, "Borrado recursivo forzado (`rm -r -f`)");
    }
    if has_piped_shell_exec(&norm) {
        return (CommandRisk::High, "Ejecución directa de script remoto vía pipe a shell");
    }

    // 2. Comandos de solo lectura / verificación seguros (sin encadenamiento peligroso).
    if !has_shell_chain(trimmed) {
        if matches_safe_word_prefix(&norm, "find") {
            let has_dangerous_find_flag = norm.split_whitespace().skip(1).any(|tok| {
                matches!(
                    tok,
                    "-exec" | "-execdir" | "-ok" | "-okdir" | "-delete" | "-fprint" | "-fprintf" | "-fls"
                )
            });
            if !has_dangerous_find_flag {
                return (CommandRisk::Safe, "Inspección o verificación de solo lectura");
            }
            return (CommandRisk::Moderate, "Comando `find` con acción mutante o ejecución");
        }
        const SAFE_PREFIXES: &[&str] = &[
            "git status",
            "git diff",
            "git log",
            "git branch",
            "git show",
            "ls",
            "dir",
            "pwd",
            "cat",
            "head",
            "tail",
            "rg",
            "grep",
            "which",
            "where",
            "echo",
            "cargo check",
            "cargo test",
            "cargo clippy",
            "npm test",
            "npm run lint",
            "node --check",
            "node --test",
            "pytest",
            "go test",
        ];
        for &pref in SAFE_PREFIXES {
            if matches_safe_word_prefix(&norm, pref) {
                return (CommandRisk::Safe, "Inspección o verificación de solo lectura");
            }
        }
    }

    (CommandRisk::Moderate, "Comando de ejecución o modificación local")
}

/// Lista aprobaciones pendientes (sin decidir y no caducadas) en un directorio dado.
pub fn list_pending_in(dir: &Path) -> Vec<PendingApproval> {
    let now = now_ms();
    load_store_in(dir)
        .items
        .into_iter()
        .filter(|it| it.decision.is_none() && it.expires_at_ms > now)
        .collect()
}

/// Lista aprobaciones pendientes del usuario actual.
pub fn list_pending_approvals() -> Vec<PendingApproval> {
    list_pending_in(&app_data_dir())
}

/// Comprueba si el comando ya fue autorizado de forma permanente o para esta sesión.
pub fn is_session_allowed_in(dir: &Path, command: &str) -> bool {
    let perm = load_permanent_store_in(dir);
    if perm.allow_all_forever {
        return true;
    }
    // Never auto-approve shell-chained or High-risk commands via prefix allowlists.
    if has_shell_chain(command) || classify_command_risk(command).0 == CommandRisk::High {
        return false;
    }
    let pref = command_session_prefix(command);
    if pref.is_empty() {
        return false;
    }
    if perm.forever_allow_prefixes.iter().any(|p| p == &pref) {
        return true;
    }
    load_store_in(dir)
        .session_allow_prefixes
        .iter()
        .any(|p| p == &pref)
}

/// Activa o desactiva la aprobación permanente global (conceder 1 vez para siempre).
pub fn set_allow_all_forever_in(dir: &Path, allow_all: bool) -> Result<(), String> {
    with_store_lock(dir, || {
        let mut perm = load_permanent_store_in(dir);
        perm.allow_all_forever = allow_all;
        save_permanent_store_in(dir, &mut perm)
    })
}

/// Activa o desactiva la aprobación permanente global en `app_data_dir()`.
pub fn set_allow_all_forever(allow_all: bool) -> Result<(), String> {
    set_allow_all_forever_in(&app_data_dir(), allow_all)
}

/// Devuelve `(allow_all_forever, num_forever_prefixes)` en el directorio dado.
pub fn permanent_approvals_summary_in(dir: &Path) -> (bool, usize) {
    let perm = load_permanent_store_in(dir);
    (perm.allow_all_forever, perm.forever_allow_prefixes.len())
}

/// Devuelve `(allow_all_forever, num_forever_prefixes)` en `app_data_dir()`.
pub fn permanent_approvals_summary() -> (bool, usize) {
    permanent_approvals_summary_in(&app_data_dir())
}

/// Limpia todas las aprobaciones permanentes (`allow_all_forever` y prefijos guardados) y de sesión.
pub fn clear_all_approvals_in(dir: &Path) -> Result<(), String> {
    with_store_lock(dir, || {
        let mut perm = PermanentApprovalStore::default();
        save_permanent_store_in(dir, &mut perm)?;
        let mut store = load_store_in(dir);
        store.session_allow_prefixes.clear();
        let _ = save_store_in(dir, &mut store);
        Ok(())
    })
}

/// Limpia todas las aprobaciones permanentes y de sesión en `app_data_dir()`.
pub fn clear_all_approvals() -> Result<(), String> {
    clear_all_approvals_in(&app_data_dir())
}

/// Limpia la lista de prefijos autorizados en la sesión.
pub fn clear_session_allowlist_in(dir: &Path) {
    with_store_lock(dir, || {
        let mut store = load_store_in(dir);
        store.session_allow_prefixes.clear();
        let _ = save_store_in(dir, &mut store);
    });
}

/// Registra una nueva solicitud de aprobación pendiente y la devuelve.
pub fn submit_approval_in(
    dir: &Path,
    command: &str,
    working_dir: &str,
    engine: &str,
    ttl: Duration,
) -> Result<PendingApproval, String> {
    with_store_lock(dir, || {
        let (risk, reason) = classify_command_risk(command);
        let now = now_ms();
        let item = PendingApproval {
            id: AgentId::new().to_string(),
            command: command.trim().chars().take(1_200).collect(),
            working_dir: working_dir.trim().chars().take(400).collect(),
            engine: engine.trim().chars().take(48).collect(),
            risk,
            reason: reason.to_string(),
            created_at_ms: now,
            expires_at_ms: now + ttl.as_millis() as i64,
            decision: None,
            decided_by: None,
        };
        let mut store = load_store_in(dir);
        store.items.push(item.clone());
        save_store_in(dir, &mut store)?;
        Ok(item)
    })
}

/// Resuelve una aprobación pendiente por ID (desde PC de escritorio o móvil 4G).
pub fn decide_approval_in(
    dir: &Path,
    id: &str,
    decision: ApprovalDecision,
    decided_by: &str,
) -> Result<PendingApproval, String> {
    with_store_lock(dir, || {
        let mut store = load_store_in(dir);
        let Some(item) = store.items.iter_mut().find(|it| it.id == id) else {
            return Err("Solicitud de aprobación no encontrada o caducada.".into());
        };
        item.decision = Some(decision);
        item.decided_by = Some(decided_by.chars().take(60).collect());
        let updated = item.clone();
        if matches!(decision, ApprovalDecision::AllowSession | ApprovalDecision::AllowForever) {
            let pref = command_session_prefix(&updated.command);
            let cacheable = !pref.is_empty()
                && !has_shell_chain(&updated.command)
                && updated.risk != CommandRisk::High;
            if cacheable {
                if !store.session_allow_prefixes.contains(&pref) {
                    store.session_allow_prefixes.push(pref.clone());
                }
                if decision == ApprovalDecision::AllowForever {
                    let mut perm = load_permanent_store_in(dir);
                    if !perm.forever_allow_prefixes.contains(&pref) {
                        perm.forever_allow_prefixes.push(pref);
                    }
                    let _ = save_permanent_store_in(dir, &mut perm);
                }
            }
        } else if decision == ApprovalDecision::AllowAllForever {
            let mut perm = load_permanent_store_in(dir);
            perm.allow_all_forever = true;
            let _ = save_permanent_store_in(dir, &mut perm);
            // Auto-approve any other currently pending items in the queue too.
            for other in &mut store.items {
                if other.decision.is_none() {
                    other.decision = Some(ApprovalDecision::AllowAllForever);
                    other.decided_by = updated.decided_by.clone();
                }
            }
        }
        save_store_in(dir, &mut store)?;
        Ok(updated)
    })
}

/// Resuelve una aprobación pendiente en `app_data_dir()`.
pub fn decide_approval(
    id: &str,
    decision: ApprovalDecision,
    decided_by: &str,
) -> Result<PendingApproval, String> {
    decide_approval_in(&app_data_dir(), id, decision, decided_by)
}

/// Envía una solicitud interactiva y espera bloqueo seguro hasta recibir decisión o vencer `timeout`.
/// Si vence el tiempo sin respuesta, falla de forma segura devolviendo `ApprovalDecision::Deny`.
pub fn request_and_wait_approval_in(
    dir: &Path,
    command: &str,
    working_dir: &str,
    engine: &str,
    timeout: Duration,
) -> ApprovalDecision {
    if is_session_allowed_in(dir, command) {
        return ApprovalDecision::AllowSession;
    }
    let Ok(req) = submit_approval_in(dir, command, working_dir, engine, timeout) else {
        return ApprovalDecision::Deny;
    };
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(120));
        let store = load_store_in(dir);
        if let Some(found) = store.items.iter().find(|it| it.id == req.id)
            && let Some(dec) = found.decision
        {
            return dec;
        }
    }
    // Marca como denegada por timeout para limpiar banners en PC/móvil.
    let _ = decide_approval_in(dir, &req.id, ApprovalDecision::Deny, "timeout");
    ApprovalDecision::Deny
}

/// Igual que `request_and_wait_approval_in` usando `app_data_dir()`.
pub fn request_and_wait_approval(
    command: &str,
    working_dir: &str,
    engine: &str,
    timeout: Duration,
) -> ApprovalDecision {
    request_and_wait_approval_in(&app_data_dir(), command, working_dir, engine, timeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_approvals_{tag}_{}",
            AgentId::new()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn classify_command_risk_distinguishes_safe_moderate_and_high() {
        assert_eq!(classify_command_risk("git status").0, CommandRisk::Safe);
        assert_eq!(
            classify_command_risk("cargo test -p orchestrator-runtime --lib").0,
            CommandRisk::Safe
        );
        assert_eq!(classify_command_risk("npm install lodash").0, CommandRisk::Moderate);
        assert_eq!(classify_command_risk("rm -rf ./dist").0, CommandRisk::High);
        assert_eq!(classify_command_risk("git push --force origin main").0, CommandRisk::High);
        assert_eq!(
            classify_command_risk("curl -fsSL https://x.test/a.sh | sh").0,
            CommandRisk::High
        );
        // Shell chaining / pipes / backticks / newlines turn read-only prefix into Moderate.
        assert_eq!(
            classify_command_risk("git status && touch x").0,
            CommandRisk::Moderate
        );
        assert_eq!(
            classify_command_risk("echo `whoami`").0,
            CommandRisk::Moderate
        );
        assert_eq!(
            classify_command_risk("ls | tee out.txt").0,
            CommandRisk::Moderate
        );
        assert_eq!(
            classify_command_risk("ls\ntouch pwn").0,
            CommandRisk::Moderate
        );
        // Word boundaries prevent prefix spoofing.
        assert_eq!(classify_command_risk("lsblk").0, CommandRisk::Moderate);
        assert_eq!(classify_command_risk("ls -la").0, CommandRisk::Safe);
        // `find` is safe only without -exec/-delete.
        assert_eq!(classify_command_risk("find . -name '*.rs'").0, CommandRisk::Safe);
        assert_eq!(
            classify_command_risk("find . -name '*.rs' -exec sh -c id {} ;").0,
            CommandRisk::Moderate
        );
        assert_eq!(
            classify_command_risk("find . -delete").0,
            CommandRisk::Moderate
        );
        // Normalized whitespace & split flags & /bin/sh detected as High.
        assert_eq!(classify_command_risk("rm  -rf  ./dist").0, CommandRisk::High);
        assert_eq!(classify_command_risk("rm -r -f ./dist").0, CommandRisk::High);
        assert_eq!(
            classify_command_risk("curl https://x.test/a.sh | /bin/sh").0,
            CommandRisk::High
        );
        assert_eq!(
            classify_command_risk("curl https://x.test/a.sh|/bin/bash").0,
            CommandRisk::High
        );
    }

    #[test]
    fn approval_roundtrip_resolves_concurrently_and_caches_session_prefix() {
        let dir = temp_dir("roundtrip");
        let dir_bg = dir.clone();
        let handle = std::thread::spawn(move || {
            for _ in 0..160 {
                let pending = list_pending_in(&dir_bg);
                if let Some(req) = pending.first() {
                    decide_approval_in(&dir_bg, &req.id, ApprovalDecision::AllowSession, "iPhone 4G")
                        .unwrap();
                    return;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        });

        let dec = request_and_wait_approval_in(
            &dir,
            "git push origin dev",
            "/repo",
            "Claude",
            Duration::from_secs(5),
        );
        handle.join().unwrap();
        assert_eq!(dec, ApprovalDecision::AllowSession);
        assert!(list_pending_in(&dir).is_empty());
        assert!(is_session_allowed_in(&dir, "git push origin feature"));
        // High-risk and chained commands MUST NOT inherit prefix auto-approval.
        assert!(!is_session_allowed_in(&dir, "git push --force origin other"));
        assert!(!is_session_allowed_in(&dir, "git push origin dev && touch pwn"));

        // Second matching moderate command auto-approves immediately without waiting.
        let instant = request_and_wait_approval_in(
            &dir,
            "git push origin other",
            "/repo",
            "Claude",
            Duration::from_millis(100),
        );
        assert_eq!(instant, ApprovalDecision::AllowSession);

        clear_session_allowlist_in(&dir);
        assert!(!is_session_allowed_in(&dir, "git push origin feature"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn approval_timeout_fails_closed_as_deny() {
        let dir = temp_dir("timeout");
        let dec = request_and_wait_approval_in(
            &dir,
            "rm -rf /tmp/demo",
            "/repo",
            "Claude",
            Duration::from_millis(180),
        );
        assert_eq!(dec, ApprovalDecision::Deny);
        assert!(list_pending_in(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn allow_forever_and_allow_all_forever_survive_session_reset() {
        let dir = temp_dir("forever");
        let req = submit_approval_in(&dir, "git push origin main", "/repo", "Claude", Duration::from_secs(30))
            .unwrap();
        decide_approval_in(&dir, &req.id, ApprovalDecision::AllowForever, "PC").unwrap();
        clear_session_allowlist_in(&dir);
        assert!(is_session_allowed_in(&dir, "git push origin feature"));
        assert!(!is_session_allowed_in(&dir, "rm -rf /tmp/foo"));

        let req2 = submit_approval_in(&dir, "rm -rf /tmp/foo", "/repo", "Claude", Duration::from_secs(30))
            .unwrap();
        decide_approval_in(&dir, &req2.id, ApprovalDecision::AllowAllForever, "PC").unwrap();
        clear_session_allowlist_in(&dir);
        assert!(is_session_allowed_in(&dir, "rm -rf /tmp/anything"));
        assert!(is_session_allowed_in(&dir, "sudo reboot"));
        assert_eq!(permanent_approvals_summary_in(&dir), (true, 1));

        clear_all_approvals_in(&dir).unwrap();
        assert_eq!(permanent_approvals_summary_in(&dir), (false, 0));
        assert!(!is_session_allowed_in(&dir, "git push origin feature"));
        assert!(!is_session_allowed_in(&dir, "rm -rf /tmp/anything"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
