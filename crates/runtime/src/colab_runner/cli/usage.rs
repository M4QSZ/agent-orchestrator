use super::*;

/// Parsea la salida de `colab sessions` (soporta JSON, prefijo XSSI `)]}'`, ANSI o tabla/texto humano).
pub fn parse_colab_sessions(output: &str) -> Vec<ColabSessionInfo> {
    let cleaned = strip_xssi_and_ansi(output);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let low_all = trimmed.to_ascii_lowercase();
    if low_all.contains("no active sessions") || low_all.contains("no sessions") {
        return Vec::new();
    }

    // 1. Intento JSON (`[ { "id": ..., "gpu": ... } ]` o `{ "sessions": [...] }`).
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        let arr = val
            .as_array()
            .or_else(|| val.get("sessions").and_then(|v| v.as_array()));
        if let Some(items) = arr {
            return items
                .iter()
                .filter_map(|item| {
                    let id = item
                        .get("id")
                        .or_else(|| item.get("session_id"))
                        .or_else(|| item.get("name"))
                        .and_then(|v| v.as_str())?
                        .trim()
                        .to_string();
                    if id.is_empty() {
                        return None;
                    }
                    let gpu = item
                        .get("gpu")
                        .or_else(|| item.get("accelerator"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("GPU")
                        .to_string();
                    let status = item
                        .get("status")
                        .or_else(|| item.get("state"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("running")
                        .to_string();
                    let cu_per_hour = item
                        .get("cu_per_hour")
                        .or_else(|| item.get("rate"))
                        .and_then(|v| v.as_f64());
                    let uptime = item
                        .get("uptime")
                        .or_else(|| item.get("duration"))
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    Some(ColabSessionInfo {
                        id,
                        gpu,
                        status,
                        cu_per_hour,
                        uptime,
                        raw_line: item.to_string(),
                    })
                })
                .collect();
        }
    }

    // 2. Fallback tabla / líneas de texto de `colab sessions`.
    let mut sessions = Vec::new();
    for line in trimmed.lines() {
        let clean = line.trim();
        if clean.is_empty()
            || clean.starts_with('-')
            || clean.starts_with('=')
            || clean.starts_with('─')
            || clean.starts_with('┌')
            || clean.starts_with('└')
        {
            continue;
        }
        let low = clean.to_ascii_lowercase();
        if (low.contains("session") && (low.contains("gpu") || low.contains("status")))
            || low.starts_with("id ")
            || low.starts_with("total")
        {
            continue;
        }
        let cols: Vec<&str> = clean
            .split(|c: char| c == '|' || c == '│')
            .flat_map(|seg| seg.split_whitespace())
            .filter(|tok| !tok.is_empty())
            .collect();
        if cols.is_empty() {
            continue;
        }
        // CLI 0.8 reports "[name] endpoint | Hardware: ...". Do not use
        // the brackets, or mistake its [colab] log prefix for a session ID.
        if cols[0] == "[colab]" {
            continue;
        }
        let id = cols[0].trim_end_matches(':').trim_matches(['[', ']']).to_string();
        if id.len() < 2 {
            continue;
        }
        let gpu = cols
            .iter()
            .find(|t| {
                let u = t.to_ascii_uppercase();
                matches!(u.as_str(), "G4" | "A100" | "H100" | "L4" | "T4" | "V100" | "CPU" | "TPU")
                    || u.starts_with("G4")
                    || u.starts_with("A100")
                    || u.starts_with("L4")
                    || u.starts_with("T4")
            })
            .map(|s| (*s).to_string())
            .or_else(|| cols.get(1).map(|s| (*s).to_string()))
            .unwrap_or_else(|| "GPU".into());
        let status = cols
            .iter()
            .find(|t| {
                matches!(
                    t.to_ascii_lowercase().as_str(),
                    "running" | "active" | "ready" | "starting" | "stopping" | "stopped"
                )
            })
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| "running".into());
        let cu_per_hour = extract_rate_per_hour(clean);
        let uptime = cols
            .iter()
            .find(|t| {
                let s = t.to_ascii_lowercase();
                (s.ends_with('m') || s.ends_with('h') || s.ends_with('s'))
                    && s.chars().next().is_some_and(|c| c.is_ascii_digit())
            })
            .map(|s| (*s).to_string());
        sessions.push(ColabSessionInfo {
            id,
            gpu,
            status,
            cu_per_hour,
            uptime,
            raw_line: clean.to_string(),
        });
    }
    sessions
}

/// Parsea la salida de `colab usage` extrayendo `CU/hr`, balance restante, sesiones activas
/// y capacidades GPU/TPU de la cuenta (`eligibleGpus`, `ineligibleGpus`, `eligibleTpus`).
pub fn parse_colab_usage(output: &str) -> ColabUsageSnapshot {
    let cleaned = strip_xssi_and_ansi(output);
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return ColabUsageSnapshot::default();
    }

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        let mut snap = usage_from_json_value(&val, trimmed);
        if snap.raw.is_empty() {
            snap.raw = trimmed.to_string();
        }
        return snap;
    }

    let cu_per_hour = extract_rate_per_hour(trimmed).unwrap_or(0.0);
    let remaining_cu = extract_remaining_cu(trimmed);
    let active_sessions = extract_active_sessions_count(trimmed)
        .unwrap_or(if cu_per_hour > 0.001 { 1 } else { 0 });

    let mut snap = ColabUsageSnapshot {
        cu_per_hour,
        remaining_cu,
        active_sessions,
        eligible_gpus: Vec::new(),
        ineligible_gpus: Vec::new(),
        eligible_tpus: Vec::new(),
        raw: trimmed.to_string(),
    };
    merge_ccu_capabilities_from_text(&mut snap, trimmed);
    snap
}

