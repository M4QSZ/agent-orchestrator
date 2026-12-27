use super::*;

/// Elimina el prefijo anti-XSSI de Google (`)]}'`) y secuencias ANSI para parsear JSON/tablas con fiabilidad.
pub fn strip_xssi_and_ansi(raw: &str) -> String {
    let mut ansi = orchestrator_core::AnsiParser::new();
    let clean: String = ansi.parse_chunk(raw).into_iter().map(|s| s.text).collect();
    let trimmed = clean.trim();
    for prefix in [")]}'\r\n", ")]}'\n", ")]}',\n", ")]}'"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.trim().to_string();
        }
    }
    trimmed.to_string()
}

/// Clasifica un error de Google Colab CLI / OAuth / REST / Kernel con un diagnóstico accionable.
pub fn diagnose_colab_error(detail: &str) -> ColabErrorDiagnostic {
    let clean = strip_xssi_and_ansi(detail);
    let low = clean.to_ascii_lowercase();
    let (kind, remediation) = if low.contains("no such file or directory")
        || low.contains("program not found")
        || low.contains("command not found")
        || low.contains("not recognized as an internal or external command")
        || low.contains("os error 2")
        || low.contains("os error 3")
        || low.contains("the system cannot find the file specified")
        || low.contains("the system cannot find the path specified")
        || low.contains("el sistema no puede encontrar el archivo especificado")
        || low.contains("el sistema no puede encontrar la ruta especificada")
    {
        (
            ColabErrorKind::CliMissing,
            cli_install_hint_for(HostPlatform::current()),
        )
    } else if low.contains("timeout tras ")
        || low.contains("timed out")
        || (low.contains("timeout")
            && !low.contains("401")
            && !low.contains("403")
            && !low.contains("unauthorized")
            && !low.contains("invalid_grant"))
    {
        (
            ColabErrorKind::Timeout,
            "Colab CLI or kernel execution timed out. For long GPU jobs, launch in background (`nohup ... > /content/job.log 2>&1 &`) and poll briefly instead of blocking `run`, or increase `timeout_secs`.".into(),
        )
    } else if low.contains("401")
        || low.contains("403")
        || low.contains("unauthorized")
        || low.contains("unauthenticated")
        || low.contains("invalid_grant")
        || low.contains("token expired")
        || low.contains("token has been expired")
        || low.contains("refresherror")
        || low.contains("not logged in")
        || low.contains("login required")
        || low.contains("credentials")
        || low.contains("oauth")
    {
        (
            ColabErrorKind::AuthRequired,
            "Google Colab OAuth token is missing or expired. Do NOT retry `cockpit_colab(action: \"run\")` in a loop; ask the user to run `colab usage` (or `colab auth login`) in a terminal to complete Google OAuth2 login in their browser, then retry.".into(),
        )
    } else if low.contains("503")
        || low.contains("unavailable")
        || low.contains("no capacity")
        || low.contains("cannot connect to gpu backend")
        || low.contains("gpu backend")
    {
        (
            ColabErrorKind::CapacityUnavailable,
            "Requested Colab GPU capacity is temporarily unavailable (HTTP 503). Retry with `gpu: \"auto\"` or `gpu: \"t4\"`.".into(),
        )
    } else if low.contains("429")
        || low.contains("quota")
        || low.contains("usage limit")
        || low.contains("compute units")
        || low.contains("insufficient balance")
    {
        (
            ColabErrorKind::QuotaExhausted,
            "Google Colab compute quota/usage limit reached. Check `/colab status` or stop idle runtimes before retrying.".into(),
        )
    } else if low.contains("session not found")
        || low.contains("no such session")
        || low.contains("unknown session")
        || low.contains("no active session")
        || low.contains("runtime disconnected")
    {
        (
            ColabErrorKind::SessionNotFound,
            "Colab session is missing or disconnected. Call `cockpit_colab(action: \"connect\")` or pass `ephemeral: true` on `run`.".into(),
        )
    } else if low.contains("connection refused")
        || low.contains("connection reset")
        || low.contains("websocket")
        || low.contains("ssl")
        || low.contains("proxy")
        || low.contains("dns")
        || low.contains("name or service not known")
    {
        (
            ColabErrorKind::NetworkOrProxy,
            "Network/WebSocket/proxy failure reaching Google Colab. Check internet/VPN/proxy settings and retry.".into(),
        )
    } else if low.contains("traceback (most recent call last)")
        || low.contains("syntaxerror")
        || low.contains("modulenotfounderror")
        || low.contains("runtimeerror")
        || low.contains("valueerror")
        || low.contains("cuda out of memory")
    {
        (
            ColabErrorKind::KernelError,
            "Remote Python kernel raised an exception. Inspect `kernel_error`/`stderr` and fix the script or install missing packages in `/content`.".into(),
        )
    } else {
        (
            ColabErrorKind::Unknown,
            "Run `cockpit_colab(action: \"status\")` to verify CLI installation, OAuth session, and active runtimes.".into(),
        )
    };
    ColabErrorDiagnostic {
        kind,
        message: clean.chars().take(600).collect(),
        remediation,
    }
}

