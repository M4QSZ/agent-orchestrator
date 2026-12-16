//! Plan fiable de importación a Canva (Canva MCP + URL efímera TTL 5 min en Relay + `open_for_drag` 0-DOM).
//! Multiplataforma: Windows (`explorer /select`), macOS (`open -R`) y Linux (`dbus-send` FileManager1 + `xdg-open`).

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::audit::FrameGuideItem;
use super::types::CanvaPlan;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadPlan {
    pub pptx_path: String,
    pub pptx_exists: bool,
    pub svg_dir: Option<String>,
    pub canva_plan: String,
    pub canva_mcp_enabled: bool,
    pub relay_ephemeral_ready: bool,
    pub recommended_method: String,
    pub primary_steps: Vec<String>,
    pub canva_mcp_steps: Vec<String>,
    pub post_import_qa_steps: Vec<String>,
    pub frame_checklist: Vec<FrameGuideItem>,
    pub share_link_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenForDragResult {
    pub opened_canva_url: bool,
    pub revealed_file_manager: bool,
    pub pptx_path: String,
    pub instructions: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EphemeralShareResult {
    pub url: String,
    pub expires_in_secs: u64,
    pub max_downloads: u64,
    pub file_name: String,
    pub size_bytes: usize,
    pub next_step: String,
}

pub fn build_upload_plan(
    pptx_path: &Path,
    svg_dir: Option<&Path>,
    plan: CanvaPlan,
    frame_checklist: Vec<FrameGuideItem>,
) -> UploadPlan {
    let bridges = crate::bridges::load_state();
    let canva_mcp_enabled = bridges.get("canva").is_some_and(|b| b.enabled);
    let relay_ephemeral_ready = crate::relay_bridge::resolve_active_relay()
        .is_some_and(|r| r.base_url.starts_with("https://"));
    let pptx_exists = pptx_path.is_file();

    let recommended_method = if canva_mcp_enabled && relay_ephemeral_ready {
        "canva_mcp_ephemeral_1click"
    } else if canva_mcp_enabled {
        "canva_mcp_or_open_for_drag"
    } else {
        "open_for_drag"
    };

    let mut primary_steps = Vec::new();
    if canva_mcp_enabled && relay_ephemeral_ready {
        primary_steps.push(format!(
            "1-Clic Canva MCP listo: llama `cockpit_canva_studio(action:'stage_ephemeral_url', pptx_path:'{}')` para generar URL HTTPS efímera (TTL 5 min) y pásala directo a `import-design-from-url` de Canva MCP.",
            pptx_path.display()
        ));
    }
    primary_steps.push(
        "Fallback local infalible (Windows/macOS/Linux): llama `cockpit_canva_studio(action:'open_for_drag', pptx_path:'...')` para abrir `https://www.canva.com/` y mostrar el `.pptx` ya seleccionado en el Explorador/Finder/Gestor de archivos.".into(),
    );
    primary_steps.push(format!(
        "Arrastra y suelta `{}` en Canva (2 segundos, 0 DOM frágil, funciona en Canva Free y Pro).",
        pptx_path.display()
    ));
    if let Some(sdir) = svg_dir {
        primary_steps.push(format!(
            "(Opcional) Arrastra los `.svg` de `{}` al panel `Subidos` de Canva para usar stickers recoloreables (`<=5` colores).",
            sdir.display()
        ));
    }

    let canva_mcp_steps = vec![
        if canva_mcp_enabled {
            "Puente oficial `canva` (`https://mcp.canva.com/mcp`) ACTIVO.".into()
        } else {
            "Opcional: activa el puente oficial `canva` con `cockpit_toggle_bridge(id:'canva', enabled:true)`.".into()
        },
        if relay_ephemeral_ready {
            "Relay 4G HTTPS activo: `stage_ephemeral_url` genera un enlace temporal (TTL 5 min, máx 6 descargas) para `import-design-from-url`.".into()
        } else {
            "Para subida 1-clic sin arrastrar vía Canva MCP, configura tu Relay 4G (`scripts/relay-worker`) o usa `open_for_drag`.".into()
        },
        if plan == CanvaPlan::Pro {
            "Con Canva Pro puedes convertir diseños aprobados en Brand Templates y usar `autofill`.".into()
        } else {
            "En Canva Free, `open_for_drag` importa cualquier `.pptx` sin depender de Brand Templates.".into()
        },
    ];

    let post_import_qa_steps = vec![
        "Abre el diseño importado en Canva y revisa los 2 primeros slides (si notas desvío de line-height o radio, pega 1 captura en Cockpit para calibrar `CANVA_*_SCALE`).".into(),
        if frame_checklist.is_empty() {
            "Sin zonas `[FOTO]` pendientes: listo para usar o compartir.".into()
        } else {
            format!(
                "Toque final rápido (~1 min en Canva): reemplaza las {} zona(s) `[FOTO]` listadas en `frame_checklist` por Canva Frames nativos (Elementos -> Marcos).",
                frame_checklist.len()
            )
        },
    ];

    let share_link_note = match plan {
        CanvaPlan::Pro => "Canva Pro: Compartir -> Enlace de plantilla -> Crear enlace de plantilla, y pégalo en `sales_kit(canva_template_url: ...)` para regenerar el PDF clicable.".into(),
        CanvaPlan::Free => "Canva Free: Compartir -> Cualquier persona con el enlace (Ver) para duplicar, o Canva Pro para el botón oficial 'Enlace de plantilla'.".into(),
    };

    UploadPlan {
        pptx_path: pptx_path.display().to_string(),
        pptx_exists,
        svg_dir: svg_dir.map(|p| p.display().to_string()),
        canva_plan: format!("{plan:?}").to_ascii_lowercase(),
        canva_mcp_enabled,
        relay_ephemeral_ready,
        recommended_method: recommended_method.into(),
        primary_steps,
        canva_mcp_steps,
        post_import_qa_steps,
        frame_checklist,
        share_link_note,
    }
}

/// Sube un `.pptx`/`.svg`/`.png`/`.pdf` al `relay-worker` con TTL efímero (5 min) y token de 192 bits
/// para pasarlo directo a `import-design-from-url` de Canva MCP en 1 clic (multiplataforma Win/Mac/Linux).
pub fn stage_ephemeral_url(file_path: &Path, ttl_secs: u64) -> Result<EphemeralShareResult, String> {
    if !file_path.is_file() {
        return Err(format!("No existe el archivo `{}`.", file_path.display()));
    }
    let Some(active) = crate::relay_bridge::resolve_active_relay() else {
        return Err(
            "Relay 4G no activo. Activa una licencia Cockpit Cloud/Pro (`ckpt2`), usa `open_for_drag` (2 seg, local) o despliega tu propio `scripts/relay-worker`."
                .into(),
        );
    };
    let bytes = fs::read(file_path)
        .map_err(|e| format!("No se pudo leer `{}`: {e}", file_path.display()))?;
    if bytes.is_empty() || bytes.len() > 4_400_000 {
        return Err(format!(
            "Tamaño inválido ({} bytes; máximo 4.4 MB para enlace efímero).",
            bytes.len()
        ));
    }
    let file_name = file_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("template.pptx")
        .to_string();
    let endpoint = format!("{}/ephemeral-put/{}", active.base_url, active.node_id);
    let ttl = ttl_secs.clamp(60, 600);

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .build();
    let mut req = agent
        .post(&endpoint)
        .set("X-Cockpit-Secret", active.auth_secret.as_str())
        .set("X-File-Name", &file_name)
        .set("X-Ttl-Secs", &ttl.to_string())
        .set("Content-Type", "application/octet-stream");
    if let Some(ref tok) = active.license_token {
        req = req.set("X-Cockpit-License", tok.as_str());
    }
    if let Some(ref dev) = active.device_id {
        req = req.set("X-Cockpit-Device-Id", dev.as_str());
    }
    let resp = req
        .send_bytes(&bytes)
        .map_err(|e| {
            format!(
                "Error subiendo archivo efímero al relay (`{endpoint}`): {e}. Asegúrate de haber redesplegado `scripts/relay-worker/worker.js` o usa `open_for_drag`."
            )
        })?;
    let val: Value = serde_json::from_reader(resp.into_reader())
        .map_err(|e| format!("Respuesta JSON inválida del relay: {e}"))?;
    let url = val["url"]
        .as_str()
        .filter(|u| u.starts_with("https://") || crate::http_client::local_http_host(u) == Some("127.0.0.1"))
        .ok_or_else(|| format!("El relay no devolvió URL efímera válida: {val}"))?
        .to_string();

    Ok(EphemeralShareResult {
        url: url.clone(),
        expires_in_secs: val["expires_in_secs"].as_u64().unwrap_or(ttl),
        max_downloads: val["max_downloads"].as_u64().unwrap_or(6),
        file_name,
        size_bytes: bytes.len(),
        next_step: format!(
            "Pasa `url: \"{url}\"` a `import-design-from-url` de Canva MCP (expira automáticamente en {ttl}s)."
        ),
    })
}

/// Acción infalible `open_for_drag` (2 seg, 0 DOM frágil, 0 anti-bot) en Windows, macOS y Linux.
pub fn open_for_drag(pptx_path: &Path, open_browser: bool) -> Result<OpenForDragResult, String> {
    if !pptx_path.is_file() {
        return Err(format!(
            "No existe el archivo `.pptx` en `{}`.",
            pptx_path.display()
        ));
    }
    let abs = pptx_path
        .canonicalize()
        .unwrap_or_else(|_| pptx_path.to_path_buf());
    let clean_path = {
        let s = abs.to_string_lossy().to_string();
        s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
    };

    let opened_canva_url = if open_browser && !cfg!(test) {
        crate::browser_open::open_url("https://www.canva.com/").is_ok()
    } else {
        false
    };

    let revealed_file_manager = if cfg!(test) {
        false
    } else {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            let mut cmd = Command::new("explorer.exe");
            cmd.raw_arg(format!("/select,\"{clean_path}\""))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            cmd.spawn().is_ok()
        }
        #[cfg(target_os = "macos")]
        {
            Command::new("open")
                .args(["-R", &clean_path])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            // Linux: intenta resaltar el archivo exacto vía freedesktop FileManager1 (Nautilus/Dolphin/Thunar),
            // y cae limpiamente a `xdg-open <carpeta>` si DBus no está disponible.
            let file_uri = crate::attachments::path_to_file_uri(&abs);
            let dbus_ok = Command::new("dbus-send")
                .args([
                    "--session",
                    "--dest=org.freedesktop.FileManager1",
                    "--type=method_call",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1.ShowItems",
                    &format!("array:string:{file_uri}"),
                    "string:",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if dbus_ok {
                true
            } else {
                let dir = abs.parent().unwrap_or(Path::new("."));
                Command::new("xdg-open")
                    .arg(dir)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok()
            }
        }
    };

    Ok(OpenForDragResult {
        opened_canva_url,
        revealed_file_manager,
        pptx_path: clean_path,
        instructions: "Arrastra el archivo `.pptx` resaltado directamente sobre la pestaña de Canva (2 segundos, editable en Canva Free y Pro).".into(),
    })
}
