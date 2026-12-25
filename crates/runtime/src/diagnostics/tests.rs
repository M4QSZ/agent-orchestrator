//! Pruebas unitarias del módulo de diagnósticos.

use super::store::{delete_from, save_entries};
use super::*;

#[test]
fn separates_usage_context_and_region_without_guessing_from_403() {
    assert_eq!(classify_failure("API Error HTTP 403: network_edge_blocked"), FailureKind::Region);
    assert_eq!(classify_failure("unexpected status 403 Forbidden"), FailureKind::Access);
    assert_eq!(classify_failure("HTTP 429: insufficient_quota"), FailureKind::Credits);
    assert_eq!(
        classify_failure("ITPM limit reached. Request too large: reduce your message size"),
        FailureKind::Context
    );
    assert_eq!(classify_failure("Rate limit reached on OTPM"), FailureKind::Quota);
    assert_eq!(classify_failure("falló la prueba en archivo.rs:429"), FailureKind::Other);
}

#[test]
fn keeps_specific_raw_failure_instead_of_a_generic_exit_or_retry() {
    let quota = "Usage limit reached · resets at 17:00";
    let regional = "HTTP 403: network_edge_blocked · unsupported region";
    assert_eq!(prefer_failure_text(None, ["connection dropped", quota]), Some(quota));
    assert_eq!(prefer_failure_text(Some("HTTP 403 Forbidden"), [regional]), Some(regional));
    assert_eq!(prefer_failure_text(Some(regional), ["connection dropped", quota]), Some(regional));
}

#[test]
fn classifies_delegation_and_supabase_separately() {
    let blocked = "MCP tool call requires approval, but approval policy is never";
    assert_eq!(classify("cockpit", "cockpit_delegate_agent", blocked), Some(Category::Delegation));
    assert_eq!(classify("codex", "mcp", blocked), Some(Category::Permission));
    assert_eq!(classify("codex_apps", "google_drive.batch_update_spreadsheet", blocked), Some(Category::Permission));
    assert_eq!(classify("playwright", "browser_tabs", blocked), Some(Category::Permission));
    assert_eq!(classify("codex_apps", "canva.edit-design", "Parameters failed connector schema validation: font_id is not allowed"), Some(Category::Agent));
    assert_eq!(classify("supabase", "execute_sql", "Unauthorized"), Some(Category::Supabase));
    assert_eq!(
        classify(
            "cockpit",
            "cockpit_delegate_agent",
            "[Subagente: Antigravity (gemini-4-neon-medium)] Hallazgos en puentes npx (supabase, github)\n[Timeout tras 150s]"
        ),
        Some(Category::Delegation)
    );
    assert_eq!(
        classify(
            "agy",
            "call_mcp_tool",
            "[Subagente: Antigravity (gemini-4-neon-medium)] Mentioned supabase in audit"
        ),
        Some(Category::Delegation)
    );
    assert_eq!(classify("claude", "Bash", "This command requires approval"), Some(Category::Permission));
    assert_eq!(
        classify("claude", "PowerShell", "Command contains subexpressions $()"),
        Some(Category::Permission)
    );
    assert_eq!(
        classify("claude", "Bash", "Exit code 1\ntail: option used in invalid context -- 6"),
        None
    );
    assert_eq!(classify("blender", "execute_blender_code", "Blender not connected"), Some(Category::Agent));
}

fn sample_entry() -> Entry {
    Entry {
        timestamp: "2026-11-17T10:00:00".into(),
        category: Category::Delegation,
        engine: "Codex".into(),
        model: "gpt-6-luna".into(),
        mode: "Coordinador · Editar".into(),
        project: "/workspace/proj".into(),
        tool: Some("cockpit/cockpit_delegate_agent".into()),
        arguments: Some("{\"task\":\"hola\"}".into()),
        message: "MCP tool call requires approval, but approval policy is never".into(),
        turn_prompt: "Usa Hydrogen para responder hola".into(),
        exit_code: None,
        raw_tail: vec![],
    }
}

