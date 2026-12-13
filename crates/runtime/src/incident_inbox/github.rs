//! Only fixed GitHub API routes are exposed. Never read or forward the gh credential.
use std::io::{Read, Seek, SeekFrom};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub(super) fn api(args: &[&str]) -> Result<String, String> {
    let exe = if cfg!(target_os = "windows") {
        "gh.exe"
    } else {
        "gh"
    };
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let roots = std::env::split_paths(&paths)
        .chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(std::path::PathBuf::from))
        .chain(
            std::env::var_os("ProgramFiles")
                .map(|d| std::path::PathBuf::from(d).join("GitHub CLI")),
        );
    let path = roots
        .filter(|p| p.is_absolute())
        .map(|p| p.join(exe))
        .find(|p| p.is_file())
        .ok_or("Instala GitHub CLI y ejecuta gh auth login.")?;
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut output = tempfile::tempfile().map_err(|e| e.to_string())?;
    let mut child = cmd
        .args(["api", "--hostname", "github.com"])
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(output.try_clone().map_err(|e| e.to_string())?)
        .spawn()
        .map_err(|_| "No se pudo abrir GitHub CLI.")?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if !status.success() {
                return Err("GitHub no confirmó el acceso. Revisa gh auth status, los permisos y la conexión.".into());
            }
            break;
        }
        if start.elapsed() > Duration::from_secs(18) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("GitHub no respondió a tiempo.".into());
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    output.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut body = String::new();
    output
        .take(65536)
        .read_to_string(&mut body)
        .map_err(|e| e.to_string())?;
    Ok(body)
}

pub fn suite_releases(repo: &str, limit: u64) -> Result<String, String> {
    if !matches!(repo, "Agenda-Equipo" | "agent-orchestrator") {
        return Err("Repositorio ajeno a Cockpit Suite.".into());
    }
    let url = format!(
        "repos/M4QSZ/{repo}/releases?page=1&per_page={}",
        limit.clamp(1, 100)
    );
    let out = api(&[
        &url,
        "--jq",
        "[.[] | {tag_name,published_at,prerelease,draft,html_url}]",
    ])?;
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(&out).map_err(|_| "GitHub devolvió una respuesta incompleta.")?;
    Ok(serde_json::json!({"repo":repo, "releases":rows}).to_string())
}

#[test]
fn only_suite_repositories_can_be_queried() {
    for repo in ["other", "Agenda-Equipo?query", "../other", "--hostname"] {
        assert!(suite_releases(repo, 16).is_err());
    }
}