/// Valida y normaliza una ruta remota dentro de la VM de Google Colab (por defecto bajo `/content/`).
pub fn validate_remote_colab_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("La ruta remota de Colab no puede estar vacía.".into());
    }
    if trimmed.contains('\0') || trimmed.contains('\n') || trimmed.contains('\r') {
        return Err("La ruta remota contiene caracteres de control inválidos.".into());
    }
    let slashed = trimmed.replace('\\', "/");
    if slashed.split('/').any(|seg| seg == "..") {
        return Err("La ruta remota de Colab no puede contener traversal (`..`).".into());
    }
    if slashed.starts_with('/') {
        Ok(slashed)
    } else {
        Ok(format!("/content/{}", slashed.trim_start_matches("./")))
    }
}

/// Parsea la salida de `colab exec` (soporta sobres JSON de kernel Jupyter o stdout/stderr plano).
pub fn parse_colab_exec_output(
    session_id: &str,
    ephemeral: bool,
    stdout_raw: &str,
    stderr_raw: &str,
    elapsed_ms: u64,
) -> ColabExecResult {
    let clean_out = strip_xssi_and_ansi(stdout_raw);
    let clean_err = strip_xssi_and_ansi(stderr_raw);

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&clean_out)
        && val.is_object()
    {
        let status_str = val.get("status").and_then(|v| v.as_str()).unwrap_or("ok");
        let mut out_parts: Vec<String> = Vec::new();
        let mut err_parts: Vec<String> = Vec::new();
        if let Some(s) = val.get("stdout").and_then(|v| v.as_str())
            && !s.trim().is_empty()
        {
            out_parts.push(s.to_string());
        }
        if let Some(s) = val.get("stderr").and_then(|v| v.as_str())
            && !s.trim().is_empty()
        {
            err_parts.push(s.to_string());
        }
        if let Some(outputs) = val.get("outputs").and_then(|v| v.as_array()) {
            for item in outputs {
                let kind = item.get("output_type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "stream" {
                    let text = item
                        .get("text")
                        .map(|t| {
                            t.as_str().map(str::to_string).unwrap_or_else(|| {
                                t.as_array()
                                    .map(|a| {
                                        a.iter()
                                            .filter_map(|x| x.as_str())
                                            .collect::<Vec<_>>()
                                            .join("")
                                    })
                                    .unwrap_or_default()
                            })
                        })
                        .unwrap_or_default();
                    if !text.is_empty() {
                        if item.get("name").and_then(|v| v.as_str()) == Some("stderr") {
                            err_parts.push(text);
                        } else {
                            out_parts.push(text);
                        }
                    }
                } else if kind == "execute_result" || kind == "display_data" {
                    if let Some(plain) = item
                        .get("data")
                        .and_then(|d| d.get("text/plain"))
                        .and_then(|v| v.as_str())
                    {
                        out_parts.push(plain.to_string());
                    }
                } else if kind == "error" {
                    let ename = item.get("ename").and_then(|v| v.as_str()).unwrap_or("Error");
                    let evalue = item.get("evalue").and_then(|v| v.as_str()).unwrap_or("");
                    err_parts.push(format!("{ename}: {evalue}"));
                }
            }
        }
        let mut kernel_error = None;
        if status_str.eq_ignore_ascii_case("error") || val.get("ename").is_some() {
            let ename = val.get("ename").and_then(|v| v.as_str()).unwrap_or("KernelError");
            let evalue = val.get("evalue").and_then(|v| v.as_str()).unwrap_or("");
            let tb = val
                .get("traceback")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .filter(|s| !s.trim().is_empty());
            kernel_error = Some(match tb {
                Some(t) => format!("{ename}: {evalue}\n{}", strip_xssi_and_ansi(&t)),
                None => format!("{ename}: {evalue}"),
            });
        }
        if !clean_err.is_empty() {
            err_parts.push(clean_err);
        }
        let ok = kernel_error.is_none() && !status_str.eq_ignore_ascii_case("error");
        return ColabExecResult {
            ok,
            session_id: session_id.to_string(),
            ephemeral,
            stdout: out_parts.join("\n").trim().to_string(),
            stderr: err_parts.join("\n").trim().to_string(),
            kernel_error,
            elapsed_ms,
        };
    }

    // Plain stdout/stderr: filter out `[colab]` transport log lines while preserving real output.
    let filtered_out: String = clean_out
        .lines()
        .filter(|l| !l.trim_start().starts_with("[colab]"))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let kernel_error = if clean_err.contains("Traceback (most recent call last)")
        || filtered_out.contains("Traceback (most recent call last)")
    {
        Some(if !clean_err.is_empty() {
            clean_err.clone()
        } else {
            filtered_out.clone()
        })
    } else {
        None
    };
    ColabExecResult {
        ok: kernel_error.is_none(),
        session_id: session_id.to_string(),
        ephemeral,
        stdout: filtered_out,
        stderr: clean_err,
        kernel_error,
        elapsed_ms,
    }
}
