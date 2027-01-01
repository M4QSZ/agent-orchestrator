//! Detección de límites temporales de cuota y cálculo de marca UTC para reanudación automática.

use chrono::{DateTime, Datelike as _, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};

use crate::accounts::PlanQuotaWindow;

/// Margen mínimo (segundos) tras el timestamp de reinicio para evitar rebotar en el segundo 0.
pub const RATE_LIMIT_RESUME_MARGIN_SECS: i64 = 5;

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
    let mut parts = tail.split_whitespace();
    let first = parts.next()?;
    let t = parse_12h_or_24h_time(first, parts.next())?;
    let mut local_dt = Local
        .from_local_datetime(&NaiveDateTime::new(now_local.date_naive(), t))
        .earliest()?;
    if local_dt <= now_local {
        let tomorrow = now_local.date_naive().succ_opt()?;
        local_dt = Local
            .from_local_datetime(&NaiveDateTime::new(tomorrow, t))
            .earliest()?;
    }
    Some(local_dt.with_timezone(&Utc).timestamp())
}

fn parse_month_name(token: &str) -> Option<u32> {
    match token {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

fn parse_12h_or_24h_time(time_tok: &str, meridiem: Option<&str>) -> Option<NaiveTime> {
    let raw = time_tok.trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ')' | '!'));
    let (clean, is_am, is_pm) = match meridiem.map(|m| m.trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ')' | '!'))) {
        Some("am") => (raw, true, false),
        Some("pm") => (raw, false, true),
        _ => (
            raw.trim_end_matches("am").trim_end_matches("pm"),
            raw.ends_with("am"),
            raw.ends_with("pm"),
        ),
    };
    if clean.is_empty() {
        return None;
    }
    let (mut h, m) = if let Some((hs, ms)) = clean.split_once(':') {
        (hs.parse::<u32>().ok()?, ms.parse::<u32>().ok()?)
    } else if is_am || is_pm {
        (clean.parse::<u32>().ok()?, 0u32)
    } else {
        return None;
    };
    if is_pm && h < 12 {
        h += 12;
    } else if is_am && h == 12 {
        h = 0;
    }
    NaiveTime::from_hms_opt(h, m, 0)
}

fn parse_try_again_at_utc(text: &str, now_local: DateTime<Local>) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let markers = ["try again at ", "retry at ", "available at ", "reintentar a las "];
    let tail = markers
        .iter()
        .find_map(|m| lower.find(m).map(|idx| lower[idx + m.len()..].trim()))?;
    let words: Vec<&str> = tail.split_whitespace().take(6).collect();
    if words.is_empty() {
        return None;
    }
    // Format: "Dec 31st, 2026 12:16 AM" or "Dec 31, 12:16 AM"
    if let Some(month) = parse_month_name(words[0].trim_end_matches('.')) {
        let day_str = words.get(1)?.trim_end_matches(',');
        let day_digits: String = day_str.chars().take_while(|c| c.is_ascii_digit()).collect();
        let day: u32 = day_digits.parse().ok()?;
        let (year, time_ix) = match words.get(2).and_then(|w| w.trim_end_matches(',').parse::<i32>().ok()) {
            Some(y) if (2020..=2100).contains(&y) => (Some(y), 3usize),
            _ => (None, 2usize),
        };
        let t = parse_12h_or_24h_time(words.get(time_ix)?, words.get(time_ix + 1).copied())?;
        let y = year.unwrap_or_else(|| now_local.date_naive().year());
        let d = NaiveDate::from_ymd_opt(y, month, day)?;
        let mut local_dt = Local.from_local_datetime(&NaiveDateTime::new(d, t)).earliest()?;
        if year.is_none() && local_dt <= now_local {
            let d_next = NaiveDate::from_ymd_opt(y + 1, month, day)?;
            local_dt = Local.from_local_datetime(&NaiveDateTime::new(d_next, t)).earliest()?;
        }
        return Some(local_dt.with_timezone(&Utc).timestamp());
    }
    // Format: "try again at 12:16 AM" or "try again at 14:30"
    let t = parse_12h_or_24h_time(words[0], words.get(1).copied())?;
    let mut local_dt = Local
        .from_local_datetime(&NaiveDateTime::new(now_local.date_naive(), t))
        .earliest()?;
    if local_dt <= now_local {
        let tomorrow = now_local.date_naive().succ_opt()?;
        local_dt = Local
            .from_local_datetime(&NaiveDateTime::new(tomorrow, t))
            .earliest()?;
    }
    Some(local_dt.with_timezone(&Utc).timestamp())
}

