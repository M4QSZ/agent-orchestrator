//! Bloqueo de instancia única y enfoque de ventana para macOS y Linux.
//! Evita dos procesos concurrentes compitiendo por `workspace_state.json` y el puerto `47823`.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::OnceLock;

static INSTANCE_LOCK: OnceLock<File> = OnceLock::new();

/// Garantiza una sola instancia de Cockpit en macOS y Linux usando bloqueo exclusivo del SO.
/// Si ya existe una instancia viva, intenta enfocar su ventana y devuelve `false`.
pub fn acquire_single_instance_or_activate_existing() -> bool {
    let dir = orchestrator_runtime::skills::app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let lock_path = dir.join("cockpit.instance.lock");
    let Ok(mut file) = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
    else {
        return true;
    };
    if file.try_lock().is_err() {
        focus_existing_unix_window();
        return false;
    }
    let _ = file.set_len(0);
    let _ = writeln!(file, "{}", std::process::id());
    let _ = INSTANCE_LOCK.set(file);
    true
}

fn focus_existing_unix_window() {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("osascript")
            .args(["-e", r#"tell application "Cockpit" to activate"#])
            .output();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("wmctrl")
            .args(["-a", "Cockpit"])
            .output();
    }
}

pub fn init_tray(_hwnd: isize) {}
pub fn hide_to_tray(_hwnd: isize) {}
pub fn is_hidden_in_tray() -> bool {
    false
}
pub fn allow_close_now() -> bool {
    true
}
pub fn remove_tray_icon() {}
pub fn exit_completely() {}
pub fn set_attention_badge(_count: usize) {}

/// Muestra una notificación nativa del sistema en macOS (`osascript`) y Linux (`notify-send`)
/// en segundo plano sin bloquear el hilo de UI de GPUI.
pub fn send_desktop_notification(title: &str, body: &str, is_error: bool) {
    send_desktop_notification_with_sound(title, body, is_error, true);
}

pub fn send_desktop_notification_with_sound(
    title: &str,
    body: &str,
    is_error: bool,
    play_native_sound: bool,
) {
    let title: String = title.chars().take(80).collect();
    let body: String = body.chars().take(240).collect();
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        {
            if play_native_sound {
                let sound = if is_error { "Basso" } else { "Glass" };
                let _ = std::process::Command::new("osascript")
                    .args([
                        "-e",
                        "on run argv",
                        "-e",
                        "display notification (item 2 of argv) with title (item 1 of argv) sound name (item 3 of argv)",
                        "-e",
                        "end run",
                        "--",
                        &title,
                        &body,
                        sound,
                    ])
                    .output();
            } else {
                let _ = std::process::Command::new("osascript")
                    .args([
                        "-e",
                        "on run argv",
                        "-e",
                        "display notification (item 2 of argv) with title (item 1 of argv)",
                        "-e",
                        "end run",
                        "--",
                        &title,
                        &body,
                    ])
                    .output();
            }
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let urgency = if is_error { "critical" } else { "normal" };
            let icon = if is_error { "dialog-error" } else { "dialog-information" };
            let mut cmd = std::process::Command::new("notify-send");
            cmd.args(["-a", "Cockpit", "-u", urgency, "-i", icon]);
            if !play_native_sound {
                cmd.args(["-h", "boolean:suppress-sound:true"]);
            }
            let _ = cmd.args(["--", &title, &body]).output();
        }
    });
}
