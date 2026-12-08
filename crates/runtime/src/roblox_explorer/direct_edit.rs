//! Edición directa segura (`$0`, modo `Edit` con `ChangeHistoryService`) y ejecución Luau en vivo.

use std::time::Duration;

use serde_json::json;

use super::api::{get_studio_state, inspect_node, list_studios};
use super::parse_tree::extract_json_slice;
use super::session::{RPC_TIMEOUT, with_session};
use super::types::RobloxNodeInspect;

/// Propiedades comunes editables de forma segura desde la UI del Explorer en modo `Edit` (`$0`).
pub const EDITABLE_PROPERTIES: &[&str] = &[
    "Name",
    "Anchored",
    "CanCollide",
    "Transparency",
    "Value",
    "Enabled",
];

#[derive(Debug, Clone, PartialEq)]
pub enum LuauScalarValue {
    Bool(bool),
    Number(f64),
    String(String),
}

/// Escapa una cadena UTF-8 arbitraria a un literal de cadena Luau seguro con comillas dobles.
pub fn escape_luau_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\{}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn parse_luau_scalar(raw: &str) -> LuauScalarValue {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("true") {
        return LuauScalarValue::Bool(true);
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return LuauScalarValue::Bool(false);
    }
    if let Ok(n) = trimmed.parse::<f64>()
        && n.is_finite()
    {
        return LuauScalarValue::Number(n);
    }
    LuauScalarValue::String(trimmed.to_string())
}

pub(super) fn luau_scalar_literal(v: &LuauScalarValue) -> String {
    match v {
        LuauScalarValue::Bool(b) => {
            if *b {
                "true".into()
            } else {
                "false".into()
            }
        }
        LuauScalarValue::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{:.0}", n)
            } else {
                format!("{n}")
            }
        }
        LuauScalarValue::String(s) => escape_luau_string(s),
    }
}

/// Genera un bloque Luau a prueba de inyección que resuelve `path` segmento a segmento en `local inst`.
pub fn build_resolve_instance_luau(path: &str) -> Result<String, String> {
    let clean = path.trim().strip_prefix("game.").unwrap_or(path.trim());
    let segs: Vec<&str> = clean.split('.').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() {
        return Err("Ruta de instancia vacía.".into());
    }
    let first = escape_luau_string(segs[0]);
    let mut code = format!(
        "local _okSvc, inst = pcall(function() return game:GetService({first}) end)\n\
         if not _okSvc or not inst then inst = game:FindFirstChild({first}) end\n\
         if not inst then error(\"Instance not found: \" .. {first}) end\n"
    );
    for seg in &segs[1..] {
        let lit = escape_luau_string(seg);
        code.push_str(&format!(
            "inst = inst:FindFirstChild({lit})\n\
             if not inst then error(\"Instance child not found: \" .. {lit}) end\n"
        ));
    }
    Ok(code)
}

fn wrap_with_change_history(label: &str, body: &str) -> String {
    let lbl = escape_luau_string(label);
    format!(
        "local _chs = game:GetService(\"ChangeHistoryService\")\n\
         local _rec = nil\n\
         pcall(function() _rec = _chs:TryBeginRecording(\"CockpitExplorerEdit\", {lbl}) end)\n\
         local _ok, _err = pcall(function()\n{body}\nend)\n\
         if _rec then pcall(function() _chs:FinishRecording(_rec, _ok and Enum.FinishRecordingOperation.Commit or Enum.FinishRecordingOperation.Cancel) end) end\n\
         if not _ok then error(_err) end\n\
         return \"OK\""
    )
}

