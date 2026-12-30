//! Ejecución UIA3 en segundo plano sin mover el cursor físico ni robar el foco al usuario.
//! Soporta nodos resueltos por `#id` (coincidencia exacta por `automation_id`/nombre + bounding box)
//! y búsquedas por nombre usando `Invoke`, `Value`, `Toggle`, `SelectionItem`, `ExpandCollapse`,
//! `Scroll` y `SetFocus`, animando solo el cursor virtual propio de Cockpit.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
    IUIAutomationInvokePattern, IUIAutomationScrollPattern, IUIAutomationSelectionItemPattern,
    IUIAutomationTogglePattern, IUIAutomationValuePattern, ScrollAmount_LargeDecrement,
    ScrollAmount_LargeIncrement, ScrollAmount_NoAmount, ScrollAmount_SmallDecrement,
    ScrollAmount_SmallIncrement, TreeScope_Descendants, UIA_ExpandCollapsePatternId,
    UIA_InvokePatternId, UIA_ScrollPatternId, UIA_SelectionItemPatternId, UIA_TogglePatternId,
    UIA_ValuePatternId,
};
use windows::core::BSTR;

use super::types::UiControlNode;
use super::win_uia::{
    ComGuard, clean_and_clip, control_type_name, is_interactive_control, resolve_target_window,
};

fn execute_element_pattern(
    el: &IUIAutomationElement,
    ct: &str,
    name: &str,
    title: &str,
    act_norm: &str,
    text: Option<&str>,
) -> Option<Result<String, String>> {
    if matches!(act_norm, "type" | "clear_and_type" | "set_value") {
        let val = text?;
        if let Ok(vp) =
            unsafe { el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        {
            let is_ro = unsafe { vp.CurrentIsReadOnly() }
                .map(|b| b.as_bool())
                .unwrap_or(false);
            if !is_ro {
                let bstr = BSTR::from(val);
                if unsafe { vp.SetValue(&bstr) }.is_ok() {
                    return Some(Ok(format!(
                        "OK UIA3 ValuePattern.SetValue on {ct} `{name}` in `{title}` (0 cursor theft, 0 vision tokens)."
                    )));
                }
            }
        }
        return None;
    }

    if act_norm == "focus" {
        if unsafe { el.SetFocus() }.is_ok() {
            return Some(Ok(format!(
                "OK UIA3 SetFocus on {ct} `{name}` in `{title}` (0 cursor theft)."
            )));
        }
        return None;
    }

    if act_norm == "scroll" {
        let delta = text
            .and_then(|t| t.trim().parse::<i32>().ok())
            .unwrap_or(-4);
        if let Ok(sp) =
            unsafe { el.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) }
        {
            let vert = if delta <= -6 {
                ScrollAmount_LargeIncrement
            } else if delta < 0 {
                ScrollAmount_SmallIncrement
            } else if delta >= 6 {
                ScrollAmount_LargeDecrement
            } else {
                ScrollAmount_SmallDecrement
            };
            if unsafe { sp.Scroll(ScrollAmount_NoAmount, vert) }.is_ok() {
                return Some(Ok(format!(
                    "OK UIA3 ScrollPattern.Scroll({delta}) on {ct} `{name}` in `{title}` (0 cursor theft)."
                )));
            }
        }
        return None;
    }

    if let Ok(inv) =
        unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
        && unsafe { inv.Invoke() }.is_ok()
    {
        return Some(Ok(format!(
            "OK UIA3 InvokePattern.Invoke on {ct} `{name}` in `{title}` (0 cursor theft, 0 vision tokens)."
        )));
    }
    if let Ok(tog) =
        unsafe { el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) }
        && unsafe { tog.Toggle() }.is_ok()
    {
        return Some(Ok(format!(
            "OK UIA3 TogglePattern.Toggle on {ct} `{name}` in `{title}` (0 cursor theft, 0 vision tokens)."
        )));
    }
    if let Ok(sel) = unsafe {
        el.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)
    } && unsafe { sel.Select() }.is_ok()
    {
        return Some(Ok(format!(
            "OK UIA3 SelectionItemPattern.Select on {ct} `{name}` in `{title}` (0 cursor theft, 0 vision tokens)."
        )));
    }
    if let Ok(exp) = unsafe {
        el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
    } && unsafe { exp.Expand() }.is_ok()
    {
        return Some(Ok(format!(
            "OK UIA3 ExpandCollapsePattern.Expand on {ct} `{name}` in `{title}` (0 cursor theft, 0 vision tokens)."
        )));
    }
    None
}

