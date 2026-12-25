//! Ultra-lightweight GUI-subsystem hidden launcher + zero-spawn `COCKPIT_MCP_GATE` wrapper
//! (`cockpit-exec`, ~400 KB, ~1.8 MB WS instead of 11–13 MB WS per `cockpit-mcp` wrapper).
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--exec-hidden") {
        std::process::exit(cockpit_cli_shims::exec_hidden::run_exec_hidden(&args[pos + 1..]));
    }
    if args.len() > 1 {
        std::process::exit(cockpit_cli_shims::exec_hidden::run_exec_hidden(&args[1..]));
    }
    std::process::exit(2);
}
