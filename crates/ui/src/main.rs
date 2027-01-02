// cockpit-size: Desktop binary entrypoint coordinates CLI subcommands, single-instance lock, OS menus, and GPUI startup.
//! Punto de entrada de Cockpit Desktop (`orchestrator-ui`) para Windows, macOS y Linux.
//!
//! Soporta ejecución directa en modo puente MCP (`--mcp-bridge`), hooks de filtrado CLI
//! (`--claude-hook`, `--filter-exec`), sondas rápidas (`--probe-turn`, `--probe-coordinator`)
//! y la interfaz nativa acelerada por GPU sobre GPUI CE 0.3.0.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod app;
mod app_icon;
mod chat_clipboard;
mod readability;
mod assets;
mod bridge_icons;
mod catalog;
mod duotone_icons;
pub(crate) mod flat_emoji;
mod i18n;
#[cfg(target_os = "linux")]
mod linux_window_frame;
mod macos_glass;
mod markdown_table;
mod pairing;
mod probe;
mod reply_choices;
mod pet_surfaces;
mod selectable_flow;
mod selectable_flow_items;
mod selectable_rich;
mod stream_viewer;
mod theme;
mod thumb_cache;
mod tray;
mod usage_ring;
mod vpn_badge;
mod wallpaper_anim;
mod wallpaper_video;
#[cfg(target_os = "windows")]
mod windows_shell;

use gpui::{
    AppContext as _, Bounds, KeyBinding, Menu, MenuItem, OsAction, Styled as _, SystemMenuType,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, px, size,
};
use gpui_kit::component::{Theme, ThemeMode, TitleBar, input};
use orchestrator_runtime::OrchestratorRuntime;

gpui::actions!(cockpit_app, [QuitApp]);

use crate::app::AgentCockpitApp;
use crate::assets::CockpitAssets;
pub(crate) use crate::theme::{apply_codex_dark_theme, hex_hsla};

pub(crate) fn showcase_mode() -> bool {
    std::env::var("COCKPIT_SHOWCASE").as_deref() == Ok("1")
        && std::env::var_os("COCKPIT_ALLOW_MULTI_INSTANCE").is_some()
}

pub(crate) fn window_title() -> &'static str {
    if showcase_mode() { "Cockpit Demo" } else { "Cockpit" }
}

