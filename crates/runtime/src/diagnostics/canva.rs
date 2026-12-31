//! Known Canva contract errors. Inspect drafts locally and never rewrite or replay calls.
use super::HumanSummary;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CanvaIssue {
    Transaction,
    Operation,
    Notes,
    Cells,
    PageIndex,
    Locator,
    Text,
    PageId,
    Empty,
    Finalize,
    FolderDenied,
    Fill,
    Font,
    Title,
    Merge,
    MergeCount,
    Unbounded,
    Shortlink,
}

fn has_string(value: &Value, key: &str) -> bool {
    value[key].as_str().is_some_and(|s| !s.trim().is_empty())
}

/// Check known constraints of edit-design. The connector owns the full, evolving
/// operation schema. In particular, do not assume every operation targets an element.
pub(crate) fn validate(args: &Value) -> Result<(), CanvaIssue> {
    use CanvaIssue::*;
    if !has_string(args, "transaction_id") {
        return Err(Transaction);
    }
    let closing = match args.get("finalize").map(Value::as_str) {
        None | Some(Some("keep_open")) => false,
        Some(Some("commit" | "cancel")) => true,
        _ => return Err(Finalize),
    };
    let ops = match args.get("operations") {
        None => &[][..],
        Some(Value::Array(ops)) => ops.as_slice(),
        Some(_) => return Err(Operation),
    };
    if ops.is_empty() {
        return if closing { Ok(()) } else { Err(Empty) };
    }
    for op in ops {
        if [
            "font_id",
            "font_name",
            "font_family",
            "font_ref",
            "fontRef",
            "fontSize",
            "fontFamily",
            "font_size",
        ]
        .iter()
        .any(|key| op["formatting"].get(*key).is_some())
            || ["font_size", "fontSize", "font_family", "fontFamily", "font_name", "style"]
                .iter()
                .any(|key| op.get(*key).is_some())
        {
            return Err(Font);
        }
        if op.get("page_ids").is_some() {
            return Err(PageIndex);
        }
        match op["type"].as_str() {
            Some("update_fill" | "insert_fill")
                if !has_string(op, "locator_id")
                    || !has_string(op, "asset_id")
                    || !op["alt_text"].is_string()
                    || !matches!(op["asset_type"].as_str(), Some("image" | "video"))
                    || op.get("fill").is_some()
                    || op.get("element_id").is_some()
                    || op.get("formatting").is_some() =>
            {
                return Err(Fill);
            }
            Some("rename_design" | "rename_page" | "update_page_title") => return Err(Title),
            Some("update_title")
                if op.get("page_id").is_some()
                    || op.get("formatting").is_some()
                    || !op["title"].is_string() =>
            {
                return Err(Title);
            }
            Some("set_speaker_notes") => return Err(Notes),
            Some("set_sheet_range") => return Err(Cells),
            Some("replace_text") if op.get("formatting").is_some() => return Err(Operation),
            Some("replace_text" | "format_text") if !has_string(op, "locator_id") => {
                return Err(Locator);
            }
            Some("add_text") if !has_string(op, "page_id") => return Err(PageId),
            Some("replace_text" | "add_text") if !op["text"].is_string() => return Err(Text),
            Some(kind) if !kind.trim().is_empty() => {}
            _ => return Err(Operation),
        }
    }
    if args["page_index"].as_u64().unwrap_or_default() < 1 {
        return Err(PageIndex);
    }
    Ok(())
}

