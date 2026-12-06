//! Auditor estático Luau (0 tokens) para fugas de conexiones, seguridad RemoteEvent,
//! protección de DataStores, netcode por frame y fronteras cliente/servidor.

use std::path::Path;

use super::detect::{collect_luau_files, detect_rojo_projects};
use super::{LuauAuditReport, LuauFinding};

fn push_finding(
    out: &mut Vec<LuauFinding>,
    file: &str,
    line: usize,
    severity: &str,
    rule: &str,
    detail: impl Into<String>,
) {
    out.push(LuauFinding {
        file: file.to_string(),
        line,
        severity: severity.into(),
        rule: rule.into(),
        detail: detail.into(),
    });
}

/// Audita un archivo fuente Luau aplicando las reglas estáticas de seguridad y rendimiento.
pub fn audit_luau_source(rel_path: &str, src: &str) -> Vec<LuauFinding> {
    let mut findings = Vec::new();
    let path_low = rel_path.to_ascii_lowercase();
    let is_client = path_low.contains("client")
        || path_low.contains("localscript")
        || path_low.ends_with(".client.luau")
        || path_low.ends_with(".client.lua");
    let is_server = path_low.contains("server")
        || path_low.ends_with(".server.luau")
        || path_low.ends_with(".server.lua");

    let has_cleanup = src.contains(":Disconnect(")
        || src.contains("Trove")
        || src.contains("Maid")
        || src.contains("Janitor")
        || src.contains("Destroying:Once")
        || src.contains("UnbindFromRenderStep");

    let lines: Vec<&str> = src.lines().collect();
    for (idx, raw_line) in lines.iter().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("--") || trimmed.is_empty() {
            continue;
        }
        let line_no = idx + 1;

        // 1. Conexión a RunService/eventos sin limpieza en el archivo.
        if !has_cleanup
            && (trimmed.contains("RenderStepped:Connect")
                || trimmed.contains("Heartbeat:Connect")
                || trimmed.contains("Stepped:Connect")
                || trimmed.contains(".Touched:Connect")
                || trimmed.contains(".Changed:Connect"))
        {
            push_finding(
                &mut findings,
                rel_path,
                line_no,
                "high",
                "leak_unmanaged_connection",
                "Event/RunService :Connect() without :Disconnect() or Trove/Maid/Janitor cleanup in script.",
            );
        }

        // 2. WaitForChild("Name") sin timeout numérico.
        if let Some(pos) = trimmed.find(":WaitForChild(") {
            let after = &trimmed[pos + ":WaitForChild(".len()..];
            if let Some(close) = after.find(')') {
                let args = &after[..close];
                if !args.contains(',') {
                    push_finding(
                        &mut findings,
                        rel_path,
                        line_no,
                        "medium",
                        "infinite_yield_waitforchild",
                        format!("WaitForChild({args}) has no timeout; add e.g. WaitForChild({args}, 5) to prevent infinite yield."),
                    );
                }
            }
        }

        // 3. `while true do` sin `task.wait` / `wait` en las siguientes 8 líneas.
        if trimmed.starts_with("while true do") {
            let window_end = (idx + 9).min(lines.len());
            let has_yield = lines[idx..window_end].iter().any(|l| {
                l.contains("task.wait") || l.contains("wait(") || l.contains(":Wait(") || l.contains("break")
            });
            if !has_yield {
                push_finding(
                    &mut findings,
                    rel_path,
                    line_no,
                    "critical",
                    "tight_while_true_loop",
                    "`while true do` without nearby `task.wait()` or `break` risks Studio script timeout.",
                );
            }
        }

        // 4. Globales legacy `wait(`, `spawn(`, `delay(`.
        for (legacy, modern) in [
            ("wait(", "task.wait("),
            ("spawn(", "task.spawn("),
            ("delay(", "task.delay("),
        ] {
            if let Some(p) = trimmed.find(legacy) {
                let before_ok = p == 0
                    || !trimmed.as_bytes()[p - 1].is_ascii_alphanumeric()
                        && trimmed.as_bytes()[p - 1] != b'.'
                        && trimmed.as_bytes()[p - 1] != b'_';
                if before_ok {
                    push_finding(
                        &mut findings,
                        rel_path,
                        line_no,
                        "low",
                        "deprecated_scheduler_global",
                        format!("Legacy `{legacy})` throttles at 30Hz; prefer `{modern})`."),
                    );
                    break;
                }
            }
        }

        // 5, 10, 11. Seguridad de RemoteEvent OnServerEvent (validación, rate-limit y NaN).
        if trimmed.contains("OnServerEvent:Connect") {
            audit_remote_server_handler(rel_path, line_no, &lines, idx, &mut findings);
        }

        // 6. Violaciones de frontera Cliente / Servidor.
        if is_client && (trimmed.contains("ServerStorage") || trimmed.contains("ServerScriptService")) {
            push_finding(
                &mut findings,
                rel_path,
                line_no,
                "critical",
                "client_server_boundary",
                "Client script references ServerStorage/ServerScriptService (always nil/blocked on client).",
            );
        }
        if is_server && (trimmed.contains("LocalPlayer") || trimmed.contains("UserInputService")) {
            push_finding(
                &mut findings,
                rel_path,
                line_no,
                "high",
                "client_server_boundary",
                "Server script references LocalPlayer/UserInputService (client-only API).",
            );
        }

        // 7. Llamadas a DataStore sin `pcall`.
        if (trimmed.contains(":GetAsync(")
            || trimmed.contains(":SetAsync(")
            || trimmed.contains(":UpdateAsync("))
            && !trimmed.contains("pcall(")
        {
            let start = idx.saturating_sub(3);
            let has_pcall = lines[start..=idx]
                .iter()
                .any(|l| l.contains("pcall(") || l.contains("xpcall("));
            if !has_pcall {
                push_finding(
                    &mut findings,
                    rel_path,
                    line_no,
                    "high",
                    "datastore_unprotected",
                    "DataStore GetAsync/SetAsync/UpdateAsync without `pcall` can drop player data on throttle.",
                );
            }
        }

        // 8. Antipatrón de segundo argumento padre en `Instance.new("Class", parent)`.
        if let Some(pos) = trimmed.find("Instance.new(") {
            let after = &trimmed[pos + "Instance.new(".len()..];
            if let Some(close) = after.find(')')
                && after[..close].contains(',')
            {
                push_finding(
                    &mut findings,
                    rel_path,
                    line_no,
                    "low",
                    "instance_new_parent_arg",
                    "Avoid 2nd parent arg in `Instance.new(class, parent)`; set properties first, then `.Parent`.",
                );
            }
        }

        // 9. BodyMovers obsoletos.
        for legacy_mover in ["\"BodyVelocity\"", "\"BodyGyro\"", "\"BodyPosition\"", "\"BodyForce\""] {
            if trimmed.contains(legacy_mover) {
                push_finding(
                    &mut findings,
                    rel_path,
                    line_no,
                    "medium",
                    "deprecated_body_mover",
                    format!("Legacy {legacy_mover} is deprecated; use LinearVelocity/AlignOrientation/AlignPosition/VectorForce."),
                );
            }
        }

        // 12. DataStore crudo sin ProfileStore/ProfileService.
        if trimmed.contains(":GetDataStore(")
            && !src.contains("ProfileStore")
            && !src.contains("ProfileService")
            && !src.contains("SessionLock")
        {
            push_finding(
                &mut findings,
                rel_path,
                line_no,
                "medium",
                "datastore_raw_no_session_lock",
                "Raw DataStoreService:GetDataStore() without ProfileStore/ProfileService risks item dupes & session-lock data loss.",
            );
        }

        // 13. FireServer/FireAllClients dentro de bucles por frame.
        if trimmed.contains("RenderStepped:Connect")
            || trimmed.contains("Heartbeat:Connect")
            || trimmed.contains("Stepped:Connect")
        {
            let window_end = (idx + 12).min(lines.len());
            if lines[idx..window_end]
                .iter()
                .any(|l| l.contains(":FireServer(") || l.contains(":FireAllClients("))
            {
                push_finding(
                    &mut findings,
                    rel_path,
                    line_no,
                    "high",
                    "remote_fire_in_heartbeat",
                    "Firing RemoteEvent every frame causes bandwidth spikes; throttle or use Blink/Zap buffer batching.",
                );
            }
        }

        // 14. `:SetAsync(` crudo en DataStore sin ProfileStore/ProfileService (sobrescribe/dupea).
        if trimmed.contains(":SetAsync(")
            && !src.contains("ProfileStore")
            && !src.contains("ProfileService")
        {
            push_finding(
                &mut findings,
                rel_path,
                line_no,
                "high",
                "datastore_raw_set_async",
                "Raw DataStore:SetAsync() overwrites concurrent saves & risks item duping; use UpdateAsync() or ProfileStore.",
            );
        }

        // 15. `ProcessReceipt` sin idempotencia (`PurchaseId` + `NotProcessedYet`).
        if trimmed.contains("ProcessReceipt") && trimmed.contains('=') {
            let has_purchase_id = src.contains("PurchaseId");
            let has_not_processed = src.contains("NotProcessedYet");
            if !has_purchase_id || !has_not_processed {
                push_finding(
                    &mut findings,
                    rel_path,
                    line_no,
                    "critical",
                    "process_receipt_not_idempotent",
                    "MarketplaceService.ProcessReceipt must record `receiptInfo.PurchaseId` and return `NotProcessedYet` on save failure.",
                );
            }
        }

        // 16. DataStore con `PlayerRemoving` sin `BindToClose` (pierde datos al cerrar servidor).
        if trimmed.contains("PlayerRemoving:Connect")
            && (src.contains(":GetDataStore(") || src.contains(":SetAsync(") || src.contains(":UpdateAsync("))
            && !src.contains("BindToClose")
        {
            push_finding(
                &mut findings,
                rel_path,
                line_no,
                "medium",
                "datastore_missing_bind_to_close",
                "DataStore save on PlayerRemoving lacks `game:BindToClose()` handler; player progress can drop on shutdown.",
            );
        }
    }
    findings
}

