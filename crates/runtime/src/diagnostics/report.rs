//! Resúmenes legibles en español y formato compacto deduplicado para portapapeles.

use super::{Category, Entry, FailureKind, classify_failure, redact_secrets};

/// Resumen comprensible de un fallo para mostrar en tarjetas de la interfaz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HumanSummary {
    pub tag: &'static str,
    pub title: String,
    pub hint: &'static str,
}

fn clip_str(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (i, ch) in text.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// Elimina páginas HTML extensas y espacios redundantes para mantener bajos los tokens y legible la UI.
pub fn sanitize_error_snippet(raw: &str, max_chars: usize) -> String {
    let mut redacted = redact_secrets(raw);
    // El puntero cambia entre intentos del mismo fallo de macOS. Conservar la
    // ruta y el código de la causa en el resumen, y el mensaje íntegro en Entry.
    if redacted.starts_with("Computer Use server error ")
        && let Some((prefix, rest)) = redacted.split_once("NSUnderlyingError=0x")
        && let Some((pointer, cause)) = rest.split_once(" {Error Domain=")
        && !pointer.is_empty()
        && pointer.bytes().all(|b| b.is_ascii_hexdigit())
    {
        redacted = format!("{prefix}NSUnderlyingError={{Error Domain={cause}");
    }
    let lower = redacted.to_ascii_lowercase();
    let trimmed = if let Some(idx) = lower.find("<!doctype").or_else(|| lower.find("<html")) {
        let prefix = redacted[..idx].trim();
        if prefix.is_empty() {
            "[HTML omitido]".to_string()
        } else {
            format!("{prefix} [HTML omitido]")
        }
    } else {
        redacted
    };
    let collapsed = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > max_chars && collapsed.starts_with("[Subagente:") {
        let header_end = collapsed.find(']').map(|i| i + 1);
        let tail_marker = ["[Error:", "[Timeout tras", "[Subagente detenido", "[Salida sin éxito"]
            .iter()
            .filter_map(|m| collapsed.find(m))
            .min();
        if let (Some(h_end), Some(m_idx)) = (header_end, tail_marker)
            && m_idx >= h_end
            && m_idx + 1 > max_chars / 2
        {
            let head = &collapsed[..h_end];
            let compact_head = if head.chars().count() > max_chars / 2 {
                if let Some(dot) = head.find(" · ") {
                    format!("{}]", &head[..dot])
                } else {
                    format!("{}]", clip_str(&head[..head.len().saturating_sub(1)], max_chars / 2))
                }
            } else {
                head.to_string()
            };
            let cause = &collapsed[m_idx..];
            let combined = format!("{compact_head} {cause}");
            return clip_str(&combined, max_chars);
        }
    }
    clip_str(&collapsed, max_chars)
}

/// Genera un resumen claro en español para entender de un vistazo el motivo de cada error.
pub fn humanize_entry(entry: &Entry) -> HumanSummary {
    let msg_low = entry.message.to_ascii_lowercase();
    // A platform restriction cannot be resolved by loosening Cockpit permissions.
    if entry.tool.as_deref() == Some("cua_repl/js")
        && msg_low.contains("computer use is not allowed to use the app")
    {
        return HumanSummary {
            tag: "Computer Use · Restricción",
            title: "Computer Use restringe el acceso a esta aplicación".into(),
            hint: "Respeta el bloqueo de la app. Cambiar los permisos de Cockpit no habilita ese acceso.",
        };
    }
    match entry.category {
        Category::Delegation => {
            if msg_low.contains("requires approval") || msg_low.contains("approval policy") {
                HumanSummary {
                    tag: "Delegación",
                    title: "Subagente bloqueado por política de permisos".into(),
                    hint: "Activa el modo Coordinador para permitir que el motor delegue subagentes.",
                }
            } else if msg_low.contains("timeout") || msg_low.contains("límite de tiempo") {
                HumanSummary {
                    tag: "Delegación · Timeout",
                    title: "El subagente superó el tiempo límite".into(),
                    hint: "Usa background: true (hasta 1200s) o divide la subtarea en pasos más cortos.",
                }
            } else {
                match classify_failure(&entry.message) {
                    FailureKind::Quota => HumanSummary {
                        tag: "Delegación · Cuota",
                        title: "El subagente alcanzó su límite de uso".into(),
                        hint: "Espera el reinicio de cuota del motor destino o delega a otro motor disponible.",
                    },
                    FailureKind::Credits => HumanSummary {
                        tag: "Delegación · Créditos",
                        title: "El subagente no tiene créditos suficientes".into(),
                        hint: "Cambia a un modelo gratis o revisa el saldo de la cuenta destino.",
                    },
                    FailureKind::Access => HumanSummary {
                        tag: "Delegación · Auth",
                        title: "Sesión rechazada en el motor del subagente".into(),
                        hint: "Vuelve a iniciar sesión en Cuentas para ese motor.",
                    },
                    _ => HumanSummary {
                        tag: "Delegación",
                        title: "Falló la llamada al subagente".into(),
                        hint: "Verifica si el motor destino tiene cuota disponible y sesión activa.",
                    },
                }
            }
        }
        Category::Permission => HumanSummary {
            tag: "Permisos",
            title: "Comando bloqueado por el perfil de permisos".into(),
            hint: "Si confías en la tarea, cambia el perfil de permisos; si no, ignóralo.",
        },
        Category::Supabase => {
            if msg_low.contains("supabase_read_only_user")
                || (msg_low.contains("28p01") && msg_low.contains("password authentication failed"))
            {
                HumanSummary {
                    tag: "Supabase · DB Auth",
                    title: "Error de autenticación interna de Postgres en Supabase (28P01)".into(),
                    hint: "Reinicia la base de datos en Supabase Dashboard (Project Settings -> General -> Restart database) o refresca el token/OAuth del puente.",
                }
            } else {
                HumanSummary {
                    tag: "Supabase",
                    title: "Error en el puente o consulta de Supabase".into(),
                    hint: "Revisa el token, el proyecto activo o el estado del puente MCP de Supabase.",
                }
            }
        }
        Category::Agent => humanize_agent_failure(entry, &msg_low),
    }
}

fn humanize_agent_failure(entry: &Entry, msg_low: &str) -> HumanSummary {
    if msg_low.contains("not supported when using codex with a chatgpt account") {
        return HumanSummary {
            tag: "Codex · Modelo",
            title: "Codex rechazó el modelo para esta cuenta de ChatGPT".into(),
            hint: "Actualiza los modelos en Cuentas y selecciona otro modelo disponible antes de reintentar.",
        };
    }
    if msg_low.contains("resource not accessible by personal access token") {
        return HumanSummary {
            tag: "GitHub · Permisos",
            title: "GitHub denegó la operación al token del puente".into(),
            hint: "Verifica el acceso al repositorio. Para subir archivos, revisa el permiso Contents de escritura.",
        };
    }
    let tool = entry.tool.as_deref().unwrap_or_default().to_ascii_lowercase();
    if tool == "github/list_releases" && msg_low.contains("404")
        && (msg_low.contains("/releases") || msg_low.contains("not found"))
    {
        return HumanSummary {
            tag: "GitHub · Versiones",
            title: "GitHub no encontró las versiones con la sesión del puente".into(),
            hint: "Un repositorio privado puede devolver 404 sin acceso. Comprueba la cuenta y el repositorio. Para Cockpit Suite usa cockpit_suite_releases con la sesión local de GitHub CLI.",
        };
    }
    if matches!(tool.as_str(), "cockpit/pc_ui_tree" | "cockpit/pc_act")
        && msg_low.starts_with("macos denegó")
        && (msg_low.contains("(-25211)") || msg_low.contains("(-1743)"))
    {
        return HumanSummary {
            tag: "macOS · Permisos",
            title: "macOS bloqueó el acceso a la ventana".into(),
            hint: "Revisa Privacidad y seguridad en Ajustes del Sistema. El código -25211 indica Accesibilidad y -1743 indica Automatización de System Events.",
        };
    }
    if matches!(tool.as_str(), "canva/edit-design" | "canva/edit_design")
        && (msg_low.contains("invalid discriminator") || msg_low.contains("-32602"))
        && (msg_low.contains("set_sheet_range")
            || entry.arguments.as_deref().is_some_and(|args| {
                args.split_whitespace().collect::<String>().contains(r#""type":"set_sheet_range""#)
            }))
    {
        return HumanSummary {
            tag: "Canva · Celdas",
            title: "edit-design no admite set_sheet_range".into(),
            hint: "Comprueba las operaciones de la hoja. Usa una operación admitida o la interfaz autorizada y verifica las celdas antes de repetir la edición.",
        };
    }
    if tool == "cua_repl/js" {
        if msg_low.contains("windows getapp requires") && msg_low.contains("windowid") {
            return HumanSummary {
                tag: "Computer Use · Ventana",
                title: "Windows necesita el identificador de la ventana".into(),
                hint: "Busca la ventana con listApps() o listWindows() y usa cua.getApp({ windowId }) con el identificador actual.",
            };
        }
        if msg_low.contains("native pipe is unavailable") || msg_low.contains("failed to connect native pipe") {
            return HumanSummary {
                tag: "Computer Use · Canal nativo",
                title: "El canal de escritorio de Windows no está disponible".into(),
                hint: "Recupera la sesión una vez. Si sigue sin conectar, consulta el estado con pc_ui_tree en una app permitida. No repitas clics ni escrituras.",
            };
        }
        if msg_low.contains("transport closed") {
            return HumanSummary {
                tag: "Computer Use · Conexión",
                title: "Se interrumpió la conexión con Computer Use".into(),
                hint: "Recupera la sesión y localiza la app y sus controles. Verifica el resultado antes de repetir clics o escrituras.",
            };
        }
        if msg_low.ends_with("computer use server error -10005: app quit")
            && entry.arguments.as_deref().is_some_and(|args| {
                let code = args.to_ascii_lowercase().replace([' ', '\'', '"', '\\'], "");
                code.split_once(".presskey(super+q)").is_some_and(|(_, after)| {
                    after.contains(".getaxstate(") || after.contains(".getstate(")
                })
            })
        {
            return HumanSummary {
                tag: "Computer Use · Cierre",
                title: "Se consultó el estado después de cerrar la aplicación".into(),
                hint: "Termina la llamada al cerrar la app. Si vuelve a abrirse, obtén una instancia nueva antes de consultar sus controles.",
            };
        }
        if msg_low.contains("input_required did not complete within")
            && msg_low.contains("mrtr rounds")
        {
            return HumanSummary {
                tag: "Computer Use · Interacción",
                title: "La herramienta agotó los intercambios de una llamada".into(),
                hint: "Consulta el estado actual y continúa con una acción por llamada. Verifica los efectos antes de repetir clics.",
            };
        }
        if msg_low.contains("cua.computer.launch_app is not a function") {
            return HumanSummary {
                tag: "Computer Use · API",
                title: "El puente no ofrece cua.computer.launch_app".into(),
                hint: "Usa cua.getApp para localizar la app y consulta las operaciones disponibles en la sesión.",
            };
        }
        if msg_low.contains("js execution timed out; kernel reset") {
            return HumanSummary {
                tag: "Computer Use · Sesión",
                title: "Se agotó el tiempo y se reinició el entorno JavaScript".into(),
                hint: "Vuelve a conectar con la app y consulta su estado antes de repetir una acción. Las variables anteriores ya no existen.",
            };
        }
        if msg_low.contains("screencapturekit.scstreamerrordomain code=-3811") {
            return HumanSummary {
                tag: "Computer Use · Captura",
                title: "macOS no pudo iniciar la captura de pantalla".into(),
                hint: "Continúa solo con el árbol de accesibilidad. Evita solicitar otra captura durante esta operación.",
            };
        }
        if msg_low.contains("nsosstatuserrordomain code=-600 ")
            || msg_low.contains("procnotfound")
            || msg_low.ends_with("computer use server error -10005: app quit")
        {
            return HumanSummary {
                tag: "Computer Use · Proceso",
                title: "La instancia de la app ya no está disponible".into(),
                hint: "Comprueba si la app sigue abierta. Tras reiniciarla, vuelve a localizar la ventana y sus controles antes de hacer clic.",
            };
        }
    }
    if tool.contains("chrome-devtools") || tool.contains("chrome_devtools") || tool.contains("playwright") {
        if msg_low.contains("could not connect to chrome") {
            return HumanSummary {
                tag: "Navegador · Conexión",
                title: "El puente no pudo conectarse a Chrome".into(),
                hint: "Acepta la depuración remota en Chrome o abre Chrome Trabajo desde Puentes MCP.",
            };
        }
        if msg_low.contains("did not become interactive")
            || (msg_low.contains("element uid") && msg_low.contains("not found"))
            || (tool.ends_with("wait_for") && msg_low.contains("timed out") && msg_low.contains("text matching"))
        {
            return HumanSummary {
                tag: "Navegador · Elemento",
                title: "El elemento no apareció o no estaba disponible".into(),
                hint: "Comprueba la pestaña, actualiza la captura del DOM y usa el identificador o texto actual del elemento.",
            };
        }
    }
    match classify_failure(&entry.message) {
        FailureKind::Region => HumanSummary {
            tag: "Región / VPN",
            title: "Servicio bloqueado por región o país".into(),
            hint: "Conecta Proton VPN (Solo App) a un país admitido y reintenta.",
        },
        FailureKind::Credits => HumanSummary {
            tag: "Sin créditos",
            title: "Cuenta sin saldo o plan inactivo".into(),
            hint: "Cambia a un modelo gratis o revisa la suscripción de esta cuenta.",
        },
        FailureKind::Quota => HumanSummary {
            tag: "Límite / Cuota",
            title: "Límite temporal de uso alcanzado".into(),
            hint: "Espera el reinicio de cuota o cambia temporalmente a otro motor.",
        },
        FailureKind::Context => HumanSummary {
            tag: "Contexto lleno",
            title: "El historial superó el tamaño máximo de contexto".into(),
            hint: "Compacta el chat o abre una conversación nueva.",
        },
        FailureKind::Access => {
            if msg_low.contains("403") || msg_low.contains("cloudflare") || msg_low.contains("<html") {
                HumanSummary {
                    tag: "403 / Bloqueo",
                    title: "El servidor rechazó la petición (HTTP 403)".into(),
                    hint: "Suele ser Cloudflare, IP bloqueada o VPN. Prueba activar/cambiar VPN o reintentar.",
                }
            } else {
                HumanSummary {
                    tag: "Sesión / Auth",
                    title: "Credencial o sesión rechazada (401/Auth)".into(),
                    hint: "Vuelve a iniciar sesión en el panel de Cuentas para este motor.",
                }
            }
        }
        FailureKind::Interrupted => HumanSummary {
            tag: "Interrumpido",
            title: "Se cerró la app o la PC mientras respondía".into(),
            hint: "Escribe o reanuda el chat para continuar donde quedó.",
        },
        FailureKind::Other => humanize_other_failure(entry, msg_low),
    }
}

fn humanize_other_failure(entry: &Entry, msg_low: &str) -> HumanSummary {
    if msg_low.contains("edit datamodel is not available in play mode")
        || (msg_low.contains("play mode")
            && entry.tool.as_deref().is_some_and(|t| t.contains("roblox")))
    {
        return HumanSummary {
            tag: "Roblox · Play",
            title: "Roblox Studio está en modo Play (no permite editar)".into(),
            hint: "Detén el Playtest (Stop) en Roblox Studio antes de ejecutar cambios en modo Edit.",
        };
    }
    if (msg_low.contains("server datamodel is not available in edit mode")
        || msg_low.contains("client datamodel is not available in edit mode"))
        && entry
            .tool
            .as_deref()
            .is_none_or(|t| t.contains("roblox"))
    {
        return HumanSummary {
            tag: "Roblox · Edit",
            title: "Roblox Studio está en modo Edit (Client/Server solo existen en Play)".into(),
            hint: "Usa `datamodel_type:\"Edit\"` en modo Edit, o inicia Playtest antes de consultar `Client`/`Server`.",
        };
    }
    if msg_low.contains("not inside a directory approved for uploads") {
        return HumanSummary {
            tag: "Roblox · Open Cloud",
            title: "Carpeta no aprobada para subir archivos en Roblox Studio".into(),
            hint: "Añade esa carpeta en Roblox Studio -> Assistant MCP Permissions (directorios aprobados para uploads).",
        };
    }
    if msg_low.contains("studio_id") && msg_low.contains("not connected") {
        return HumanSummary {
            tag: "Roblox · Sesión",
            title: "La instancia de Roblox Studio se desconectó o recargó".into(),
            hint: "Confirma que el place siga abierto en Studio; la IA debe refrescar con `list_roblox_studios`.",
        };
    }
    if (msg_low.contains("open cloud")
        || msg_low.contains("assistant mcp permissions")
        || (msg_low.contains("scope") && msg_low.contains("has not been granted")))
        && entry
            .tool
            .as_deref()
            .is_none_or(|t| t.contains("roblox") || t.contains("open_cloud"))
    {
        return HumanSummary {
            tag: "Roblox · Open Cloud",
            title: "Faltan permisos Open Cloud en Roblox Studio".into(),
            hint: "Activa los scopes requeridos en Roblox Studio -> Assistant MCP Permissions (o usa herramientas locales Edit/execute_luau).",
        };
    }
    if (msg_low.contains("no page found")
        || msg_low.contains("no page selected")
        || (msg_low.contains("pageid") && msg_low.contains("expected number")))
        && entry
            .tool
            .as_deref()
            .is_none_or(|t| t.contains("chrome-devtools") || t.contains("browser"))
    {
        return HumanSummary {
            tag: "Navegador · Pestaña",
            title: "Chrome DevTools no encontró la pestaña indicada (`pageId`)".into(),
            hint: "Usa `new_page(url)` o llama `list_pages` primero; Cockpit desactiva `pageIdRouting` para evitar este fallo.",
        };
    }
    if msg_low.contains("access denied: path")
        && entry
            .tool
            .as_deref()
            .is_none_or(|t| t.contains("chrome-devtools") || t.contains("browser"))
    {
        return HumanSummary {
            tag: "Navegador · Rutas",
            title: "Chrome DevTools bloqueó el acceso a un archivo local".into(),
            hint: "Sincroniza el puente `chrome-devtools` con `--allow-unrestricted-paths` para permitir adjuntos y capturas.",
        };
    }
    if msg_low.contains("unable to parse range") || msg_low.contains("exceeds grid limits") {
        return HumanSummary {
            tag: "Google Sheets · Rango",
            title: "Pestaña o rango A1 inexistente en Google Sheets".into(),
            hint: "Lista primero los nombres reales de las pestañas del spreadsheet antes de leer o buscar filas.",
        };
    }
    if (msg_low.contains("ffprobe no disponible") || msg_low.contains("ffmpeg no disponible"))
        && entry
            .tool
            .as_deref()
            .is_none_or(|t| t.contains("video") || t.contains("roblox") || t.contains("media"))
    {
        return HumanSummary {
            tag: "FFmpeg",
            title: "FFmpeg / ffprobe no está instalado o no está en PATH".into(),
            hint: "Instala FFmpeg (`brew install ffmpeg` en macOS, `winget install Gyan.FFmpeg` en Windows, `sudo apt install ffmpeg` en Linux).",
        };
    }
    const NET_MARKERS: &[&str] = &[
        "timeout",
        "timed out",
        "reconnecting",
        "connection reset",
        "connection refused",
        "broken pipe",
        "unexpected eof",
        "dns",
        "network",
    ];
    if NET_MARKERS.iter().any(|m| msg_low.contains(m)) {
        HumanSummary {
            tag: "Red / Conexión",
            title: "Se cortó la conexión o expiró el tiempo de espera".into(),
            hint: "Revisa tu conexión/VPN y vuelve a intentar.",
        }
    } else if let Some(tool) = entry.tool.as_deref().filter(|t| !t.trim().is_empty()) {
        let short_tool = tool.rsplit('/').next().unwrap_or(tool);
        HumanSummary {
            tag: "Herramienta",
            title: format!("Falló la herramienta `{short_tool}`"),
            hint: "Verifica que el puente MCP o programa externo esté abierto y conectado.",
        }
    } else if msg_low.contains("sin completar la respuesta") {
        HumanSummary {
            tag: "Sin respuesta",
            title: "El motor terminó sin devolver respuesta".into(),
            hint: "Reintenta el turno o expande el detalle técnico para ver el código de salida.",
        }
    } else {
        HumanSummary {
            tag: "Fallo CLI",
            title: "El motor devolvió un error técnico".into(),
            hint: "Expande para ver el detalle técnico o copia el reporte compacto.",
        }
    }
}

/// Genera un reporte compacto y deduplicado optimizado para gastar pocos tokens al pegarlo en una IA.
pub fn format_compact_report(entries: &[Entry]) -> String {
    if entries.is_empty() {
        return "### Cockpit · Detector de bugs\nSin errores registrados.\n".into();
    }
    struct Group<'a> {
        entry: &'a Entry,
        count: usize,
        clean_msg: String,
        tag: &'static str,
    }
    let mut groups: Vec<Group<'_>> = Vec::new();
    for entry in entries {
        let summary = humanize_entry(entry);
        let clean_msg = sanitize_error_snippet(&entry.message, 220);
        if let Some(existing) = groups.iter_mut().find(|g| {
            g.entry.category == entry.category
                && g.entry.tool == entry.tool
                && g.entry.engine == entry.engine
                && g.entry.model == entry.model
                && g.tag == summary.tag
                && g.clean_msg == clean_msg
        }) {
            existing.count += 1;
        } else {
            groups.push(Group {
                entry,
                count: 1,
                clean_msg,
                tag: summary.tag,
            });
        }
    }

    let mut buf = if groups.len() == entries.len() {
        format!("### Cockpit · Bugs ({})\n", entries.len())
    } else {
        format!(
            "### Cockpit · Bugs ({} únicos / {} totales)\n",
            groups.len(),
            entries.len()
        )
    };
    for g in groups {
        let d = g.entry;
        let count_prefix = if g.count > 1 {
            format!("x{} · ", g.count)
        } else {
            String::new()
        };
        let exit = d
            .exit_code
            .map(|c| format!("exit {c}"))
            .unwrap_or_else(|| "exit n/a".into());
        buf.push_str(&format!(
            "\n- [{}{}] [{}] {} / {} ({} · {})\n  Error: {}\n",
            count_prefix, d.timestamp, g.tag, d.engine, d.model, exit, d.mode, g.clean_msg
        ));
        if g.tag.starts_with("Computer Use ·") || g.tag == "Canva · Celdas" {
            buf.push_str(&format!("  {}\n", humanize_entry(d).hint));
        }
        if let Some(tool) = &d.tool {
            let args_part = d
                .arguments
                .as_deref()
                .filter(|a| !a.trim().is_empty())
                .map(|a| format!(" · Args: {}", sanitize_error_snippet(a, 160)))
                .unwrap_or_default();
            buf.push_str(&format!("  Tool: {tool}{args_part}\n"));
        }
        if !d.turn_prompt.trim().is_empty() {
            buf.push_str(&format!(
                "  Turno: {}\n",
                sanitize_error_snippet(&d.turn_prompt, 140)
            ));
        }
        let mut kept_tail: Vec<String> = Vec::new();
        for line in &d.raw_tail {
            let clean = sanitize_error_snippet(line, 160);
            if clean.is_empty() || clean == g.clean_msg || kept_tail.contains(&clean) {
                continue;
            }
            kept_tail.push(clean);
            if kept_tail.len() >= 3 {
                break;
            }
        }
        if !kept_tail.is_empty() {
            buf.push_str("  Tail:\n");
            for line in kept_tail {
                buf.push_str(&format!("    {line}\n"));
            }
        }
    }
    buf
}