// The deployed merge endpoint currently rejects multiple operations even
// though the discovery schema exposes an array. Never split writes implicitly.
pub(crate) fn validate_merge(args: &Value, document_types: &Value) -> Result<(), CanvaIssue> {
    use CanvaIssue::*;
    let [op] = args["operations"].as_array().ok_or(Merge)?.as_slice() else {
        return Err(MergeCount);
    };
    let check_design = |v: &Value| {
        let id = v["design_id"]
            .as_str()
            .filter(|s| s.starts_with('D') && s.len() > 1)
            .ok_or(Merge)?;
        match document_types[id].as_str() {
            Some("unbounded" | "whiteboard") => Err(Unbounded),
            _ => Ok(()),
        }
    };
    let pages = |v: &Value| {
        v.as_array()
            .is_some_and(|a| !a.is_empty() && a.iter().all(|n| n.as_u64().is_some_and(|n| n > 0)))
    };
    let existing = match args["type"].as_str() {
        Some("modify_existing_design") => {
            check_design(args)?;
            true
        }
        Some("create_new_design")
            if has_string(args, "title") && args.get("design_id").is_none() =>
        {
            false
        }
        _ => return Err(Merge),
    };
    match op["type"].as_str() {
        Some("insert_pages")
            if op["source"]["type"] == "design"
                && op["source"].get("page_numbers").is_none_or(pages)
                && op.get("after_page_number").is_none_or(Value::is_u64) =>
        {
            check_design(&op["source"])
        }
        Some("move_pages")
            if existing
                && pages(&op["from_page_numbers"])
                && op["to_after_page_number"].is_u64() =>
        {
            Ok(())
        }
        Some("delete_pages") if existing && pages(&op["page_numbers"]) => Ok(()),
        _ => Err(Merge),
    }
}

// Diagnostic excerpts may end halfway through the first operation. Match only
// a complete discriminator value, never a stray mention in the user's content.
fn mentions_type(args: &str, kind: &str) -> bool {
    args.split(r#""type""#).skip(1).any(|tail| {
        tail.trim_start()
            .strip_prefix(':')
            .and_then(|s| s.trim_start().strip_prefix('"'))
            .and_then(|s| s.strip_prefix(kind))
            .is_some_and(|s| s.starts_with('"'))
    })
}

pub(crate) fn detect(tool: &str, cause: &str, args: Option<&str>) -> Option<CanvaIssue> {
    use CanvaIssue::*;
    let name = tool
        .strip_prefix("canva/")
        .or_else(|| tool.strip_prefix("mcp__canva__"))
        .or_else(|| tool.strip_prefix("codex_apps/canva_"))
        .or_else(|| tool.strip_prefix("codex_apps/canva."))
        .or_else(|| tool.strip_prefix("mcp__codex_apps__canva_"))?;
    if matches!(name, "move-item-to-folder" | "move_item_to_folder") {
        return cause
            .contains("not allowed to access this folder")
            .then_some(FolderDenied);
    }
    if matches!(name, "merge-designs" | "merge_designs") {
        return if cause.contains("only a single operation") {
            Some(MergeCount)
        } else if cause.contains("unsupported document type: unbounded") {
            Some(Unbounded)
        } else {
            None
        };
    }
    if matches!(name, "resolve-shortlink" | "resolve_shortlink")
        && cause.contains("shortlink not found")
    {
        return Some(Shortlink);
    }
    if !matches!(name, "edit-design" | "edit_design") {
        return None;
    }
    if cause.contains("page_index") && cause.contains("is required when applying edit operations") {
        return Some(PageIndex);
    }
    if cause.contains("nothing to do") && cause.contains("operations") {
        return Some(Empty);
    }
    let discriminator = cause.contains("invalid discriminator");
    let schema = cause.contains("connector schema validation");
    if !schema
        && !discriminator
        && !cause.contains("-32602")
        && !cause.contains("input validation error")
    {
        return None;
    }
    let args = args.unwrap_or_default();
    let cause_lower = cause.to_ascii_lowercase();
    if cause_lower.contains(".formatting.font")
        || cause_lower.contains("].font_size")
        || cause_lower.contains("].style")
    {
        Some(Font)
    } else if mentions_type(args, "update_fill")
        || mentions_type(args, "insert_fill")
        || cause.contains("].asset_id")
        || cause.contains("].asset_type")
    {
        Some(Fill)
    } else if cause.contains("update_title")
        || mentions_type(args, "update_title")
        || mentions_type(args, "rename_design")
        || mentions_type(args, "rename_page")
        || mentions_type(args, "update_page_title")
    {
        Some(Title)
    } else if cause.contains("].locator_id") {
        Some(Locator)
    } else if cause.contains("].page_id") {
        Some(PageId)
    } else if cause.contains("].text") {
        Some(Text)
    } else if mentions_type(args, "set_speaker_notes") || cause.contains("set_speaker_notes") {
        Some(Notes)
    } else if mentions_type(args, "set_sheet_range") || cause.contains("set_sheet_range") {
        Some(Cells)
    } else if discriminator || schema {
        Some(Operation)
    } else {
        None
    }
}

