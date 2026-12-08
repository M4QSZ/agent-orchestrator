//! Inspección nativa COM de Windows UI Automation (UIA) sin procesos `powershell.exe`
//! ni overhead del CLR .NET (`<15 ms`, 0 MB de pico externo).

use windows::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationExpandCollapsePattern, IUIAutomationInvokePattern,
    IUIAutomationSelectionItemPattern, IUIAutomationTogglePattern, IUIAutomationValuePattern,
    TreeScope_Descendants, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId,
    UIA_ComboBoxControlTypeId, UIA_CONTROLTYPE_ID, UIA_CustomControlTypeId,
    UIA_DataGridControlTypeId, UIA_DataItemControlTypeId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_ExpandCollapsePatternId, UIA_GroupControlTypeId,
    UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId, UIA_HyperlinkControlTypeId,
    UIA_ImageControlTypeId, UIA_InvokePatternId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_MenuBarControlTypeId, UIA_MenuControlTypeId, UIA_MenuItemControlTypeId,
    UIA_PaneControlTypeId, UIA_ProgressBarControlTypeId, UIA_RadioButtonControlTypeId,
    UIA_ScrollBarControlTypeId, UIA_SelectionItemPatternId, UIA_SliderControlTypeId,
    UIA_SpinnerControlTypeId, UIA_SplitButtonControlTypeId, UIA_StatusBarControlTypeId,
    UIA_TabControlTypeId, UIA_TabItemControlTypeId, UIA_TableControlTypeId, UIA_TextControlTypeId,
    UIA_ThumbControlTypeId, UIA_TitleBarControlTypeId, UIA_TogglePatternId,
    UIA_ToolBarControlTypeId, UIA_ToolTipControlTypeId, UIA_TreeControlTypeId,
    UIA_TreeItemControlTypeId, UIA_ValuePatternId, UIA_WindowControlTypeId,
};
use windows::core::BSTR;

use super::types::{UiControlNode, UiTreeSnapshot};
use super::win_ffi::GetForegroundWindow;
use super::win_windows::list_windows;

#[allow(non_upper_case_globals)]
fn control_type_name(id: UIA_CONTROLTYPE_ID) -> &'static str {
    match id {
        UIA_ButtonControlTypeId => "Button",
        UIA_CheckBoxControlTypeId => "CheckBox",
        UIA_ComboBoxControlTypeId => "ComboBox",
        UIA_EditControlTypeId => "Edit",
        UIA_HyperlinkControlTypeId => "Hyperlink",
        UIA_ImageControlTypeId => "Image",
        UIA_ListItemControlTypeId => "ListItem",
        UIA_ListControlTypeId => "List",
        UIA_MenuControlTypeId => "Menu",
        UIA_MenuBarControlTypeId => "MenuBar",
        UIA_MenuItemControlTypeId => "MenuItem",
        UIA_ProgressBarControlTypeId => "ProgressBar",
        UIA_RadioButtonControlTypeId => "RadioButton",
        UIA_ScrollBarControlTypeId => "ScrollBar",
        UIA_SliderControlTypeId => "Slider",
        UIA_SpinnerControlTypeId => "Spinner",
        UIA_StatusBarControlTypeId => "StatusBar",
        UIA_TabControlTypeId => "Tab",
        UIA_TabItemControlTypeId => "TabItem",
        UIA_TextControlTypeId => "Text",
        UIA_ToolBarControlTypeId => "ToolBar",
        UIA_ToolTipControlTypeId => "ToolTip",
        UIA_TreeControlTypeId => "Tree",
        UIA_TreeItemControlTypeId => "TreeItem",
        UIA_CustomControlTypeId => "Custom",
        UIA_GroupControlTypeId => "Group",
        UIA_ThumbControlTypeId => "Thumb",
        UIA_DataGridControlTypeId => "DataGrid",
        UIA_DataItemControlTypeId => "DataItem",
        UIA_DocumentControlTypeId => "Document",
        UIA_SplitButtonControlTypeId => "SplitButton",
        UIA_WindowControlTypeId => "Window",
        UIA_PaneControlTypeId => "Pane",
        UIA_HeaderControlTypeId => "Header",
        UIA_HeaderItemControlTypeId => "HeaderItem",
        UIA_TableControlTypeId => "Table",
        UIA_TitleBarControlTypeId => "TitleBar",
        _ => "Control",
    }
}