pub fn build_set_property_luau(path: &str, prop: &str, value_raw: &str) -> Result<String, String> {
    if !EDITABLE_PROPERTIES.contains(&prop) {
        return Err(format!(
            "Propiedad `{prop}` no está en la lista editable segura ({}).",
            EDITABLE_PROPERTIES.join(", ")
        ));
    }
    let resolve = build_resolve_instance_luau(path)?;
    let trimmed = value_raw.trim();
    let assign = match prop {
        "Anchored" | "CanCollide" | "Enabled" => {
            let b = if trimmed.eq_ignore_ascii_case("true") || trimmed == "1" {
                "true"
            } else if trimmed.eq_ignore_ascii_case("false") || trimmed == "0" {
                "false"
            } else {
                return Err(format!("`{prop}` requiere `true` o `false`."));
            };
            format!("inst.{prop} = {b}")
        }
        "Transparency" => {
            let n: f64 = trimmed
                .parse()
                .map_err(|_| "`Transparency` requiere número entre 0 y 1.".to_string())?;
            if !n.is_finite() {
                return Err("`Transparency` inválido (NaN/Inf).".into());
            }
            let clamped = n.clamp(0.0, 1.0);
            format!("inst.Transparency = {clamped}")
        }
        "Name" => {
            if trimmed.is_empty() {
                return Err("`Name` no puede estar vacío.".into());
            }
            format!("inst.Name = {}", escape_luau_string(trimmed))
        }
        "Value" => {
            let str_lit = escape_luau_string(trimmed);
            let scalar = parse_luau_scalar(trimmed);
            let num_opt = match &scalar {
                LuauScalarValue::Number(n) => format!("{n}"),
                _ => "nil".to_string(),
            };
            let bool_opt = match &scalar {
                LuauScalarValue::Bool(b) => {
                    if *b { "true" } else { "false" }
                }
                _ => "nil",
            };
            format!(
                "local _t = typeof(inst.Value)\n\
                 if _t == \"boolean\" then\n\
                   local _b = {bool_opt}\n\
                   if _b == nil then error(\"Value booleano requiere true/false\") end\n\
                   inst.Value = _b\n\
                 elseif _t == \"number\" then\n\
                   local _n = {num_opt}\n\
                   if _n == nil then error(\"Value numérico requiere un número válido\") end\n\
                   inst.Value = _n\n\
                 elseif _t == \"string\" then\n\
                   inst.Value = {str_lit}\n\
                 else\n\
                   error(\"Tipo de Value no soportado para edición rápida: \" .. _t)\n\
                 end"
            )
        }
        _ => unreachable!(),
    };
    Ok(wrap_with_change_history(
        &format!("Set {prop}"),
        &format!("{resolve}{assign}"),
    ))
}

pub fn build_set_attribute_luau(
    path: &str,
    key: &str,
    value_raw: Option<&str>,
) -> Result<String, String> {
    let clean_key = key.trim();
    if clean_key.is_empty() || clean_key.len() > 100 {
        return Err("Nombre de atributo vacío o demasiado largo.".into());
    }
    let resolve = build_resolve_instance_luau(path)?;
    let key_lit = escape_luau_string(clean_key);
    let expr = match value_raw {
        None => "nil".to_string(),
        Some(v) => luau_scalar_literal(&parse_luau_scalar(v)),
    };
    Ok(wrap_with_change_history(
        &format!("Attribute {clean_key}"),
        &format!("{resolve}inst:SetAttribute({key_lit}, {expr})"),
    ))
}

pub fn build_tag_luau(path: &str, tag: &str, add: bool) -> Result<String, String> {
    let clean_tag = tag.trim();
    if clean_tag.is_empty() || clean_tag.len() > 100 {
        return Err("Nombre de tag vacío o demasiado largo.".into());
    }
    let resolve = build_resolve_instance_luau(path)?;
    let tag_lit = escape_luau_string(clean_tag);
    let method = if add { "AddTag" } else { "RemoveTag" };
    Ok(wrap_with_change_history(
        &format!("{method} {clean_tag}"),
        &format!(
            "{resolve}local _cs = game:GetService(\"CollectionService\")\n_cs:{method}(inst, {tag_lit})"
        ),
    ))
}

pub fn build_get_tags_luau(path: &str) -> Result<String, String> {
    let resolve = build_resolve_instance_luau(path)?;
    Ok(format!(
        "{resolve}local _cs = game:GetService(\"CollectionService\")\n\
         local _http = game:GetService(\"HttpService\")\n\
         return _http:JSONEncode(_cs:GetTags(inst))"
    ))
}

pub fn parse_tags_luau_output(raw: &str) -> Vec<String> {
    let Some(slice) = extract_json_slice(raw, true) else {
        return Vec::new();
    };
    let mut tags: Vec<String> = serde_json::from_str::<Vec<String>>(slice).unwrap_or_default();
    tags.sort();
    tags.dedup();
    tags
}

