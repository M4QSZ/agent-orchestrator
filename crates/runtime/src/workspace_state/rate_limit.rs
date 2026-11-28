//! Detección de límites temporales de cuota y cálculo de marca UTC para reanudación automática.

use chrono::{DateTime, Datelike as _, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};

use crate::accounts::PlanQuotaWindow;

fn parse_duration_secs_after(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let markers = [
        "try again in ",
        "retry in ",
        "wait ",
        "resets in ",
        "reintentar en ",
        "espera ",
    ];
    let slice = markers
        .iter()
        .find_map(|m| lower.find(m).map(|idx| &lower[idx + m.len()..]))?;

    let mut total_secs: f64 = 0.0;
    let mut matched_any = false;
    let bytes = slice.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && i < 48 {
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b',') {
            i += 1;
        }
        let num_start = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
            i += 1;
        }
        if i == num_start {
            break;
        }
        let Ok(val) = slice[num_start..i].parse::<f64>() else {
            break;
        };
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        let unit_start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        let unit = &slice[unit_start..i];
        let mult = if unit.starts_with('h') {
            3600.0
        } else if unit.starts_with('m') {
            60.0
        } else if unit.starts_with('s') {
            1.0
        } else {
            break;
        };
        total_secs += val * mult;
        matched_any = true;
    }
    matched_any.then(|| total_secs.ceil().max(1.0) as i64)
}

fn parse_ddmm_hhmm_utc(label: &str, now_local: DateTime<Local>) -> Option<i64> {
    let parts: Vec<&str> = label.trim().split_whitespace().collect();
    if parts.len() == 2 {
        let dp: Vec<&str> = parts[0].split('/').collect();
        let tp: Vec<&str> = parts[1].split(':').collect();
        if dp.len() == 2 && tp.len() == 2 {
            let day: u32 = dp[0].parse().ok()?;
            let month: u32 = dp[1].parse().ok()?;
            let hour: u32 = tp[0].parse().ok()?;
            let min: u32 = tp[1].parse().ok()?;
            let year = now_local.date_naive().year();
            let d = NaiveDate::from_ymd_opt(year, month, day)?;
            let t = NaiveTime::from_hms_opt(hour, min, 0)?;
            let ndt = NaiveDateTime::new(d, t);
            let mut local_dt = Local.from_local_datetime(&ndt).single()?;
            if local_dt <= now_local {
                let d_next = NaiveDate::from_ymd_opt(year + 1, month, day)?;
                local_dt = Local
                    .from_local_datetime(&NaiveDateTime::new(d_next, t))
                    .single()?;
            }
            return Some(local_dt.with_timezone(&Utc).timestamp());
        }
    }
    None
}

fn parse_clock_reset_utc(text: &str, now_local: DateTime<Local>) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let idx = lower.find("resets ")?;
    let tail = lower[idx + 7..].trim();
    let token: String = tail
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == '/' || *c == ' ')
        .collect();
    let first = token.split_whitespace().next().unwrap_or("");
    let is_pm = first.ends_with("pm");
    let is_am = first.ends_with("am");
    let clean = first.trim_end_matches("pm").trim_end_matches("am");
    if clean.is_empty() {
        return None;
    }
    let (mut h, m) = if let Some((hs, ms)) = clean.split_once(':') {
        (hs.parse::<u32>().ok()?, ms.parse::<u32>().ok()?)
    } else if is_pm || is_am {
        (clean.parse::<u32>().ok()?, 0u32)
    } else {
        return None;
    };
    if is_pm && h < 12 {
        h += 12;
    } else if is_am && h == 12 {
        h = 0;
    }
    let t = NaiveTime::from_hms_opt(h, m, 0)?;
    let mut local_dt = Local
        .from_local_datetime(&NaiveDateTime::new(now_local.date_naive(), t))
        .single()?;
    if local_dt <= now_local {
        let tomorrow = now_local.date_naive().succ_opt()?;
        local_dt = Local
            .from_local_datetime(&NaiveDateTime::new(tomorrow, t))
            .single()?;
    }
    Some(local_dt.with_timezone(&Utc).timestamp())
}

/// Detecta un límite temporal recuperable de cuota/rate-limit y devuelve el timestamp UTC
/// de reanudación (`hora_de_reinicio + 60s` de margen) junto con una etiqueta legible.
pub fn parse_rate_limit_resume_utc_at(
    err_text: &str,
    windows: &[PlanQuotaWindow],
    now_utc: DateTime<Utc>,
) -> Option<(i64, String)> {
    use crate::diagnostics::{FailureKind, classify_failure};
    if classify_failure(err_text) != FailureKind::Quota {
        return None;
    }

    if let Some(secs) = parse_duration_secs_after(err_text) {
        let target = now_utc.timestamp() + secs + 60;
        return Some((target, format!("Reinicio en {secs}s + 60s margen")));
    }

    // Buscar timestamps ISO RFC3339 embebidos en el JSON de error de la API.
    for word in err_text.split(|c: char| c.is_whitespace() || c == '"' || c == ',' || c == '}') {
        if word.len() >= 19
            && word.contains('T')
            && (word.ends_with('Z') || word.contains('+'))
            && let Ok(dt) = DateTime::parse_from_rfc3339(word)
        {
            let ts = dt.with_timezone(&Utc).timestamp();
            if ts >= now_utc.timestamp() && ts <= now_utc.timestamp() + 86_400 * 10 {
                return Some((ts + 60, "Reinicio exacto + 60s".into()));
            }
        }
    }

    let now_local = now_utc.with_timezone(&Local);
    if let Some(ts) = parse_clock_reset_utc(err_text, now_local) {
        return Some((ts + 60, "Reinicio horario + 60s".into()));
    }

    for w in windows {
        if (w.used_percent >= 85.0 || windows.len() == 1)
            && let Some(lbl) = w.reset_label.as_deref()
            && let Some(ts) = parse_ddmm_hhmm_utc(lbl, now_local)
        {
            return Some((ts + 60, format!("{} ({lbl}) + 60s", w.label)));
        }
    }

    // Límite transitorio RPM/TPM/429 sin marca explícita: esperar 1m05s.
    Some((
        now_utc.timestamp() + 65,
        "Espera segura de 1m05s por límite".into(),
    ))
}

/// Variante de [`parse_rate_limit_resume_utc_at`] usando la hora UTC actual.
pub fn parse_rate_limit_resume_utc(
    err_text: &str,
    windows: &[PlanQuotaWindow],
) -> Option<(i64, String)> {
    parse_rate_limit_resume_utc_at(err_text, windows, Utc::now())
}
