//! Perfil local del usuario (nombre visible, correo/identificador y foto de avatar)
//! persistido en `app_data_dir()` y compartido con dispositivos emparejados.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};

use crate::skills::app_data_dir;
use crate::workspace_state::atomic_write_bytes;

const PROFILE_FILE: &str = "user_profile.json";
const AVATAR_FILE_PREFIX: &str = "user_avatar";
static AVATAR_NONCE: AtomicU64 = AtomicU64::new(0);

/// Identidad visual del usuario en la barra lateral y en dispositivos emparejados.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserProfile {
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub account_email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_file: Option<String>,
    /// Miniatura PNG (`96x96`) en base64 para reconocimiento instantáneo entre dispositivos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_b64: Option<String>,
}

impl UserProfile {
    /// Devuelve `data:image/png;base64,...` cuando hay miniatura lista para clientes remotos.
    pub fn avatar_data_url(&self) -> Option<String> {
        self.avatar_b64
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|b64| format!("data:image/png;base64,{b64}"))
    }
}

pub fn load_user_profile() -> UserProfile {
    load_user_profile_in(&app_data_dir())
}

pub fn load_user_profile_in(base_dir: &Path) -> UserProfile {
    let path = base_dir.join(PROFILE_FILE);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<UserProfile>(&raw).ok())
        .unwrap_or_default()
}

pub fn save_user_profile(profile: &UserProfile) -> Result<(), String> {
    save_user_profile_in(&app_data_dir(), profile)
}

pub fn save_user_profile_in(base_dir: &Path, profile: &UserProfile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(profile).map_err(|e| e.to_string())?;
    atomic_write_bytes(&base_dir.join(PROFILE_FILE), &bytes)
}

/// Ruta absoluta en disco de la foto de avatar si existe.
pub fn avatar_full_path(profile: &UserProfile) -> Option<PathBuf> {
    avatar_full_path_in(&app_data_dir(), profile)
}

pub fn avatar_full_path_in(base_dir: &Path, profile: &UserProfile) -> Option<PathBuf> {
    let name = profile.avatar_file.as_deref()?.trim();
    if name.is_empty() || name.contains(['/', '\\']) {
        return None;
    }
    let full = base_dir.join(name);
    full.is_file().then_some(full)
}

fn decode_avatar_source(src_path: &Path) -> Result<image::DynamicImage, String> {
    if let Ok(reader) = image::ImageReader::open(src_path)
        && let Ok(guessed) = reader.with_guessed_format()
        && let Ok(img) = guessed.decode()
    {
        return Ok(img);
    }
    if let Ok(img) = image::open(src_path) {
        return Ok(img);
    }
    // macOS fallback via built-in `sips` so HEIC/HEIF/AVIF/TIFF/PSD/etc. photos work seamlessly.
    #[cfg(target_os = "macos")]
    {
        let tmp_png = std::env::temp_dir().join(format!(
            "cockpit_avatar_sips_{}_{}.png",
            std::process::id(),
            AVATAR_NONCE.fetch_add(1, Ordering::Relaxed)
        ));
        let status = std::process::Command::new("/usr/bin/sips")
            .args(["-s", "format", "png"])
            .arg(src_path)
            .arg("--out")
            .arg(&tmp_png)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let converted = if status.is_ok_and(|s| s.success()) {
            image::open(&tmp_png).ok()
        } else {
            None
        };
        let _ = std::fs::remove_file(&tmp_png);
        if let Some(img) = converted {
            return Ok(img);
        }
    }
    Err(format!(
        "Could not read the selected image ({}). Try PNG, JPG, WEBP, or HEIC.",
        src_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
    ))
}

fn next_avatar_filename() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = AVATAR_NONCE.fetch_add(1, Ordering::Relaxed);
    format!("{AVATAR_FILE_PREFIX}_{millis}_{seq}.png")
}

