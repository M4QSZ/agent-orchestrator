//! Inyección de eventos de ratón y teclado Unicode/atajos en Windows mediante `SendInput`.

use super::hotkeys::parse_hotkey_vks;
use super::types::MouseAction;
use super::win_ffi::{
    GetCursorPos, INPUT_KEYBOARD, INPUT_MOUSE, Input, InputUnion, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, KeybdInput, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MouseInput, Point, SendInput, SetCursorPos, ensure_dpi_aware,
    virtual_bounds,
};
use super::win_windows::slip_cockpit_behind_target_at;

fn save_physical_cursor() -> Option<Point> {
    let mut pt = Point::default();
    if unsafe { GetCursorPos(&mut pt) } != 0 {
        Some(pt)
    } else {
        None
    }
}

pub(super) fn current_cursor_position() -> Option<(i32, i32)> {
    save_physical_cursor().map(|pt| (pt.x, pt.y))
}

fn restore_physical_cursor(orig: Option<Point>) {
    if let Some(pt) = orig {
        std::thread::sleep(std::time::Duration::from_millis(20));
        crate::pc_overlay::mark_synthetic_input_window(120);
        unsafe {
            let _ = SetCursorPos(pt.x, pt.y);
        }
    }
}

fn normalize_abs(x: i32, y: i32) -> (i32, i32) {
    let (vx, vy, vw, vh) = virtual_bounds();
    let nx = (((x - vx) as f64 / vw.max(1) as f64).clamp(0.0, 1.0) * 65535.0).round() as i32;
    let ny = (((y - vy) as f64 / vh.max(1) as f64).clamp(0.0, 1.0) * 65535.0).round() as i32;
    (nx, ny)
}

fn send_inputs(inputs: &[Input]) {
    crate::pc_overlay::mark_synthetic_input_window(120);
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<Input>() as i32,
        );
    }
}

fn mouse_event(flags: u32, dx: i32, dy: i32, mouse_data: u32) -> Input {
    Input {
        r#type: INPUT_MOUSE,
        u: InputUnion {
            mi: MouseInput {
                dx,
                dy,
                mouse_data,
                dw_flags: flags,
                time: 0,
                dw_extra_info: 0,
            },
        },
    }
}

/// Ejecuta acciones de ratón animando el cursor virtual propio de Cockpit y restaurando al instante
/// el puntero físico del usuario (`GetCursorPos`/`SetCursorPos`) para no secuestrar su ratón.
pub(super) fn mouse_action(
    action: MouseAction,
    x: i32,
    y: i32,
    end_x: Option<i32>,
    end_y: Option<i32>,
    scroll_delta: i32,
) -> Result<(), String> {
    let (action_tag, lbl, is_click) = match action {
        MouseAction::Move => ("move", format!("Moviendo cursor ({x}, {y})"), false),
        MouseAction::Click => ("click", format!("Clic en ({x}, {y})"), true),
        MouseAction::DoubleClick => ("double_click", format!("Doble clic en ({x}, {y})"), true),
        MouseAction::RightClick => ("right_click", format!("Clic derecho en ({x}, {y})"), true),
        MouseAction::Drag => ("drag", format!("Arrastrando desde ({x}, {y})"), true),
        MouseAction::Scroll => ("scroll", "Desplazando pantalla".to_string(), false),
    };
    crate::pc_overlay::begin_pc_action(&lbl)?;
    crate::pc_overlay::set_cursor_target(x, y, None, action_tag, is_click);
    if is_click {
        let pause = crate::pc_overlay::preflight_pause_ms();
        if pause > 0 {
            std::thread::sleep(std::time::Duration::from_millis(pause));
            crate::pc_overlay::check_not_aborted()?;
        }
    }
    ensure_dpi_aware();
    slip_cockpit_behind_target_at(x, y);
    crate::pc_overlay::wait_if_user_yielding(1_200)?;
    let _fg_guard = crate::pc_overlay::begin_foreground_input_guard();
    let orig_cursor = if action != MouseAction::Move {
        save_physical_cursor()
    } else {
        None
    };
    let (ax, ay) = normalize_abs(x, y);
    let mv = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;

    match action {
        MouseAction::Move => send_inputs(&[mouse_event(mv, ax, ay, 0)]),
        MouseAction::Click => send_inputs(&[
            mouse_event(mv, ax, ay, 0),
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0),
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0),
        ]),
        MouseAction::DoubleClick => send_inputs(&[
            mouse_event(mv, ax, ay, 0),
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0),
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0),
            mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0),
            mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0),
        ]),
        MouseAction::RightClick => send_inputs(&[
            mouse_event(mv, ax, ay, 0),
            mouse_event(MOUSEEVENTF_RIGHTDOWN, 0, 0, 0),
            mouse_event(MOUSEEVENTF_RIGHTUP, 0, 0, 0),
        ]),
        MouseAction::Drag => {
            let (ex, ey) = normalize_abs(end_x.unwrap_or(x), end_y.unwrap_or(y));
            send_inputs(&[
                mouse_event(mv, ax, ay, 0),
                mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0),
            ]);
            std::thread::sleep(std::time::Duration::from_millis(40));
            if crate::pc_overlay::check_not_aborted().is_err() {
                send_inputs(&[mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0)]);
                restore_physical_cursor(orig_cursor);
                return crate::pc_overlay::check_not_aborted();
            }
            send_inputs(&[
                mouse_event(mv, ex, ey, 0),
                mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0),
            ]);
        }
        MouseAction::Scroll => {
            let wheel = (scroll_delta * 120) as u32;
            send_inputs(&[
                mouse_event(mv, ax, ay, 0),
                mouse_event(MOUSEEVENTF_WHEEL, 0, 0, wheel),
            ]);
        }
    }
    restore_physical_cursor(orig_cursor);
    Ok(())
}

fn key_vk(vk: u16, up: bool) -> Input {
    Input {
        r#type: INPUT_KEYBOARD,
        u: InputUnion {
            ki: KeybdInput {
                w_vk: vk,
                w_scan: 0,
                dw_flags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dw_extra_info: 0,
            },
        },
    }
}

/// Escribe una cadena arbitraria vía eventos `KEYEVENTF_UNICODE`.
pub(super) fn type_text(text: &str) {
    ensure_dpi_aware();
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        if unit == b'\n' as u16 {
            inputs.push(key_vk(0x0D, false));
            inputs.push(key_vk(0x0D, true));
            continue;
        }
        inputs.push(Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: 0,
                    w_scan: unit,
                    dw_flags: KEYEVENTF_UNICODE,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        });
        inputs.push(Input {
            r#type: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: 0,
                    w_scan: unit,
                    dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        });
    }
    if !inputs.is_empty() {
        send_inputs(&inputs);
    }
}

/// Pulsa y suelta en orden inverso una combinación de teclas (ej. `ctrl+shift+s`).
pub(super) fn press_hotkey(combo: &str) -> Result<(), String> {
    ensure_dpi_aware();
    let vks = parse_hotkey_vks(combo)?;
    let mut inputs = Vec::with_capacity(vks.len() * 2);
    for &vk in &vks {
        inputs.push(key_vk(vk, false));
    }
    for &vk in vks.iter().rev() {
        inputs.push(key_vk(vk, true));
    }
    send_inputs(&inputs);
    Ok(())
}