fn parse_gpu_array(val: &serde_json::Value, keys: &[&str]) -> Vec<ColabGpu> {
    let mut out = Vec::new();
    for key in keys {
        if let Some(arr) = val.get(*key).and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str()
                    && let Some(gpu) = ColabGpu::parse(s)
                    && !out.contains(&gpu)
                {
                    out.push(gpu);
                }
            }
        }
    }
    out
}

fn parse_string_array(val: &serde_json::Value, keys: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for key in keys {
        if let Some(arr) = val.get(*key).and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty())
                    && !out.iter().any(|x| x == s)
                {
                    out.push(s.to_string());
                }
            }
        }
    }
    out
}

fn usage_from_json_value(val: &serde_json::Value, raw: &str) -> ColabUsageSnapshot {
    let cu_per_hour = val
        .get("cu_per_hour")
        .or_else(|| val.get("consumptionRateHourly"))
        .or_else(|| val.get("burn_rate"))
        .or_else(|| val.get("rate"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let remaining_cu = val
        .get("remaining_cu")
        .or_else(|| val.get("currentBalance"))
        .or_else(|| val.get("balance"))
        .or_else(|| val.get("compute_units"))
        .and_then(|v| v.as_f64());
    let active_sessions = val
        .get("active_sessions")
        .or_else(|| val.get("assignmentsCount"))
        .or_else(|| val.get("sessions"))
        .and_then(|v| v.as_u64())
        .unwrap_or(if cu_per_hour > 0.001 { 1 } else { 0 }) as usize;
    let eligible_gpus = parse_gpu_array(val, &["eligibleGpus", "eligible_gpus"]);
    let ineligible_gpus = parse_gpu_array(val, &["ineligibleGpus", "ineligible_gpus"]);
    let eligible_tpus = parse_string_array(val, &["eligibleTpus", "eligible_tpus"]);
    ColabUsageSnapshot {
        cu_per_hour,
        remaining_cu,
        active_sessions,
        eligible_gpus,
        ineligible_gpus,
        eligible_tpus,
        raw: raw.to_string(),
    }
}

/// Extrae el payload JSON de `/tun/m/ccu-info` incrustado en logs de `colab --logtostderr usage`
/// (incluso si viene precedido por `)]}'` o dividido en varias líneas).
pub fn merge_ccu_capabilities_from_text(snap: &mut ColabUsageSnapshot, text: &str) {
    let Some(marker) = text
        .find("\"eligibleGpus\"")
        .or_else(|| text.find("\"eligible_gpus\""))
        .or_else(|| text.find("\"ineligibleGpus\""))
    else {
        return;
    };
    let Some(start) = text[..marker].rfind('{') else {
        return;
    };
    let slice = &text[start..];
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut end_idx = None;
    for (i, ch) in slice.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end_idx = Some(i + 1);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(end) = end_idx else {
        return;
    };
    let json_str = &slice[..end];
    let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return;
    };
    let parsed = usage_from_json_value(&val, "");
    if !parsed.eligible_gpus.is_empty() {
        snap.eligible_gpus = parsed.eligible_gpus;
    }
    if !parsed.ineligible_gpus.is_empty() {
        snap.ineligible_gpus = parsed.ineligible_gpus;
    }
    if !parsed.eligible_tpus.is_empty() {
        snap.eligible_tpus = parsed.eligible_tpus;
    }
    if snap.remaining_cu.is_none() {
        snap.remaining_cu = parsed.remaining_cu;
    }
    if snap.cu_per_hour <= 0.001 && parsed.cu_per_hour > 0.001 {
        snap.cu_per_hour = parsed.cu_per_hour;
    }
    if snap.active_sessions == 0 && parsed.active_sessions > 0 {
        snap.active_sessions = parsed.active_sessions;
    }
}

fn extract_rate_per_hour(text: &str) -> Option<f64> {
    let low = text.to_ascii_lowercase();
    for needle in ["cu/hr", "cu/h", "/hr", "/h"] {
        if let Some(pos) = low.find(needle) {
            let prefix = text[..pos].trim_end();
            // Toma el último token numérico antes de `cu/hr` o `/hr` (saltando palabra `cu` si existe).
            let mut candidate = prefix.trim_end();
            if candidate.to_ascii_lowercase().ends_with("cu") {
                candidate = candidate[..candidate.len() - 2].trim_end();
            }
            let num_str: String = candidate
                .chars()
                .rev()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if let Ok(val) = num_str.parse::<f64>() {
                return Some(val);
            }
        }
    }
    None
}

fn extract_remaining_cu(text: &str) -> Option<f64> {
    for line in text.lines() {
        let low = line.to_ascii_lowercase();
        if low.contains("remaining")
            || low.contains("balance")
            || low.contains("available")
            || low.contains("restante")
            || low.contains("compute units")
        {
            if let Some(v) = first_number_after_keyword(line) {
                return Some(v);
            }
        }
    }
    None
}

fn extract_active_sessions_count(text: &str) -> Option<usize> {
    for line in text.lines() {
        let low = line.to_ascii_lowercase();
        if low.contains("active session")
            || low.contains("active assignment")
            || low.contains("sessions:")
            || low.contains("sesiones")
        {
            if let Some(v) = first_number_after_keyword(line) {
                return Some(v.round().max(0.0) as usize);
            }
        }
    }
    None
}

fn first_number_after_keyword(line: &str) -> Option<f64> {
    let after_colon = line.split_once(':').map(|(_, r)| r).unwrap_or(line);
    for token in after_colon.split_whitespace() {
        let clean = token.trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
        if !clean.is_empty()
            && clean.chars().any(|c| c.is_ascii_digit())
            && let Ok(v) = clean.parse::<f64>()
        {
            return Some(v);
        }
    }
    None
}

/// Intenta extraer un `session_id` desde la salida de `colab start` / `colab new`.
pub fn extract_session_id(output: &str) -> Option<String> {
    let cleaned = strip_xssi_and_ansi(output);
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(cleaned.trim())
        && let Some(id) = val
            .get("session_id")
            .or_else(|| val.get("sessionId"))
            .or_else(|| val.get("id"))
            .or_else(|| val.get("name"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
    {
        return Some(id.trim().to_string());
    }
    for line in cleaned.lines() {
        let low = line.to_ascii_lowercase();
        if low.contains("session")
            && let Some((_, rest)) = line.split_once(':').or_else(|| line.split_once('='))
            && let Some(tok) = rest.split_whitespace().next()
        {
            let clean = tok.trim_matches(|c: char| matches!(c, '\'' | '"' | ',' | '.' | '(' | ')' | '[' | ']'));
            if clean.len() >= 3 {
                return Some(clean.to_string());
            }
        }
    }
    // "Session READY." contains no ID. The requested -s name remains authoritative.
    None
}