fn cleanup_old_avatar_files(base_dir: &Path, keep_name: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(base_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if keep_name == Some(name_str) {
            continue;
        }
        let is_avatar = name_str == "user_avatar.png"
            || (name_str.starts_with("user_avatar_") && name_str.ends_with(".png"));
        if is_avatar {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Importa una imagen local, la recorta centrada a cuadrado (`256x256` PNG nítido en disco)
/// y genera una miniatura `96x96` PNG en base64 para sincronizar con otros dispositivos.
/// Usa un nombre versionado por importación para invalidar la caché de texturas de GPUI al instante.
pub fn import_avatar_image(src_path: &Path, profile: &mut UserProfile) -> Result<PathBuf, String> {
    import_avatar_image_in(&app_data_dir(), src_path, profile)
}

pub fn import_avatar_image_in(
    base_dir: &Path,
    src_path: &Path,
    profile: &mut UserProfile,
) -> Result<PathBuf, String> {
    let img = decode_avatar_source(src_path)?;
    let w = img.width();
    let h = img.height();
    let side = w.min(h).max(1);
    let x = (w.saturating_sub(side)) / 2;
    let y = (h.saturating_sub(side)) / 2;
    let square = img.crop_imm(x, y, side, side);

    let hi_res = square.resize_exact(256, 256, FilterType::Lanczos3);
    let mut hi_buf = Cursor::new(Vec::<u8>::new());
    hi_res
        .write_to(&mut hi_buf, image::ImageFormat::Png)
        .map_err(|e| format!("Error encoding avatar PNG: {e}"))?;
    let file_name = next_avatar_filename();
    let dest = base_dir.join(&file_name);
    atomic_write_bytes(&dest, hi_buf.get_ref())?;

    let thumb = square.resize_exact(96, 96, FilterType::Lanczos3);
    let mut thumb_buf = Cursor::new(Vec::<u8>::new());
    thumb
        .write_to(&mut thumb_buf, image::ImageFormat::Png)
        .map_err(|e| format!("Error encoding remote thumbnail: {e}"))?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(thumb_buf.get_ref());

    profile.avatar_file = Some(file_name.clone());
    profile.avatar_b64 = Some(b64);
    save_user_profile_in(base_dir, profile)?;
    cleanup_old_avatar_files(base_dir, Some(&file_name));
    Ok(dest)
}

/// Elimina la foto personalizada del perfil y limpia el archivo local.
pub fn remove_avatar_image(profile: &mut UserProfile) -> Result<(), String> {
    remove_avatar_image_in(&app_data_dir(), profile)
}

pub fn remove_avatar_image_in(base_dir: &Path, profile: &mut UserProfile) -> Result<(), String> {
    let old = avatar_full_path_in(base_dir, profile);
    let mut next = profile.clone();
    next.avatar_file = None;
    next.avatar_b64 = None;
    save_user_profile_in(base_dir, &next)?;
    *profile = next;
    if let Some(full) = old {
        let _ = std::fs::remove_file(full);
    }
    cleanup_old_avatar_files(base_dir, None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_profile_and_square_avatar_import() {
        let dir = std::env::temp_dir().join(format!(
            "cockpit_profile_test_{}",
            orchestrator_core::AgentId::new()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("sample.png");
        let raw = image::RgbaImage::from_pixel(320, 180, image::Rgba([66, 133, 244, 255]));
        raw.save(&src).unwrap();

        let mut prof = UserProfile {
            display_name: "Ana Dev".into(),
            account_email: "ana@example.com".into(),
            ..Default::default()
        };
        let saved_img = import_avatar_image_in(&dir, &src, &mut prof).unwrap();
        assert!(saved_img.is_file());
        let decoded = image::open(&saved_img).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (256, 256));
        assert!(prof.avatar_data_url().unwrap().starts_with("data:image/png;base64,"));

        let loaded = load_user_profile_in(&dir);
        assert_eq!(loaded.display_name, "Ana Dev");
        assert_eq!(loaded.account_email, "ana@example.com");
        assert!(avatar_full_path_in(&dir, &loaded).is_some());

        // Replacing an avatar must produce a distinct filename (busting GPUI's PathBuf image cache)
        // and clean up the superseded file on disk.
        let src2 = dir.join("sample_wrong_ext.jpg");
        let raw2 = image::RgbaImage::from_pixel(128, 128, image::Rgba([244, 67, 54, 255]));
        // Write PNG bytes under a `.jpg` filename to verify format sniffing works.
        raw2.save_with_format(&src2, image::ImageFormat::Png).unwrap();
        let saved_img2 = import_avatar_image_in(&dir, &src2, &mut prof).unwrap();
        assert_ne!(saved_img, saved_img2);
        assert!(saved_img2.is_file());
        assert!(!saved_img.exists());

        remove_avatar_image_in(&dir, &mut prof).unwrap();
        assert!(avatar_full_path_in(&dir, &prof).is_none());
        assert!(!saved_img2.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