fn renamed_instance_path(old_path: &str, new_name: &str) -> String {
    let clean = old_path.trim().strip_prefix("game.").unwrap_or(old_path.trim());
    match clean.rsplit_once('.') {
        Some((parent, _)) => format!("{parent}.{}", new_name.trim()),
        None => new_name.trim().to_string(),
    }
}

/// Inspecciona un nodo y, en modo `Edit`, lee también los tags de `CollectionService` (`$0`).
pub fn inspect_node_with_tags(
    studio_id: &str,
    datamodel_type: &str,
    path: &str,
) -> Result<RobloxNodeInspect, String> {
    let mut info = inspect_node(studio_id, path)?;
    if datamodel_type.eq_ignore_ascii_case("Edit")
        && let Ok(code) = build_get_tags_luau(&info.path)
        && let Ok(raw) = execute_edit_luau(studio_id, datamodel_type, &code)
    {
        info.tags = parse_tags_luau_output(&raw);
    }
    Ok(info)
}

/// Ejecuta un snippet Luau estrictamente en modo `Edit` vía `StudioMCP`.
pub fn execute_edit_luau(
    studio_id: &str,
    datamodel_type: &str,
    code: &str,
) -> Result<String, String> {
    if !datamodel_type.eq_ignore_ascii_case("Edit") {
        return Err("Edición directa deshabilitada en modo Play: cambia a Edit primero.".into());
    }
    with_session(|s| {
        s.call_tool_text(
            "execute_luau",
            json!({
                "studio_id": studio_id,
                "datamodel_type": "Edit",
                "code": code,
            }),
        )
    })
}

/// Actualiza directamente una propiedad permitida en Studio (`Edit`, `$0`) y re-inspecciona el nodo.
pub fn set_property(
    studio_id: &str,
    datamodel_type: &str,
    path: &str,
    prop: &str,
    value_raw: &str,
) -> Result<RobloxNodeInspect, String> {
    let code = build_set_property_luau(path, prop, value_raw)?;
    let _ = execute_edit_luau(studio_id, datamodel_type, &code)?;
    let next_path = if prop == "Name" {
        renamed_instance_path(path, value_raw)
    } else {
        path.to_string()
    };
    inspect_node_with_tags(studio_id, datamodel_type, &next_path)
}

/// Crea, actualiza o elimina (`value_raw: None`) un Attribute en Studio (`Edit`, `$0`).
pub fn set_attribute(
    studio_id: &str,
    datamodel_type: &str,
    path: &str,
    key: &str,
    value_raw: Option<&str>,
) -> Result<RobloxNodeInspect, String> {
    let code = build_set_attribute_luau(path, key, value_raw)?;
    let _ = execute_edit_luau(studio_id, datamodel_type, &code)?;
    inspect_node_with_tags(studio_id, datamodel_type, path)
}

/// Añade o quita un tag de `CollectionService` en Studio (`Edit`, `$0`).
pub fn set_tag(
    studio_id: &str,
    datamodel_type: &str,
    path: &str,
    tag: &str,
    add: bool,
) -> Result<RobloxNodeInspect, String> {
    let code = build_tag_luau(path, tag, add)?;
    let _ = execute_edit_luau(studio_id, datamodel_type, &code)?;
    inspect_node_with_tags(studio_id, datamodel_type, path)
}

/// Ejecuta un snippet Luau contra `Edit`, `Client` o `Server` sin requerir `ChangeHistoryService`.
pub fn execute_live_luau(
    studio_id: &str,
    datamodel_type: &str,
    code: &str,
) -> Result<String, String> {
    execute_live_luau_timeout(studio_id, datamodel_type, code, RPC_TIMEOUT)
}

pub fn execute_live_luau_timeout(
    studio_id: &str,
    datamodel_type: &str,
    code: &str,
    timeout: Duration,
) -> Result<String, String> {
    let dm = match datamodel_type.trim() {
        s if s.eq_ignore_ascii_case("Edit") => "Edit",
        s if s.eq_ignore_ascii_case("Client") => "Client",
        s if s.eq_ignore_ascii_case("Server") => "Server",
        other => {
            return Err(format!(
                "DataModel inválido `{other}` (esperado Edit, Client o Server)."
            ));
        }
    };
    with_session(|s| {
        s.call_tool_text_timeout(
            "execute_luau",
            json!({
                "studio_id": studio_id,
                "datamodel_type": dm,
                "code": code,
            }),
            timeout,
        )
    })
}

