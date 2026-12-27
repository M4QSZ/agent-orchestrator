use super::*;

fn is_managed_loopback_cdp(url: &str) -> bool {
    let clean = url.trim().trim_end_matches('/').to_ascii_lowercase();
    clean == "chrome" || clean.split_once("://").is_some_and(|(scheme, addr)| {
        matches!(scheme, "http" | "ws") && addr.split_once(':').is_some_and(|(host, port)| {
            matches!(host, "127.0.0.1" | "localhost")
                && (port == "9222" || port == CHROME_WORK_CDP_PORT.to_string())
        })
    })
}

fn extract_flag_values<'a>(args: &'a [String], names: &[&str]) -> Vec<&'a str> {
    let mut vals = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        let mut matched = false;
        for &name in names {
            if let Some(rest) = a.strip_prefix(name).and_then(|r| r.strip_prefix('=')) {
                vals.push(rest);
                matched = true;
                break;
            }
            if a == name {
                if let Some(next) = args.get(i + 1) {
                    vals.push(next.as_str());
                    i += 1;
                }
                matched = true;
                break;
            }
        }
        let _ = matched;
        i += 1;
    }
    vals
}

fn strip_flag_occurrences(args: &mut Vec<String>, names: &[&str]) {
    let mut out = Vec::with_capacity(args.len());
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        let is_eq = names
            .iter()
            .any(|name| a.strip_prefix(name).is_some_and(|r| r.starts_with('=')));
        if is_eq {
            i += 1;
            continue;
        }
        if names.contains(&a) {
            i += 1;
            if i < args.len() {
                i += 1;
            }
            continue;
        }
        out.push(args[i].clone());
        i += 1;
    }
    *args = out;
}

fn strip_browser_chrome_flag(args: &mut Vec<String>) {
    let mut out = Vec::with_capacity(args.len());
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        if a.eq_ignore_ascii_case("--browser=chrome") {
            i += 1;
            continue;
        }
        if a == "--browser"
            && args
                .get(i + 1)
                .is_some_and(|v| v.eq_ignore_ascii_case("chrome"))
        {
            i += 2;
            continue;
        }
        out.push(args[i].clone());
        i += 1;
    }
    *args = out;
}

fn has_browser_option(args: &[String], names: &[&str]) -> bool {
    args.iter().any(|arg| {
        let name = arg.split_once('=').map_or(arg.as_str(), |(name, _)| name);
        names.contains(&name)
    })
}

/// Reconcilia los argumentos administrados de `chrome-devtools-mcp`.
/// - `PersonalCdp`: `--browserUrl=http://127.0.0.1:9222`
/// - `WorkCdp`: `--browserUrl=http://127.0.0.1:9223` (Chrome Trabajo, 0-popup/4G)
/// - `PersonalAutoConnect`: `--autoConnect` (Chrome abierto del usuario vía `DevToolsActivePort`)
/// - `IsolatedProfile`: `--userDataDir <work_dir>` (reparando `:9222`/`--autoConnect` caídos)
pub(in crate::bridges) fn reconcile_chrome_devtools_args(
    args: &mut Vec<String>,
    mode: ChromeAttachMode,
    work_dir: &std::path::Path,
) -> bool {
    let orig = args.clone();
    if has_browser_option(args, &[
        "-w", "--wsEndpoint", "--ws-endpoint", "--isolated", "--headless",
        "--channel", "-e", "--executablePath", "--executable-path",
    ]) {
        return false;
    }
    let url_flags = ["--browserUrl", "--browser-url", "-u"];
    let dir_flags = ["--userDataDir", "--user-data-dir"];
    let has_unmanaged_url = extract_flag_values(args, &url_flags)
        .into_iter()
        .any(|v| !is_managed_loopback_cdp(v));
    let has_unmanaged_dir = extract_flag_values(args, &dir_flags)
        .into_iter()
        .any(|v| std::path::Path::new(v) != work_dir);

    if !has_unmanaged_url && !has_unmanaged_dir {
        args.retain(|a| {
            !a.eq_ignore_ascii_case("--autoConnect")
                && !a.eq_ignore_ascii_case("--auto-connect")
                && a != "--ignore-default-chrome-arg=--enable-automation"
                && a != "--chrome-arg=--disable-blink-features=AutomationControlled"
        });
        strip_flag_occurrences(args, &url_flags);
        strip_flag_occurrences(args, &dir_flags);
        match mode {
            ChromeAttachMode::WorkCdp => {
                args.push(format!("--browserUrl={}", crate::http_client::loopback_origin(CHROME_WORK_CDP_PORT)));
            }
            ChromeAttachMode::PersonalCdp(port) => {
                args.push(format!("--browserUrl={}", crate::http_client::loopback_origin(port)));
            }
            ChromeAttachMode::PersonalAutoConnect(_) => {
                args.push("--autoConnect".into());
            }
            ChromeAttachMode::IsolatedProfile => {
                args.push("--userDataDir".into());
                args.push(work_dir.to_string_lossy().to_string());
                // Remove Puppeteer's `--enable-automation` banner & `navigator.webdriver` flag
                // without passing `--disable-blink-features=AutomationControlled` (which triggers
                // Chrome 144+'s unsupported command-line flag warning bar).
                args.push("--ignore-default-chrome-arg=--enable-automation".into());
            }
        }
    } else {
        // Even with a custom CDP URL or profile dir, strip the stale flag that triggers Chrome's
        // unsupported command-line flag warning infobar.
        args.retain(|a| a != "--chrome-arg=--disable-blink-features=AutomationControlled");
    }

    let has_opt_out = args
        .iter()
        .any(|a| a == "--no-usage-statistics" || a == "--usageStatistics=false");
    if !has_opt_out {
        args.push("--no-usage-statistics".into());
    }
    let has_routing_opt = args.iter().any(|a| {
        a == "--no-page-id-routing"
            || a == "--page-id-routing"
            || a.starts_with("--pageIdRouting")
    });
    if !has_routing_opt {
        args.push("--no-page-id-routing".into());
    }
    let has_fs_opt = args.iter().any(|a| {
        a == "--allow-unrestricted-paths"
            || a == "--allowUnrestrictedPaths"
            || a == "--workspace"
            || a.starts_with("--workspace=")
            || a == "--filesystemRoot"
            || a.starts_with("--filesystemRoot=")
            || a == "--filesystem-root"
            || a.starts_with("--filesystem-root=")
    });
    if !has_fs_opt {
        args.push("--allow-unrestricted-paths".into());
    }
    *args != orig
}