fn audit_remote_server_handler(
    rel_path: &str,
    line_no: usize,
    lines: &[&str],
    idx: usize,
    findings: &mut Vec<LuauFinding>,
) {
    let val_end = (idx + 9).min(lines.len());
    let validates = lines[idx..val_end].iter().any(|l| {
        l.contains("typeof(")
            || l.contains("type(")
            || l.contains("assert(")
            || l.contains("t.")
            || l.contains("validate")
    });
    if !validates {
        push_finding(
            findings,
            rel_path,
            line_no,
            "critical",
            "remote_security_no_validation",
            "OnServerEvent handler lacks `typeof(...)`/type validation on client args (exploit/NaN risk).",
        );
    }

    let window_end = (idx + 15).min(lines.len());
    let has_rate_limit = lines[idx..window_end].iter().any(|l| {
        let low = l.to_ascii_lowercase();
        low.contains("cooldown")
            || low.contains("debounce")
            || low.contains("ratelimit")
            || low.contains("rate_limit")
            || low.contains("lastfired")
            || low.contains("os.clock(")
            || low.contains("tick(")
    });
    if !has_rate_limit {
        push_finding(
            findings,
            rel_path,
            line_no,
            "medium",
            "remote_missing_rate_limit",
            "OnServerEvent handler has no visible per-player cooldown/rate-limit (os.clock/debounce).",
        );
    }

    if lines[idx..window_end].iter().any(|l| l.contains("\"number\"")) {
        let guards_nan_or_range = lines[idx..window_end].iter().any(|l| {
            l.contains("~= ") && l.contains("math.")
                || l.contains("math.clamp")
                || l.contains("math.isfinite")
                || l.contains("~= dmg")
                || l.contains("~= amount")
                || l.contains("~= value")
                || l.contains("~= count")
                || l.contains("~= price")
                || l.contains("~= x")
                || l.contains("x ~= x")
                || l.contains("n ~= n")
                || l.contains("== ")
                || l.contains("<= ")
                || l.contains(">= ")
        });
        if !guards_nan_or_range {
            push_finding(
                findings,
                rel_path,
                line_no,
                "high",
                "remote_nan_or_range_risk",
                "Numeric OnServerEvent arg lacks NaN (`n ~= n`) or range (`math.clamp` / bounds) guard.",
            );
        }
    }
}

/// Escanea un proyecto Roblox/Rojo completo buscando fugas, riesgos de exploit y problemas de red.
pub fn audit_luau_project(root: &Path, max_findings: usize) -> LuauAuditReport {
    let mut files = Vec::new();
    collect_luau_files(root, 0, &mut files);
    let mut findings = Vec::new();
    let cap = max_findings.clamp(10, 200);
    for file in &files {
        if findings.len() >= cap {
            break;
        }
        let Ok(src) = std::fs::read_to_string(file) else {
            continue;
        };
        let rel = file
            .strip_prefix(root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        for f in audit_luau_source(&rel, &src) {
            findings.push(f);
            if findings.len() >= cap {
                break;
            }
        }
    }
    LuauAuditReport {
        scripts_scanned: files.len(),
        rojo_projects: detect_rojo_projects(root),
        findings,
    }
}