fn is_interactive_control(ct: &str) -> bool {
    matches!(
        ct,
        "Button" | "Edit" | "TabItem" | "MenuItem" | "CheckBox" | "ComboBox" | "Hyperlink"
    )
}

fn clean_and_clip(raw: &str, max_chars: usize) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() {
            Ok(Self { should_uninit: true })
        } else if hr == RPC_E_CHANGED_MODE {
            Ok(Self { should_uninit: false })
        } else {
            Err(format!("CoInitializeEx falló: {hr:?}"))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn walk_uia_nodes_com(hwnd_val: usize, limit: usize) -> Result<Vec<UiControlNode>, String> {
    let _com = ComGuard::init()?;
    let uia: IUIAutomation = unsafe {
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("No se pudo crear IUIAutomation COM: {e}"))?
    };
    let hwnd = HWND(hwnd_val as isize);
    let Ok(root) = (unsafe { uia.ElementFromHandle(hwnd) }) else {
        return Ok(Vec::new());
    };
    let cond = unsafe {
        uia.CreateTrueCondition()
            .map_err(|e| format!("UIA CreateTrueCondition falló: {e}"))?
    };
    let Ok(all) = (unsafe { root.FindAll(TreeScope_Descendants, &cond) }) else {
        return Ok(Vec::new());
    };
    let count = unsafe { all.Length().unwrap_or(0) };
    let mut out = Vec::with_capacity(limit.min(count.max(0) as usize));
    let mut idx = 0usize;

    for i in 0..count {
        if out.len() >= limit {
            break;
        }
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
        if name.is_empty() && aid.is_empty() && !is_interactive_control(ct) {
            continue;
        }
        idx += 1;
        out.push(UiControlNode {
            id: idx,
            control_type: ct.to_string(),
            name,
            automation_id: aid,
            x: rect.left,
            y: rect.top,
            width: w,
            height: h,
            cx: rect.left + w / 2,
            cy: rect.top + h / 2,
        });
    }
    Ok(out)
}

/// Extrae los controles interactivos con cajas delimitadoras exactas de la ventana activa
/// o de la ventana cuyo título coincida con `window_query`.
pub(super) fn inspect_ui_tree(
    window_query: Option<&str>,
    max_nodes: usize,
) -> Result<UiTreeSnapshot, String> {
    let action_lbl = match window_query.map(str::trim).filter(|s| !s.is_empty()) {
        Some(q) => format!("Leyendo UI de {q}"),
        None => "Leyendo controles UI".to_string(),
    };
    crate::pc_overlay::begin_pc_action(&action_lbl)?;
    let limit = max_nodes.clamp(10, 120);
    let windows = list_windows();
    let hwnd_target = if let Some(q) = window_query.filter(|s| !s.trim().is_empty()) {
        let ql = q.trim().to_ascii_lowercase();
        windows
            .iter()
            .find(|w| w.title.to_ascii_lowercase().contains(&ql))
            .map(|w| (w.hwnd, w.title.clone()))
    } else {
        let fg = unsafe { GetForegroundWindow() as usize };
        windows
            .iter()
            .find(|w| w.hwnd == fg)
            .or_else(|| windows.iter().find(|w| !w.minimized))
            .map(|w| (w.hwnd, w.title.clone()))
    };
    let (hwnd_val, title) = hwnd_target.ok_or_else(|| {
        let open_sample: Vec<&str> = windows
            .iter()
            .map(|w| w.title.as_str())
            .filter(|t| !t.trim().is_empty())
            .take(8)
            .collect();
        if let Some(q) = window_query.filter(|s| !s.trim().is_empty()) {
            if open_sample.is_empty() {
                format!("No matching visible window for '{q}' (no visible windows found).")
            } else {
                format!(
                    "No matching visible window for '{q}'. Open windows: [{}]. Pass a matching substring or omit `window`.",
                    open_sample.join(" | ")
                )
            }
        } else {
            "No matching visible window found for UIA tree.".to_string()
        }
    })?;
    let nodes = walk_uia_nodes_com(hwnd_val, limit)?;
    Ok(UiTreeSnapshot {
        window_title: title,
        nodes,
    })
}

