//! Execution backend for browser & tab voice reflexes: CDP (`:9222`/`:9223`) first,
//! then OS URL launch, then explicit browser-window focus + hotkey.

use crate::cdp_browser::list_cdp_pages;
use crate::pc_control;

use crate::live_voice::cdp_probe::{any_cdp_port_listening, cdp_port_is_listening};

use super::browser::{BrowserTabAction, encode_url_query, search_url};
use super::fold_latin_diacritics;

fn primary_mod() -> &'static str {
    if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }
}

/// Focuses any open browser window (Chrome, Edge, Firefox, Brave, Opera, Vivaldi, Arc, Safari).
pub(super) fn focus_any_browser_window() -> bool {
    let wins = pc_control::list_windows();
    let browsers = [
        "chrome", "edge", "firefox", "brave", "opera", "vivaldi", "arc", "safari", "chromium",
    ];
    for w in &wins {
        if w.minimized {
            continue;
        }
        let low = w.title.to_ascii_lowercase();
        if browsers.iter().any(|b| low.contains(b)) {
            if pc_control::focus_window(&w.title).is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(35));
                return true;
            }
        }
    }
    false
}

fn cdp_open_new_tab(url: &str) -> Option<u16> {
    let agent = crate::http_client::shared_loopback_fast_agent();
    let encoded = encode_url_query(url);
    for port in [9222u16, crate::bridges::CHROME_WORK_CDP_PORT] {
        if !cdp_port_is_listening(port) {
            continue;
        }
        let base = crate::http_client::loopback_origin(port);
        let endpoint = if url.is_empty() {
            format!("{base}/json/new")
        } else {
            format!("{base}/json/new?{encoded}")
        };
        match agent.put(&endpoint).call() {
            Ok(_) => return Some(port),
            Err(ureq::Error::Status(405, _)) => {
                if agent.get(&endpoint).call().is_ok() {
                    return Some(port);
                }
            }
            Err(_) => {}
        }
    }
    None
}

fn cdp_activate_page(port: u16, id: &str) -> bool {
    let agent = crate::http_client::shared_loopback_fast_agent();
    let endpoint = format!("{}/json/activate/{id}", crate::http_client::loopback_origin(port));
    agent.get(&endpoint).call().is_ok()
}

fn cdp_close_page(port: u16, id: &str) -> bool {
    let agent = crate::http_client::shared_loopback_fast_agent();
    let endpoint = format!("{}/json/close/{id}", crate::http_client::loopback_origin(port));
    agent.get(&endpoint).call().is_ok()
}

