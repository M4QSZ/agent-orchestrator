//! Read-only MCP access to the visible embedded tab. No listener, external profile,
//! arbitrary JS, screenshots, form values or persistent page cache.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, time::Duration};

/// Shared by WKWebView, WebView2 and the Linux CDP session. Content is untrusted.
/// No model-supplied data is inserted into the script.
pub const READ_VISIBLE: &str = r#"(() => {
  if (!/^https?:$/.test(location.protocol)) return [];
  const result = [];
  const elements = document.querySelectorAll('h1,h2,h3,h4,h5,h6,a[href],button,input,select,textarea,summary,[role],p,li,th,td');
  for (let i = 0; i < Math.min(elements.length, 4000) && result.length < 180; i++) {
    const e = elements[i];
    if (e.closest('[hidden],[aria-hidden="true"],[contenteditable],input[type=password],input[type=hidden]')) continue;
    const r = e.getBoundingClientRect();
    if (!r.width || !r.height || r.top >= innerHeight || r.left >= innerWidth || r.bottom <= 0 || r.right <= 0) continue;
    const style = getComputedStyle(e);
    if (style.visibility !== 'visible' || style.opacity === '0') continue;
    const role = e.getAttribute('role') || e.localName;
    if (e.matches('li,td,[role=region],[role=main],[role=list]') && e.childElementCount) continue;
    const field = e.matches('input,textarea,select,[role=textbox]');
    const text = e.getAttribute('aria-label') || (field ? e.labels?.[0]?.innerText || e.placeholder :
      e.querySelector('input,textarea,select,[contenteditable],[role=textbox]') ? '' : e.innerText) || e.title || '';
    const label = text.replace(/\s+/g,' ').trim().slice(0,160);
    if (label) result.push([role.slice(0,24),label,e.matches(':disabled,[aria-disabled=true]')?'disabled':
      e.matches(':checked,[aria-checked=true],[aria-selected=true]')?'selected':'']);
  }
  return result;
})()"#;

fn inbox() -> PathBuf {
    crate::skills::app_data_dir().join("browser-ipc")
}

#[derive(Debug, Clone)]
pub struct Request(PathBuf, std::sync::Weak<orchestrator_core::AgentId>);

impl Request {
    pub fn pending(grant: std::sync::Weak<orchestrator_core::AgentId>) -> Option<Self> {
        let thread = grant.upgrade()?.to_string();
        for entry in fs::read_dir(inbox()).ok()?.flatten() {
            let path = entry.path();
            if !entry.file_type().ok()?.is_dir() || !path.join("ready").is_file() {
                continue;
            }
            if path.metadata().ok()?.modified().ok()?.elapsed().ok()? > Duration::from_secs(5) {
                continue;
            }
            let ready = path.join("ready");
            if fs::read_to_string(&ready).ok().as_deref() == Some(thread.as_str())
                && fs::remove_file(ready).is_ok()
            {
                return Some(Self(path, grant));
            }
        }
        None
    }

    pub fn is_active(&self) -> bool {
        self.1.strong_count() > 0
    }

    pub fn reply(&self, raw: &str) {
        use std::io::Write;
        if !self.is_active() || raw.len() > 262_144 || !self.0.is_dir() {
            return;
        }
        // Do not recreate expired requests if a WebView responds late.
        let tmp = self.0.join("partial");
        if let Ok(mut f) = fs::File::create_new(&tmp)
            && f.write_all(raw.as_bytes()).is_ok()
        {
            drop(f);
            if self.is_active() {
                let _ = fs::rename(tmp, self.0.join("result"));
            } else {
                let _ = fs::remove_file(tmp);
            }
        }
    }
}

