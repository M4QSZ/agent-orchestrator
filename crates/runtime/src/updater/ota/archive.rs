use std::io::{Read as _, Write as _};
use super::*;

fn find_binary_dir(dir: &Path, bin_name: &str, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    if dir.join(bin_name).is_file() {
        return Some(dir.to_path_buf());
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && let Some(found) = find_binary_dir(&path, bin_name, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

pub(super) fn locate_staged_payload(extracted_dir: &Path) -> Result<(PathBuf, bool), String> {
    #[cfg(target_os = "macos")]
    {
        if let Some(app) = find_mac_app_bundle(extracted_dir, 4) {
            return Ok((app, true));
        }
        if let Some(dir) = find_binary_dir(extracted_dir, "orchestrator-ui", 4) {
            return Ok((dir, false));
        }
        Err("El paquete de macOS no contiene `Cockpit.app` ni `orchestrator-ui`.".into())
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(dir) = find_binary_dir(extracted_dir, "orchestrator-ui.exe", 4) {
            return Ok((dir, false));
        }
        if let Some(dir) = find_binary_dir(extracted_dir, "Cockpit.exe", 4) {
            return Ok((dir, false));
        }
        Err("El paquete de Windows no contiene `orchestrator-ui.exe`.".into())
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if let Some(dir) = find_binary_dir(extracted_dir, "orchestrator-ui", 4) {
            return Ok((dir, false));
        }
        Err("El paquete de Linux no contiene `orchestrator-ui`.".into())
    }
}

fn normalize_relative_entry_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty()
        || raw.contains('\0')
        || raw.starts_with('/')
        || raw.starts_with('\\')
        || raw.chars().any(|c| c.is_control())
    {
        return Err(format!("Ruta de archivo peligrosa en el paquete: `{raw}`"));
    }
    let normalized_slashes = raw.replace('\\', "/");
    let mut out = PathBuf::new();
    for comp in Path::new(&normalized_slashes).components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Ruta de archivo fuera de destino en el paquete: `{raw}`"));
            }
        }
    }
    if out.as_os_str().is_empty() {
        return Err(format!("Entrada vacía inválida en el paquete: `{raw}`"));
    }
    Ok(out)
}

