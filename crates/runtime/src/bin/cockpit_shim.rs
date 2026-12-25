//! Binario console-subsystem (`CUI`) dedicado a shims CLI (`git`, `cargo`, `npm`, etc.).
//!
//! Usa el subsistema de consola por defecto (`IMAGE_SUBSYSTEM_WINDOWS_CUI`) en Windows para que
//! PowerShell 5.1, `cmd.exe` y Git Bash esperen sincrónicamente, capturen `stdout`/`stderr`
//! y reciban `$LASTEXITCODE` exacto. Nunca abre ventanas extra al correr dentro de shells ocultas
//! o ConPTY de los agentes.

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
    if let Some(pos) = args.iter().position(|a| a == "--filter-exec") {
        std::process::exit(orchestrator_runtime::cli_filter::run_cli_filter_exec(
            &args[pos + 1..],
        ));
    }
    eprintln!("cockpit-shim: expected a shimmed CLI name or --filter-exec <program> [args...]");
    std::process::exit(2);
}