impl CanvaIssue {
    pub(crate) fn summary(self) -> HumanSummary {
        let (tag, title, hint) = match self {
            Self::Fill => (
                "Canva · Relleno",
                "El reemplazo de imagen o video no es válido",
                "Usa page_index desde 1 y los campos locator_id, asset_type (image o video), asset_id y alt_text dentro de update_fill. Verifica el recurso y el localizador en el borrador.",
            ),
            Self::Font => (
                "Canva · Fuente",
                "Canva rechazó el campo de fuente o estilo",
                "No pruebes variantes de font_id, font_name, font_family, font_ref, fontFamily, fontSize ni style/font_size en la raíz. Usa formatting solo en format_text según el esquema activo; si no admite esa fuente, conserva el original.",
            ),
            Self::Title => (
                "Canva · Título",
                "El cambio de título no es válido",
                "Usa update_title con title, sin page_id. Verifica page_index desde 1 en la raíz de edit-design.",
            ),
            Self::Merge => (
                "Canva · Páginas",
                "Revisa los campos de merge-designs",
                "Para crear usa title e insert_pages. Para modificar usa design_id. Verifica los diseños, las páginas desde 1 y la posición de inserción desde 0.",
            ),
            Self::MergeCount => (
                "Canva · Páginas",
                "El servidor admite una operación por solicitud",
                "Agrupa páginas del mismo diseño en source.page_numbers de insert_pages. Verifica el resultado y la numeración antes de cada operación adicional autorizada.",
            ),
            Self::Unbounded => (
                "Canva · Formato",
                "No se puede combinar una pizarra sin páginas",
                "Verifica el tipo de origen y destino. Usa diseños paginados compatibles. No vuelvas a enviar la misma combinación.",
            ),
            Self::Shortlink => (
                "Canva · Enlace",
                "Canva no reconoce el enlace corto",
                "Verifica el enlace original y la cuenta. Si tienes un enlace directo de diseño, usa su design_id con read-design.",
            ),
            Self::Transaction => (
                "Canva · Transacción",
                "Falta la transacción de edición",
                "Abre el diseño con read-design y open_transaction. Usa el transaction_id vigente del diseño correcto.",
            ),
            Self::Operation => (
                "Canva · Operación",
                "La operación de edición no es válida",
                "Consulta el esquema actual de edit-design y verifica el tipo y los campos de cada operación antes de editar.",
            ),
            Self::Notes => (
                "Canva · Notas",
                "edit-design no admite set_speaker_notes",
                "Consulta replace_speaker_notes en el esquema actual. Verifica la página y las notas del borrador antes de reemplazarlas.",
            ),
            Self::Cells => (
                "Canva · Celdas",
                "edit-design no admite set_sheet_range",
                "Comprueba las operaciones de la hoja. Usa una operación admitida o la interfaz autorizada y verifica las celdas antes de repetir la edición.",
            ),
            Self::PageIndex => (
                "Canva · Página",
                "Falta un número de página válido",
                "Verifica la página en read-design. Envía page_index desde 1 en la raíz de edit-design junto a operations.",
            ),
            Self::Locator => (
                "Canva · Elemento",
                "Falta el localizador del elemento de texto",
                "Lee el borrador con read-design y transaction_id. Usa su locator_id en lugar de element_id para replace_text o format_text. Incluye text en replace_text.",
            ),
            Self::Text => (
                "Canva · Texto",
                "Falta el campo text en la operación",
                "Verifica el texto del borrador y proporciona text. Para búsquedas revisa el esquema de find_and_replace_text.",
            ),
            Self::PageId => (
                "Canva · Página",
                "Falta el identificador de página en la operación",
                "Consulta read-design con transaction_id. Usa el page_id vigente dentro de add_text y el page_index correspondiente en la raíz.",
            ),
            Self::Empty => (
                "Canva · Borrador",
                "No hay operaciones para aplicar",
                "Para inspeccionar el borrador usa read-design con transaction_id. No envíes una edición vacía ni guardes o descartes cambios para probar la conexión.",
            ),
            Self::Finalize => (
                "Canva · Borrador",
                "El valor de finalize no es válido",
                "Usa keep_open para editar y read-design para verificar. Reserva commit o cancel para el cierre autorizado.",
            ),
            Self::FolderDenied => (
                "Canva · Permisos",
                "Canva denegó el acceso a la carpeta de destino",
                "Detén los movimientos a esa carpeta. Verifica la cuenta, el equipo, el acceso de escritura y la ubicación actual del archivo antes de volver a moverlo.",
            ),
        };
        HumanSummary {
            tag,
            title: title.into(),
            hint,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CanvaIssue::*, *};
    use serde_json::json;

    #[test]
    fn reject_invalid_edits_including_later_operations() {
        let mut args = json!({"transaction_id":"tx", "page_index":1});
        for (ops, issue) in [
            (json!([{"type":"set_speaker_notes"}]), Notes),
            (json!([{"type":"set_sheet_range"}]), Cells),
            (
                json!([{"type":"replace_text","element_id":"e","find_text":"old","replace_text":"new"}]),
                Locator,
            ),
            (json!([{"type":"format_text","element_id":"e"}]), Locator),
            (
                json!([{"type":"replace_text","locator_id":"e","replace_text":"new"}]),
                Text,
            ),
            (
                json!([{"type":"update_title","title":"t"},{"type":"add_text","text":"a"}]),
                PageId,
            ),
            (json!([]), Empty),
            (json!([{}]), Operation),
        ] {
            args["operations"] = ops;
            assert_eq!(validate(&args), Err(issue));
        }
        args["operations"] = json!([{"type":"replace_text","locator_id":"e","text":"a"}]);
        assert_eq!(validate(&args), Ok(()));
        args["page_index"] = json!(0);
        assert_eq!(validate(&args), Err(PageIndex));
        args.as_object_mut().unwrap().remove("page_index");
        assert_eq!(validate(&args), Err(PageIndex));
    }

    #[test]
    fn distinguish_inspection_from_finalization_and_valid_edits() {
        let mut args = json!({"transaction_id":"tx","operations":[],"finalize":"keep_open"});
        assert_eq!(validate(&args), Err(Empty));
        args["finalize"] = json!("commit");
        assert_eq!(validate(&args), Ok(()));
        assert_eq!(
            validate(&json!({"transaction_id":"tx","finalize":"cancel"})),
            Ok(())
        );
        args["finalize"] = json!("save");
        assert_eq!(validate(&args), Err(Finalize));
        assert_eq!(validate(&json!({"finalize":"cancel"})), Err(Transaction));
        assert_eq!(
            validate(&json!({"transaction_id":"tx","page_index":2,"operations":[
                {"type":"update_title","title":"a"},
                {"type":"add_text","page_id":"p","text":"b"},
                {"type":"format_text","locator_id":"p-e","formatting":{"bold":true}},
                {"type":"replace_speaker_notes","page_id":"p","notes":"set_speaker_notes"}
            ]})),
            Ok(())
        );
    }

    #[test]
    fn recover_from_truncated_diagnostics_without_copying_content() {
        let invalid = "mcp error -32602: invalid discriminator value";
        let args = Some(r#"{"operations":[{"type": "set_speaker_notes","notes":"private…"#);
        let issue = detect("canva/edit-design", invalid, args).unwrap();
        assert_eq!(issue, Notes);
        assert!(!issue.summary().hint.contains("private"));
        assert_eq!(detect("other/edit-design", invalid, args), None);
        assert_eq!(
            detect("canva/edit-design", "authentication failed", args),
            None
        );
        assert_eq!(
            detect(
                "canva/edit_design",
                invalid,
                Some(r#"{"text":"set_speaker_notes"}"#)
            ),
            Some(Operation)
        );
        let denied = "not allowed to access this folder (request id: private)";
        assert_eq!(
            detect("codex_apps/canva_move_item_to_folder", denied, None),
            Some(FolderDenied)
        );
        assert_eq!(detect("canva/edit-design", denied, None), None);
    }
}

#[cfg(test)]
mod reported_cases {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_fill_font_and_page_title() {
        use CanvaIssue::*;
        let check = |op| validate(&json!({"transaction_id":"t","page_index":1,"operations":[op]}));
        assert_eq!(
            check(json!({"type":"update_fill","element_id":"e","fill":{"media_id":"m"}})),
            Err(Fill)
        );
        let mut fill = json!({"type":"update_fill","locator_id":"l","asset_type":"video","asset_id":"a"});
        assert_eq!(check(fill.clone()), Err(Fill));
        fill["alt_text"] = json!("Sample");
        assert!(check(fill).is_ok());
        for field in [
            "font_id",
            "font_name",
            "font_family",
            "font_ref",
            "fontRef",
            "fontSize",
            "fontFamily",
            "font_size",
        ] {
            assert_eq!(
                check(json!({"type":"format_text","locator_id":"l","formatting":{(field):"x"}})),
                Err(Font)
            );
        }
        assert_eq!(
            check(json!({"type":"format_text","locator_id":"l","style":"bold"})),
            Err(Font)
        );
        assert_eq!(
            check(json!({"type":"format_text","locator_id":"l","font_size":24})),
            Err(Font)
        );
        assert_eq!(
            check(json!({"type":"replace_text","locator_id":"l","text":"hi","formatting":{"bold":true}})),
            Err(Operation)
        );
        assert_eq!(
            check(json!({"type":"format_text","locator_id":"l","page_ids":["p1"]})),
            Err(PageIndex)
        );
        assert_eq!(
            check(json!({"type":"insert_fill","locator_id":"l"})),
            Err(Fill)
        );
        for op in ["rename_design", "rename_page", "update_page_title", "update_title"] {
            assert_eq!(
                check(json!({"type":op,"page_id":"p","title":"Example"})),
                Err(Title)
            );
        }
        assert_eq!(
            detect(
                "codex_apps/canva.edit-design",
                "Parameters failed connector schema validation: operations[0].formatting.fontSize [additionalProperties]",
                None
            ),
            Some(Font)
        );
        assert_eq!(
            detect(
                "codex_apps/canva.edit-design",
                "Parameters failed connector schema validation: operations[0].type [const]: Value must equal 'update_title'",
                Some(r#"{"operations":[{"type":"rename_design","title":"Feb"}]}"#)
            ),
            Some(Title)
        );
        assert!(check(json!({"type":"update_title","title":"Example"})).is_ok());
    }

    #[test]
    fn validates_merge_without_sending_or_splitting() {
        use CanvaIssue::*;
        let op = json!({"type":"insert_pages","source":{"type":"design","design_id":"Dsrc","page_numbers":[1,3]}});
        let mut args =
            json!({"type":"modify_existing_design","design_id":"Ddst","operations":[op]});
        assert_eq!(validate_merge(&args, &Value::Null), Ok(()));
        for id in ["Dsrc", "Ddst"] {
            assert_eq!(
                validate_merge(&args, &json!({(id):"unbounded"})),
                Err(Unbounded)
            );
        }
        args["operations"] = json!([op, op]);
        assert_eq!(validate_merge(&args, &Value::Null), Err(MergeCount));
        args["operations"] = json!([{"type":"delete_pages","page_numbers":[0]}]);
        assert_eq!(validate_merge(&args, &Value::Null), Err(Merge));
    }
}
