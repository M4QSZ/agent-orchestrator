//! The other suite binaries do not need a reader, GitHub credentials or
//! network access. Observe only new OS crash reports after explicit consent.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read};

const APPS: [(&str, &str); 4] = [
    ("Cluster", "com.m4qsz.agenda-equipo"),
    ("Kepler", "com.m4qsz.kepler"),
    ("Tess", "com.m4qsz.tess"),
    ("Obliterate", "com.m4qsz.obliterate"),
];

fn directories() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(target_os = "macos") {
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Logs/DiagnosticReports"));
        }
    } else if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let root = PathBuf::from(local);
            dirs.push(root.join("Microsoft/Windows/WER/ReportArchive"));
            dirs.push(root.join("CrashDumps"));
        }
    } else if cfg!(target_os = "linux") {
        dirs.push("/var/lib/systemd/coredump".into());
        dirs.push("/var/crash".into());
    }
    dirs
}

fn source(name: &str, platform: &str) -> Option<(&'static str, &'static str)> {
    let name = name.to_ascii_lowercase();
    APPS.into_iter().find(|(app, _)| {
        let app = app.to_ascii_lowercase();
        match platform {
            "macos" => name.starts_with(&format!("{app}-")) && name.ends_with(".ips"),
            "windows" => {
                name.starts_with(&format!("appcrash_{app}.exe_"))
                    || (name.starts_with(&format!("{app}.exe.")) && name.ends_with(".dmp"))
            }
            "linux" => {
                name.starts_with(&format!("core.{app}."))
                    || (name.starts_with('_')
                        && name.contains(&format!("_{app}."))
                        && name.ends_with(".crash"))
            }
            _ => false,
        }
    })
}

pub(super) fn version(s: &str) -> Option<&str> {
    let mut parts = s.split('.');
    for n in [4, 4, 6] {
        let p = parts.next()?;
        if p.is_empty() || p.len() > n || !p.bytes().all(|x| x.is_ascii_digit()) {
            return None;
        }
    }
    parts.next().is_none().then_some(s)
}

fn apple_header(path: &Path, bundle: &str) -> Option<String> {
    // Read only the bounded header, never a stack, process list, or crash payload.
    let file = fs::File::open(path).ok()?;
    let mut line = String::new();
    BufReader::with_capacity(4096, file.take(4096))
        .read_line(&mut line)
        .ok()?;
    let header: serde_json::Value = serde_json::from_str(&line).ok()?;
    if header["bundleID"].as_str() != Some(bundle) || header["bug_type"].as_str() != Some("309") {
        return None;
    }
    Some(
        header["app_version"]
            .as_str()
            .and_then(version)
            .unwrap_or("0.0.0")
            .to_owned(),
    )
}

fn scan(
    base: &Path,
    root: &Path,
    platform: &str,
    cfg: &TelemetryPrivacyConfig,
    since: i64,
) -> bool {
    let mut complete = true;
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((app, bundle)) = source(&name, platform) else {
            continue;
        };
        if !entry
            .file_type()
            .is_ok_and(|f| f.is_file() || (f.is_dir() && platform == "windows"))
        {
            continue;
        }
        let Some(at) = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|t| t.as_secs() as i64)
        else {
            continue;
        };
        if at < since {
            continue;
        }
        let version = if platform == "macos" {
            let Some(v) = apple_header(&entry.path(), bundle) else {
                continue;
            };
            v
        } else {
            "0.0.0".into()
        };
        // Same OS report and installation always yield the same id across restarts.
        let mut h = Sha256::new();
        h.update(&cfg.install_id);
        h.update(name.as_bytes());
        h.update(at.to_le_bytes());
        let id = format!("{:x}", h.finalize())[..32].to_owned();
        let path = outbox(base).join(format!("{id}.json"));
        let event = Event {
            id,
            app: app.into(),
            platform: platform.into(),
            version,
            code: "session_crash".into(),
            area: "app".into(),
            line: 0,
            exit: None,
            at,
        };
        if let Ok(bytes) = serde_json::to_vec(&event) {
            complete &= atomic_write_bytes(&path, &bytes).is_ok();
        }
    }
    complete
}

pub(super) fn collect(base: &Path) {
    let Some(cfg) = settings(base) else { return };
    if !cfg.consent_reviewed || !cfg.share_crash_reports || cfg.suite_crash_since <= 0 {
        return;
    }
    let cursor = base.join("suite-crash-cursor-v1");
    let now = chrono::Utc::now().timestamp();
    let since = fs::read_to_string(&cursor)
        .ok()
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
        .min(now)
        .max(cfg.suite_crash_since);
    if directories()
        .iter()
        .all(|root| scan(base, root, std::env::consts::OS, &cfg, since))
    {
        let _ = atomic_write_bytes(&cursor, now.to_string().as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn os_sources_only_recognize_distinct_suite_apps() {
        for (name, os, expected) in [
            ("AppCrash_cluster.exe_abcd", "windows", "Cluster"),
            ("OBLITERATE.EXE.128.dmp", "windows", "Obliterate"),
            ("core.kepler.999.abc", "linux", "Kepler"),
            ("_opt_tess.1000.crash", "linux", "Tess"),
            ("tess-2026-12-12.ips", "macos", "Tess"),
        ] {
            assert_eq!(source(name, os).unwrap().0, expected);
        }
        for file in [
            "core.tessellate.123",
            "Other.ips",
            "cluster-helper.exe.42.dmp",
            "core.unknown.1",
        ] {
            for os in ["macos", "windows", "linux"] {
                assert!(source(file, os).is_none());
            }
        }
    }
    #[test]
    fn checks_bundle_time_and_id_without_uploading_crash_text() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let file = dir.join("cluster-2026.ips");
        let cfg = TelemetryPrivacyConfig::default();
        fs::write(&file, r#"{"bundleID":"other","bug_type":"309"}"#).unwrap();
        scan(dir, dir, "macos", &cfg, 0);
        assert_eq!(pending(dir).count(), 0);
        fs::write(&file,"{\"bundleID\":\"com.m4qsz.agenda-equipo\",\"bug_type\":\"309\",\"app_version\":\"0.2.43\"}\nsecret").unwrap();
        scan(dir, dir, "macos", &cfg, i64::MAX);
        assert_eq!(pending(dir).count(), 0);
        for _ in 0..2 {
            scan(dir, dir, "macos", &cfg, 0);
        }
        assert_eq!(pending(dir).count(), 1);
        let text = fs::read_to_string(pending(dir).next().unwrap()).unwrap();
        assert!(!text.contains("secret") && !text.contains(".ips") && text.contains("0.2.43"));
    }
}
