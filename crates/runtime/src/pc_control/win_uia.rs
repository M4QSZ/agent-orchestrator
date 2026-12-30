//! Inspección nativa COM de Windows UI Automation (UIA) sin procesos `powershell.exe`
//! ni overhead del CLR .NET (`<15 ms`, 0 MB de pico externo).

use windows::Win32::Foundation::{HWND, RPC_E_CHANGED_MODE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_ButtonControlTypeId,
    UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_CONTROLTYPE_ID,
    UIA_CustomControlTypeId, UIA_DataGridControlTypeId, UIA_DataItemControlTypeId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_GroupControlTypeId,
    UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId, UIA_HyperlinkControlTypeId,
    UIA_ImageControlTypeId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_MenuBarControlTypeId, UIA_MenuControlTypeId, UIA_MenuItemControlTypeId,
    UIA_PaneControlTypeId, UIA_ProgressBarControlTypeId, UIA_RadioButtonControlTypeId,
    UIA_ScrollBarControlTypeId, UIA_SliderControlTypeId, UIA_SpinnerControlTypeId,
    UIA_SplitButtonControlTypeId, UIA_StatusBarControlTypeId, UIA_TabControlTypeId,
    UIA_TabItemControlTypeId, UIA_TableControlTypeId, UIA_TextControlTypeId,
    UIA_ThumbControlTypeId, UIA_TitleBarControlTypeId, UIA_ToolBarControlTypeId,
    UIA_ToolTipControlTypeId, UIA_TreeControlTypeId, UIA_TreeItemControlTypeId,
    UIA_WindowControlTypeId,
};

use super::types::{UiControlNode, UiTreeSnapshot};
use super::win_ffi::GetForegroundWindow;
use super::win_windows::list_windows;

#[allow(non_upper_case_globals)]
pub(super) fn control_type_name(id: UIA_CONTROLTYPE_ID) -> &'static str {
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

pub(super) fn is_interactive_control(ct: &str) -> bool {
    matches!(
        ct,
        "Button" | "Edit" | "TabItem" | "MenuItem" | "CheckBox" | "ComboBox" | "Hyperlink"
    )
}

pub(super) fn clean_and_clip(raw: &str, max_chars: usize) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

pub(super) struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub(super) fn init() -> Result<Self, String> {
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
    let hwnd = HWND(hwnd_val as *mut core::ffi::c_void);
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

pub(super) fn resolve_target_window(window_query: Option<&str>) -> Result<(usize, String), String> {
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
    hwnd_target.ok_or_else(|| {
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
    })
}

/// Extrae los controles interactivos con cajas delimitadoras exactas sin activar el overlay.
pub(super) fn inspect_ui_tree_quiet(
    window_query: Option<&str>,
    max_nodes: usize,
) -> Result<UiTreeSnapshot, String> {
    let limit = max_nodes.clamp(10, 120);
    let (hwnd_val, title) = resolve_target_window(window_query)?;
    let nodes = walk_uia_nodes_com(hwnd_val, limit)?;
    Ok(UiTreeSnapshot {
        window_title: title,
        nodes,
    })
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
    inspect_ui_tree_quiet(window_query, max_nodes)
}
