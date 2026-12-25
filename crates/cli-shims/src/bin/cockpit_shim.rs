//! Ultra-lightweight console-subsystem (`CUI`) CLI output filter shim (`cockpit-shim`, ~300 KB).
//!
//! Uses Windows console subsystem so PowerShell 5.1, `cmd.exe`, and Git Bash wait synchronously,
//! capture `stdout`/`stderr`, and receive exact `$LASTEXITCODE` without flashing extra consoles.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 2 && args[1] == "--supports-cli-shims" {
        std::process::exit(0);
    }
    if let Some(tool) = args
        .first()
        .and_then(|a| std::path::Path::new(a).file_stem())
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|stem| cockpit_cli_shims::filter::SHIMMED_CLI_TOOLS.contains(&stem.as_str()))
    {
        let mut forward = Vec::with_capacity(args.len());
        forward.push(tool);
        forward.extend(args.iter().skip(1).cloned());
        std::process::exit(cockpit_cli_shims::filter::run_cli_filter_exec(&forward));
    }
    if let Some(pos) = args.iter().position(|a| a == "--filter-exec") {
        std::process::exit(cockpit_cli_shims::filter::run_cli_filter_exec(&args[pos + 1..]));
    }
    eprintln!("cockpit-shim: expected a shimmed CLI name or --filter-exec <program> [args...]");
    std::process::exit(2);
}
