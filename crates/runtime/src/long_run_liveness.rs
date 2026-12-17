//! Detección `$0` de progreso real en transcripciones nativas y subagentes de CLIs
//! (Antigravity `invoke_subagent`, Claude Code `subagents/`, Codex `sessions/`)
//! para evitar falsos positivos del watchdog silencioso cuando el padre espera reactivamente.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use orchestrator_core::AgentKind;

/// Techo ampliado cuando el CLI tiene subagentes nativos en vuelo (p. ej. `agy invoke_subagent`
/// o `claude Agent`) que pueden pensar varios minutos en un paso antes de volcar disco.
pub const SILENT_HANG_NATIVE_SUBAGENT_SECS: u64 = 600;

/// Tope máximo de lectura desde el final del `transcript.jsonl` padre (evita leer MB enteros).
const MAX_TRANSCRIPT_TAIL_BYTES: u64 = 512 * 1024;
/// Tolerancia de desfase reloj-sistema de archivos (mtime ligeramente futuro).
const MAX_FUTURE_SKEW_SECS: u64 = 60;

/// Resultado de evaluación pura del watchdog silencioso para un hilo activo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchdogVerdict {
    /// El turno sigue vivo (recibió eventos recientes o actividad nativa/subagente en disco).
    Alive { active_native_subagents: usize },
    /// Silencio sostenido por encima del umbral efectivo (`timeout_mins` para el mensaje de UI).
    Hung { timeout_mins: u64 },
}

/// Evalúa si un turno activo debe considerarse colgado combinando silencio de stdout,
/// procesos hijos activos (`cargo`, `rustc`, shells) y actividad nativa en disco (transcripts/subagentes).
pub fn evaluate_watchdog_timeout(
    ui_silence_secs: u64,
    has_active_child_proc: bool,
    native: Option<&NativeLivenessReport>,
) -> WatchdogVerdict {
    let active_subs = native.map(|r| r.active_native_subagents).unwrap_or(0);
    let threshold_secs = if has_active_child_proc {
        super::SILENT_HANG_ACTIVE_PROC_SECS
    } else if active_subs > 0 {
        SILENT_HANG_NATIVE_SUBAGENT_SECS
    } else {
        super::SILENT_HANG_SECS
    };
    let effective_silence_secs = match native.and_then(|r| r.latest_activity_age_secs) {
        Some(native_age) => ui_silence_secs.min(native_age),
        None => ui_silence_secs,
    };
    if effective_silence_secs >= threshold_secs {
        WatchdogVerdict::Hung {
            timeout_mins: (threshold_secs / 60).max(1),
        }
    } else {
        WatchdogVerdict::Alive {
            active_native_subagents: active_subs,
        }
    }
}

/// Entrada de sondeo para un hilo activo cuyo stream stdout lleva silencio sostenido.
#[derive(Debug, Clone)]
pub struct NativeLivenessProbe {
    pub thread_id: String,
    pub kind: AgentKind,
    pub cli_session_id: String,
    pub working_dir: PathBuf,
}

/// Resultado de actividad real observada en disco para un hilo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NativeLivenessReport {
    /// Segundos transcurridos desde la escritura más reciente del transcript padre o sus subagentes.
    pub latest_activity_age_secs: Option<u64>,
    /// Número de subagentes nativos vivos/en curso detectados en el turno actual.
    pub active_native_subagents: usize,
}

fn user_home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Sondea en disco la actividad nativa de un conjunto de hilos silenciosos.
pub fn probe_threads_native_liveness(
    probes: &[NativeLivenessProbe],
) -> HashMap<String, NativeLivenessReport> {
    let mut out = HashMap::new();
    let Some(home) = user_home_dir() else {
        return out;
    };
    let now = SystemTime::now();
    for probe in probes {
        if probe.cli_session_id.trim().is_empty() {
            continue;
        }
        let report = probe_native_liveness_in(&home, probe, now);
        if report.latest_activity_age_secs.is_some() || report.active_native_subagents > 0 {
            out.insert(probe.thread_id.clone(), report);
        }
    }
    out
}

