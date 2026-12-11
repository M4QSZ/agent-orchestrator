//! Punto de entrada de Cockpit Desktop (`orchestrator-ui`) para Windows, macOS y Linux.
//!
//! Soporta ejecución directa en modo puente MCP (`--mcp-bridge`), hooks de filtrado CLI
//! (`--claude-hook`, `--filter-exec`), sondas rápidas (`--probe-turn`, `--probe-coordinator`)
//! y la interfaz nativa acelerada por GPU sobre GPUI CE 0.3.0.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

// Sugiere GPU dedicada en portátiles Windows híbridos (NVIDIA Optimus / AMD Switchable).
#[cfg(target_os = "windows")]
#[unsafe(no_mangle)]
pub static NvOptimusEnablement: u32 = 1;

#[cfg(target_os = "windows")]
#[unsafe(no_mangle)]
pub static AmdPowerXpressRequestHighPerformance: u32 = 1;

mod app;
mod assets;
mod bridge_icons;
mod catalog;
mod duotone_icons;
mod i18n;
#[cfg(target_os = "linux")]
mod linux_window_frame;
mod macos_glass;
mod markdown_table;
mod pairing;
mod probe;
mod stream_viewer;
mod theme;
mod thumb_cache;
mod tray;
mod usage_ring;
mod vpn_badge;
#[cfg(target_os = "windows")]
mod windows_shell;

use gpui::{
    AppContext as _, Bounds, Styled as _, WindowBackgroundAppearance, WindowBounds, WindowOptions, px, size,
};
use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use orchestrator_runtime::OrchestratorRuntime;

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
            .unwrap_or(48622);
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
            let bounds = Bounds::centered(None, init_size, cx);
            let initial_glass = orchestrator_runtime::workspace_state::load_workspace_state()
                .is_some_and(|ws| ws.theme_glass)
                && !orchestrator_runtime::offload::is_game_mode();
            let mut options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(680.), px(500.))),
                ..TitleBar::window_options()
            };
            if let Some(tb) = options.titlebar.as_mut() {
                tb.title = Some(window_title().into());
                #[cfg(target_os = "macos")]
                {
                    // Place traffic lights cleanly inside the 8px-inset floating sidebar card
                    // (centered vertically with the 36px top utility row at y=27px).
                    tb.traffic_light_position = Some(gpui::point(px(20.0), px(21.0)));
                }
            }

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
                    window.set_background_appearance(if macos_glass::has_native_liquid_glass() {
                        WindowBackgroundAppearance::Transparent
                    } else {
                        WindowBackgroundAppearance::Blurred
                    });
                }
                let app_entity = cx.new(|cx| AgentCockpitApp::new(handle, window, cx));
                let app_for_quit = app_entity.clone();
                cx.on_app_quit(move |cx| {
                    app_for_quit.update(cx, |this, cx| {
                        this.save_workspace_on_close(cx);
                        this.release_runtime_resources_on_exit();
                    });
                    orchestrator_runtime::system_audio::stop();
                    orchestrator_runtime::resource_guard::reap_all_active_agent_groups();
                    async {}
                })
                .detach();
                let app_for_close = app_entity.clone();
                window.on_window_should_close(cx, move |window, cx| {
                    app_for_close.read(cx).save_workspace_on_close(cx);
                    orchestrator_runtime::system_audio::stop();
                    macos_glass::cleanup_window_glass(window);
                    #[cfg(target_os = "windows")]
                    {
                        if tray::allow_close_now() {
                            app_for_close.update(cx, |this, _| {
                                this.release_runtime_resources_on_exit();
                            });
                            orchestrator_runtime::resource_guard::reap_all_active_agent_groups();
                            tray::remove_tray_icon();
                            true
                        } else {
                            let hwnd = windows_shell::apply_windows_taskbar_icon();
                            tray::init_tray(hwnd);
                            tray::hide_to_tray(hwnd);
                            false
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        app_for_close.update(cx, |this, _| {
                            this.release_runtime_resources_on_exit();
                        });
                        orchestrator_runtime::resource_guard::reap_all_active_agent_groups();
                        #[cfg(target_os = "linux")]
                        orchestrator_runtime::linux_headless_browser::stop_linux_embedded_browser();
                        true
                    }
                });
                // The app paints its own backdrop, including transparent glass and WebView areas.
                cx.new(|cx| gpui_kit::base::Root::new(app_entity, window, cx).bg(gpui::transparent_black()))
            })
            .expect("Failed to open main window");

            cx.activate(true);
            #[cfg(target_os = "windows")]
            {
                let hwnd = windows_shell::apply_windows_taskbar_icon();
                tray::init_tray(hwnd);
                let _ = windows_shell::sync_windows_rounded_region(0.0, 0.0, false);
                windows_shell::sync_windows_liquid_glass_active(true);
                cx.spawn(async move |cx| {
                    for delay_ms in [250u64, 900u64] {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(delay_ms))
                            .await;
                        let _ = cx.update(|_| {
                            let hwnd = windows_shell::apply_windows_taskbar_icon();
                            tray::init_tray(hwnd);
                            windows_shell::sync_windows_liquid_glass_active(true);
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
    tray::remove_tray_icon();

    #[cfg(target_os = "linux")]
    orchestrator_runtime::linux_headless_browser::stop_linux_embedded_browser();
}

/// Attaches a minimal unified `NSToolbar` to the native `NSWindow` so macOS 26 Tahoe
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
            // NSWindowToolbarStyleUnified = 3 -> 26pt Tahoe rounded window corners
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