/// Extrae una marca explícita de reinicio de cuota (sin aplicar el fallback genérico).
pub fn parse_explicit_rate_limit_reset_utc_at(
    err_text: &str,
    windows: &[PlanQuotaWindow],
    now_utc: DateTime<Utc>,
) -> Option<(i64, String)> {
    use crate::diagnostics::{FailureKind, classify_failure};
    if classify_failure(err_text) != FailureKind::Quota {
        return None;
    }

    if let Some(secs) = parse_duration_secs_after(err_text) {
        let target = now_utc.timestamp() + secs + RATE_LIMIT_RESUME_MARGIN_SECS;
        return Some((
            target,
            format!("Reinicio en {secs}s + {RATE_LIMIT_RESUME_MARGIN_SECS}s margen"),
        ));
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
                return Some((
                    ts + RATE_LIMIT_RESUME_MARGIN_SECS,
                    format!("Reinicio exacto + {RATE_LIMIT_RESUME_MARGIN_SECS}s"),
                ));
            }
        }
    }

    let now_local = now_utc.with_timezone(&Local);
    if let Some(ts) = parse_try_again_at_utc(err_text, now_local) {
        return Some((
            ts + RATE_LIMIT_RESUME_MARGIN_SECS,
            format!("Reinicio programado + {RATE_LIMIT_RESUME_MARGIN_SECS}s"),
        ));
    }
    if let Some(ts) = parse_clock_reset_utc(err_text, now_local) {
        return Some((
            ts + RATE_LIMIT_RESUME_MARGIN_SECS,
            format!("Reinicio horario + {RATE_LIMIT_RESUME_MARGIN_SECS}s"),
        ));
    }

    for w in windows {
        if (w.used_percent >= 85.0 || windows.len() == 1)
            && let Some(lbl) = w.reset_label.as_deref()
            && let Some(ts) = parse_ddmm_hhmm_utc(lbl, now_local)
        {
            return Some((
                ts + RATE_LIMIT_RESUME_MARGIN_SECS,
                format!("{} ({lbl}) + {RATE_LIMIT_RESUME_MARGIN_SECS}s", w.label),
            ));
        }
    }

    None
}

/// Variante de [`parse_explicit_rate_limit_reset_utc_at`] usando la hora UTC actual.
pub fn parse_explicit_rate_limit_reset_utc(
    err_text: &str,
    windows: &[PlanQuotaWindow],
) -> Option<(i64, String)> {
    parse_explicit_rate_limit_reset_utc_at(err_text, windows, Utc::now())
}

/// Detecta un límite temporal recuperable de cuota/rate-limit y devuelve el timestamp UTC
/// de reanudación (`hora_de_reinicio + RATE_LIMIT_RESUME_MARGIN_SECS`) junto con una etiqueta legible.
pub fn parse_rate_limit_resume_utc_at(
    err_text: &str,
    windows: &[PlanQuotaWindow],
    now_utc: DateTime<Utc>,
) -> Option<(i64, String)> {
    use crate::diagnostics::{FailureKind, classify_failure};
    if classify_failure(err_text) != FailureKind::Quota {
        return None;
    }
    if let Some(found) = parse_explicit_rate_limit_reset_utc_at(err_text, windows, now_utc) {
        return Some(found);
    }

    // Límite transitorio RPM/TPM/429 sin marca explícita: esperar 30s.
    Some((
        now_utc.timestamp() + 30,
        "Espera segura de 30s por límite".into(),
    ))
}

/// Variante de [`parse_rate_limit_resume_utc_at`] usando la hora UTC actual.
pub fn parse_rate_limit_resume_utc(
    err_text: &str,
    windows: &[PlanQuotaWindow],
) -> Option<(i64, String)> {
    parse_rate_limit_resume_utc_at(err_text, windows, Utc::now())
}

#[cfg(test)]
mod rate_limit_tests {
    use super::*;

    #[test]
    fn parses_chatgpt_try_again_at_month_day_year_clock() {
        let now_local = Local
            .with_ymd_and_hms(2026, 12, 30, 19, 50, 0)
            .earliest()
            .unwrap();
        let now_utc = now_local.with_timezone(&Utc);
        let msg = "You've hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/settings/usage to purchase more credits or try again at Dec 31st, 2026 12:16 AM.";
        let (ts, _) = parse_explicit_rate_limit_reset_utc_at(msg, &[], now_utc).expect("parsed");
        let expected = Local
            .with_ymd_and_hms(2026, 12, 31, 0, 16, 0)
            .earliest()
            .unwrap()
            .with_timezone(&Utc)
            .timestamp()
            + RATE_LIMIT_RESUME_MARGIN_SECS;
        assert_eq!(ts, expected);
    }
}
