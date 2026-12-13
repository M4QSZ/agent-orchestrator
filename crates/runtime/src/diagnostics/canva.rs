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
        match op["type"].as_str() {
            Some("set_speaker_notes") => return Err(Notes),
            Some("set_sheet_range") => return Err(Cells),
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
    if !discriminator && !cause.contains("-32602") && !cause.contains("input validation error") {
        return None;
    }
    let args = args.unwrap_or_default();
    if cause.contains("].locator_id") {
        Some(Locator)
    } else if cause.contains("].page_id") {
        Some(PageId)
    } else if cause.contains("].text") {
        Some(Text)
    } else if mentions_type(args, "set_speaker_notes") || cause.contains("set_speaker_notes") {
        Some(Notes)
    } else if mentions_type(args, "set_sheet_range") || cause.contains("set_sheet_range") {
        Some(Cells)
    } else if discriminator {
        Some(Operation)
    } else {
        None
    }
}

impl CanvaIssue {
    pub(crate) fn summary(self) -> HumanSummary {
        let (tag, title, hint) = match self {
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