pub(super) fn resolve_studio_and_datamodel(
    studio_id: Option<&str>,
    preferred_dm: Option<&str>,
) -> Result<(String, String), String> {
    let explicit_id = studio_id.map(str::trim).filter(|s| !s.is_empty());
    let studios = list_studios().unwrap_or_default();
    if studios.is_empty() {
        // Si el caller ya conoce un `studio_id` válido (p. ej. de otro bridge MCP),
        // intenta consultar `get_studio_state` directamente antes de rendirse.
        if let Some(id) = explicit_id
            && let Ok((focused, available)) = get_studio_state(id)
        {
            let dm = preferred_dm
                .filter(|s| !s.trim().is_empty())
                .and_then(|want| available.iter().find(|a| a.eq_ignore_ascii_case(want)).cloned())
                .unwrap_or(focused);
            return Ok((id.to_string(), dm));
        }
        if crate::bridges::is_roblox_studio_running() {
            return Err(
                "Roblox Studio está abierto pero no respondió al bridge interno de StudioMCP (otro proceso StudioMCP puede tener el puerto/sesión exclusivo tras un restart). Usa `emit_luau_only: true` y ejecuta el snippet vía `roblox-studio::execute_luau`."
                    .into(),
            );
        }
        return Err("Roblox Studio no está abierto o conectado a StudioMCP.".into());
    }
    let chosen = explicit_id
        .and_then(|id| studios.iter().find(|s| s.id == id))
        .unwrap_or(&studios[0]);
    let (focused, available) = get_studio_state(&chosen.id)
        .unwrap_or_else(|_| (chosen.focused_datamodel.clone(), chosen.available_datamodels.clone()));
    let dm = preferred_dm
        .filter(|s| !s.trim().is_empty())
        .and_then(|want| available.iter().find(|a| a.eq_ignore_ascii_case(want)).cloned())
        .unwrap_or(focused);
    Ok((chosen.id.clone(), dm))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_luau_strings_and_builds_safe_direct_edit_snippets() {
        assert_eq!(escape_luau_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
        let prop_code = build_set_property_luau("Workspace.Bar\"1.Part", "Anchored", "true").unwrap();
        assert!(prop_code.contains("FindFirstChild(\"Bar\\\"1\")"));
        assert!(prop_code.contains("inst.Anchored = true"));
        assert!(build_set_property_luau("Workspace.Part", "Parent", "nil").is_err());

        let tr_code = build_set_property_luau("Workspace.Glass", "Transparency", "0.45").unwrap();
        assert!(tr_code.contains("inst.Transparency = 0.45"));

        let attr_add = build_set_attribute_luau("Workspace.Door", "Speed", Some("12.5")).unwrap();
        assert!(attr_add.contains("SetAttribute(\"Speed\", 12.5)"));
        let attr_del = build_set_attribute_luau("Workspace.Door", "Speed", None).unwrap();
        assert!(attr_del.contains("SetAttribute(\"Speed\", nil)"));

        let tag_add = build_tag_luau("Workspace.Door", "Interactable", true).unwrap();
        assert!(tag_add.contains("AddTag(inst, \"Interactable\")"));
        let tag_rm = build_tag_luau("Workspace.Door", "Interactable", false).unwrap();
        assert!(tag_rm.contains("RemoveTag(inst, \"Interactable\")"));

        assert_eq!(
            parse_tags_luau_output("Result: [\"Door\",\"Interactable\",\"Door\"]"),
            vec!["Door", "Interactable"]
        );
        assert_eq!(
            renamed_instance_path("Workspace.Zonas.OldBar", "NewBar"),
            "Workspace.Zonas.NewBar"
        );
        assert!(execute_edit_luau("id", "Client", "return 1").is_err());
        assert!(execute_live_luau("id", "BogusDM", "return 1").is_err());
    }
}
