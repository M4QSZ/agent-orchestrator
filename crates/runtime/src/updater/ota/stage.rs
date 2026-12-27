use super::*;

fn prune_other_staged_versions(root: &Path, keep_folder: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() && name.starts_with('v') && name != keep_folder {
            let _ = fs::remove_dir_all(&path);
        } else if path.is_file() && name.starts_with("cockpit-updater.") {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Descarga y prepara (extrae + valida) una release de GitHub lista para aplicar al reiniciar.
/// Es idempotente: si esa versión ya fue descargada y validada previamente, la reutiliza al instante.
pub fn download_and_stage_release(update: &UpdateInfo) -> Result<StagedRelease, String> {
    let url = update
        .install_asset_url
        .as_deref()
        .or(update.asset_url.as_deref())
        .ok_or_else(|| "Esta versión no incluye paquete descargable para tu sistema.".to_string())?;
    if !is_allowed_release_url(url) {
        return Err("URL de actualización fuera de GitHub Releases bloqueada por seguridad.".into());
    }

    let ver_clean = sanitize_version_tag(&update.latest_version);
    let folder_name = format!("v{ver_clean}");
    let root = updates_root_dir();
    let version_dir = root.join(&folder_name);
    let extracted_dir = version_dir.join("extracted");
    let asset_name = update
        .install_asset_name
        .as_deref()
        .or_else(|| url.rsplit('/').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("cockpit-update.tar.gz");
    let safe_asset: String = asset_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    let archive_file_name = if safe_asset.is_empty() {
        "cockpit-update.tar.gz".to_string()
    } else {
        safe_asset
    };
    let archive_path = version_dir.join(&archive_file_name);

    let expected_sha256 = fetch_release_expected_sha256(url, &archive_file_name);

    // Reutilizar actualización SOLO si existe un marcador de digest SHA-256 verificado que coincide
    // con el archivo en disco (y con el checksum remoto si fue publicado) y el payload sigue siendo válido.
    if extracted_dir.is_dir()
        && archive_path.is_file()
        && let Some(marker_digest) = read_verified_digest_marker(&version_dir)
        && let Ok(actual_digest) = sha256_file_hex(&archive_path)
        && constant_time_hex_eq(&actual_digest, &marker_digest)
        && expected_sha256
            .as_deref()
            .is_none_or(|exp| constant_time_hex_eq(&actual_digest, exp))
        && verify_extracted_tree_confined(&extracted_dir).is_ok()
        && let Ok((payload_path, is_mac_app)) = locate_staged_payload(&extracted_dir)
        && clear_macos_quarantine(&payload_path).is_ok()
    {
        return Ok(StagedRelease {
            version: update.latest_version.clone(),
            archive_path,
            extracted_dir,
            payload_path,
            is_mac_app,
        });
    }

    // Limpiar cualquier extracción previa no verificada o obsoleta antes de descargar/re-extraer.
    let _ = fs::remove_file(version_dir.join(VERIFIED_DIGEST_MARKER));
    if extracted_dir.exists() {
        let _ = fs::remove_dir_all(&extracted_dir);
    }

    fs::create_dir_all(&version_dir).map_err(|e| format!("mkdir updates: {e}"))?;
    let tmp_archive = version_dir.join(format!("download.{}.part", std::process::id()));
    let _ = fs::remove_file(&tmp_archive);

    let mut curl = hidden_command("curl");
    curl.args([
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "-fSL",
        "--retry",
        "2",
        "--connect-timeout",
        "15",
        "--max-time",
        "300",
        "-H",
        "User-Agent: Cockpit-Updater/1.0",
        "-o",
    ])
    .arg(&tmp_archive)
    .arg(url);

    let out = run_hidden(&mut curl).map_err(|e| format!("curl no disponible: {e}"))?;
    if !out.status.success() {
        let _ = fs::remove_file(&tmp_archive);
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Error descargando v{ver_clean}: {}", stderr.trim()));
    }
    let meta = fs::metadata(&tmp_archive).map_err(|e| format!("stat descarga: {e}"))?;
    if meta.len() < 100 * 1024 {
        let _ = fs::remove_file(&tmp_archive);
        return Err("El archivo descargado parece incompleto o corrupto.".into());
    }
    let _ = fs::remove_file(&archive_path);
    fs::rename(&tmp_archive, &archive_path).map_err(|e| format!("rename archivo: {e}"))?;

    let verified_sha256 = verify_archive_sha256(&archive_path, expected_sha256.as_deref())?;

    if extracted_dir.exists() {
        let _ = fs::remove_dir_all(&extracted_dir);
    }
    extract_archive(&archive_path, &extracted_dir)?;
    let (payload_path, is_mac_app) = locate_staged_payload(&extracted_dir)?;
    if let Err(e) = clear_macos_quarantine(&payload_path) {
        let _ = fs::remove_dir_all(&extracted_dir);
        return Err(e);
    }
    write_verified_digest_marker(&version_dir, &verified_sha256)?;
    prune_other_staged_versions(&root, &folder_name);

    Ok(StagedRelease {
        version: update.latest_version.clone(),
        archive_path,
        extracted_dir,
        payload_path,
        is_mac_app,
    })
}