/// Instala un hook global de pánico que guarda backtraces en `crash.log` dentro de `app_data_dir()`.
fn install_panic_logger() {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(at) = info.location() {
            orchestrator_runtime::incident_inbox::panic_at(at.file(), at.line());
        } else {
            orchestrator_runtime::incident_inbox::panic_at("", 0);
        }
        let log_path = orchestrator_runtime::skills::app_data_dir().join("crash.log");
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let thread_name = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".into()
        };
        let bt = std::backtrace::Backtrace::force_capture();
        let entry = format!(
            "\n=== PANIC {ts} [thread: {thread_name}] ===\nLocation: {loc}\nMessage: {payload}\nBacktrace:\n{bt}\n"
        );
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
        {
            use std::io::Write as _;
            let _ = f.write_all(entry.as_bytes());
        }
        orchestrator_runtime::telemetry::record_session_crash("ui_panic", 101, false);
        prev_hook(info);
    }));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if matches!(args.get(1).map(String::as_str), Some("--mcp-auth-check" | "--mcp-login")) {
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
        std::process::exit(orchestrator_runtime::updater::run_apply_release_update_cli(
            &args[pos + 1..],
        ));
    }
    if args.len() == 2 && args[1] == "--check-update" {
        match orchestrator_runtime::updater::check_github_release() {
            Ok(info) => {
                println!(
                    "OK current=v{} latest=v{} update_available={} asset={}",
                    info.current_version, info.latest_version, info.update_available,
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
        if let Err(e) = orchestrator_runtime::mcp_server::run_streamable_http_blocking(port, allow_pc) {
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
    if let Some(pos) = args
        .iter()
        .position(|a| matches!(a.as_str(), "--probe-turn" | "--probe-coordinator"))
    {
        std::process::exit(probe::run_probe_turn(
            &args[pos + 1..],
            args[pos] == "--probe-coordinator",
        ));
    }

    install_panic_logger();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "orchestrator_runtime=info,orchestrator_ui=info".into()),
        )
        .init();

    if !tray::acquire_single_instance_or_activate_existing() {
        return;
    }

    let _incident_session = std::env::var_os("COCKPIT_ALLOW_MULTI_INSTANCE").is_none()
        .then(orchestrator_runtime::incident_inbox::start);

    // Reap any agent/MCP process groups left orphaned by a prior crashed/SIGKILLed Cockpit PID.
    std::thread::spawn(|| {
        orchestrator_runtime::resource_guard::reap_orphaned_agent_groups_from_dead_cockpit();
    });

    #[cfg(target_os = "windows")]
    {
        windows_shell::ensure_windows_dev_tools_in_path();
        windows_shell::set_windows_app_user_model_id();
        orchestrator_runtime::pc_control::start_windows_console_suppressor();
    }

    let runtime =
        OrchestratorRuntime::start().expect("Failed to start Tokio orchestrator runtime");
    let handle = runtime.handle();

    // Prefetch persisted workspace state off the main thread while GPUI initializes
    // the GPU context, fonts, and native menus so startup stays fast and safe.
    let prefetched_ws = std::thread::Builder::new()
        .name("cockpit-ws-load".into())
        .spawn(orchestrator_runtime::workspace_state::load_workspace_state)
        .ok();

    let app = gpui_kit::application()
        .with_assets(CockpitAssets)
        .with_quit_mode(if cfg!(target_os = "macos") {
            gpui::QuitMode::LastWindowClosed
        } else {
            gpui::QuitMode::Default
        });

    app.run(move |cx| {
        let launch_ui = move |cx: &mut gpui::App| {
            gpui_kit::init(cx);
            crate::theme::register_fonts(cx);
            readability::init(orchestrator_runtime::skills::app_data_dir().join("readability.json"));
            theme::motion::configure(cx);
            install_app_menus(cx);
            #[cfg(target_os = "macos")]
            install_macos_webview_edit_shortcuts();
            #[cfg(target_os = "linux")]
            linux_window_frame::register(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            apply_codex_dark_theme(cx);

            let init_size = cx
                .primary_display()
                .map(|d| {
                    let b = d.bounds().size;
                    let w = (b.width.as_f32() - 48.0).clamp(720.0, 1440.0);
                    let h = (b.height.as_f32() - 72.0).clamp(520.0, 900.0);
                    size(px(w), px(h))
                })
                .unwrap_or_else(|| size(px(1280.), px(820.)));
            let saved_ws = prefetched_ws
                .and_then(|jh| jh.join().ok())
                .unwrap_or_else(orchestrator_runtime::workspace_state::load_workspace_state);
            let bounds = saved_ws
                .as_ref()
                .and_then(|ws| ws.window_bounds)
                .filter(|b| b.width.is_finite() && b.height.is_finite() && b.x.is_finite() && b.y.is_finite())
                .map(|b| {
                    let (max_w, max_h, min_x, min_y) = cx
                        .primary_display()
                        .map(|d| {
                            let db = d.bounds();
                            (
                                db.size.width.as_f32().max(720.0),
                                db.size.height.as_f32().max(520.0),
                                db.origin.x.as_f32(),
                                db.origin.y.as_f32(),
                            )
                        })
                        .unwrap_or((1920.0, 1080.0, 0.0, 0.0));
                    let w = b.width.clamp(680.0, max_w);
                    let h = b.height.clamp(500.0, max_h);
                    let x = b.x.clamp(min_x, (min_x + max_w - w).max(min_x));
                    let y = b.y.clamp(min_y, (min_y + max_h - h).max(min_y));
                    Bounds {
                        origin: gpui::point(px(x), px(y)),
                        size: size(px(w), px(h)),
                    }
                })
                .unwrap_or_else(|| Bounds::centered(None, init_size, cx));
            let initial_glass = saved_ws
                .as_ref()
                .map_or(true, |ws| ws.theme_glass)
                && !orchestrator_runtime::offload::is_game_mode();
            let mut options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(340.), px(420.))),
                ..TitleBar::window_options()
            };
            #[cfg(target_os = "linux")]
            {
                let force_ssd = matches!(
                    std::env::var("COCKPIT_LINUX_SSD")
                        .unwrap_or_default()
                        .trim()
                        .to_ascii_lowercase()
                        .as_str(),
                    "1" | "true" | "yes" | "on"
                );
                if !force_ssd {
                    options.window_decorations = Some(gpui::WindowDecorations::Client);
                }
                // Keep an alpha-capable ARGB visual on Linux so compositor blur and rounded
                // CSD corners work at startup and when toggling Liquid Glass at runtime.
                options.linux_window_background = if initial_glass {
                    gpui::LinuxWindowBackground::Blurred
                } else {
                    gpui::LinuxWindowBackground::Transparent
                };
                if options.app_id.is_none() {
                    options.app_id = Some("cockpit".into());
                }
            }
            if let Some(tb) = options.titlebar.as_mut() {
                tb.title = Some(window_title().into());
                #[cfg(target_os = "macos")]
                {
                    // Place traffic lights cleanly inside the 8px-inset floating sidebar card
                    // (centered vertically with the 36px top utility row at y=27px).
                    tb.traffic_light_position = Some(gpui::point(px(20.0), px(21.0)));
                }
            }

            app_icon::configure(&mut options, cx);
            cx.open_window(options, |window, cx| {
                window.set_window_title(window_title());
                #[cfg(target_os = "macos")]
                apply_macos_rounded_window_chrome(window);
                #[cfg(target_os = "windows")]
                {
                    // Always keep an alpha-capable swapchain on Windows so both WebView2
                    // and native Win10/Win11 Acrylic glass composite cleanly without GPUI
                    // injecting a conflicting WCA accent policy on Windows 11.
                    window.set_background_appearance(WindowBackgroundAppearance::Transparent);
                    let _ = initial_glass;
                }
                #[cfg(not(target_os = "windows"))]
                if initial_glass {
                    window.set_background_appearance(if macos_glass::has_native_glass_view() {
                        WindowBackgroundAppearance::Transparent
                    } else {
                        WindowBackgroundAppearance::Blurred
                    });
                }
                let app_entity = cx.new(|cx| AgentCockpitApp::new(handle, saved_ws, window, cx));
                let app_for_quit = app_entity.clone();
                cx.on_app_quit(move |cx| {
                    #[cfg(target_os = "windows")]
                    {
                        tray::remove_tray_icon();
                        tray::exit_completely();
                    }
                    if std::env::var_os("COCKPIT_ALLOW_MULTI_INSTANCE").is_none() {
                        orchestrator_runtime::incident_inbox::clean_shutdown();
                    }
                    app_for_quit.update(cx, |this, cx| {
                        if !this.workspace_saved_for_exit {
                            this.save_workspace_on_close(cx);
                            this.workspace_saved_for_exit = true;
                        }
                        this.release_runtime_resources_on_exit();
                        this.install_staged_update_on_exit();
                    });
                    orchestrator_runtime::system_audio::stop();
                    orchestrator_runtime::ui_sounds::stop();
                    orchestrator_runtime::resource_guard::reap_all_active_agent_groups();
                    async {}
                })
                .detach();
                let app_for_close = app_entity.clone();
                window.on_window_should_close(cx, move |window, cx| {
                    let snap = app_for_close
                        .read(cx)
                        .prepare_workspace_snapshot_for_close(Some(window.bounds()), cx);
                    #[cfg(target_os = "windows")]
                    {
                        if tray::allow_close_now() {
                            let hwnd = windows_shell::apply_windows_taskbar_icon();
                            tray::hide_to_tray(hwnd);
                            app_for_close.update(cx, |this, _| {
                                this.workspace_saved_for_exit = true;
                                this.release_runtime_resources_on_exit();
                            });
                            orchestrator_runtime::system_audio::stop();
                            orchestrator_runtime::ui_sounds::stop();
                            let _ = orchestrator_runtime::workspace_state::flush_workspace_state_durable(
                                snap,
                                std::time::Duration::from_millis(1500),
                            );
                            orchestrator_runtime::resource_guard::reap_all_active_agent_groups();
                            tray::exit_completely();
                            true
                        } else {
                            let hwnd = windows_shell::apply_windows_taskbar_icon();
                            tray::init_tray(hwnd);
                            tray::hide_to_tray(hwnd);
                            orchestrator_runtime::system_audio::stop();
                            orchestrator_runtime::ui_sounds::stop();
                            orchestrator_runtime::workspace_state::save_workspace_state_durable_async(
                                snap,
                            );
                            false
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        macos_glass::cleanup_window_glass(window);
                        app_for_close.update(cx, |this, _| {
                            this.workspace_saved_for_exit = true;
                            this.release_runtime_resources_on_exit();
                        });
                        orchestrator_runtime::system_audio::stop();
                        orchestrator_runtime::ui_sounds::stop();
                        let _ = orchestrator_runtime::workspace_state::flush_workspace_state_durable(
                            snap,
                            std::time::Duration::from_millis(1500),
                        );
                        orchestrator_runtime::resource_guard::reap_all_active_agent_groups();
                        #[cfg(target_os = "linux")]
                        orchestrator_runtime::linux_headless_browser::stop_linux_embedded_browser();
                        true
                    }
                });
                // Mount `AppRootShell` (not `AgentCockpitApp`) as the root GPUI view so descendant
                // micro-animations never mark the model entity dirty across sibling retained islands.
                let root_shell = cx.new(|_| crate::app::AppRootShell::new(app_entity));
                // The app paints its own backdrop, including transparent glass and WebView areas.
                cx.new(|cx| gpui_kit::base::Root::new(root_shell, window, cx).bg(gpui::transparent_black()))
            })
            .expect("Failed to open main window");

            cx.activate(true);
            #[cfg(target_os = "windows")]
            {
                let hwnd = windows_shell::apply_windows_taskbar_icon();
                tray::init_tray(hwnd);
                windows_shell::sync_windows_frame(false);
                windows_shell::sync_windows_glass_active(true);
                cx.spawn(async move |cx| {
                    for delay_ms in [250u64, 900u64] {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(delay_ms))
                            .await;
                        let _ = cx.update(|_| {
                            let hwnd = windows_shell::apply_windows_taskbar_icon();
                            tray::init_tray(hwnd);
                            windows_shell::sync_windows_glass_active(true);
                        });
                    }
                })
                .detach();
            }
        };

        if cfg!(target_os = "macos") {
            // `gpui_ce_macos 0.3.0` (crates.io, upstream issue #432) holds `platform.0.lock()`
            // across `did_finish_launching`'s `if let Some(cb) = ...take() { cb(); }`.
            // Deferring UI init & `open_window` by one GCD main-queue turn lets
            // `did_finish_launching` drop the mutex first so startup never deadlocks.
            cx.spawn(async move |cx| {
                let _ = cx.update(launch_ui);
            })
            .detach();
        } else {
            launch_ui(cx);
        }
    });

    #[cfg(target_os = "windows")]
    tray::exit_completely();

    #[cfg(target_os = "linux")]
    orchestrator_runtime::linux_headless_browser::stop_linux_embedded_browser();

    drop(runtime);
    drop(_incident_session);
    std::process::exit(0);
}