/// Executes a [`BrowserTabAction`] using CDP first (`:9222`/`:9223`), then direct OS URL launch,
/// then explicit browser-window focus + hotkey.
pub(super) fn execute_browser_tab(action: &BrowserTabAction) -> Result<String, String> {
    let m = primary_mod();
    match action {
        BrowserTabAction::New => {
            let _ = crate::pc_overlay::begin_pc_action("Nueva pestaña");
            if let Some(port) = cdp_open_new_tab("https://www.google.com") {
                let _ = focus_any_browser_window();
                return Ok(format!("Opened new tab via CDP (:{port})."));
            }
            if focus_any_browser_window() {
                pc_control::keyboard_action(None, Some(&format!("{m}+t")))?;
                return Ok("Opened new browser tab.".into());
            }
            pc_control::launch_app("https://www.google.com")?;
            Ok("Opened browser with new tab.".into())
        }
        BrowserTabAction::OpenUrl { url } => {
            let _ = crate::pc_overlay::begin_pc_action(&format!("Abriendo {url}"));
            if let Some(port) = cdp_open_new_tab(url) {
                let _ = focus_any_browser_window();
                return Ok(format!("Opened `{url}` in tab (CDP :{port})."));
            }
            pc_control::launch_app(url)?;
            Ok(format!("Opened `{url}`."))
        }
        BrowserTabAction::Search { engine, query } => {
            let url = search_url(*engine, query);
            let label = format!("Buscando: {}", query.chars().take(36).collect::<String>());
            let _ = crate::pc_overlay::begin_pc_action(&label);
            if let Some(port) = cdp_open_new_tab(&url) {
                let _ = focus_any_browser_window();
                return Ok(format!("Searched `{query}` (CDP :{port})."));
            }
            pc_control::launch_app(&url)?;
            Ok(format!("Searched `{query}` in browser."))
        }
        BrowserTabAction::Close => {
            let _ = crate::pc_overlay::begin_pc_action("Cerrando pestaña");
            if focus_any_browser_window() {
                pc_control::keyboard_action(None, Some(&format!("{m}+w")))?;
                return Ok("Closed browser tab.".into());
            }
            if any_cdp_port_listening()
                && let Ok(pages) = list_cdp_pages()
                && let Some(first) = pages.first()
                && cdp_close_page(first.port, &first.id)
            {
                return Ok(format!("Closed tab `{}`.", first.title));
            }
            Err("No open browser window found to close tab.".into())
        }
        BrowserTabAction::Reopen => {
            let _ = crate::pc_overlay::begin_pc_action("Reabriendo pestaña");
            let _ = focus_any_browser_window();
            pc_control::keyboard_action(None, Some(&format!("{m}+shift+t")))?;
            Ok("Reopened last closed tab.".into())
        }
        BrowserTabAction::Next => {
            let _ = crate::pc_overlay::begin_pc_action("Siguiente pestaña");
            let _ = focus_any_browser_window();
            pc_control::keyboard_action(None, Some("ctrl+tab"))?;
            Ok("Switched to next tab.".into())
        }
        BrowserTabAction::Prev => {
            let _ = crate::pc_overlay::begin_pc_action("Pestaña anterior");
            let _ = focus_any_browser_window();
            pc_control::keyboard_action(None, Some("ctrl+shift+tab"))?;
            Ok("Switched to previous tab.".into())
        }
        BrowserTabAction::SwitchNumber(n) => {
            let _ = crate::pc_overlay::begin_pc_action(&format!("Pestaña {n}"));
            if any_cdp_port_listening()
                && let Ok(pages) = list_cdp_pages()
                && let Some(page) = pages.get((*n as usize).saturating_sub(1))
                && cdp_activate_page(page.port, &page.id)
            {
                let _ = focus_any_browser_window();
                return Ok(format!("Switched to tab {n}: `{}`.", page.title));
            }
            let _ = focus_any_browser_window();
            pc_control::keyboard_action(None, Some(&format!("{m}+{n}")))?;
            Ok(format!("Switched to tab {n}."))
        }
        BrowserTabAction::SwitchByTitle { query } => {
            let q = fold_latin_diacritics(query);
            let _ = crate::pc_overlay::begin_pc_action(&format!("Pestaña · {query}"));
            if any_cdp_port_listening()
                && let Ok(pages) = list_cdp_pages()
                && let Some(page) = pages.iter().find(|p| {
                    fold_latin_diacritics(&p.title).contains(&q)
                        || p.url.to_ascii_lowercase().contains(&q)
                })
                && cdp_activate_page(page.port, &page.id)
            {
                let _ = focus_any_browser_window();
                return Ok(format!("Switched to tab `{}`.", page.title));
            }
            pc_control::focus_window(query)
        }
        BrowserTabAction::FindOnPage { query } => {
            let _ = crate::pc_overlay::begin_pc_action(&format!("Buscar en página: {query}"));
            let _ = focus_any_browser_window();
            pc_control::keyboard_action(None, Some(&format!("{m}+f")))?;
            std::thread::sleep(std::time::Duration::from_millis(60));
            pc_control::keyboard_action(Some(query), None)?;
            std::thread::sleep(std::time::Duration::from_millis(25));
            pc_control::keyboard_action(None, Some("enter"))?;
            Ok(format!("Searching page for `{query}`."))
        }
        BrowserTabAction::Duplicate => {
            let _ = crate::pc_overlay::begin_pc_action("Duplicando pestaña");
            if let Ok(pages) = list_cdp_pages()
                && let Some(first) = pages.first()
                && !first.url.is_empty()
                && cdp_open_new_tab(&first.url).is_some()
            {
                let _ = focus_any_browser_window();
                return Ok(format!("Duplicated tab `{}`.", first.title));
            }
            let _ = focus_any_browser_window();
            pc_control::keyboard_action(None, Some("alt+d"))?;
            std::thread::sleep(std::time::Duration::from_millis(30));
            pc_control::keyboard_action(None, Some("alt+enter"))?;
            Ok("Duplicated browser tab.".into())
        }
        BrowserTabAction::Incognito => {
            let _ = crate::pc_overlay::begin_pc_action("Ventana incógnito");
            let _ = focus_any_browser_window();
            pc_control::keyboard_action(None, Some(&format!("{m}+shift+n")))?;
            Ok("Opened incognito window.".into())
        }
    }
}