fn validate_symlink_target_confined(entry_rel: &Path, target_raw: &str) -> Result<(), String> {
    if target_raw.is_empty()
        || target_raw.starts_with('/')
        || target_raw.starts_with('\\')
        || target_raw.contains('\0')
        || target_raw.chars().any(|c| c.is_control())
    {
        return Err(format!(
            "Symlink absoluto o inválido en el paquete: `{}` -> `{target_raw}`",
            entry_rel.display()
        ));
    }
    let mut stack: Vec<std::ffi::OsString> = entry_rel
        .parent()
        .map(|p| {
            p.components()
                .filter_map(|c| match c {
                    Component::Normal(s) => Some(s.to_os_string()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let norm_target = target_raw.replace('\\', "/");
    for comp in Path::new(&norm_target).components() {
        match comp {
            Component::Normal(part) => stack.push(part.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                if stack.pop().is_none() {
                    return Err(format!(
                        "Symlink escapa del directorio de extracción: `{}` -> `{target_raw}`",
                        entry_rel.display()
                    ));
                }
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "Symlink absoluto en el paquete: `{}` -> `{target_raw}`",
                    entry_rel.display()
                ));
            }
        }
    }
    Ok(())
}

fn validate_tar_archive_listing(archive_path: &Path) -> Result<(), String> {
    // First validate plain path names with `tar -tzf` (handles spaces in filenames reliably).
    let mut tz = hidden_command("tar");
    tz.arg("-tzf").arg(archive_path);
    let tz_out = run_hidden(&mut tz).map_err(|e| format!("tar -tzf falló: {e}"))?;
    if !tz_out.status.success() {
        return Err(format!(
            "tar -tzf falló: {}",
            String::from_utf8_lossy(&tz_out.stderr).trim()
        ));
    }
    let tz_text = String::from_utf8_lossy(&tz_out.stdout);
    let mut count = 0usize;
    for raw_line in tz_text.lines() {
        let entry = raw_line.trim_end_matches('\r');
        if entry.is_empty() || entry == "." || entry == "./" {
            continue;
        }
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err("El archivo tar contiene demasiadas entradas.".into());
        }
        let cleaned = entry.trim_end_matches('/');
        if !cleaned.is_empty() && cleaned != "." {
            let _ = normalize_relative_entry_path(cleaned)?;
        }
    }

    // Also inspect verbose listing (`tar -tvzf`) to reject hardlinks, device nodes, and escaping symlinks.
    let mut tvz = hidden_command("tar");
    tvz.arg("-tvzf").arg(archive_path);
    let tvz_out = run_hidden(&mut tvz).map_err(|e| format!("tar -tvzf falló: {e}"))?;
    if !tvz_out.status.success() {
        return Err(format!(
            "tar -tvzf falló: {}",
            String::from_utf8_lossy(&tvz_out.stderr).trim()
        ));
    }
    let tvz_text = String::from_utf8_lossy(&tvz_out.stdout);
    for raw_line in tvz_text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let first = line.as_bytes()[0] as char;
        match first {
            '-' | 'd' => {}
            'l' => {
                let Some((left, target)) = line.rsplit_once(" -> ") else {
                    return Err(format!("Entrada symlink malformada en tar: `{line}`"));
                };
                // Extract entry path after metadata columns (permissions, links, owner, group, size, date/time).
                // On BSD tar & GNU tar, the path follows after the time/year column.
                let entry_name = left
                    .split_whitespace()
                    .last()
                    .ok_or_else(|| format!("Symlink sin ruta en tar: `{line}`"))?;
                let rel = normalize_relative_entry_path(entry_name)?;
                validate_symlink_target_confined(&rel, target)?;
            }
            'h' | 'b' | 'c' | 'p' => {
                return Err(format!(
                    "Tipo de entrada tar no permitido (`{first}`): `{line}`"
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn verify_extracted_tree_confined(root: &Path) -> Result<(), String> {
    let canonical_root =
        fs::canonicalize(root).map_err(|e| format!("canonicalize extracted dir: {e}"))?;
    let mut stack = vec![canonical_root.clone()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| format!("readdir {}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            visited += 1;
            if visited > MAX_ARCHIVE_ENTRIES {
                return Err("El paquete extraído excede el máximo de archivos permitidos.".into());
            }
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| format!("lstat {}: {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                let target = fs::read_link(&path)
                    .map_err(|e| format!("readlink {}: {e}", path.display()))?;
                if target.is_absolute() {
                    return Err(format!(
                        "Symlink absoluto detectado tras extracción: {}",
                        path.display()
                    ));
                }
                let resolved = fs::canonicalize(&path).map_err(|_| {
                    format!(
                        "Symlink roto o fuera del paquete tras extracción: {}",
                        path.display()
                    )
                })?;
                if !resolved.starts_with(&canonical_root) {
                    return Err(format!(
                        "Symlink escapa de la carpeta de extracción: {} -> {}",
                        path.display(),
                        resolved.display()
                    ));
                }
            } else if meta.is_dir() {
                stack.push(path);
            }
        }
    }
    Ok(())
}

fn extract_zip_safe(archive_path: &Path, extracted_dir: &Path) -> Result<(), String> {
    let file = fs::File::open(archive_path)
        .map_err(|e| format!("No se pudo abrir .zip {}: {e}", archive_path.display()))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Archivo .zip inválido: {e}"))?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err("El archivo .zip contiene demasiadas entradas.".into());
    }
    let mut total_written: u64 = 0;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Error leyendo entrada .zip #{idx}: {e}"))?;
        let name = entry.name()
            .map_err(|e| format!("Nombre inválido en la entrada ZIP #{idx}: {e}"))?
            .into_owned();
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(format!(
                "Ruta zip-slip rechazada en .zip: `{}`",
                name
            ));
        };
        if let Some(mode) = entry.unix_mode() {
            let file_type = mode & 0o170000;
            if file_type == 0o120000 {
                return Err(format!(
                    "Symlink rechazado en archivo .zip: `{}`",
                    name
                ));
            }
        }
        let out_path = extracted_dir.join(&enclosed);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("mkdir {}: {e}", out_path.display()))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let mut outfile = fs::File::create(&out_path)
            .map_err(|e| format!("create {}: {e}", out_path.display()))?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = entry
                .read(&mut buf)
                .map_err(|e| format!("read zip entry `{}`: {e}", name))?;
            if n == 0 {
                break;
            }
            total_written = total_written.saturating_add(n as u64);
            if total_written > MAX_ARCHIVE_UNCOMPRESSED_BYTES {
                return Err("El archivo .zip excede el tamaño máximo permitido al descomprimir.".into());
            }
            outfile
                .write_all(&buf[..n])
                .map_err(|e| format!("write {}: {e}", out_path.display()))?;
        }
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let safe_mode = mode & 0o777;
            if safe_mode != 0 {
                let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(safe_mode));
            }
        }
    }
    verify_extracted_tree_confined(extracted_dir)?;
    Ok(())
}

pub(super) fn extract_archive(archive_path: &Path, extracted_dir: &Path) -> Result<(), String> {
    let lower = archive_path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    fs::create_dir_all(extracted_dir).map_err(|e| format!("mkdir extracted: {e}"))?;

    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        validate_tar_archive_listing(archive_path)?;
        let mut cmd = hidden_command("tar");
        cmd.arg("-xzf").arg(archive_path).arg("-C").arg(extracted_dir);
        let out = run_hidden(&mut cmd).map_err(|e| format!("tar -xzf falló: {e}"))?;
        if !out.status.success() {
            let _ = fs::remove_dir_all(extracted_dir);
            return Err(format!(
                "tar -xzf falló: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        if let Err(e) = verify_extracted_tree_confined(extracted_dir) {
            let _ = fs::remove_dir_all(extracted_dir);
            return Err(e);
        }
        return Ok(());
    }

    if lower.ends_with(".zip") {
        if let Err(e) = extract_zip_safe(archive_path, extracted_dir) {
            let _ = fs::remove_dir_all(extracted_dir);
            return Err(e);
        }
        return Ok(());
    }

    if lower.ends_with(".exe") {
        let dest = extracted_dir.join("orchestrator-ui.exe");
        fs::copy(archive_path, &dest).map_err(|e| format!("copy exe: {e}"))?;
        return Ok(());
    }

    Err(format!("Formato de actualización no soportado: {lower}"))
}