/// Attaches a minimal unified `NSToolbar` to the native `NSWindow` so macOS
/// renders its 26pt continuous rounded window corners (concentric with our 8px-inset
/// 18px floating panels) without drawing any separator line or intercepting clicks.
#[cfg(target_os = "macos")]
fn apply_macos_rounded_window_chrome(window: &gpui::Window) {
    use std::ffi::{c_char, c_void};
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    let ns_view = appkit.ns_view.as_ptr();
    if ns_view.is_null() {
        return;
    }

    unsafe {
        let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_ptr_ret: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_cstr: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send_responds: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
            std::mem::transmute(objc_msgSend as *const ());
        let send_set_bool: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_set_isize: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_set_usize: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
            std::mem::transmute(objc_msgSend as *const ());

        let ns_window = send_0(ns_view, sel_registerName(c"window".as_ptr()));
        if ns_window.is_null() {
            return;
        }

        let ns_string_cls = objc_getClass(c"NSString".as_ptr());
        let ns_toolbar_cls = objc_getClass(c"NSToolbar".as_ptr());
        if ns_string_cls.is_null() || ns_toolbar_cls.is_null() {
            return;
        }

        let ident = send_cstr(
            ns_string_cls,
            sel_registerName(c"stringWithUTF8String:".as_ptr()),
            c"cockpit.unified.chrome".as_ptr(),
        );
        let toolbar_alloc = send_0(ns_toolbar_cls, sel_registerName(c"alloc".as_ptr()));
        let toolbar = send_ptr_ret(
            toolbar_alloc,
            sel_registerName(c"initWithIdentifier:".as_ptr()),
            ident,
        );
        if toolbar.is_null() {
            return;
        }

        send_set_bool(
            toolbar,
            sel_registerName(c"setAllowsUserCustomization:".as_ptr()),
            0,
        );
        // NSToolbarDisplayModeIconOnly = 2
        send_set_usize(
            toolbar,
            sel_registerName(c"setDisplayMode:".as_ptr()),
            2,
        );

        send_set_ptr(
            ns_window,
            sel_registerName(c"setToolbar:".as_ptr()),
            toolbar,
        );
        send_void(toolbar, sel_registerName(c"release".as_ptr()));

        let responds_sel = sel_registerName(c"respondsToSelector:".as_ptr());
        let set_toolbar_style = sel_registerName(c"setToolbarStyle:".as_ptr());
        if send_responds(ns_window, responds_sel, set_toolbar_style) != 0 {
            // NSWindowToolbarStyleUnified = 3 -> 26pt rounded window corners
            send_set_isize(ns_window, set_toolbar_style, 3);
        }

        let set_sep_style = sel_registerName(c"setTitlebarSeparatorStyle:".as_ptr());
        if send_responds(ns_window, responds_sel, set_sep_style) != 0 {
            // NSTitlebarSeparatorStyleNone = 1 -> no hairline under titlebar
            send_set_isize(ns_window, set_sep_style, 1);
        }

        // Enforce OS-level minimum window size so macOS never lets the window collapse
        // below coherent adaptive layout bounds.
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct NSSize {
            w: f64,
            h: f64,
        }
        let send_set_size: unsafe extern "C" fn(*mut c_void, *mut c_void, NSSize) =
            std::mem::transmute(objc_msgSend as *const ());
        send_set_size(
            ns_window,
            sel_registerName(c"setMinSize:".as_ptr()),
            NSSize { w: 680.0, h: 500.0 },
        );

        send_void(ns_window, sel_registerName(c"layoutIfNeeded".as_ptr()));
    }
}

