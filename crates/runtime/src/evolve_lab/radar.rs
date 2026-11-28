//! Radar paralelo de novedad científica ($0, sin API key): OEIS, arXiv, Loogle y LeanSearch.

use serde_json::Value;

fn curl_json_or_text(url: &str) -> Result<String, String> {
    crate::http_client::get_text(
        url,
        &[("User-Agent", "Cockpit-NoveltyRadar/2.0")],
        12,
        512 * 1024,
        false,
        None,
    )
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b',' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn extract_xml_tag(src: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let start_tag = src.find(&open)?;
    let after_open = src[start_tag..].find('>')? + start_tag + 1;
    let end_tag = src[after_open..].find(&close)? + after_open;
    Some(src[after_open..end_tag].trim().to_string())
}

fn query_oeis_section(seq_q: &str) -> String {
    let url = format!("https://oeis.org/search?fmt=json&q={}", url_encode(seq_q));
    let mut out = format!("## 1. OEIS (`{seq_q}`)\n");
    match curl_json_or_text(&url) {
        Ok(body) => {
            if let Ok(val) = serde_json::from_str::<Value>(&body) {
                let results = val
                    .get("results")
                    .and_then(Value::as_array)
                    .or_else(|| val.as_array());
                if let Some(arr) = results {
                    if arr.is_empty() {
                        out.push_str("- **0 coincidencias en OEIS** (posible secuencia nueva o formato distinto).\n\n");
                    } else {
                        for item in arr.iter().take(4) {
                            let num = item.get("number").and_then(Value::as_u64).unwrap_or(0);
                            let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                            let data = item.get("data").and_then(Value::as_str).unwrap_or("");
                            let formula = item
                                .get("formula")
                                .and_then(Value::as_array)
                                .and_then(|f| f.first())
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            out.push_str(&format!(
                                "- **A{num:06}**: {name}\n  - `data`: `{}`\n",
                                data.chars().take(120).collect::<String>()
                            ));
                            if !formula.is_empty() {
                                out.push_str(&format!(
                                    "  - `formula`: {}\n",
                                    formula.chars().take(140).collect::<String>()
                                ));
                            }
                        }
                        out.push('\n');
                    }
                } else {
                    out.push_str("- **0 coincidencias en OEIS**.\n\n");
                }
            } else {
                out.push_str("- Respuesta OEIS no JSON.\n\n");
            }
        }
        Err(e) => out.push_str(&format!("- Error consultando OEIS: {e}\n\n")),
    }
    out
}

fn query_arxiv_section(q: &str) -> String {
    let arxiv_url = format!(
        "https://export.arxiv.org/api/query?search_query=all:{}&start=0&max_results=4",
        url_encode(q)
    );
    let mut out = format!("## 2. arXiv Literature (`{q}`)\n");
    match curl_json_or_text(&arxiv_url) {
        Ok(xml) => {
            let mut count = 0usize;
            for entry in xml.split("<entry>").skip(1).take(4) {
                let title = extract_xml_tag(entry, "title")
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                let id = extract_xml_tag(entry, "id").unwrap_or_default();
                let summary = extract_xml_tag(entry, "summary")
                    .unwrap_or_default()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !title.is_empty() {
                    count += 1;
                    out.push_str(&format!(
                        "- **{}** (`{}`)\n  - {}\n",
                        title,
                        id.trim(),
                        summary.chars().take(180).collect::<String>()
                    ));
                }
            }
            if count == 0 {
                out.push_str("- Sin resultados directos en arXiv.\n");
            }
            out.push('\n');
        }
        Err(e) => out.push_str(&format!("- Error consultando arXiv: {e}\n\n")),
    }
    out
}

fn query_loogle_section(q: &str) -> String {
    let loogle_url = format!("https://loogle.lean-lang.org/json?q={}", url_encode(q));
    let mut out = format!("## 3. Lean 4 Mathlib / Loogle (`{q}`)\n");
    match curl_json_or_text(&loogle_url) {
        Ok(body) => {
            if let Ok(val) = serde_json::from_str::<Value>(&body) {
                if let Some(hits) = val.get("hits").and_then(Value::as_array) {
                    if hits.is_empty() {
                        out.push_str("- 0 lemas encontrados en Loogle/Mathlib4.\n");
                    } else {
                        for h in hits.iter().take(5) {
                            let name = h.get("name").and_then(Value::as_str).unwrap_or("");
                            let mod_name = h.get("module").and_then(Value::as_str).unwrap_or("");
                            let typ = h.get("type").and_then(Value::as_str).unwrap_or("");
                            out.push_str(&format!(
                                "- `{name}` (`{mod_name}`): `{}`\n",
                                typ.chars().take(140).collect::<String>()
                            ));
                        }
                    }
                } else if let Some(err) = val.get("error").and_then(Value::as_str) {
                    out.push_str(&format!(
                        "- Loogle nota: {}\n",
                        err.chars().take(140).collect::<String>()
                    ));
                }
            }
        }
        Err(e) => out.push_str(&format!("- Error consultando Loogle: {e}\n")),
    }
    out.push('\n');
    out
}

fn query_leansearch_section(q: &str) -> String {
    let url = format!(
        "https://leansearch.net/search?query={}&num_results=5",
        url_encode(q)
    );
    let mut out = format!("## 4. LeanSearch Semantic Mathlib4 (`{q}`)\n");
    match curl_json_or_text(&url) {
        Ok(body) => {
            if let Ok(val) = serde_json::from_str::<Value>(&body) {
                let items = val
                    .as_array()
                    .or_else(|| val.get("results").and_then(Value::as_array));
                if let Some(arr) = items {
                    let mut shown = 0usize;
                    for item in arr.iter().take(5) {
                        let node = item.get("result").unwrap_or(item);
                        let name = node
                            .get("name")
                            .and_then(|n| {
                                n.as_str().map(str::to_string).or_else(|| {
                                    n.as_array().map(|a| {
                                        a.iter()
                                            .filter_map(Value::as_str)
                                            .collect::<Vec<_>>()
                                            .join(".")
                                    })
                                })
                            })
                            .unwrap_or_default();
                        let typ = node
                            .get("type")
                            .or_else(|| node.get("signature"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let mod_name = node
                            .get("module_name")
                            .and_then(|m| {
                                m.as_str().map(str::to_string).or_else(|| {
                                    m.as_array().map(|a| {
                                        a.iter()
                                            .filter_map(Value::as_str)
                                            .collect::<Vec<_>>()
                                            .join(".")
                                    })
                                })
                            })
                            .unwrap_or_default();
                        if !name.is_empty() {
                            shown += 1;
                            out.push_str(&format!(
                                "- `{name}` ({mod_name}): `{}`\n",
                                typ.chars().take(140).collect::<String>()
                            ));
                        }
                    }
                    if shown == 0 {
                        out.push_str("- Sin resultados semánticos directos en LeanSearch.\n");
                    }
                } else {
                    out.push_str("- Sin resultados semánticos directos en LeanSearch.\n");
                }
            } else {
                out.push_str("- LeanSearch no devolvió JSON (usa `lean-lsp-mcp` para búsqueda local).\n");
            }
        }
        Err(e) => out.push_str(&format!("- LeanSearch no disponible ({e}).\n")),
    }
    out.push('\n');
    out
}

/// Consulta OEIS, arXiv, Loogle y LeanSearch en paralelo para minimizar latencia.
pub fn run_novelty_radar(sequence: Option<&str>, query: Option<&str>) -> Result<String, String> {
    if sequence.is_none_or(|s| s.trim().is_empty()) && query.is_none_or(|q| q.trim().is_empty()) {
        return Err(
            "Pasa `sequence` (ej. '1,1,2,3,5,8,13') y/o `query` (ej. 'Ramsey graph bound' o 'Nat.prime') para `novelty_radar`."
                .into(),
        );
    }

    let oeis_q = sequence
        .filter(|s| !s.trim().is_empty())
        .or_else(|| query.filter(|q| q.chars().any(|c| c.is_ascii_digit())));
    let q_opt = query.filter(|s| !s.trim().is_empty());

    let (oeis_sec, arxiv_sec, loogle_sec, leansearch_sec) = std::thread::scope(|s| {
        let h_oeis = oeis_q.map(|sq| s.spawn(move || query_oeis_section(sq)));
        let h_arxiv = q_opt.map(|q| s.spawn(move || query_arxiv_section(q)));
        let h_loogle = q_opt.map(|q| s.spawn(move || query_loogle_section(q)));
        let h_ls = q_opt.map(|q| s.spawn(move || query_leansearch_section(q)));

        (
            h_oeis.and_then(|h| h.join().ok()).unwrap_or_default(),
            h_arxiv.and_then(|h| h.join().ok()).unwrap_or_default(),
            h_loogle.and_then(|h| h.join().ok()).unwrap_or_default(),
            h_ls.and_then(|h| h.join().ok()).unwrap_or_default(),
        )
    });

    let mut report =
        String::from("# Cockpit Novelty Radar (OEIS + arXiv + Loogle + LeanSearch)\n\n");
    report.push_str(&oeis_sec);
    report.push_str(&arxiv_sec);
    report.push_str(&loogle_sec);
    report.push_str(&leansearch_sec);
    Ok(report)
}
