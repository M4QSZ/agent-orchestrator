//! Cockpit is the only reader. Clients send anonymous diagnostic codes.
//! Authorization is a signed, short-lived grant for a random per-process key.
mod collector;
mod github;
pub(crate) use collector::{capture, diagnostic, preview, revoke, telemetry};
pub use collector::{clean_shutdown, panic_at, pet_window_failed, start, update_failed};
pub use github::suite_releases;

use ring::rand::{SecureRandom, SystemRandom};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    sync::{Mutex, OnceLock},
    time::Duration,
};
const ENDPOINT: &str = "https://cockpit-bug-inbox.maqzdev.workers.dev/v1";

fn random_hex<const N: usize>() -> Result<String, String> {
    let mut buf = [0; N];
    SystemRandom::new()
        .fill(&mut buf)
        .map_err(|_| "No se pudo generar el identificador temporal.")?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn client() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .redirects(0)
            .user_agent("Cockpit-Runtime/1.0")
            .timeout_connect(Duration::from_secs(5))
            .timeout(Duration::from_secs(12))
            .build()
    })
}

#[derive(Default, Clone, Copy)]
pub struct Filters {
    pub app: &'static str,
    pub platform: &'static str,
    pub offset: u64,
    pub before: u64,
}

#[derive(Deserialize, Clone)]
pub struct Group {
    pub app: String,
    pub platform: String,
    pub version: String,
    pub code: String,
    pub area: String,
    pub line: u32,
    pub exit: Option<i32>,
    pub count: u64,
    pub first: i64,
    pub last: i64,
}
#[derive(Deserialize, Default, Clone)]
pub struct Page {
    pub rows: Vec<Group>,
    pub before: u64,
    pub more: bool,
}

fn read_page(key: &str, f: Filters) -> Result<Option<Page>, String> {
    let resp = client()
        .post(&format!("{ENDPOINT}/inbox"))
        .set("Authorization", &format!("Bearer {key}"))
        .query("app", f.app)
        .query("platform", f.platform)
        .query("offset", &f.offset.to_string())
        .query("before", &f.before.to_string())
        .call();
    let mut bytes = Vec::new();
    match resp {
        Err(ureq::Error::Status(403, _)) => return Ok(None),
        Ok(resp) if resp.status() == 200 => {
            resp.into_reader()
                .take(65536)
                .read_to_end(&mut bytes)
                .map_err(|_| "Respuesta incompleta.")?;
        }
        _ => {
            return Err(
                "La bandeja no está disponible. Revisa tu conexión e inténtalo de nuevo.".into(),
            );
        }
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| "Respuesta de bandeja no válida.".into())
}

fn tr(en: &'static str, es: &'static str) -> String {
    if crate::app_settings::load_snapshot()
        .ui_language
        .eq_ignore_ascii_case("en")
    {
        en.into()
    } else {
        es.into()
    }
}

/// Never exchange an account token with the collector. The GitHub-issued OIDC
/// identity attests to the hash of the secret held only by this process.
pub fn load(f: Filters) -> Result<Page, String> {
    static SESSION: Mutex<Option<(String, String)>> = Mutex::new(None);
    let actor = github::api(&["user", "--jq", ".id"])?;
    if !matches!(actor.trim(), "175517184" | "367147582") {
        return Err(tr(
            "Access is restricted to Cockpit creators and moderators.",
            "Acceso reservado a creadores y moderadores de Cockpit.",
        ));
    }
    let mut session = SESSION.lock().map_err(|_| {
        tr("Session unavailable.", "Sesión no disponible.")
    })?;
    if let Some((who, key)) = session.as_ref()
        && who == &actor
        && let Some(page) = read_page(key, f)?
    {
        return Ok(page);
    }
    *session = None;
    let key = random_hex::<32>()?;
    let challenge = format!("inputs[challenge]={:x}", Sha256::digest(key.as_bytes()));
    github::api(&[
        "-X",
        "POST",
        "repos/M4QSZ/agent-orchestrator/actions/workflows/bug-inbox.yml/dispatches",
        "-f",
        "ref=main",
        "-f",
        &challenge,
    ])?;
    for _ in 0..28 {
        std::thread::sleep(Duration::from_secs(3));
        if let Some(page) = read_page(&key, f)? {
            *session = Some((actor, key));
            return Ok(page);
        }
    }
    Err(tr(
        "GitHub did not confirm access in time. Check GitHub Actions.",
        "GitHub no confirmó el acceso a tiempo. Comprueba GitHub Actions.",
    ))
}

#[test]
#[ignore = "requires a signed-in GitHub moderator, dispatches an access workflow"]
fn verified_reader_can_filter_live_reports() {
    let releases = suite_releases("Agenda-Equipo", 16).unwrap();
    let releases: serde_json::Value = serde_json::from_str(&releases).unwrap();
    assert!(!releases["releases"].as_array().unwrap().is_empty());
    let page = load(Filters::default()).unwrap();
    let filtered = load(Filters {
        app: "Cockpit",
        platform: "windows",
        ..Default::default()
    })
    .unwrap();
    assert!(
        filtered
            .rows
            .iter()
            .all(|g| g.app == "Cockpit" && g.platform == "windows")
    );
    eprintln!(
        "Verified groups {} / Windows {}",
        page.rows.len(),
        filtered.rows.len()
    );
    for row in page.rows.iter().filter(|r| r.version == "0.0.0") {
        eprintln!("{} {} {} x{}", row.app, row.platform, row.code, row.count);
    }
}
