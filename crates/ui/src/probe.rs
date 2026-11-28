//! Sonda CLI sin interfaz gráfica (`--probe-turn` y `--probe-coordinator`) para probar
//! rápidamente motores de IA y consumo de tokens desde consola en Windows, macOS y Linux.

use orchestrator_runtime::OrchestratorRuntime;

/// Ejecuta un turno único contra el motor indicado en `args` y devuelve código de salida `0`/`1`/`2`.
pub(crate) fn run_probe_turn(args: &[String], coordinator: bool) -> i32 {
    let engine_raw = args.first().map(|s| s.as_str()).unwrap_or("opencode");
    let model = args
        .get(1)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "auto")
        .map(str::to_string);
    let prompt = if args.len() > 2 {
        args[2..].join(" ")
    } else {
        "hi".to_string()
    };

    let kind = match engine_raw.to_ascii_lowercase().as_str() {
        "claude" | "claude-code" => orchestrator_core::AgentKind::ClaudeCode,
        "codex" => orchestrator_core::AgentKind::CodexCli,
        "antigravity" | "agy" | "gemini" => orchestrator_core::AgentKind::Antigravity,
        "opencode" => orchestrator_core::AgentKind::OpenCode,
        other => {
            eprintln!("Unknown engine `{other}`");
            return 2;
        }
    };

    let rt = match OrchestratorRuntime::start() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Runtime start error: {e}");
            return 1;
        }
    };
    let handle = rt.handle();
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let mut spec = orchestrator_core::AgentLaunchSpec::new(kind, prompt, cwd);
    spec.model = model;
    spec.permission_profile = if coordinator {
        spec.env.push(("COCKPIT_COORDINATOR".into(), "1".into()));
        spec.env
            .push(("COCKPIT_THREAD_ID".into(), spec.id.to_string()));
        orchestrator_core::PermissionProfile::SafeReadOnly
    } else {
        orchestrator_core::PermissionProfile::AcceptEdits
    };
    let agent_id = spec.id;
    handle.launch_agent(spec);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut text = String::new();
    let mut err: Option<String> = None;
    let mut session_id: Option<String> = None;
    let mut exit_code: Option<i32> = None;
    let mut in_tok = 0u64;
    let mut out_tok = 0u64;
    let mut ansi = orchestrator_core::AnsiParser::new();
    let mut raw_tail: Vec<String> = Vec::new();

    while std::time::Instant::now() < deadline {
        match handle
            .event_rx
            .recv_timeout(std::time::Duration::from_millis(250))
        {
            Ok(orchestrator_core::RuntimeEvent::Agent(ev)) => match ev {
                orchestrator_core::AgentEvent::SessionInitialized {
                    agent_id: id,
                    session_id: sid,
                    ..
                } if id == agent_id => {
                    session_id = Some(sid);
                }
                orchestrator_core::AgentEvent::MarkdownDelta {
                    agent_id: id,
                    markdown,
                    ..
                } if id == agent_id => {
                    text.push_str(&markdown);
                }
                orchestrator_core::AgentEvent::AnsiOutput {
                    agent_id: id,
                    raw_ansi,
                    ..
                } if id == agent_id => {
                    let clean: String = ansi
                        .parse_chunk(&raw_ansi)
                        .into_iter()
                        .map(|s| s.text)
                        .collect();
                    let t = clean.trim().to_string();
                    if !t.is_empty() {
                        raw_tail.push(t);
                        if raw_tail.len() > 8 {
                            raw_tail.remove(0);
                        }
                    }
                }
                orchestrator_core::AgentEvent::Usage {
                    agent_id: id,
                    input_tokens,
                    output_tokens,
                    ..
                } if id == agent_id => {
                    in_tok += input_tokens;
                    out_tok += output_tokens;
                }
                orchestrator_core::AgentEvent::Error {
                    agent_id: id,
                    message,
                    ..
                } if id == agent_id => {
                    let break_early = message.contains("Free usage limit reached")
                        || message.contains("AI_RetryError");
                    err = Some(message);
                    if break_early {
                        break;
                    }
                }
                orchestrator_core::AgentEvent::Completed {
                    agent_id: id,
                    exit_code: code,
                    ..
                } if id == agent_id => {
                    exit_code = code;
                    break;
                }
                _ => {}
            },
            Ok(_) => {}
            Err(flume::RecvTimeoutError::Timeout) => {}
            Err(flume::RecvTimeoutError::Disconnected) => break,
        }
    }

    println!("ENGINE={}", kind.display_name());
    if let Some(sid) = session_id {
        println!("SESSION={sid}");
    }
    println!("EXIT={:?}", exit_code);
    println!("TOKENS=in:{in_tok} out:{out_tok}");
    if let Some(e) = &err {
        println!("ERROR={e}");
    }
    println!("TEXT={}", text.trim());
    if (text.trim().is_empty() || err.is_some()) && !raw_tail.is_empty() {
        println!("RAW_TAIL={}", raw_tail.join(" | "));
    }
    if err.is_some() || text.trim().is_empty() {
        1
    } else {
        0
    }
}