/// Versión determinista inyectando `home` y `now` (para pruebas unitarias reproducibles).
pub fn probe_native_liveness_in(
    home: &Path,
    probe: &NativeLivenessProbe,
    now: SystemTime,
) -> NativeLivenessReport {
    match probe.kind {
        AgentKind::Antigravity => probe_agy_liveness(home, &probe.cli_session_id, now),
        AgentKind::ClaudeCode => probe_claude_liveness(home, &probe.cli_session_id, now),
        AgentKind::CodexCli => probe_codex_liveness(home, &probe.cli_session_id, now),
        AgentKind::OpenCode => NativeLivenessReport::default(),
    }
}

fn mtime_of(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn update_newest(newest: &mut Option<SystemTime>, candidate: Option<SystemTime>) {
    let Some(cand) = candidate else {
        return;
    };
    match newest {
        Some(cur) if *cur >= cand => {}
        _ => *newest = Some(cand),
    }
}

fn age_secs_from(mtime: SystemTime, now: SystemTime) -> Option<u64> {
    match now.duration_since(mtime) {
        Ok(d) => Some(d.as_secs()),
        Err(skew) if skew.duration().as_secs() <= MAX_FUTURE_SKEW_SECS => Some(0),
        Err(_) => None,
    }
}

fn read_file_tail(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(max_bytes);
    if start > 0 {
        file.seek(SeekFrom::Start(start)).ok()?;
    }
    let mut buf = Vec::with_capacity((len - start) as usize);
    file.read_to_end(&mut buf).ok()?;
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    // Si empezamos a mitad de una línea JSONL, descartar el fragmento inicial incompleto.
    if start > 0
        && let Some(nl) = text.find('\n')
    {
        text.drain(..=nl);
    }
    Some(text)
}

fn is_valid_cid_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn looks_like_conv_id(s: &str) -> bool {
    s.len() >= 16 && s.len() <= 64 && s.bytes().all(is_valid_cid_char) && s.contains('-')
}

/// Extrae `conversationId` o rutas `/brain/<uuid>/.system_generated/` desde una línea de `transcript.jsonl`.
fn extract_agy_spawned_subagents(line: &str, out: &mut Vec<String>) {
    // 1) Contenido JSON serializado dentro de `transcript.jsonl`: \"conversationId\": \"<uuid>\"
    for needle in [r#"\"conversationId\":"#, r#""conversationId":"#] {
        let mut rest = line;
        while let Some(idx) = rest.find(needle) {
            rest = &rest[idx + needle.len()..];
            let trimmed = rest.trim_start();
            let val_rest = trimmed
                .strip_prefix(r#"\""#)
                .or_else(|| trimmed.strip_prefix('"'));
            if let Some(after_q) = val_rest {
                let end = after_q
                    .bytes()
                    .take_while(|&b| is_valid_cid_char(b))
                    .count();
                let cand = &after_q[..end];
                if looks_like_conv_id(cand) && !out.iter().any(|x| x == cand) {
                    out.push(cand.to_string());
                }
            }
        }
    }
    // 2) Fallback: `logAbsoluteUri` con `/brain/<uuid>/.system_generated/`
    let marker = "/brain/";
    let mut rest = line;
    while let Some(idx) = rest.find(marker) {
        rest = &rest[idx + marker.len()..];
        let end = rest.bytes().take_while(|&b| is_valid_cid_char(b)).count();
        let cand = &rest[..end];
        if looks_like_conv_id(cand)
            && rest[end..].starts_with("/.system_generated/")
            && !out.iter().any(|x| x == cand)
        {
            out.push(cand.to_string());
        }
    }
}

/// Extrae `sender=<uuid>` de `<SYSTEM_MESSAGE>` cuando un subagente responde al padre.
fn extract_agy_replied_sender(line: &str, out: &mut HashSet<String>) {
    let marker = "sender=";
    let mut rest = line;
    while let Some(idx) = rest.find(marker) {
        rest = &rest[idx + marker.len()..];
        let end = rest.bytes().take_while(|&b| is_valid_cid_char(b)).count();
        let cand = &rest[..end];
        if looks_like_conv_id(cand) {
            out.insert(cand.to_string());
        }
    }
}

fn probe_agy_liveness(home: &Path, conv_id: &str, now: SystemTime) -> NativeLivenessReport {
    let brain_root = home.join(".gemini").join("antigravity-cli").join("brain");
    let parent_logs = brain_root
        .join(conv_id)
        .join(".system_generated")
        .join("logs");
    let parent_compact = parent_logs.join("transcript.jsonl");
    let parent_full = parent_logs.join("transcript_full.jsonl");

    let mut parent_newest: Option<SystemTime> = None;
    update_newest(&mut parent_newest, mtime_of(&parent_compact));
    update_newest(&mut parent_newest, mtime_of(&parent_full));
    let mut newest: Option<SystemTime> = parent_newest;

    let transcript_path = if parent_compact.is_file() {
        &parent_compact
    } else if parent_full.is_file() {
        &parent_full
    } else {
        return NativeLivenessReport {
            latest_activity_age_secs: newest.and_then(|m| age_secs_from(m, now)),
            active_native_subagents: 0,
        };
    };

    let mut spawned: Vec<String> = Vec::new();
    let mut replied: HashSet<String> = HashSet::new();

    if let Some(tail) = read_file_tail(transcript_path, MAX_TRANSCRIPT_TAIL_BYTES) {
        let lines: Vec<&str> = tail.lines().collect();
        // Ubicar el último turno de usuario explícito para no arrastrar subagentes de turnos anteriores.
        let turn_start = lines
            .iter()
            .rposition(|l| {
                l.contains(r#""type":"USER_INPUT""#) && l.contains(r#""source":"USER_EXPLICIT""#)
            })
            .unwrap_or(0);
        for line in &lines[turn_start..] {
            if line.contains("All your subagents and background tasks have been stopped") {
                spawned.clear();
                replied.clear();
                continue;
            }
            if line.contains("Created the following subagent:")
                || line.contains("logAbsoluteUri")
            {
                extract_agy_spawned_subagents(line, &mut spawned);
            }
            if line.contains(r#""type":"SYSTEM_MESSAGE""#) && line.contains("sender=") {
                extract_agy_replied_sender(line, &mut replied);
            }
        }
    }

    spawned.retain(|cid| cid != conv_id);

    let mut active_native_subagents = 0usize;
    for sub_cid in &spawned {
        let sub_sys = brain_root.join(sub_cid).join(".system_generated");
        let sub_logs = sub_sys.join("logs");
        let mut sub_newest: Option<SystemTime> = None;
        update_newest(&mut sub_newest, mtime_of(&sub_logs.join("transcript.jsonl")));
        update_newest(&mut sub_newest, mtime_of(&sub_logs.join("transcript_full.jsonl")));
        update_newest(&mut sub_newest, mtime_of(&sub_sys.join("steps")));
        update_newest(&mut newest, sub_newest);

        let wrote_after_parent = match (sub_newest, parent_newest) {
            (Some(s), Some(p)) => s > p,
            (Some(_), None) => true,
            _ => false,
        };
        if !replied.contains(sub_cid) || wrote_after_parent {
            active_native_subagents += 1;
        }
    }

    NativeLivenessReport {
        latest_activity_age_secs: newest.and_then(|m| age_secs_from(m, now)),
        active_native_subagents,
    }
}

fn probe_claude_liveness(home: &Path, session_id: &str, now: SystemTime) -> NativeLivenessReport {
    let projects_dir = home.join(".claude").join("projects");
    let Ok(entries) = std::fs::read_dir(&projects_dir) else {
        return NativeLivenessReport::default();
    };
    let jsonl_name = format!("{session_id}.jsonl");
    let mut newest: Option<SystemTime> = None;
    let mut active_native_subagents = 0usize;

    for entry in entries.flatten() {
        let proj = entry.path();
        if !proj.is_dir() {
            continue;
        }
        let main_log = proj.join(&jsonl_name);
        let sess_dir = proj.join(session_id);
        if !main_log.is_file() && !sess_dir.is_dir() {
            continue;
        }
        update_newest(&mut newest, mtime_of(&main_log));
        let sub_dir = sess_dir.join("subagents");
        if let Ok(subs) = std::fs::read_dir(&sub_dir) {
            for sub in subs.flatten() {
                let p = sub.path();
                if p.extension().is_some_and(|e| e == "jsonl") {
                    let sub_mt = mtime_of(&p);
                    update_newest(&mut newest, sub_mt);
                    if sub_mt
                        .and_then(|m| age_secs_from(m, now))
                        .is_some_and(|age| age < SILENT_HANG_NATIVE_SUBAGENT_SECS)
                    {
                        active_native_subagents += 1;
                    }
                }
            }
        }
        update_newest(&mut newest, mtime_of(&sess_dir.join("tool-results")));
        break;
    }

    NativeLivenessReport {
        latest_activity_age_secs: newest.and_then(|m| age_secs_from(m, now)),
        active_native_subagents,
    }
}

fn probe_codex_liveness(home: &Path, session_id: &str, now: SystemTime) -> NativeLivenessReport {
    let sessions_root = home.join(".codex").join("sessions");
    if !sessions_root.is_dir() {
        return NativeLivenessReport::default();
    }
    let dt_now: chrono::DateTime<chrono::Utc> = now.into();
    let mut newest: Option<SystemTime> = None;
    for day_offset in [0i64, 1] {
        let day = dt_now - chrono::Duration::days(day_offset);
        let dir = sessions_root
            .join(day.format("%Y").to_string())
            .join(day.format("%m").to_string())
            .join(day.format("%d").to_string());
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "jsonl")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.contains(session_id))
            {
                update_newest(&mut newest, mtime_of(&p));
            }
        }
    }

    NativeLivenessReport {
        latest_activity_age_secs: newest.and_then(|m| age_secs_from(m, now)),
        active_native_subagents: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn set_mtime(path: &Path, t: SystemTime) {
        let f = File::options().write(true).open(path).unwrap();
        let times = std::fs::FileTimes::new().set_modified(t);
        f.set_times(times).unwrap();
    }

    #[test]
    fn agy_liveness_tracks_active_native_subagent_transcripts_and_ignores_prior_turns() {
        let tmp = tempfile::tempdir().unwrap();
        let brain = tmp.path().join(".gemini/antigravity-cli/brain");
        let parent_cid = "cbbf27dc-38cf-4faf-9196-ff4cc268a802";
        let old_sub_cid = "0298bca4-50a3-4e7a-99cb-3cd0b648898d";
        let live_sub_cid = "31b174bf-4e37-4500-bbf0-8243be19f2ed";

        let parent_logs = brain.join(parent_cid).join(".system_generated/logs");
        std::fs::create_dir_all(&parent_logs).unwrap();
        let parent_tr = parent_logs.join("transcript.jsonl");
        let content = format!(
            concat!(
                "{{\"step_index\":1,\"source\":\"USER_EXPLICIT\",\"type\":\"USER_INPUT\",\"content\":\"old turn\"}}\n",
                "{{\"step_index\":2,\"type\":\"GENERIC\",\"content\":\"Created the following subagent:\\n{{\\n  \\\"conversationId\\\":  \\\"{old}\\\"\\n}}\"}}\n",
                "{{\"step_index\":10,\"source\":\"USER_EXPLICIT\",\"type\":\"USER_INPUT\",\"content\":\"new turn\"}}\n",
                "{{\"step_index\":11,\"type\":\"GENERIC\",\"content\":\"Created the following subagent:\\n{{\\n  \\\"conversationId\\\":  \\\"{live}\\\",\\n  \\\"logAbsoluteUri\\\": \\\"file:///C:/Users/x/.gemini/antigravity-cli/brain/{live}/.system_generated/logs/transcript.jsonl\\\"\\n}}\"}}\n"
            ),
            old = old_sub_cid,
            live = live_sub_cid,
        );
        std::fs::write(&parent_tr, content).unwrap();

        let old_sub_logs = brain.join(old_sub_cid).join(".system_generated/logs");
        std::fs::create_dir_all(&old_sub_logs).unwrap();
        let old_sub_tr = old_sub_logs.join("transcript.jsonl");
        std::fs::write(&old_sub_tr, "{}\n").unwrap();

        let live_sub_logs = brain.join(live_sub_cid).join(".system_generated/logs");
        std::fs::create_dir_all(&live_sub_logs).unwrap();
        let live_sub_tr = live_sub_logs.join("transcript.jsonl");
        std::fs::write(&live_sub_tr, "{\"step_index\":46}\n").unwrap();

        let now = SystemTime::now();
        // Parent silent for 8 min (> 420s), old subagent modified 5s ago (ignored!), live subagent modified 20s ago.
        set_mtime(&parent_tr, now - Duration::from_secs(480));
        set_mtime(&old_sub_tr, now - Duration::from_secs(5));
        set_mtime(&live_sub_tr, now - Duration::from_secs(20));

        let probe = NativeLivenessProbe {
            thread_id: "t1".into(),
            kind: AgentKind::Antigravity,
            cli_session_id: parent_cid.into(),
            working_dir: tmp.path().to_path_buf(),
        };
        let report = probe_native_liveness_in(tmp.path(), &probe, now);
        assert_eq!(report.active_native_subagents, 1);
        let age = report.latest_activity_age_secs.expect("fresh subagent age");
        assert!(
            (18..=25).contains(&age),
            "expected ~20s age from live subagent (not 5s from old turn), got {age}s"
        );
    }

    #[test]
    fn agy_liveness_clears_stopped_subagents_and_ages_out_when_truly_hung() {
        let tmp = tempfile::tempdir().unwrap();
        let brain = tmp.path().join(".gemini/antigravity-cli/brain");
        let parent_cid = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
        let sub_cid = "11111111-2222-3333-4444-555555555555";

        let parent_logs = brain.join(parent_cid).join(".system_generated/logs");
        std::fs::create_dir_all(&parent_logs).unwrap();
        let parent_tr = parent_logs.join("transcript.jsonl");
        let content = format!(
            concat!(
                "{{\"step_index\":1,\"source\":\"USER_EXPLICIT\",\"type\":\"USER_INPUT\",\"content\":\"go\"}}\n",
                "{{\"step_index\":2,\"type\":\"GENERIC\",\"content\":\"Created the following subagent:\\n{{\\n  \\\"conversationId\\\":  \\\"{sub}\\\"\\n}}\"}}\n",
                "{{\"step_index\":3,\"type\":\"SYSTEM_MESSAGE\",\"content\":\"[Notice] All your subagents and background tasks have been stopped due to server restart.\"}}\n"
            ),
            sub = sub_cid,
        );
        std::fs::write(&parent_tr, content).unwrap();

        let sub_logs = brain.join(sub_cid).join(".system_generated/logs");
        std::fs::create_dir_all(&sub_logs).unwrap();
        let sub_tr = sub_logs.join("transcript.jsonl");
        std::fs::write(&sub_tr, "{}\n").unwrap();

        let now = SystemTime::now();
        set_mtime(&parent_tr, now - Duration::from_secs(500));
        set_mtime(&sub_tr, now - Duration::from_secs(10));

        let probe = NativeLivenessProbe {
            thread_id: "t1".into(),
            kind: AgentKind::Antigravity,
            cli_session_id: parent_cid.into(),
            working_dir: tmp.path().to_path_buf(),
        };
        let report = probe_native_liveness_in(tmp.path(), &probe, now);
        assert_eq!(report.active_native_subagents, 0);
        let age = report.latest_activity_age_secs.expect("parent age");
        assert!(age >= 495, "expected stale parent age ~500s, got {age}s");
    }

    #[test]
    fn claude_liveness_detects_active_subagent_jsonl() {
        let tmp = tempfile::tempdir().unwrap();
        let sess_id = "c7f7bd77-0618-4954-b5db-24139d1beb83";
        let proj = tmp.path().join(".claude/projects/C--demo-proj");
        let sub_dir = proj.join(sess_id).join("subagents");
        std::fs::create_dir_all(&sub_dir).unwrap();
        let main_log = proj.join(format!("{sess_id}.jsonl"));
        let sub_log = sub_dir.join("agent-1.jsonl");
        std::fs::write(&main_log, "{}\n").unwrap();
        std::fs::write(&sub_log, "{}\n").unwrap();

        let now = SystemTime::now();
        set_mtime(&main_log, now - Duration::from_secs(480));
        set_mtime(&sub_log, now - Duration::from_secs(15));

        let probe = NativeLivenessProbe {
            thread_id: "t-claude".into(),
            kind: AgentKind::ClaudeCode,
            cli_session_id: sess_id.into(),
            working_dir: tmp.path().to_path_buf(),
        };
        let report = probe_native_liveness_in(tmp.path(), &probe, now);
        assert_eq!(report.active_native_subagents, 1);
        let age = report.latest_activity_age_secs.expect("subagent age");
        assert!((12..=20).contains(&age), "expected ~15s, got {age}s");
    }

    #[test]
    fn agy_liveness_marks_replied_subagent_inactive_once_quiet() {
        let tmp = tempfile::tempdir().unwrap();
        let brain = tmp.path().join(".gemini/antigravity-cli/brain");
        let parent_cid = "bbbbbbbb-cccc-dddd-eeee-ffffffffffff";
        let sub_cid = "99999999-8888-7777-6666-555555555555";

        let parent_logs = brain.join(parent_cid).join(".system_generated/logs");
        std::fs::create_dir_all(&parent_logs).unwrap();
        let parent_tr = parent_logs.join("transcript.jsonl");
        let content = format!(
            concat!(
                "{{\"step_index\":1,\"source\":\"USER_EXPLICIT\",\"type\":\"USER_INPUT\",\"content\":\"go\"}}\n",
                "{{\"step_index\":2,\"type\":\"GENERIC\",\"content\":\"Created the following subagent:\\n{{\\n  \\\"conversationId\\\":  \\\"{sub}\\\"\\n}}\"}}\n",
                "{{\"step_index\":3,\"source\":\"SYSTEM\",\"type\":\"SYSTEM_MESSAGE\",\"content\":\"[Message] sender={sub} content=done\"}}\n"
            ),
            sub = sub_cid,
        );
        std::fs::write(&parent_tr, content).unwrap();

        let sub_logs = brain.join(sub_cid).join(".system_generated/logs");
        std::fs::create_dir_all(&sub_logs).unwrap();
        let sub_tr = sub_logs.join("transcript.jsonl");
        std::fs::write(&sub_tr, "{}\n").unwrap();

        let now = SystemTime::now();
        set_mtime(&parent_tr, now - Duration::from_secs(450));
        set_mtime(&sub_tr, now - Duration::from_secs(460));

        let probe = NativeLivenessProbe {
            thread_id: "t1".into(),
            kind: AgentKind::Antigravity,
            cli_session_id: parent_cid.into(),
            working_dir: tmp.path().to_path_buf(),
        };
        let report = probe_native_liveness_in(tmp.path(), &probe, now);
        assert_eq!(report.active_native_subagents, 0);
        assert_eq!(
            evaluate_watchdog_timeout(450, false, Some(&report)),
            WatchdogVerdict::Hung { timeout_mins: 7 }
        );
    }

    #[test]
    fn watchdog_verdict_protects_live_subagents_and_catches_real_hangs() {
        // Exact incident pattern: parent silent 427s (>7 min), 4 native subagents wrote 20s ago.
        let live_subs = NativeLivenessReport {
            latest_activity_age_secs: Some(20),
            active_native_subagents: 4,
        };
        assert_eq!(
            evaluate_watchdog_timeout(427, false, Some(&live_subs)),
            WatchdogVerdict::Alive {
                active_native_subagents: 4,
            }
        );

        // Truly hung native subagents: all quiet for >= 10 min -> still caught cleanly!
        let dead_subs = NativeLivenessReport {
            latest_activity_age_secs: Some(SILENT_HANG_NATIVE_SUBAGENT_SECS),
            active_native_subagents: 4,
        };
        assert_eq!(
            evaluate_watchdog_timeout(605, false, Some(&dead_subs)),
            WatchdogVerdict::Hung { timeout_mins: 10 }
        );

        // No subagents, no child proc, quiet >= 7 min -> hung at 7 min.
        assert_eq!(
            evaluate_watchdog_timeout(420, false, None),
            WatchdogVerdict::Hung { timeout_mins: 7 }
        );

        // Active build child proc (`cargo`/`rustc`) -> ceiling stays 20 min.
        assert_eq!(
            evaluate_watchdog_timeout(900, true, None),
            WatchdogVerdict::Alive {
                active_native_subagents: 0,
            }
        );
        assert_eq!(
            evaluate_watchdog_timeout(1200, true, None),
            WatchdogVerdict::Hung { timeout_mins: 20 }
        );
    }
}