/// Intenta operar un control mediante patrones UIA3 en segundo plano (`InvokePattern`,
/// `ValuePattern`, `TogglePattern`, `SelectionItemPattern`, `ExpandCollapsePattern`)
/// **sin mover el cursor físico ni robar el foco al usuario**.
///
/// Devuelve `Some(Ok(..))` si UIA3 ejecutó la acción limpiamente, o `None` si el control
/// no expone un patrón compatible (para que el llamador haga fallback a `SendInput`).
pub(super) fn try_uia_background_act(
    window_query: Option<&str>,
    target: &str,
    control_type: Option<&str>,
    action: &str,
    text: Option<&str>,
) -> Option<Result<String, String>> {
    let act_norm = action.trim().to_ascii_lowercase();
    if matches!(act_norm.as_str(), "double_click" | "right_click") {
        return None;
    }
    let q = target.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    let type_filter = control_type
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let windows = list_windows();
    let (hwnd_val, title) = if let Some(wq) = window_query.filter(|s| !s.trim().is_empty()) {
        let ql = wq.trim().to_ascii_lowercase();
        windows
            .iter()
            .find(|w| w.title.to_ascii_lowercase().contains(&ql))
            .map(|w| (w.hwnd, w.title.clone()))?
    } else {
        let fg = unsafe { GetForegroundWindow() as usize };
        windows
            .iter()
            .find(|w| w.hwnd == fg)
            .or_else(|| windows.iter().find(|w| !w.minimized))
            .map(|w| (w.hwnd, w.title.clone()))?
    };

    let _com = ComGuard::init().ok()?;
    let uia: IUIAutomation =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()? };
    let root = unsafe { uia.ElementFromHandle(HWND(hwnd_val as isize)).ok()? };
    let cond = unsafe { uia.CreateTrueCondition().ok()? };
    let all = unsafe { root.FindAll(TreeScope_Descendants, &cond).ok()? };
    let count = unsafe { all.Length().unwrap_or(0) }.min(350);

    let mut best: Option<(usize, windows::Win32::UI::Accessibility::IUIAutomationElement, String, String)> = None;
    for i in 0..count {
        let Ok(el) = (unsafe { all.GetElement(i) }) else {
            continue;
        };
        let ct = unsafe { el.CurrentControlType() }
            .map(control_type_name)
            .unwrap_or("Control");
        let ct_low = ct.to_ascii_lowercase();
        if let Some(ref tf) = type_filter
            && !ct_low.contains(tf)
        {
            continue;
        }
        let name = unsafe { el.CurrentName() }
            .map(|b| clean_and_clip(&b.to_string(), 60))
            .unwrap_or_default();
        let aid = unsafe { el.CurrentAutomationId() }
            .map(|b| clean_and_clip(&b.to_string(), 40))
            .unwrap_or_default();
        let name_low = name.to_ascii_lowercase();
        let aid_low = aid.to_ascii_lowercase();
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

    if act_norm == "type" || act_norm == "set_value" {
        let val = text?;
        if let Ok(vp) = unsafe { el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) } {
            let is_ro = unsafe { vp.CurrentIsReadOnly() }.map(|b| b.as_bool()).unwrap_or(false);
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

    if let Ok(inv) = unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) }
        && unsafe { inv.Invoke() }.is_ok()
    {
        return Some(Ok(format!(
            "OK UIA3 InvokePattern.Invoke on {ct} `{name}` in `{title}` (0 cursor theft, 0 vision tokens)."
        )));
    }
    if let Ok(tog) = unsafe { el.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) }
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
