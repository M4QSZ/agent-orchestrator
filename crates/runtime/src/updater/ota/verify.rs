use std::io::Read as _;
use super::*;

pub(in crate::updater) fn is_allowed_release_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return false;
    }
    let Ok(uri) = trimmed.parse::<hyper::Uri>() else {
        return false;
    };
    if uri.scheme_str() != Some("https") {
        return false;
    }
    let Some(authority) = uri.authority() else {
        return false;
    };
    // Reject embedded userinfo (`user:pass@host`) and non-HTTPS ports.
    if authority.as_str().contains('@') {
        return false;
    }
    if authority.port_u16().is_some_and(|p| p != 443) {
        return false;
    }
    let host = authority.host().to_ascii_lowercase();
    let path = uri.path();
    if !path.starts_with('/') || path.len() <= 1 {
        return false;
    }
    if path
        .split('/')
        .any(|seg| seg == ".." || seg == "." || seg.contains("%2e") || seg.contains("%2E"))
    {
        return false;
    }

    if host == "github.com" {
        let repo = configured_repo_slug();
        let expected_prefix = format!("/{}/releases/download/", repo.to_ascii_lowercase());
        let path_lower = path.to_ascii_lowercase();
        path_lower.starts_with(&expected_prefix) && path_lower.len() > expected_prefix.len()
    } else {
        host == "objects.githubusercontent.com" || host == "release-assets.githubusercontent.com"
    }
}

pub(super) fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn constant_time_hex_eq(a: &str, b: &str) -> bool {
    let a_low = a.trim().to_ascii_lowercase();
    let b_low = b.trim().to_ascii_lowercase();
    if !is_valid_sha256_hex(&a_low) || !is_valid_sha256_hex(&b_low) {
        return false;
    }
    let diff = a_low
        .as_bytes()
        .iter()
        .zip(b_low.as_bytes().iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(diff) == 0
}

pub(in crate::updater) fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    let target = Path::new(asset_name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(asset_name);
    let mut single_hash_only: Option<String> = None;
    let mut non_empty_lines = 0usize;

    for raw_line in sums_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        non_empty_lines += 1;
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        if !is_valid_sha256_hex(hash) {
            continue;
        }
        if let Some(file_part) = parts.next() {
            let clean_name = file_part.trim_start_matches('*');
            let base = Path::new(clean_name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(clean_name);
            if base == target {
                return Some(hash.to_ascii_lowercase());
            }
        } else if non_empty_lines == 1 {
            single_hash_only = Some(hash.to_ascii_lowercase());
        }
    }
    if non_empty_lines == 1 {
        single_hash_only
    } else {
        None
    }
}

fn fetch_text_with_curl(url: &str) -> Option<String> {
    if !is_allowed_release_url(url) {
        return None;
    }
    let mut curl = hidden_command("curl");
    curl.args([
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "-fsSL",
        "--connect-timeout",
        "8",
        "--max-time",
        "20",
        "-H",
        "User-Agent: Cockpit-Updater/1.0",
    ])
    .arg(url);
    let out = run_hidden(&mut curl).ok()?;
    if !out.status.success() || out.stdout.len() > 256 * 1024 {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

fn checksum_urls(asset_url: &str) -> Option<[String; 3]> {
    let (base_dir, _) = asset_url.rsplit_once('/')?;
    Some([
        format!("{asset_url}.sha256"),
        format!("{base_dir}/SHA256SUMS.txt"),
        format!("{base_dir}/SHA256SUMS"),
    ])
}

pub(super) fn fetch_release_expected_sha256(asset_url: &str, asset_name: &str) -> Option<String> {
    checksum_urls(asset_url)?.into_iter().find_map(|url| {
        let text = fetch_text_with_curl(&url)?;
        parse_sha256_for_asset(&text, asset_name)
    })
}

#[test]
fn use_published_checksum_names_before_legacy_manifest() {
    let root = "https://github.com/M4QSZ/agent-orchestrator/releases/download/v0.2.91";
    let asset = format!("{root}/Cockpit-windows-x86_64.zip");
    assert_eq!(checksum_urls(&asset).unwrap(), [
        format!("{asset}.sha256"),
        format!("{root}/SHA256SUMS.txt"),
        format!("{root}/SHA256SUMS"),
    ]);
}

pub(in crate::updater) fn verify_archive_sha256(
    archive_path: &Path,
    expected_hex: Option<&str>,
) -> Result<String, String> {
    let actual = sha256_file_hex(archive_path)?;
    if let Some(expected) = expected_hex
        && !constant_time_hex_eq(&actual, expected)
    {
        let _ = fs::remove_file(archive_path);
        return Err(format!(
            "Verificación SHA-256 falló para {}: se esperaba {}, se obtuvo {actual}.",
            archive_path.display(),
            expected.trim()
        ));
    }
    Ok(actual)
}

pub(super) fn read_verified_digest_marker(version_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(version_dir.join(VERIFIED_DIGEST_MARKER)).ok()?;
    let trimmed = raw.trim().to_ascii_lowercase();
    is_valid_sha256_hex(&trimmed).then_some(trimmed)
}

pub(super) fn write_verified_digest_marker(version_dir: &Path, sha256_hex: &str) -> Result<(), String> {
    crate::workspace_state::atomic_write_bytes(
        &version_dir.join(VERIFIED_DIGEST_MARKER),
        format!("{}\n", sha256_hex.to_ascii_lowercase()).as_bytes(),
    )
}