#[test]
fn agent_errors_distinguish_browser_and_account_failures_from_network() {
    let mut entry = sample_entry();
    entry.category = Category::Agent;
    for (tool, message, tag) in [
        ("cockpit/pc_ui_tree", "macOS denegó Accesibilidad (-25211).", "macOS · Permisos"),
        ("cockpit/pc_act", "macOS denegó la automatización de System Events (-1743).", "macOS · Permisos"),
        ("chrome_devtools/fill", "Element did not become interactive within the configured timeout", "Navegador · Elemento"),
        ("chrome-devtools/click", "Element uid 1_101 not found on page 1", "Navegador · Elemento"),
        ("chrome-devtools/wait_for", "Timed out after waiting 20000ms. Text matching is case-sensitive", "Navegador · Elemento"),
        ("playwright/browser_navigate", "Could not connect to chrome", "Navegador · Conexión"),
        ("github/push_files", "403 Resource not accessible by personal access token", "GitHub · Permisos"),
        ("cockpit/cockpit_execute", "Op #0 is null (4/4 items in `ops` were null — host CLI tool serializer likely dropped nested objects).", "Code Mode · Payload"),
        ("", "Model is not supported when using Codex with a ChatGPT account.", "Codex · Modelo"),
        ("chrome-devtools/click", "connection reset", "Red / Conexión"),
    ] {
        entry.tool = (!tool.is_empty()).then(|| tool.to_owned());
        entry.message = message.into();
        assert_eq!(humanize_entry(&entry).tag, tag, "{message}");
    }
}

#[test]
fn computer_use_refresh_is_scoped_and_actual_failures_remain_visible() {
    let mut entry = sample_entry();
    entry.category = Category::Agent;
    entry.tool = Some("cua_repl/js".into());
    entry.message = "The user changed '/Applications/Example.app'. Re-query the latest state with `get_app_state` before sending more actions.".into();
    assert_eq!(reclassify(&entry), None);
    assert_eq!(classify("other", "js", &entry.message), Some(Category::Agent));
    assert_eq!(classify("cua_repl", "js", "The user changed settings"), Some(Category::Agent));

    for (message, tag) in [
        ("js execution timed out; kernel reset, rerun your request", "Computer Use · Sesión"),
        ("Computer Use server error -10005: Error Domain=com.apple.ScreenCaptureKit.SCStreamErrorDomain Code=-3811", "Computer Use · Captura"),
        ("tool call failed for `cua_repl/js`: input_required did not complete within 10 MRTR rounds", "Computer Use · Interacción"),
        ("cua.computer.launch_app is not a function", "Computer Use · API"),
        ("Computer Use server error -10005: App quit", "Computer Use · Proceso"),
        ("Computer Use server error -10005: Error Domain=NSCocoaErrorDomain Code=256", "Herramienta"),
        ("connection reset", "Red / Conexión"),
        ("HTTP 403 Forbidden", "403 / Bloqueo"),
    ] {
        entry.message = message.into();
        assert_eq!(reclassify(&entry), Some(Category::Agent));
        assert_eq!(humanize_entry(&entry).tag, tag, "{message}");
    }
}

#[test]
fn computer_use_groups_process_failures_without_losing_the_raw_cause() {
    let mut entry = sample_entry();
    entry.category = Category::Agent;
    entry.tool = Some("cua_repl/js".into());
    entry.message = "Computer Use server error -10005: Error Domain=NSCocoaErrorDomain Code=256 UserInfo={NSURL=file:///Applications/Example.app/, NSUnderlyingError=0x123abc {Error Domain=NSOSStatusErrorDomain Code=-600 \"procNotFound\"}}".into();
    let mut retry = entry.clone();
    retry.message = retry.message.replace("0x123abc", "0x9999");
    let report = format_compact_report(&[entry.clone(), retry.clone()]);
    assert!(report.contains("1 únicos / 2 totales"));
    assert!(report.contains("Computer Use · Proceso"));
    assert!(report.contains("Code=-600"));
    assert!(entry.message.contains("0x123abc"));
    retry.message = retry.message.replace("Example.app", "Other.app");
    assert!(!format_compact_report(&[entry, retry]).contains("x2 ·"));
}

#[test]
fn entry_roundtrips_as_one_json_line() {
    let entry = sample_entry();
    let line = serde_json::to_string(&entry).unwrap();
    assert!(!line.contains('\n'));
    assert_eq!(serde_json::from_str::<Entry>(&line).unwrap(), entry);
}