fn compact(raw: &str, args: &Value) -> Result<Value, String> {
    let rows: Vec<[String; 3]> = serde_json::from_str(raw).map_err(|_| "Invalid browser data")?;
    let query: String = args["query"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(120)
        .collect::<String>()
        .to_lowercase();
    let limit = args["limit"].as_u64().unwrap_or(24).clamp(1, 60) as usize;
    let mut items = Vec::new();
    for [role, label, state] in rows.into_iter().take(180) {
        let name = format!("{role} {label} {state}");
        if !name.to_lowercase().contains(&query) {
            continue;
        }
        let text = crate::diagnostics::redact_secrets(&name);
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let line = line.chars().take(190).collect::<String>();
        if !items.contains(&line) {
            items.push(line);
        }
    }
    let hash = format!(
        "{:x}",
        Sha256::digest(format!("{limit}\n{}", items.join("\n")).as_bytes())
    );
    let revision = &hash[..16];
    if args["since"].as_str() == Some(revision) {
        return Ok(json!({"revision":revision, "unchanged":true}));
    }
    let total = items.len();
    items.truncate(limit);
    let joined_visible = items.join("\n");
    let mut payload = json!({"revision":revision, "matches":total, "visible":items});
    if let Some(handoff) = crate::cdp_browser::detect_human_verification_challenge(
        "",
        "",
        &joined_visible,
    ) {
        crate::cdp_browser::bring_chrome_window_to_foreground();
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("human_verification_required".into(), Value::Bool(true));
            obj.insert("handoff_message".into(), Value::String(handoff.user_message));
            if handoff.recommend_canva_mcp {
                obj.insert("recommend_canva_mcp".into(), Value::Bool(true));
            }
        }
    }
    Ok(payload)
}

pub fn snapshot(args: &Value) -> Result<Value, String> {
    if std::env::var("COCKPIT_REMOTE_RUN").as_deref() == Ok("1") {
        return Err("Requires a local Cockpit chat.".into());
    }
    let thread = std::env::var("COCKPIT_THREAD_ID")
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or("Requires an active Cockpit chat.")?;
    let dir = inbox().join(crate::mesh_crypto::generate_nonce().1);
    let mut create = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        create.mode(0o700);
    }
    create
        .recursive(true)
        .create(inbox())
        .map_err(|e| e.to_string())?;
    create
        .recursive(false)
        .create(&dir)
        .map_err(|e| e.to_string())?;
    let result = (|| {
        fs::write(dir.join("ready"), thread).map_err(|e| e.to_string())?;
        for _ in 0..60 {
            std::thread::sleep(Duration::from_millis(50));
            if let Ok(raw) = fs::read_to_string(dir.join("result")) {
                return compact(&raw, args);
            }
        }
        Err("Open the built-in browser, enable AI in its toolbar and allow PC Control for this chat.".into())
    })();
    let _ = fs::remove_dir_all(dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revoked_grants_discard_late_browser_replies() {
        let dir = tempfile::tempdir().unwrap();
        let grant = std::sync::Arc::new(orchestrator_core::AgentId::new());
        let request = Request(dir.path().to_owned(), std::sync::Arc::downgrade(&grant));
        drop(grant);
        request.reply("private");
        assert!(!dir.path().join("result").exists());
        assert!(!dir.path().join("partial").exists());
    }

    #[test]
    fn snapshot_filters_bounds_and_skips_unchanged_content() {
        let data = r#"[["h1","Inicio",""],["button","Abrir",""],["button","Abrir",""],["button","Atrás","disabled"]]"#;
        let args = json!({"query":"BUTTON","limit":1});
        let result = compact(data, &args).unwrap();
        assert_eq!(result["matches"], 2);
        assert_eq!(result["visible"], json!(["button Abrir"]));
        let mut next = args;
        next["since"] = result["revision"].clone();
        assert_eq!(compact(data, &next).unwrap()["unchanged"], true);
        assert!(compact("null", &next).is_err());

        // Cloudflare / human verification in visible text surfaces handoff metadata.
        let cf_data = r#"[["h1","Just a moment...",""],["p","Verify you are human on Canva (Cloudflare Ray ID: 123)",""]]"#;
        let cf_res = compact(cf_data, &json!({})).unwrap();
        assert_eq!(cf_res["human_verification_required"], true);
        assert_eq!(cf_res["recommend_canva_mcp"], true);
        assert!(cf_res["handoff_message"].as_str().unwrap().contains("visible Chrome window"));
    }
}
