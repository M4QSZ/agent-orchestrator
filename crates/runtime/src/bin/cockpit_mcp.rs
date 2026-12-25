//! Binario headless ligero `cockpit-mcp` (sin GPUI, `wry` ni `tiny-skia`).
//!
//! Atiende el servidor MCP stdio/HTTP, el wrapper `--exec-hidden` (con compuerta
//! zero-spawn `COCKPIT_MCP_GATE`), hooks de Claude y utilidades CLI con una fracción
//! de la RAM y tiempo de arranque del monolito GUI (`Cockpit.exe`).
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 2 && args[1] == "--supports-cli-shims" {
        std::process::exit(0);
    }
    if let Some(tool) = args
        .first()
        .and_then(|arg0| std::path::Path::new(arg0).file_stem())
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|stem| {
            orchestrator_runtime::cli_filter::SHIMMED_CLI_TOOLS.contains(&stem.as_str())
        })
    {
        let mut forward = Vec::with_capacity(args.len());
        forward.push(tool);
        forward.extend(args.iter().skip(1).cloned());
        std::process::exit(orchestrator_runtime::cli_filter::run_cli_filter_exec(
            &forward,
        ));
    }
    if matches!(
        args.get(1).map(String::as_str),
        Some("--mcp-auth-check" | "--mcp-login")
    ) {
        if args.len() != 3 {
            eprintln!("Usage: {} {} <catalog-id>", args[0], args[1]);
            std::process::exit(2);
        }
        match orchestrator_runtime::bridges::cli_bridge_auth(&args[2], args[1] == "--mcp-login") {
            Ok(message) => println!("{message}"),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.len() == 2 && args[1] == "--gws-mcp" {
        orchestrator_runtime::gws_mcp::run();
        return;
    }
    if args.len() == 2 && args[1] == "--mcp-guard" {
        std::process::exit(orchestrator_runtime::diagnostics::run_mcp_guard());
    }
    if let Some(pos) = args.iter().position(|a| a == "--exec-hidden") {
        std::process::exit(orchestrator_runtime::bridges::run_exec_hidden(
            &args[pos + 1..],
        ));
    }
    if let Some(pos) = args.iter().position(|a| a == "--apply-update") {
        std::process::exit(orchestrator_runtime::updater::run_self_update_cli(
            &args[pos + 1..],
        ));
    }
    if let Some(pos) = args.iter().position(|a| a == "--apply-release-update") {
        std::process::exit(
            orchestrator_runtime::updater::run_apply_release_update_cli(&args[pos + 1..]),
        );
    }
    if args.len() == 2 && args[1] == "--check-update" {
        match orchestrator_runtime::updater::check_github_release() {
            Ok(info) => {
                println!(
                    "OK current=v{} latest=v{} update_available={} asset={}",
                    info.current_version,
                    info.latest_version,
                    info.update_available,
                    info.install_asset_name.as_deref().unwrap_or("none"),
                );
                return;
            }
            Err(err) => {
                eprintln!("ERR {err}");
                std::process::exit(1);
            }
        }
    }
    if args.iter().any(|a| a == "--open-lan-firewall") {
        std::process::exit(orchestrator_runtime::remote_server::run_open_lan_firewall_cli());
    }
    if args.iter().any(|a| a == "--mcp-bridge") {
        let allow_pc = args.iter().any(|a| a == "--pc-control");
        orchestrator_runtime::mcp_server::run_stdio(allow_pc);
        std::process::exit(0);
    }
    if let Some(pos) = args.iter().position(|a| a == "--mcp-http") {
        let port = args
            .get(pos + 1)
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(orchestrator_runtime::mcp_server::DEFAULT_HTTP_PORT);
        let allow_pc = args.iter().any(|a| a == "--pc-control");
        if let Err(e) =
            orchestrator_runtime::mcp_server::run_streamable_http_blocking(port, allow_pc)
        {
            eprintln!("{e}");
            std::process::exit(1);
        }
        std::process::exit(0);
    }
    if args.iter().any(|a| a == "--claude-hook") {
        std::process::exit(orchestrator_runtime::cli_filter::run_claude_pre_tool_hook());
    }
    if let Some(pos) = args.iter().position(|a| a == "--filter-exec") {
        std::process::exit(orchestrator_runtime::cli_filter::run_cli_filter_exec(
            &args[pos + 1..],
        ));
    }

    eprintln!(
        "cockpit-mcp (headless): expected --mcp-bridge, --exec-hidden, --mcp-http, --claude-hook, --filter-exec, --gws-mcp, or --mcp-guard"
    );
    std::process::exit(2);
}