/// Ejecuta una acción UIA3 en segundo plano sobre un nodo ya resuelto (incluyendo refs `#id`),
/// localizando el elemento COM exacto por identidad + proximidad geométrica.
pub(super) fn try_uia_background_act_on_node(
    window_title: &str,
    node: &UiControlNode,
    action: &str,
    text: Option<&str>,
) -> Option<Result<String, String>> {
    let act_norm = action.trim().to_ascii_lowercase();
    if matches!(act_norm.as_str(), "double_click" | "right_click" | "hover" | "move") {
        return None;
    }
    let (hwnd_val, title) = resolve_target_window(Some(window_title)).ok()?;
    let _com = ComGuard::init().ok()?;
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()? };
    let root = unsafe {
        uia.ElementFromHandle(HWND(hwnd_val as *mut core::ffi::c_void))
            .ok()?
    };
    let cond = unsafe { uia.CreateTrueCondition().ok()? };
    let all = unsafe { root.FindAll(TreeScope_Descendants, &cond).ok()? };
    let count = unsafe { all.Length().unwrap_or(0) }.min(2_000);

    let want_name = node.name.trim().to_ascii_lowercase();
    let want_aid = node.automation_id.trim().to_ascii_lowercase();
    let want_ct = node.control_type.trim().to_ascii_lowercase();
    let mut best: Option<(i64, IUIAutomationElement, String, String)> = None;

    for i in 0..count {
        let Ok(el) = (unsafe { all.GetElement(i) }) else {
            continue;
        };
        let Ok(rect) = (unsafe { el.CurrentBoundingRectangle() }) else {
            continue;
        };
        let w = rect.right.saturating_sub(rect.left);
        let h = rect.bottom.saturating_sub(rect.top);
        if w < 4 || h < 4 {
            continue;
        }
        let ct = unsafe { el.CurrentControlType() }
            .map(control_type_name)
            .unwrap_or("Control");
        let name = unsafe { el.CurrentName() }
            .map(|b| clean_and_clip(&b.to_string(), 60))
            .unwrap_or_default();
        let aid = unsafe { el.CurrentAutomationId() }
            .map(|b| clean_and_clip(&b.to_string(), 40))
            .unwrap_or_default();

        let cx = rect.left + w / 2;
        let cy = rect.top + h / 2;
        let dist = ((cx - node.cx).abs() + (cy - node.cy).abs()) as i64;
        let mut score = 0i64;
        if !want_aid.is_empty() && aid.to_ascii_lowercase() == want_aid {
            score += 120;
        }
        if !want_name.is_empty() && name.to_ascii_lowercase() == want_name {
            score += 100;
        }
        if !want_ct.is_empty() && ct.to_ascii_lowercase() == want_ct {
            score += 40;
        }
        if dist <= 12 {
            score += 180;
        } else if dist <= 40 {
            score += 90;
        } else if score == 0 {
            continue;
        }
        score -= (dist / 8).min(80);
        if best.as_ref().is_none_or(|(bs, _, _, _)| score > *bs) {
            best = Some((score, el, ct.to_string(), name));
            if score >= 380 && dist <= 4 {
                break;
            }
        }
    }

    let (score, el, ct, name) = best?;
    if score < 120 {
        return None;
    }
    execute_element_pattern(&el, &ct, &name, &title, &act_norm, text)
}

/// Búsqueda directa por nombre/automation_id para operar UIA3 en segundo plano sin mover el cursor.
pub(super) fn try_uia_background_act(
    window_query: Option<&str>,
    target: &str,
    control_type: Option<&str>,
    action: &str,
    text: Option<&str>,
) -> Option<Result<String, String>> {
    let act_norm = action.trim().to_ascii_lowercase();
    if matches!(act_norm.as_str(), "double_click" | "right_click" | "hover" | "move") {
        return None;
    }
    let q = target.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    let type_filter = control_type
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let (hwnd_val, title) = resolve_target_window(window_query).ok()?;
    let _com = ComGuard::init().ok()?;
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()? };
    let root = unsafe {
        uia.ElementFromHandle(HWND(hwnd_val as *mut core::ffi::c_void))
            .ok()?
    };
    let cond = unsafe { uia.CreateTrueCondition().ok()? };
    let all = unsafe { root.FindAll(TreeScope_Descendants, &cond).ok()? };
    let count = unsafe { all.Length().unwrap_or(0) }.min(2_000);

    let mut best: Option<(usize, IUIAutomationElement, String, String)> = None;
    for i in 0..count {
        let Ok(el) = (unsafe { all.GetElement(i) }) else {
            continue;
        };
        let ct = unsafe { el.CurrentControlType() }
            .map(control_type_name)
            .unwrap_or("Control");
        if let Some(ref tf) = type_filter
            && !ct.to_ascii_lowercase().contains(tf)
        {
            continue;
        }
        let name = unsafe { el.CurrentName() }
            .map(|b| clean_and_clip(&b.to_string(), 60))
            .unwrap_or_default();
        let aid = unsafe { el.CurrentAutomationId() }
            .map(|b| clean_and_clip(&b.to_string(), 40))
            .unwrap_or_default();
        let (name_low, aid_low) = (name.to_ascii_lowercase(), aid.to_ascii_lowercase());
        let mut score = 0usize;
        if name_low == q || aid_low == q {
            score += 100;
        } else {
            if name_low.contains(&q) {
                score += 60;
            }
            if aid_low.contains(&q) {
                score += 50;
            }
        }
        if score == 0 {
            continue;
        }
        if is_interactive_control(ct) {
            score += 15;
        }
        if best.as_ref().is_none_or(|(bs, _, _, _)| score > *bs) {
            best = Some((score, el, ct.to_string(), name));
        }
    }
    let (_, el, ct, name) = best?;
    execute_element_pattern(&el, &ct, &name, &title, &act_norm, text)
}