#[test]
fn deletes_one_legacy_entry_without_erasing_others() {
    let file = std::env::temp_dir().join(format!(
        "cockpit-diagnostics-{}.jsonl",
        orchestrator_core::AgentId::new()
    ));
    let selected = sample_entry();
    let legacy = Entry { category: Category::Agent, ..selected.clone() };
    let other = Entry { timestamp: "2026-11-18T10:00:00".into(), ..selected.clone() };
    save_entries(&file, &[legacy, other.clone()]).unwrap();
    delete_from(&file, &selected).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(serde_json::from_str::<Entry>(text.trim()).unwrap(), other);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn humanizes_and_compacts_duplicate_html_errors() {
    let mut e1 = sample_entry();
    e1.category = Category::Agent;
    e1.tool = None;
    e1.message =
        "unexpected status 403 Forbidden: <!DOCTYPE html><html><body>Cloudflare block</body></html>".into();
    e1.raw_tail = vec![
        e1.message.clone(),
        "retry 1/5".into(),
        "retry 1/5".into(),
        "retry 2/5".into(),
    ];
    let summary = humanize_entry(&e1);
    assert_eq!(summary.tag, "403 / Bloqueo");
    assert!(summary.title.contains("403"));

    let report = format_compact_report(&[e1.clone(), e1]);
    assert!(report.contains("1 únicos / 2 totales"));
    assert!(report.contains("x2 ·"));
    assert!(report.contains("[HTML omitido]"));
    assert!(!report.contains("<body>"));
}

#[test]
fn redact_secrets_masks_keys_jwts_bearer_and_dsn_passwords() {
    let raw = "err Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.abc.def key=sk-ant-1234567890abcdef1234 dsn=postgres://admin:supersecret99@db.local:5432/app api_key=mysecretvalue123";
    let clean = redact_secrets(raw);
    assert!(!clean.contains("supersecret99"), "dsn password leaked: {clean}");
    assert!(!clean.contains("1234567890abcdef1234"), "sk-ant leaked: {clean}");
    assert!(!clean.contains("mysecretvalue123"), "api_key leaked: {clean}");
    assert!(!clean.contains("OiJIUzI1NiIsInR5cCI6IkpXVCJ9"), "jwt leaked: {clean}");
    assert!(clean.contains("[REDACTED]"));
    assert!(clean.contains("db.local:5432/app"));

    // Linear-time guard: 60 KB input must finish in milliseconds (previously O(N^2) allocated ~1.8 GB).
    let mut big = "lorem ipsum dolor sit amet ".repeat(2200);
    big.push_str("api_key=mysecretvalue123");
    let t0 = std::time::Instant::now();
    let big_clean = redact_secrets(&big);
    assert!(t0.elapsed() < std::time::Duration::from_millis(250), "elapsed={:?}", t0.elapsed());
    assert!(!big_clean.contains("mysecretvalue123"));
    assert!(big_clean.contains("api_key=[REDACTED]"));
}

#[test]
fn classifies_antigravity_ai_credits_balance_too_low_as_credits() {
    assert_eq!(
        classify_failure("Your AI credits balance is too low to continue."),
        FailureKind::Credits
    );
}

#[test]
fn delegation_snippet_and_summary_surface_trailing_timeout_and_quota() {
    let long_prose = "Revisaré el generador, el plano maestro y las reglas del repositorio. ".repeat(8);
    let timeout_msg = format!(
        "[Subagente: Codex CLI (gpt-6.2-astra) · modo: edición · 155566ms]\n{long_prose}\n[Timeout tras 155s — usa background: true]"
    );
    let snippet = sanitize_error_snippet(&timeout_msg, 220);
    assert!(snippet.contains("[Timeout tras 155s"), "snippet={snippet}");

    let mut e_timeout = sample_entry();
    e_timeout.message = timeout_msg;
    assert_eq!(humanize_entry(&e_timeout).tag, "Delegación · Timeout");

    let quota_msg = format!(
        "[Subagente: Codex CLI (gpt-6.2-astra) · modo: edición · 378583ms]\n{long_prose}\n[Error: You've hit your usage limit. Try again at 6:25 PM.]"
    );
    let q_snip = sanitize_error_snippet(&quota_msg, 220);
    assert!(q_snip.contains("usage limit"), "q_snip={q_snip}");

    let mut e_quota = sample_entry();
    e_quota.message = quota_msg;
    assert_eq!(humanize_entry(&e_quota).tag, "Delegación · Cuota");

    // Long `[Subagente: ... Auto: ...]` headers (>220 chars) must compact the header so `[Timeout tras ...]` stays visible.
    let long_header_timeout = "[Subagente: Codex CLI (gpt-6.2-astra) · Auto: Categoría: 3D/Espacial/CAD · Regla: fallback tras Opus 5.5 (S+ 3D/Blender/Roblox) (Cuenta del motor sin verificar) -> GPT-6.2 Astra (S+ 3D/CAD/math) · Complejo · Máxima capacidad · modo: solo lectura · 120512ms · tok: 0 in / 0 out]\n[Timeout tras 120s — usa background: true (hasta 1200s sin límite RPC de 180s) o divide la subtarea]";
    let lh_snip = sanitize_error_snippet(long_header_timeout, 220);
    assert!(lh_snip.contains("[Subagente: Codex CLI (gpt-6.2-astra)]"), "lh_snip={lh_snip}");
    assert!(lh_snip.contains("[Timeout tras 120s"), "lh_snip={lh_snip}");

    let mut e_sb = sample_entry();
    e_sb.category = Category::Supabase;
    e_sb.tool = Some("supabase_mcp/list_tables".into());
    e_sb.message = "Failed to run sql query: FATAL: 28P01: password authentication failed for user \"supabase_read_only_user\"".into();
    assert_eq!(humanize_entry(&e_sb).tag, "Supabase · DB Auth");
}

#[test]
fn filters_ordinary_roblox_luau_script_errors_but_keeps_bridge_and_play_mode_issues() {
    let luau_member = "sabuiltin_Assistant.rbxm.Assistant.Packages._Index.AssistantUI.AssistantUI.Tools.ExecuteLuauTool:101: sabuiltin_Assistant.rbxm.Assistant.Packages._Index.AssistantUI.AssistantUI.Util.CommandExecution:54: 'Name' is not a valid member";
    let luau_http403 = "sabuiltin_Assistant.rbxm.Assistant.Packages._Index.AssistantUI.AssistantUI.Tools.ExecuteLuauTool:101: CommandExecution:54: HTTP 403 (Forbidden)";
    let script_missing = "sabuiltin_Assistant.rbxm.Assistant.Packages._Index.AssistantUI.AssistantUI.Tools.ReadFileTool:55: Script not found at path: ServerScriptService.InitTerreno_B66_Server";
    assert_eq!(classify("roblox-studio", "execute_luau", luau_member), None);
    assert_eq!(classify("roblox-studio", "execute_luau", luau_http403), None);
    assert_eq!(classify("roblox_studio", "script_read", script_missing), None);

    assert_eq!(
        classify(
            "roblox-studio",
            "execute_luau",
            "Edit datamodel is not available in Play mode"
        ),
        Some(Category::Agent)
    );
    assert_eq!(
        classify(
            "roblox-studio",
            "screen_capture",
            "Missing required argument: capture_id"
        ),
        Some(Category::Agent)
    );
    let disconnected = "The requested `studio_id` is not connected — call `list_roblox_studios`";
    assert_eq!(
        classify("roblox-studio", "get_console_output", disconnected),
        Some(Category::Agent)
    );
    let mut entry = sample_entry();
    entry.category = Category::Agent;
    entry.tool = Some("roblox-studio/get_console_output".into());
    entry.message = disconnected.into();
    assert_eq!(humanize_entry(&entry).tag, "Roblox · Sesión");

    let mut oc_entry = sample_entry();
    oc_entry.category = Category::Agent;
    oc_entry.tool = Some("roblox-studio/open_cloud_invoke".into());
    oc_entry.message =
        "Could not acquire an Open Cloud access token: Scope 'universe:read' has not been granted. Ask the creator to grant the required scope in the Assistant MCP Permissions settings, then retry.".into();
    assert_eq!(humanize_entry(&oc_entry).tag, "Roblox · Open Cloud");

    let codex_ndjson = r#"{"type":"item.completed","item":{"id":"item_13","type":"mcp_tool_call","server":"roblox_studio","tool":"get_roblox_skill","result":"HTTP 403 Forbidden docs"}}"#;
    assert_eq!(classify_failure(codex_ndjson), FailureKind::Other);
    assert_eq!(
        classify_failure("Failed to authenticate: OAuth session expired and could not be refreshed"),
        FailureKind::Access
    );
    let mut edit_dm = sample_entry();
    edit_dm.category = Category::Agent;
    edit_dm.tool = Some("roblox-studio/execute_luau".into());
    edit_dm.message = "Server datamodel is not available in Edit mode".into();
    assert_eq!(humanize_entry(&edit_dm).tag, "Roblox · Edit");

    let mut upload_dir = sample_entry();
    upload_dir.category = Category::Agent;
    upload_dir.tool = Some("roblox-studio/open_cloud_invoke".into());
    upload_dir.message = "C:\\demo\\a.glb is not inside a directory approved for uploads.".into();
    assert_eq!(humanize_entry(&upload_dir).tag, "Roblox · Open Cloud");
}

#[test]
fn filters_ordinary_google_sheets_range_errors_but_keeps_auth_and_quota() {
    let bad_range = "HTTPError: 400: Bad Request Content: {'code': 400, 'message': \"Unable to parse range: 'Marketing Calendar'!A1:R2100\", 'status': 'INVALID_ARGUMENT'} Request URL: https://sheets.googleapis.com/v4/spreadsheets/1A-A";
    assert_eq!(
        classify("codex_apps", "google_drive.search_spreadsheet_rows", bad_range),
        None
    );

    assert_eq!(
        classify(
            "codex_apps",
            "google_drive.search_spreadsheet_rows",
            "HTTPError: 401: Unauthorized - OAuth session expired"
        ),
        Some(Category::Agent)
    );
    assert_eq!(
        classify(
            "codex_apps",
            "google_drive.search_spreadsheet_rows",
            "HTTPError: 429: Too Many Requests - rate limit exceeded"
        ),
        Some(Category::Agent)
    );

    let mut sheets_entry = sample_entry();
    sheets_entry.category = Category::Agent;
    sheets_entry.tool = Some("codex_apps/google_drive.search_spreadsheet_rows".into());
    sheets_entry.message = bad_range.into();
    assert_eq!(reclassify(&sheets_entry), None);
    assert_eq!(humanize_entry(&sheets_entry).tag, "Google Sheets · Rango");
}

#[test]
fn tool_incidents_keep_raw_causes_and_offer_safe_next_actions() {
    let mut d = sample_entry();
    d.tool = Some("cua_repl/js".into());
    d.category = Category::Agent;
    d.message = "Computer Use server error -10005: App quit".into();
    d.arguments = Some(r#"{"code":"await a.pressKey('super+q'); await a.getAXState()"}"#.into());
    assert_eq!(humanize_entry(&d).tag, "Computer Use · Cierre");
    d.arguments = Some(r#"{"code":"await a.getAXState()"}"#.into());
    assert_eq!(humanize_entry(&d).tag, "Computer Use · Proceso");
    d.message = "Computer Use is not allowed to use the app 'com.apple.Terminal' for safety reasons.".into();
    d.category = reclassify(&d).unwrap();
    assert_eq!(d.category, Category::Permission);
    assert_eq!(humanize_entry(&d).tag, "Computer Use · Restricción");
    d.category = Category::Agent;
    d.message = "Caused by: Transport closed".into();
    assert_eq!(humanize_entry(&d).tag, "Computer Use · Conexión");
    assert_eq!(recovery::for_entry(&d), Some(recovery::Recovery::TransportClosed));
    d.category = Category::Permission;
    assert!(recovery::for_entry(&d).is_none());
    d.category = Category::Agent;
    d.message = "Error Domain=com.apple.ScreenCaptureKit.SCStreamErrorDomain Code=-3811".into();
    let report = format_compact_report(&[d.clone(), d.clone()]);
    assert!(report.contains("x2 ·") && report.contains("solo con el árbol") && report.contains("-3811"));
    d.tool = Some("canva/edit-design".into());
    d.message = "MCP error -32602: Invalid discriminator value".into();
    d.arguments = Some(r#"{"operations":[{"type": "set_sheet_range","page_index":2}]}"#.into());
    assert_eq!(humanize_entry(&d).tag, "Canva · Celdas");
    d.arguments = None;
    assert_ne!(humanize_entry(&d).tag, "Canva · Celdas");
}

#[test]
fn windows_native_errors_win_over_network_words_in_api_documentation() {
    let mut d = sample_entry();
    d.category = Category::Agent;
    for (tool, message, tag) in [
        ("github/list_releases", "failed to list releases: GET https://api.github.com/repos/M4QSZ/Agenda-Equipo/releases?page=1&per_page=16: 404 Not Found []", "GitHub · Versiones"),
        ("cua_repl/js", "Computer Use native pipe is unavailable: failed to connect native pipe: El sistema no puede encontrar el archivo especificado. (os error 2)", "Computer Use · Canal nativo"),
        ("cua_repl/js", "windows getApp requires { windowId } from listApps() or listWindows(). ## Computer Use Control native apps and browsers. network connection", "Computer Use · Ventana"),
    ] {
        d.tool = Some(tool.into());
        d.message = message.into();
        assert_eq!(humanize_entry(&d).tag, tag);
        assert_eq!(reclassify(&d), Some(Category::Agent));
    }
    d.tool = Some("other/js".into());
    assert_ne!(humanize_entry(&d).tag, "Computer Use · Ventana");
}

#[test]
fn reported_incidents_keep_their_cause_and_scope() {
    let mut d = sample_entry();
    d.category = Category::Agent;
    for (tool, message, hint) in [
        ("node_repl/js", "Computer Use native pipe is unavailable", "pc_ui_tree"),
        ("cua_repl/js", "axR is not defined ## Computer Use Control native apps network connection", "typeof"),
        ("roblox_studio/list_roblox_skills", "No Roblox Studio instances are connected.", "list_roblox_studios"),
        ("roblox-studio/get_best_practices", "No Roblox Studio instances are connected.", "studio_id"),
        ("github/list_releases", "GET https://api.github.com/repos/M4QSZ/Agenda-Equipo/releases: 404 Not Found", "Agenda-Equipo"),
    ] {
        d.tool = Some(tool.into());
        d.message = message.into();
        assert!(humanize_entry(&d).hint.contains(hint));
        let text = format_compact_report(&[d.clone()]);
        assert!(text.contains(message) && text.contains(hint));
    }
    d.tool = Some("roblox_studio/http_get".into());
    d.message = "HTTP GET request failed with status 404".into();
    d.arguments = Some(r#"{"url":"https://create.roblox.com/docs/production/publishing/data-stores.md"}"#.into());
    assert!(humanize_entry(&d).hint.contains("/docs/cloud-services/data-stores.md"));
    let mut other = d.clone();
    other.arguments = Some(r#"{"url":"https://create.roblox.com/docs/moved.md"}"#.into());
    assert!(format_compact_report(&[d.clone(), other]).contains("llms.txt"));
    d.arguments = Some(r#"{"url":"https://example.org/missing"}"#.into());
    assert_ne!(humanize_entry(&d).tag, "Roblox · Documentación");
}

#[test]
fn connector_failures_keep_evidence_and_offer_scoped_recovery() {
    let mut entry = sample_entry();
    for (tool, message, args, hint) in [
        (
            "canva/edit-design",
            "MCP error -32602: Invalid discriminator value",
            r#"{"operations":[{"type":"set_speaker_notes","notes":"…"#,
            "replace_speaker_notes",
        ),
        (
            "canva/edit_design",
            "page_index is required when applying edit operations.",
            "{}",
            "page_index",
        ),
        (
            "canva/edit-design",
            "MCP error -32602 at operations[0].locator_id",
            "{}",
            "locator_id",
        ),
        (
            "canva/edit-design",
            "MCP error -32602 at operations[1].page_id",
            "{}",
            "page_id",
        ),
        (
            "canva/edit-design",
            "Nothing to do: provide operations",
            "{}",
            "read-design",
        ),
        (
            "canva/move-item-to-folder",
            "Not allowed to access this folder",
            "{}",
            "escritura",
        ),
        (
            "chrome_devtools/take_snapshot",
            "Error: No page selected",
            "{}",
            "list_pages",
        ),
        (
            "chrome-devtools/take_snapshot",
            "The selected page has been closed.",
            "{}",
            "select_page",
        ),
        (
            "chrome_devtools/upload_file",
            "Clicking it did not trigger a file chooser.",
            "{}",
            "uid",
        ),
        (
            "Roblox_Studio/http_get",
            "HTTP GET request failed with status 404",
            r#"{"url":"https://create.roblox.com/docs/parts/assemblies.md"}"#,
            "physics/assemblies.md",
        ),
        (
            "cua_repl/js",
            "js execution timed out; kernel reset, rerun your request",
            "{}",
            "sesión",
        ),
        (
            "cua_repl/js",
            "ScreenCaptureKit.SCStreamErrorDomain Code=-3811",
            "{}",
            "accesibilidad",
        ),
        (
            "cua_repl/js",
            "ScreenCaptureKit.SCStreamErrorDomain Code=-3812",
            "{}",
            "accesibilidad",
        ),
        (
            "cua_repl/js",
            r#"Computer Use server error -10005: keyNotFound("Shift")"#,
            "{}",
            "Shift",
        ),
        (
            "cua_repl/js",
            "Ambiguous app identifier",
            "{}",
            "instancias",
        ),
        (
            "cua_repl/js",
            "timeoutReached",
            "{}",
            "instancias",
        ),
        (
            "cua_repl/js",
            "cannotClickOffscreenElement",
            "{}",
            "accesibilidad",
        ),
        (
            "cua_repl/js",
            "AXError.notImplemented",
            "{}",
            "accesibilidad",
        ),
        (
            "cua_repl/js",
            "Kernel state was reset",
            "{}",
            "sesión",
        ),
        (
            "cua_repl/js",
            "native pipe unavailable",
            "{}",
            "pc_ui_tree",
        ),
    ] {
        entry.tool = Some(tool.to_string());
        entry.arguments = Some(args.to_string());
        entry.message = message.to_string();
        entry.category = reclassify(&entry).unwrap();
        let summary = humanize_entry(&entry);
        assert!(summary.hint.contains(hint), "{message}: {summary:?}");
        let code = recovery::for_entry(&entry).unwrap();
        assert_eq!(code.summary(), summary);
        let report = format_compact_report(std::slice::from_ref(&entry));
        assert!(
            report.contains(message) && report.contains(hint),
            "{report}"
        );
    }
    entry.tool = Some("canva/move-item-to-folder".into());
    entry.message = "Not allowed to access this folder".into();
    entry.category = reclassify(&entry).unwrap();
    assert_eq!(entry.category, Category::Permission);
    assert_eq!(humanize_entry(&entry).tag, "Canva · Permisos");
    entry.message = "Blocked by approval policy".into();
    assert_eq!(humanize_entry(&entry).tag, "Permisos");
    assert!(recovery::for_entry(&entry).is_none());

    // TLS BadRecordMac and MCP AuthRequired classify cleanly.
    assert_eq!(classify_failure("AuthRequired: session missing"), FailureKind::Access);
    let mut tls_entry = sample_entry();
    tls_entry.category = Category::Agent;
    tls_entry.tool = Some("mcp/request".into());
    tls_entry.message = "rustls alert received: BadRecordMac".into();
    assert_eq!(humanize_entry(&tls_entry).tag, "Red / Conexión");
    let mut auth_entry = sample_entry();
    auth_entry.category = Category::Agent;
    auth_entry.tool = Some("mcp/request".into());
    auth_entry.message = "AuthRequired".into();
    assert_eq!(humanize_entry(&auth_entry).tag, "Sesión / Auth");
}

#[test]
fn classifies_and_recovers_opencode_drain_session_browser_and_github_production_bugs() {
    // 1. OpenCode `Failed to drain Session`
    assert_eq!(
        classify_failure("Failed to drain Session"),
        FailureKind::Interrupted
    );
    let mut oc = sample_entry();
    oc.category = Category::Agent;
    oc.engine = "OpenCode".into();
    oc.tool = None;
    oc.message = "Failed to drain Session".into();
    let oc_summary = humanize_entry(&oc);
    assert_eq!(oc_summary.tag, "OpenCode · Sesión");
    assert_eq!(recovery::for_entry(&oc), Some(recovery::Recovery::OpenCodeSession));
    assert!(oc_summary.hint.contains("ID de sesión"));

    // 2. Filesystem path denial must NOT be misclassified as FailureKind::Access (401/Auth)
    assert_eq!(
        classify_failure("Error: Access denied: path \"C:/Users/Miguel/.gemini/scratch/play.png\""),
        FailureKind::Other
    );
    assert_eq!(
        classify_failure("File access denied: C:\\Users\\Miguel\\scratch\\out.json is outside allowed roots."),
        FailureKind::Other
    );

    // 3. Browser & GitHub MCP production incidents recover with targeted hints
    let mut entry = sample_entry();
    entry.category = Category::Agent;
    for (tool, message, expected_tag, expected_recovery, hint_needle) in [
        (
            "chrome-devtools/take_screenshot",
            "Error: Access denied: path \"C:/Users/Miguel/.gemini/scratch/play_00.png\"",
            "Navegador · Rutas",
            recovery::Recovery::BrowserPath,
            "workspace",
        ),
        (
            "playwright/browser_evaluate",
            "File access denied: C:\\Users\\Miguel\\scratch\\ig_posts.json is outside allowed roots.",
            "Navegador · Rutas",
            recovery::Recovery::BrowserPath,
            "filePath/filename",
        ),
        (
            "playwright/browser_navigate",
            "Error: Access to \"file:\" protocol is blocked. Attempted URL: \"file:///C:/index.html\"",
            "Navegador · Protocolo",
            recovery::Recovery::BrowserFileProtocol,
            "http://127.0.0.1",
        ),
        (
            "playwright/browser_resize",
            "async initializeServer: Could not connect to chrome. Make sure chrome is running with remote debugging enabled.",
            "Navegador · Conexión",
            recovery::Recovery::BrowserConnection,
            ":9223",
        ),
        (
            "chrome-devtools/list_pages",
            "Tool \"list_pages\" timed out after 60000ms waiting for the browser connection to be established.",
            "Navegador · Conexión",
            recovery::Recovery::BrowserConnection,
            "Chrome Trabajo",
        ),
        (
            "chrome_devtools/click",
            "Error: Element with uid 2_41 no longer exists on the page.",
            "Navegador · Elemento",
            recovery::Recovery::BrowserElement,
            "take_snapshot",
        ),
        (
            "chrome-devtools/click",
            "Error: Failed to interact with the element with uid 6_7. The element did not become interactive within the configured timeout.",
            "Navegador · Elemento",
            recovery::Recovery::BrowserElement,
            "take_snapshot",
        ),
        (
            "chrome_devtools/new_page",
            "Error: net::ERR_CONNECTION_REFUSED at http://127.0.0.1:4350/",
            "Navegador · Servidor local",
            recovery::Recovery::BrowserServerDown,
            "127.0.0.1",
        ),
        (
            "playwright/browser_take_screenshot",
            "TimeoutError: Timeout 5000ms exceeded. - taking page screenshot - waiting for fonts to load...",
            "Navegador · Captura",
            recovery::Recovery::BrowserScreenshotTimeout,
            "fuentes",
        ),
        (
            "github/create_repository",
            "failed to create repository: POST https://api.github.com/user/repos: 403 Resource not accessible by personal access token []",
            "GitHub · Permisos",
            recovery::Recovery::GitHubTokenScope,
            "gh",
        ),
        (
            "github/list_commits",
            "failed to list commits: main: GET https://api.github.com/repos/M4QSZ/Pagina-Jose-Quevedo/commits?sha=main: 404 Not Found []",
            "GitHub · Repositorio",
            recovery::Recovery::GitHubNotFound,
            "rama",
        ),
    ] {
        entry.tool = Some(tool.into());
        entry.message = message.into();
        let summary = humanize_entry(&entry);
        assert_eq!(summary.tag, expected_tag, "{message}");
        assert!(summary.hint.contains(hint_needle), "{message}: {:?}", summary.hint);
        assert_eq!(recovery::for_entry(&entry), Some(expected_recovery), "{message}");
    }
}

#[test]
fn codex_workspace_routing_and_gateway_errors_humanize_as_network() {
    for msg in [
        "workspace routing discovery failed",
        "stream disconnected before completion",
        "Eligibility check failed: Post \"https://daily-cloudcode-pa.googleapis.com/v1internal:loadCodeAssist\": Bad Gateway",
    ] {
        let mut entry = sample_entry();
        entry.category = Category::Agent;
        entry.tool = None;
        entry.message = msg.into();
        let summary = humanize_entry(&entry);
        assert_eq!(summary.tag, "Red / Conexión", "{msg}");
    }
}

#[test]
fn codemode_recursion_and_windows_missing_window_recover_and_classify_cleanly() {
    let mut rec = sample_entry();
    rec.category = Category::Agent;
    rec.tool = Some("cockpit/cockpit_execute".into());
    rec.message =
        "Recursion blocked: nested `cockpit_execute` is forbidden inside `cockpit_execute` (op #0)."
            .into();
    assert_eq!(reclassify(&rec), Some(Category::Agent));
    assert_eq!(recovery::for_entry(&rec), Some(recovery::Recovery::CodeModeRecursion));
    let rec_summary = humanize_entry(&rec);
    assert_eq!(rec_summary.tag, "Code Mode · Recursión");
    assert!(rec_summary.hint.contains("cockpit_app_status"));
    assert!(format_compact_report(&[rec]).contains("cockpit_app_status"));

    let mut win_miss = sample_entry();
    win_miss.category = Category::Agent;
    win_miss.tool = Some("cockpit/cockpit_execute".into());
    win_miss.message = "idx\tid\ttool\tstatus\tchars\tpreview\n0\t-\tpc_ui_tree\terr\t270\tNo matching visible window for 'Cockpit Demo'. Open windows: [Herramienta Recortes]".into();
    assert_eq!(reclassify(&win_miss), None);
    assert_eq!(recovery::for_entry(&win_miss), Some(recovery::Recovery::DesktopWindow));
    assert_eq!(humanize_entry(&win_miss).tag, "Escritorio · Ventana");

    // Action failures (`pc_act`) and real UIA/COM/permission failures remain visible.
    assert_eq!(
        classify(
            "cockpit",
            "pc_act",
            "No matching visible window for 'Cockpit Demo'."
        ),
        Some(Category::Agent)
    );
    assert_eq!(
        classify(
            "cockpit",
            "pc_ui_tree",
            "No se pudo crear IUIAutomation COM: E_FAIL"
        ),
        Some(Category::Agent)
    );

    // Inverted/out-of-range fs_read_range bounds are caller argument typos, not Cockpit bugs.
    let mut bad_range = sample_entry();
    bad_range.category = Category::Agent;
    bad_range.tool = Some("cockpit/cockpit_execute".into());
    bad_range.message = "# fs_read_range (err · 29c) end_line 125 < start_line 700".into();
    assert_eq!(reclassify(&bad_range), None);
    assert_eq!(
        classify(
            "cockpit",
            "fs_read_range",
            "start_line 999 > total lines 120"
        ),
        None
    );
}