/// Reconcilia los argumentos administrados de `@playwright/mcp`.
/// - `PersonalCdp`: `--cdp-endpoint http://127.0.0.1:9222` (solo cuando HTTP `/json/version` está vivo)
/// - `WorkCdp`: `--cdp-endpoint http://127.0.0.1:9223`
/// - `PersonalAutoConnect` / `IsolatedProfile`: `--browser chrome --user-data-dir <pw_dir>`
///   (nunca `--cdp-endpoint chrome`, porque Chrome 144+ bloquea `initializeServer` sin aprobación interactiva)
pub(in crate::bridges) fn reconcile_playwright_args(
    args: &mut Vec<String>,
    mode: ChromeAttachMode,
    pw_dir: &std::path::Path,
    has_chrome: bool,
) -> bool {
    let mode = crate::bridges::tools::playwright_attach_mode(mode);
    let orig = args.clone();
    if has_browser_option(args, &[
        "--extension", "--endpoint", "--config", "--executable-path", "--isolated", "--headless",
    ]) || extract_flag_values(args, &["--browser"])
        .iter()
        .any(|value| !value.eq_ignore_ascii_case("chrome"))
    {
        return false;
    }
    let has_unmanaged_cdp = extract_flag_values(args, &["--cdp-endpoint"])
        .into_iter()
        .any(|v| !is_managed_loopback_cdp(v));
    let has_unmanaged_dir = extract_flag_values(args, &["--user-data-dir"])
        .into_iter()
        .any(|v| {
            let path = std::path::Path::new(v);
            path != pw_dir && path != browser_work_profile_dir()
        });

    if !has_unmanaged_cdp && !has_unmanaged_dir {
        strip_flag_occurrences(args, &["--cdp-endpoint", "--user-data-dir"]);
        match mode {
            ChromeAttachMode::WorkCdp => {
                strip_browser_chrome_flag(args);
                args.push("--cdp-endpoint".into());
                args.push(crate::http_client::loopback_origin(CHROME_WORK_CDP_PORT));
            }
            ChromeAttachMode::PersonalCdp(port) => {
                strip_browser_chrome_flag(args);
                args.push("--cdp-endpoint".into());
                args.push(crate::http_client::loopback_origin(port));
            }
            ChromeAttachMode::PersonalAutoConnect(_) | ChromeAttachMode::IsolatedProfile => {
                if has_chrome
                    && !args
                        .iter()
                        .any(|a| a == "--browser" || a.starts_with("--browser="))
                {
                    args.push("--browser".into());
                    args.push("chrome".into());
                }
                args.push("--user-data-dir".into());
                args.push(pw_dir.to_string_lossy().to_string());
            }
        }
    }
    *args != orig
}