/// Registers standard native application menus (including Edit: Undo, Redo, Cut, Copy, Paste,
/// Select All) so macOS `WKWebView` and all GPUI inputs share native clipboard & edit shortcuts.
fn install_app_menus(cx: &mut gpui::App) {
    cx.on_action(|_: &QuitApp, cx| {
        #[cfg(target_os = "windows")]
        {
            tray::remove_tray_icon();
            tray::exit_completely();
        }
        cx.quit();
    });
    #[cfg(target_os = "macos")]
    cx.bind_keys([KeyBinding::new("cmd-q", QuitApp, None)]);

    cx.set_menus([
        Menu::new(window_title()).items([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(format!("Quit {}", window_title()), QuitApp),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("Window"),
    ]);
}

/// On macOS, child `WKWebView` instances rely on two AppKit invariants for `Cmd+V/C/X/A/Z`:
/// 1. `NSApp.mainMenu` must expose `Edit` items with nil-targeted responder selectors
///    (`cut:`, `copy:`, `paste:`, `pasteAsPlainText:`, `selectAll:`, `undo:`, `redo:`).
///    (`gpui_ce_macos` wires `Undo`/`Redo` to `handleGPUIMenuItem:` instead of `undo:`/`redo:`,
///    so we patch those two selectors here while keeping `GPUIApplicationDelegate` support.)
/// 2. `GPUIView::performKeyEquivalent:` must NOT intercept `Cmd+*` shortcuts when the window's
///    `firstResponder` is a child `NSView` (such as `WKContentView` inside our embedded browser);
///    returning `NO` lets AppKit dispatch the shortcut straight to `NSApp.mainMenu` -> `WKWebView`
///    instead of stealing pastes into the last focused GPUI input.
#[cfg(target_os = "macos")]
fn install_macos_webview_edit_shortcuts() {
    use std::ffi::{CStr, c_char, c_void};
    use std::sync::Once;
    use std::sync::atomic::{AtomicPtr, Ordering};

    const NSEVENT_MOD_SHIFT: usize = 1 << 17;
    const NSEVENT_MOD_OPTION: usize = 1 << 19;
    const NSEVENT_MOD_COMMAND: usize = 1 << 20;

    static ORIG_PERFORM_KEY_EQUIV: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static SWIZZLE_ONCE: Once = Once::new();

    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
        fn class_getInstanceMethod(cls: *mut c_void, name: *mut c_void) -> *mut c_void;
        fn method_setImplementation(method: *mut c_void, imp: *mut c_void) -> *mut c_void;
    }

    unsafe extern "C" fn cockpit_gpui_perform_key_equivalent(
        this: *mut c_void,
        sel: *mut c_void,
        event: *mut c_void,
    ) -> i8 {
        unsafe {
            let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let send_bool_1: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
                std::mem::transmute(objc_msgSend as *const ());

            let window = send_0(this, sel_registerName(c"window".as_ptr()));
            if !window.is_null() {
                let first_responder = send_0(window, sel_registerName(c"firstResponder".as_ptr()));
                if !first_responder.is_null() && first_responder != this {
                    let ns_view_cls = objc_getClass(c"NSView".as_ptr());
                    if !ns_view_cls.is_null()
                        && send_bool_1(
                            first_responder,
                            sel_registerName(c"isKindOfClass:".as_ptr()),
                            ns_view_cls,
                        ) != 0
                        && send_bool_1(
                            first_responder,
                            sel_registerName(c"isDescendantOf:".as_ptr()),
                            this,
                        ) != 0
                    {
                        // A native child view (embedded WKWebView) owns keyboard focus:
                        // let AppKit dispatch `Cmd+V/C/X/A/Z` via `NSApp.mainMenu` or `keyDown:`.
                        return 0;
                    }
                }
            }

            let orig = ORIG_PERFORM_KEY_EQUIV.load(Ordering::Acquire);
            if !orig.is_null() {
                let orig_fn: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i8 =
                    std::mem::transmute(orig);
                return orig_fn(this, sel, event);
            }
            0
        }
    }

    SWIZZLE_ONCE.call_once(|| unsafe {
        let gpui_view_cls = objc_getClass(c"GPUIView".as_ptr());
        if !gpui_view_cls.is_null() {
            let method = class_getInstanceMethod(
                gpui_view_cls,
                sel_registerName(c"performKeyEquivalent:".as_ptr()),
            );
            if !method.is_null() {
                let prev = method_setImplementation(
                    method,
                    cockpit_gpui_perform_key_equivalent as *const () as *mut c_void,
                );
                ORIG_PERFORM_KEY_EQUIV.store(prev, Ordering::Release);
            }
        }
    });

    // Patch the Edit submenu selectors & key equivalents so `WKWebView` handles Undo/Redo/Paste.
    unsafe {
        let send_0: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send_usize: unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize =
            std::mem::transmute(objc_msgSend as *const ());
        let send_idx: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send_cstr_ret: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const c_char =
            std::mem::transmute(objc_msgSend as *const ());
        let send_cstr: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send_set_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_set_usize: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_init_item: unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
        ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let send_insert: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, isize) =
            std::mem::transmute(objc_msgSend as *const ());
        let send_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
            std::mem::transmute(objc_msgSend as *const ());

        let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
        let ns_str_cls = objc_getClass(c"NSString".as_ptr());
        let ns_item_cls = objc_getClass(c"NSMenuItem".as_ptr());
        if ns_app_cls.is_null() || ns_str_cls.is_null() || ns_item_cls.is_null() {
            return;
        }
        let app = send_0(ns_app_cls, sel_registerName(c"sharedApplication".as_ptr()));
        let main_menu = send_0(app, sel_registerName(c"mainMenu".as_ptr()));
        if main_menu.is_null() {
            return;
        }

        let make_nsstr = |cstr: &CStr| -> *mut c_void {
            send_cstr(
                ns_str_cls,
                sel_registerName(c"stringWithUTF8String:".as_ptr()),
                cstr.as_ptr(),
            )
        };
        let title_of = |obj: *mut c_void| -> String {
            let ns_title = send_0(obj, sel_registerName(c"title".as_ptr()));
            if ns_title.is_null() {
                return String::new();
            }
            let ptr = send_cstr_ret(ns_title, sel_registerName(c"UTF8String".as_ptr()));
            if ptr.is_null() {
                return String::new();
            }
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        };

        let top_items = send_0(main_menu, sel_registerName(c"itemArray".as_ptr()));
        let top_count = send_usize(top_items, sel_registerName(c"count".as_ptr()));
        for i in 0..top_count {
            let top_item = send_idx(top_items, sel_registerName(c"objectAtIndex:".as_ptr()), i);
            let submenu = send_0(top_item, sel_registerName(c"submenu".as_ptr()));
            if submenu.is_null() || title_of(submenu) != "Edit" {
                continue;
            }
            let items = send_0(submenu, sel_registerName(c"itemArray".as_ptr()));
            let count = send_usize(items, sel_registerName(c"count".as_ptr()));
            let mut paste_index: Option<isize> = None;
            let mut has_paste_plain = false;

            for j in 0..count {
                let item = send_idx(items, sel_registerName(c"objectAtIndex:".as_ptr()), j);
                match title_of(item).as_str() {
                    "Undo" => {
                        send_set_ptr(
                            item,
                            sel_registerName(c"setAction:".as_ptr()),
                            sel_registerName(c"undo:".as_ptr()),
                        );
                        send_set_ptr(
                            item,
                            sel_registerName(c"setKeyEquivalent:".as_ptr()),
                            make_nsstr(c"z"),
                        );
                        send_set_usize(
                            item,
                            sel_registerName(c"setKeyEquivalentModifierMask:".as_ptr()),
                            NSEVENT_MOD_COMMAND,
                        );
                    }
                    "Redo" => {
                        send_set_ptr(
                            item,
                            sel_registerName(c"setAction:".as_ptr()),
                            sel_registerName(c"redo:".as_ptr()),
                        );
                        send_set_ptr(
                            item,
                            sel_registerName(c"setKeyEquivalent:".as_ptr()),
                            make_nsstr(c"z"),
                        );
                        send_set_usize(
                            item,
                            sel_registerName(c"setKeyEquivalentModifierMask:".as_ptr()),
                            NSEVENT_MOD_COMMAND | NSEVENT_MOD_SHIFT,
                        );
                    }
                    "Cut" => {
                        send_set_ptr(
                            item,
                            sel_registerName(c"setKeyEquivalent:".as_ptr()),
                            make_nsstr(c"x"),
                        );
                        send_set_usize(
                            item,
                            sel_registerName(c"setKeyEquivalentModifierMask:".as_ptr()),
                            NSEVENT_MOD_COMMAND,
                        );
                    }
                    "Copy" => {
                        send_set_ptr(
                            item,
                            sel_registerName(c"setKeyEquivalent:".as_ptr()),
                            make_nsstr(c"c"),
                        );
                        send_set_usize(
                            item,
                            sel_registerName(c"setKeyEquivalentModifierMask:".as_ptr()),
                            NSEVENT_MOD_COMMAND,
                        );
                    }
                    "Paste" => {
                        paste_index = Some(j as isize);
                        send_set_ptr(
                            item,
                            sel_registerName(c"setKeyEquivalent:".as_ptr()),
                            make_nsstr(c"v"),
                        );
                        send_set_usize(
                            item,
                            sel_registerName(c"setKeyEquivalentModifierMask:".as_ptr()),
                            NSEVENT_MOD_COMMAND,
                        );
                    }
                    "Paste and Match Style" => {
                        has_paste_plain = true;
                    }
                    "Select All" => {
                        send_set_ptr(
                            item,
                            sel_registerName(c"setKeyEquivalent:".as_ptr()),
                            make_nsstr(c"a"),
                        );
                        send_set_usize(
                            item,
                            sel_registerName(c"setKeyEquivalentModifierMask:".as_ptr()),
                            NSEVENT_MOD_COMMAND,
                        );
                    }
                    _ => {}
                }
            }

            if !has_paste_plain && let Some(ix) = paste_index {
                let alloc = send_0(ns_item_cls, sel_registerName(c"alloc".as_ptr()));
                let plain_item = send_init_item(
                    alloc,
                    sel_registerName(c"initWithTitle:action:keyEquivalent:".as_ptr()),
                    make_nsstr(c"Paste and Match Style"),
                    sel_registerName(c"pasteAsPlainText:".as_ptr()),
                    make_nsstr(c"v"),
                );
                if !plain_item.is_null() {
                    send_set_usize(
                        plain_item,
                        sel_registerName(c"setKeyEquivalentModifierMask:".as_ptr()),
                        NSEVENT_MOD_COMMAND | NSEVENT_MOD_OPTION | NSEVENT_MOD_SHIFT,
                    );
                    send_insert(
                        submenu,
                        sel_registerName(c"insertItem:atIndex:".as_ptr()),
                        plain_item,
                        ix + 1,
                    );
                    send_void(plain_item, sel_registerName(c"release".as_ptr()));
                }
            }
            break;
        }
    }
}
