//! Copiado fiable al portapapeles, supresión/fin de selección y orden de documento por frame.

use std::cell::Cell;

use gpui::{
    App, Bounds, ClipboardItem, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Style, Window,
};
use gpui_kit::base::{GlobalState, TextSelection};

thread_local! {
    static FRAME_SELECTION_ORDER: Cell<u64> = const { Cell::new(1) };
}

/// Reinicia el contador de orden de documento al comienzo de cada frame raíz.
pub(crate) fn reset_frame_selection_order() {
    FRAME_SELECTION_ORDER.with(|c| c.set(1));
}

/// Devuelve el orden de documento actual (alineado con el `TextView` que se está pintando).
pub(crate) fn current_selection_order() -> u64 {
    FRAME_SELECTION_ORDER.with(Cell::get)
}

/// Elemento de tamaño cero que avanza el orden de selección justo después de pintar un `TextView`.
pub(crate) fn after_text_view_order_marker() -> impl IntoElement {
    AfterTextViewOrderMarker
}

struct AfterTextViewOrderMarker;

impl IntoElement for AfterTextViewOrderMarker {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for AfterTextViewOrderMarker {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
        FRAME_SELECTION_ORDER.with(|c| c.set(c.get().wrapping_add(1)));
    }
}

/// Suprime la selección de texto global de ventana para el `MouseDown` actual.
pub(crate) fn suppress_text_selection(cx: &mut App) {
    GlobalState::init(cx);
    GlobalState::suppress_text_selection(cx);
}

/// Finaliza cualquier arrastre de selección activo (sin borrar la selección ya completada).
pub(crate) fn end_text_selection(window: &mut Window, cx: &mut App) {
    TextSelection::end(window, cx);
}

/// Limpia cualquier selección de texto activa en la ventana.
pub(crate) fn clear_text_selection(window: &mut Window, cx: &mut App) {
    TextSelection::clear(window, cx);
}

/// Indica si hay alguna selección de texto activa en la ventana.
pub(crate) fn has_window_selection(window: &mut Window, cx: &mut App) -> bool {
    TextSelection::has_selection(window, cx)
}

/// Normaliza NULs embebidos como hace `gpui_ce_windows` para verificar lo escrito en el portapapeles.
pub(crate) fn normalize_clipboard_text(text: &str) -> String {
    if text.contains('\0') {
        text.replace('\0', " ")
    } else {
        text.to_owned()
    }
}

/// Escribe texto al portapapeles de forma fiable (en Windows reintenta brevemente ante bloqueo de `OpenClipboard`).
pub(crate) fn copy_text_reliable(text: &str, cx: &mut App) {
    let normalized = normalize_clipboard_text(text);
    cx.write_to_clipboard(ClipboardItem::new_string(normalized.clone()));
    #[cfg(target_os = "windows")]
    {
        for attempt in 0..5u64 {
            if cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .is_some_and(|current| current == normalized)
            {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(6 * (attempt + 1)));
            cx.write_to_clipboard(ClipboardItem::new_string(normalized.clone()));
        }
    }
}

/// Si existe texto seleccionado en la ventana (chat/tablas/bloques), lo copia y devuelve `true`.
pub(crate) fn try_copy_window_selection(window: &mut Window, cx: &mut App) -> bool {
    if !TextSelection::has_selection(window, cx) {
        return false;
    }
    let selected = TextSelection::selected_text(window, cx);
    let trimmed = selected.trim();
    if trimmed.is_empty() {
        return false;
    }
    copy_text_reliable(trimmed, cx);
    orchestrator_runtime::ui_sounds::play(orchestrator_runtime::ui_sounds::SoundCue::CopyTick);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_embedded_nul_bytes_for_windows_clipboard_check() {
        assert_eq!(normalize_clipboard_text("hola mundo"), "hola mundo");
        assert_eq!(normalize_clipboard_text("a\0b\0c"), "a b c");
    }
}
