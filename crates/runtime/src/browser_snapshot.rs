//! Bidirectional DOM Vision & Interactive Browser Bridge for Cockpit's integrated browser
//! (WKWebView on macOS, WebView2 on Windows, Chromium CDP on all platforms).
//!
//! Features:
//! - Distills interactive DOM elements into compact numbered IDs (`[1]`, `[2]`, `[3]`...)
//!   without expensive screenshot loops.
//! - Draws subtle theme-tinted numbered bounding boxes over interactive elements when active.
//! - Exposes safe interactive primitives: `inspect`, `navigate`, `click_element`, `type_into`,
//!   `scroll_page`, `extract_markdown`, `back`, `forward`, `reload`, `clear_overlays`.
//! - Enforces configurable domain allowlists and automatic Login / CAPTCHA / Payment pause gates.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, time::Duration};

const SECURITY_CONFIG_FILE: &str = "browser_security.json";

/// Persisted browser automation security & visual overlay settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BrowserSecurityConfig {
    /// Comma-separated or list of allowed domains for AI browser control. Empty = all HTTPS/localhost allowed.
    #[serde(default)]
    pub domain_allowlist: Vec<String>,
    /// Draw subtle numbered `[1] [2] [3]` bounding boxes when the AI inspects or interacts.
    #[serde(default = "default_true")]
    pub show_bounding_boxes: bool,
    /// Automatically pause AI writes when a login, CAPTCHA, or payment page is detected.
    #[serde(default = "default_true")]
    pub pause_on_auth_or_payment: bool,
    /// Prefer Chrome CDP Bridge (`:9222` / `:9223`) as default engine instead of native WebView.
    #[serde(default)]
    pub prefer_chrome_cdp: bool,
}

fn default_true() -> bool {
    true
}

impl Default for BrowserSecurityConfig {
    fn default() -> Self {
        Self {
            domain_allowlist: Vec::new(),
            show_bounding_boxes: true,
            pause_on_auth_or_payment: true,
            prefer_chrome_cdp: false,
        }
    }
}

pub fn security_config_path() -> PathBuf {
    crate::skills::app_data_dir().join(SECURITY_CONFIG_FILE)
}

pub fn load_security_config() -> BrowserSecurityConfig {
    fs::read_to_string(security_config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_security_config(cfg: &BrowserSecurityConfig) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    crate::workspace_state::atomic_write_bytes(&security_config_path(), &bytes)
}

/// Parses a user-entered allowlist string (`"github.com, *.canva.com, localhost"`) into clean host rules.
pub fn parse_allowlist_csv(raw: &str) -> Vec<String> {
    raw.split([',', ';', '\n'])
        .map(|s| {
            s.trim()
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_start_matches("*.")
                .trim_end_matches('/')
                .to_ascii_lowercase()
        })
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_whitespace))
        .collect()
}

/// Checks whether `url` is permitted by `allowlist`. An empty allowlist permits any `http(s)://` URL.
pub fn check_domain_allowlist(url: &str, allowlist: &[String]) -> Result<(), String> {
    let trimmed = url.trim();
    let low = trimmed.to_ascii_lowercase();
    if !(low.starts_with("http://") || low.starts_with("https://")) {
        return Err("Only http:// and https:// URLs are permitted in Cockpit Browser.".into());
    }
    if allowlist.is_empty() {
        return Ok(());
    }
    let host = trimmed
        .parse::<hyper::Uri>()
        .ok()
        .and_then(|u| u.host().map(|h| h.to_ascii_lowercase()))
        .unwrap_or_default();
    if host.is_empty() {
        return Err("Invalid destination host.".into());
    }
    let allowed = allowlist.iter().any(|rule| {
        let r = rule.trim().trim_start_matches("*.").to_ascii_lowercase();
        !r.is_empty() && (host == r || host.ends_with(&format!(".{r}")))
    });
    if allowed {
        Ok(())
    } else {
        Err(format!(
            "Blocked by Cockpit Browser Domain Allowlist: `{host}` is not in [{}]. Add it in Dive In Mode settings or browse manually.",
            allowlist.join(", ")
        ))
    }
}

/// Detects whether a URL looks like a login, OAuth/SSO, payment, or verification page where
/// the user should take over control manually.
pub fn detect_auth_or_payment_url(raw: &str) -> Option<&'static str> {
    let low = raw.trim().to_ascii_lowercase();
    if low.is_empty() {
        return None;
    }
    if low.contains("challenges.cloudflare.com")
        || low.contains("/cdn-cgi/challenge-platform")
        || low.contains("captcha")
        || low.contains("recaptcha")
    {
        return Some("captcha");
    }
    if low.contains("checkout.stripe.com")
        || low.contains("paypal.com/checkout")
        || low.contains("/checkout")
        || low.contains("/billing/pay")
        || low.contains("/payment")
    {
        return Some("payment");
    }
    if low.contains("accounts.google.com")
        || low.contains("appleid.apple.com")
        || low.contains("login.microsoftonline.com")
        || low.contains("login.live.com")
        || low.contains(".auth0.com")
        || low.contains(".okta.com")
        || low.contains("/oauth")
        || low.contains("/login")
        || low.contains("/signin")
        || low.contains("/sign-in")
        || low.contains("/sso")
        || low.contains("/auth/")
    {
        return Some("login");
    }
    None
}

/// Structured command executed inside the live embedded browser tab.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum BrowserCommand {
    Inspect {
        #[serde(default = "default_true")]
        show_boxes: bool,
        #[serde(default)]
        accent_hex: u32,
    },
    Navigate {
        url: String,
    },
    ClickElement {
        id: u32,
        #[serde(default)]
        accent_hex: u32,
    },
    TypeInto {
        id: u32,
        text: String,
        #[serde(default)]
        submit: bool,
        #[serde(default)]
        accent_hex: u32,
    },
    ScrollPage {
        direction: String,
        #[serde(default)]
        amount: i32,
    },
    ExtractMarkdown,
    Back,
    Forward,
    Reload,
    ClearOverlays,
}

impl Default for BrowserCommand {
    fn default() -> Self {
        Self::Inspect {
            show_boxes: true,
            accent_hex: crate::pc_overlay::DEFAULT_CURSOR_ACCENT_HEX,
        }
    }
}

/// Legacy read-only visible label reader (kept for compatibility with simple inspections).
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

/// Removes Cockpit's numbered visual bounding-box overlay (`#__cockpit_dom_overlay__`) cleanly.
pub const CLEAR_OVERLAYS_JS: &str = r#"(() => {
  const el = document.getElementById('__cockpit_dom_overlay__');
  if (el) el.remove();
  return JSON.stringify({ ok: true, cleared: true });
})()"#;

fn hex_css(accent_hex: u32) -> String {
    let hex = if accent_hex == 0 {
        crate::pc_overlay::DEFAULT_CURSOR_ACCENT_HEX
    } else {
        accent_hex & 0x00ff_ffff
    };
    format!("#{hex:06x}")
}

/// Generates the injected DOM-distillation & optional numbered bounding-box JS script.
/// Tags interactive elements with `data-cockpit-id="1"`, `"2"`, `"3"`... and never reads password/card values.
pub fn build_inspect_script(show_boxes: bool, accent_hex: u32) -> String {
    let accent = hex_css(accent_hex);
    let draw_flag = if show_boxes { "true" } else { "false" };
    format!(
        r#"(() => {{
  if (!/^https?:$/.test(location.protocol)) {{
    return JSON.stringify({{ url: location.href || '', title: document.title || '', elements: [], gate: null }});
  }}
  const prevOverlay = document.getElementById('__cockpit_dom_overlay__');
  if (prevOverlay) prevOverlay.remove();
  const prevTagged = document.querySelectorAll('[data-cockpit-id]');
  for (const el of prevTagged) el.removeAttribute('data-cockpit-id');

  const hasPassword = !!document.querySelector('input[type="password"]:not([disabled])');
  const hasCardInput = !!document.querySelector('input[autocomplete*="cc-"],input[name*="cardnumber" i],input[name*="cvc" i],input[name*="cvv" i],iframe[src*="stripe.com"],iframe[src*="paypal.com"]');
  const hasCaptcha = !!document.querySelector('iframe[src*="turnstile"],iframe[src*="recaptcha"],iframe[src*="hcaptcha"],.cf-turnstile,.g-recaptcha');
  const gate = hasCaptcha ? 'captcha' : (hasCardInput ? 'payment' : (hasPassword ? 'login' : null));

  const selector = 'a[href],button,input,select,textarea,summary,[role="button"],[role="link"],[role="textbox"],[role="searchbox"],[role="tab"],[role="menuitem"],[role="checkbox"],[role="switch"],[role="combobox"],[role="option"],[contenteditable="true"],h1,h2,h3';
  const nodes = document.querySelectorAll(selector);
  const elements = [];
  let nextId = 1;
  let overlay = null;
  if ({draw_flag}) {{
    overlay = document.createElement('div');
    overlay.id = '__cockpit_dom_overlay__';
    overlay.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483646;font-family:system-ui,-apple-system,sans-serif;';
  }}

  for (let i = 0; i < Math.min(nodes.length, 3500) && elements.length < 150; i++) {{
    const e = nodes[i];
    if (e.closest('#__cockpit_dom_overlay__,[hidden],[aria-hidden="true"]')) continue;
    if (e.matches('input[type="hidden"]')) continue;
    const r = e.getBoundingClientRect();
    if (r.width < 4 || r.height < 4 || r.top >= innerHeight || r.left >= innerWidth || r.bottom <= 0 || r.right <= 0) continue;
    const st = getComputedStyle(e);
    if (st.visibility !== 'visible' || parseFloat(st.opacity || '1') < 0.05) continue;

    const tag = e.localName;
    const role = (e.getAttribute('role') || tag).slice(0, 24);
    const isInteractive = !/^h[1-3]$/.test(tag);
    const isSecret = e.matches('input[type="password"],input[autocomplete*="cc-"],input[name*="card" i],input[name*="cvv" i],input[name*="cvc" i]');
    const isField = e.matches('input,textarea,select,[role="textbox"],[role="searchbox"],[contenteditable="true"]');
    const labelRaw = e.getAttribute('aria-label')
      || (isField ? (e.labels?.[0]?.innerText || e.placeholder || e.name || tag) : e.innerText)
      || e.title || e.getAttribute('alt') || '';
    const label = String(labelRaw).replace(/\s+/g, ' ').trim().slice(0, 140);
    if (!label && !isField) continue;

    let id = 0;
    if (isInteractive) {{
      id = nextId++;
      e.setAttribute('data-cockpit-id', String(id));
      if (overlay && id <= 80) {{
        const box = document.createElement('div');
        box.style.cssText = 'position:fixed;left:' + Math.round(r.left) + 'px;top:' + Math.round(r.top) + 'px;width:' + Math.round(r.width) + 'px;height:' + Math.round(r.height) + 'px;border:1.5px solid {accent}cc;border-radius:6px;background:{accent}12;box-sizing:border-box;';
        const badge = document.createElement('span');
        badge.textContent = String(id);
        badge.style.cssText = 'position:absolute;top:-11px;left:-1px;background:{accent};color:#fff;font-size:10px;font-weight:700;line-height:14px;padding:0 4px;border-radius:4px;box-shadow:0 1px 4px rgba(0,0,0,0.35);';
        box.appendChild(badge);
        overlay.appendChild(box);
      }}
    }}

    const state = isSecret ? 'sensitive'
      : e.matches(':disabled,[aria-disabled="true"]') ? 'disabled'
      : e.matches(':checked,[aria-checked="true"],[aria-selected="true"]') ? 'selected'
      : '';
    elements.push([id, role, label || ('<' + tag + '>'), state, Math.round(r.left + r.width / 2), Math.round(r.top + r.height / 2)]);
  }}
  if (overlay && overlay.childElementCount > 0) {{
    document.documentElement.appendChild(overlay);
  }}
  return JSON.stringify({{
    url: location.href || '',
    title: (document.title || '').slice(0, 140),
    gate,
    elements
  }});
}})()"#
    )
}

/// Generates a JS script that clicks a tagged `[data-cockpit-id="{id}"]` element and flashes a theme highlight ring.
pub fn build_click_script(id: u32, accent_hex: u32) -> String {
    let accent = hex_css(accent_hex);
    format!(
        r#"(() => {{
  const el = document.querySelector('[data-cockpit-id="{id}"]');
  if (!el) return JSON.stringify({{ ok: false, error: 'Element [{id}] not found. Run cockpit_browser inspect first.' }});
  el.scrollIntoView({{ block: 'center', inline: 'center', behavior: 'instant' }});
  const r = el.getBoundingClientRect();
  const ring = document.createElement('div');
  ring.style.cssText = 'position:fixed;left:' + Math.round(r.left - 3) + 'px;top:' + Math.round(r.top - 3) + 'px;width:' + Math.round(r.width + 6) + 'px;height:' + Math.round(r.height + 6) + 'px;border:2px solid {accent};border-radius:8px;box-shadow:0 0 14px {accent}aa;pointer-events:none;z-index:2147483647;transition:opacity 0.35s ease;';
  document.documentElement.appendChild(ring);
  setTimeout(() => {{ ring.style.opacity = '0'; setTimeout(() => ring.remove(), 380); }}, 220);
  try {{ el.focus(); }} catch (_) {{}}
  el.click();
  const label = (el.getAttribute('aria-label') || el.innerText || el.placeholder || el.localName || '').replace(/\s+/g,' ').trim().slice(0, 120);
  return JSON.stringify({{ ok: true, id: {id}, tag: el.localName, label, url: location.href || '' }});
}})()"#
    )
}

/// Generates a JS script that types into `[data-cockpit-id="{id}"]` safely (blocking password/card fields)
/// and fires native framework-compatible input/change events.
pub fn build_type_script(id: u32, text: &str, submit: bool, accent_hex: u32) -> String {
    let accent = hex_css(accent_hex);
    let text_json = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
    let submit_flag = if submit { "true" } else { "false" };
    format!(
        r#"(() => {{
  const el = document.querySelector('[data-cockpit-id="{id}"]');
  if (!el) return JSON.stringify({{ ok: false, error: 'Element [{id}] not found. Run cockpit_browser inspect first.' }});
  const isSecret = el.matches('input[type="password"],input[autocomplete*="cc-"],input[name*="card" i],input[name*="cvv" i],input[name*="cvc" i]');
  if (isSecret) {{
    return JSON.stringify({{ ok: false, handoff_required: true, gate: 'login', error: 'Paused on password or payment field [{id}]. Let the user type credentials manually.' }});
  }}
  el.scrollIntoView({{ block: 'center', inline: 'center', behavior: 'instant' }});
  const r = el.getBoundingClientRect();
  const ring = document.createElement('div');
  ring.style.cssText = 'position:fixed;left:' + Math.round(r.left - 3) + 'px;top:' + Math.round(r.top - 3) + 'px;width:' + Math.round(r.width + 6) + 'px;height:' + Math.round(r.height + 6) + 'px;border:2px solid {accent};border-radius:8px;box-shadow:0 0 14px {accent}aa;pointer-events:none;z-index:2147483647;transition:opacity 0.35s ease;';
  document.documentElement.appendChild(ring);
  setTimeout(() => {{ ring.style.opacity = '0'; setTimeout(() => ring.remove(), 380); }}, 220);

  const val = {text_json};
  el.focus();
  if (el.isContentEditable) {{
    el.textContent = val;
  }} else {{
    const proto = el.localName === 'textarea' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
    if (setter) setter.call(el, val);
    else el.value = val;
  }}
  el.dispatchEvent(new Event('input', {{ bubbles: true }}));
  el.dispatchEvent(new Event('change', {{ bubbles: true }}));
  if ({submit_flag}) {{
    el.dispatchEvent(new KeyboardEvent('keydown', {{ key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }}));
    el.dispatchEvent(new KeyboardEvent('keyup', {{ key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true }}));
    if (el.form && typeof el.form.requestSubmit === 'function') {{
      try {{ el.form.requestSubmit(); }} catch (_) {{}}
    }}
  }}
  return JSON.stringify({{ ok: true, id: {id}, tag: el.localName, submitted: {submit_flag}, url: location.href || '' }});
}})()"#
    )
}

/// Generates a JS script that scrolls the page cleanly (`up`, `down`, `top`, `bottom`).
pub fn build_scroll_script(direction: &str, amount: i32) -> String {
    let px = amount.abs().clamp(120, 3200);
    match direction.trim().to_ascii_lowercase().as_str() {
        "top" => "(() => { window.scrollTo({ top: 0, behavior: 'smooth' }); return JSON.stringify({ ok: true, scrollY: 0 }); })()".into(),
        "bottom" => "(() => { window.scrollTo({ top: document.documentElement.scrollHeight, behavior: 'smooth' }); return JSON.stringify({ ok: true, scrollY: document.documentElement.scrollHeight }); })()".into(),
        "up" => format!("(() => {{ window.scrollBy({{ top: -{px}, behavior: 'smooth' }}); return JSON.stringify({{ ok: true, scrollY: Math.round(window.scrollY) }}); }})()"),
        _ => format!("(() => {{ window.scrollBy({{ top: {px}, behavior: 'smooth' }}); return JSON.stringify({{ ok: true, scrollY: Math.round(window.scrollY) }}); }})()"),
    }
}

/// Extracts clean, structured Markdown from the live page without scripts, styles, or nav chrome.
pub fn build_extract_markdown_script() -> String {
    r#"(() => {
  if (!/^https?:$/.test(location.protocol)) return JSON.stringify({ ok: true, url: '', title: '', markdown: '' });
  const root = document.querySelector('main,article,[role="main"]') || document.body;
  const blocks = root ? root.querySelectorAll('h1,h2,h3,h4,p,li,pre,blockquote,tr') : [];
  const lines = [];
  for (let i = 0; i < Math.min(blocks.length, 600) && lines.length < 180; i++) {
    const el = blocks[i];
    if (el.closest('script,style,noscript,nav,footer,[hidden],[aria-hidden="true"],#__cockpit_dom_overlay__')) continue;
    const tag = el.localName;
    const txt = (el.innerText || '').replace(/\s+/g, ' ').trim();
    if (!txt) continue;
    const line = tag === 'h1' ? '# ' + txt
      : tag === 'h2' ? '## ' + txt
      : tag === 'h3' ? '### ' + txt
      : tag === 'h4' ? '#### ' + txt
      : tag === 'li' ? '- ' + txt
      : tag === 'blockquote' ? '> ' + txt
      : tag === 'pre' ? '```\n' + txt.slice(0, 600) + '\n```'
      : txt;
    if (!lines.length || lines[lines.length - 1] !== line) lines.push(line.slice(0, 500));
  }
  return JSON.stringify({
    ok: true,
    url: location.href || '',
    title: (document.title || '').slice(0, 140),
    markdown: lines.join('\n\n').slice(0, 14000)
  });
})()"#
        .to_string()
}

fn inbox() -> PathBuf {
    crate::skills::app_data_dir().join("browser-ipc")
}

#[derive(Debug, Clone)]
pub struct Request {
    dir: PathBuf,
    grant: std::sync::Weak<orchestrator_core::AgentId>,
    command: BrowserCommand,
}

impl Request {
    pub fn pending(grant: std::sync::Weak<orchestrator_core::AgentId>) -> Option<Self> {
        let thread = grant.upgrade()?.to_string();
        for entry in fs::read_dir(inbox()).ok()?.flatten() {
            let path = entry.path();
            if !entry.file_type().ok()?.is_dir() || !path.join("ready").is_file() {
                continue;
            }
            if path.metadata().ok()?.modified().ok()?.elapsed().ok()? > Duration::from_secs(6) {
                continue;
            }
            let ready = path.join("ready");
            if fs::read_to_string(&ready).ok().as_deref() == Some(thread.as_str())
                && fs::remove_file(ready).is_ok()
            {
                let command = fs::read_to_string(path.join("cmd.json"))
                    .ok()
                    .and_then(|raw| serde_json::from_str::<BrowserCommand>(&raw).ok())
                    .unwrap_or_default();
                return Some(Self {
                    dir: path,
                    grant,
                    command,
                });
            }
        }
        None
    }

    pub fn command(&self) -> &BrowserCommand {
        &self.command
    }

    pub fn is_active(&self) -> bool {
        self.grant.strong_count() > 0
    }

    pub fn reply(&self, raw: &str) {
        use std::io::Write;
        if !self.is_active() || raw.len() > 262_144 || !self.dir.is_dir() {
            return;
        }
        // Do not recreate expired requests if a WebView responds late.
        let tmp = self.dir.join("partial");
        if let Ok(mut f) = fs::File::create_new(&tmp)
            && f.write_all(raw.as_bytes()).is_ok()
        {
            drop(f);
            if self.is_active() {
                let _ = fs::rename(tmp, self.dir.join("result"));
            } else {
                let _ = fs::remove_file(tmp);
            }
        }
    }
}

/// Parses MCP `cockpit_browser` arguments into a validated [`BrowserCommand`].
pub fn parse_command_from_args(args: &Value, sec: &BrowserSecurityConfig) -> Result<BrowserCommand, String> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("inspect")
        .trim()
        .to_ascii_lowercase();
    let (accent_hex, _) = crate::pc_overlay::current_theme_colors();
    match action.as_str() {
        "" | "inspect" | "snapshot" | "read" => {
            let show_boxes = args
                .get("show_boxes")
                .and_then(Value::as_bool)
                .unwrap_or(sec.show_bounding_boxes);
            Ok(BrowserCommand::Inspect {
                show_boxes,
                accent_hex,
            })
        }
        "navigate" | "goto" | "open" => {
            let raw_url = args
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Missing `url` for `navigate`.")?;
            let normalized = crate::cdp_browser::normalize_navigation_url(raw_url)?;
            check_domain_allowlist(&normalized, &sec.domain_allowlist)?;
            Ok(BrowserCommand::Navigate { url: normalized })
        }
        "click_element" | "click" => {
            let id = args
                .get("id")
                .and_then(Value::as_u64)
                .filter(|&v| v > 0 && v <= u32::MAX as u64)
                .ok_or("Missing positive integer `id` for `click_element`.")? as u32;
            Ok(BrowserCommand::ClickElement { id, accent_hex })
        }
        "type_into" | "type" | "fill" => {
            let id = args
                .get("id")
                .and_then(Value::as_u64)
                .filter(|&v| v > 0 && v <= u32::MAX as u64)
                .ok_or("Missing positive integer `id` for `type_into`.")? as u32;
            let text = args
                .get("text")
                .and_then(Value::as_str)
                .ok_or("Missing `text` for `type_into`.")?
                .to_string();
            let submit = args.get("submit").and_then(Value::as_bool).unwrap_or(false);
            Ok(BrowserCommand::TypeInto {
                id,
                text,
                submit,
                accent_hex,
            })
        }
        "scroll_page" | "scroll" => {
            let direction = args
                .get("direction")
                .and_then(Value::as_str)
                .unwrap_or("down")
                .trim()
                .to_ascii_lowercase();
            let amount = args.get("amount").and_then(Value::as_i64).unwrap_or(520) as i32;
            Ok(BrowserCommand::ScrollPage { direction, amount })
        }
        "extract_markdown" | "markdown" => Ok(BrowserCommand::ExtractMarkdown),
        "back" => Ok(BrowserCommand::Back),
        "forward" => Ok(BrowserCommand::Forward),
        "reload" | "refresh" => Ok(BrowserCommand::Reload),
        "clear_overlays" | "hide_boxes" => Ok(BrowserCommand::ClearOverlays),
        other => Err(format!(
            "Unknown browser action `{other}`. Valid: inspect, navigate, click_element, type_into, scroll_page, extract_markdown, back, forward, reload, clear_overlays."
        )),
    }
}

fn compact(raw: &str, args: &Value) -> Result<Value, String> {
    // 1. Handle new structured DOM Vision JSON payloads (`{ url, title, gate, elements }` or action replies `{ ok, ... }`).
    if let Ok(mut obj_val) = serde_json::from_str::<Value>(raw)
        && let Some(obj) = obj_val.as_object_mut()
    {
        if let Some(elements_arr) = obj.get("elements").and_then(Value::as_array).cloned() {
            let page_url = obj.get("url").and_then(Value::as_str).unwrap_or("").to_string();
            let page_title = obj.get("title").and_then(Value::as_str).unwrap_or("").to_string();
            let dom_gate = obj.get("gate").and_then(Value::as_str).map(ToOwned::to_owned);
            let url_gate = detect_auth_or_payment_url(&page_url).map(ToOwned::to_owned);
            let gate = dom_gate.or(url_gate);

            let query: String = args["query"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(120)
                .collect::<String>()
                .to_lowercase();
            let limit = args["limit"].as_u64().unwrap_or(40).clamp(1, 100) as usize;
            let mut items = Vec::new();
            for row in elements_arr.into_iter().take(180) {
                let Some(arr) = row.as_array() else { continue };
                let id = arr.first().and_then(Value::as_u64).unwrap_or(0);
                let role = arr.get(1).and_then(Value::as_str).unwrap_or("");
                let label = arr.get(2).and_then(Value::as_str).unwrap_or("");
                let state = arr.get(3).and_then(Value::as_str).unwrap_or("");
                let prefix = if id > 0 { format!("[{id}] ") } else { String::new() };
                let raw_line = format!("{prefix}{role} {label} {state}");
                if !raw_line.to_lowercase().contains(&query) {
                    continue;
                }
                let text = crate::diagnostics::redact_secrets(&raw_line);
                let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let line = line.chars().take(190).collect::<String>();
                if !items.contains(&line) {
                    items.push(line);
                }
            }
            let hash = format!(
                "{:x}",
                Sha256::digest(format!("{page_url}\n{limit}\n{}", items.join("\n")).as_bytes())
            );
            let revision = &hash[..16];
            if args["since"].as_str() == Some(revision) {
                return Ok(json!({ "revision": revision, "unchanged": true, "url": page_url }));
            }
            let total = items.len();
            items.truncate(limit);
            let joined_visible = items.join("\n");
            let mut payload = json!({
                "url": page_url,
                "title": page_title,
                "revision": revision,
                "matches": total,
                "visible": items,
            });
            if let Some(ref gate_kind) = gate
                && let Some(pobj) = payload.as_object_mut()
            {
                pobj.insert("handoff_required".into(), Value::Bool(true));
                pobj.insert("gate_kind".into(), Value::String(gate_kind.clone()));
                pobj.insert(
                    "handoff_message".into(),
                    Value::String(format!(
                        "Paused on `{gate_kind}` screen. Let the user complete sign-in, verification, or payment directly in Cockpit Browser (or Chrome CDP), then continue."
                    )),
                );
            }
            if let Some(handoff) = crate::cdp_browser::detect_human_verification_challenge(
                &page_url,
                &page_title,
                &joined_visible,
            ) {
                crate::cdp_browser::bring_chrome_window_to_foreground();
                if let Some(pobj) = payload.as_object_mut() {
                    pobj.insert("human_verification_required".into(), Value::Bool(true));
                    pobj.insert("handoff_message".into(), Value::String(handoff.user_message));
                    if handoff.recommend_canva_mcp {
                        pobj.insert("recommend_canva_mcp".into(), Value::Bool(true));
                    }
                }
            }
            return Ok(payload);
        }

        // Action reply (`click_element`, `type_into`, `navigate`, `scroll_page`, `extract_markdown`).
        if let Some(md) = obj.get("markdown").and_then(Value::as_str) {
            let clean = crate::diagnostics::redact_secrets(md);
            obj.insert("markdown".into(), Value::String(clean));
        }
        return Ok(obj_val);
    }

    // 2. Fallback: legacy compact 3-tuple array format (`[[role, label, state], ...]`).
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
    snapshot_for_thread(&thread, args)
}

pub fn snapshot_for_thread(thread: &str, args: &Value) -> Result<Value, String> {
    if thread.trim().is_empty() {
        return Err("Requires an active Cockpit chat.".into());
    }
    let sec = load_security_config();
    let cmd = parse_command_from_args(args, &sec)?;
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
        let cmd_json = serde_json::to_vec(&cmd).map_err(|e| e.to_string())?;
        fs::write(dir.join("cmd.json"), cmd_json).map_err(|e| e.to_string())?;
        fs::write(dir.join("ready"), thread).map_err(|e| e.to_string())?;
        for _ in 0..80 {
            std::thread::sleep(Duration::from_millis(50));
            if let Ok(raw) = fs::read_to_string(dir.join("result")) {
                return compact(&raw, args);
            }
        }
        Err("Open Cockpit Browser, click 'AI Control' in its toolbar (not paused/Take Over), and ensure PC Control is enabled. If the tab is in an external browser (Chrome/Safari/Edge), use pc_list_windows/pc_ui_tree or a browser MCP bridge instead.".into())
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
        let request = Request {
            dir: dir.path().to_owned(),
            grant: std::sync::Arc::downgrade(&grant),
            command: BrowserCommand::default(),
        };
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

    #[test]
    fn dom_vision_payload_tags_numbered_elements_and_triggers_auth_payment_gates() {
        let dom = json!({
            "url": "https://accounts.google.com/signin",
            "title": "Sign in - Google Accounts",
            "gate": "login",
            "elements": [
                [1, "textbox", "Email or phone", "", 220, 180],
                [2, "button", "Next", "", 310, 260]
            ]
        })
        .to_string();
        let out = compact(&dom, &json!({})).unwrap();
        assert_eq!(out["handoff_required"], true);
        assert_eq!(out["gate_kind"], "login");
        assert_eq!(out["visible"][0], "[1] textbox Email or phone");
        assert_eq!(out["visible"][1], "[2] button Next");

        assert_eq!(detect_auth_or_payment_url("https://checkout.stripe.com/c/pay/cs_123"), Some("payment"));
        assert_eq!(detect_auth_or_payment_url("https://challenges.cloudflare.com/turnstile"), Some("captcha"));
        assert_eq!(detect_auth_or_payment_url("https://docs.rs/gpui"), None);
    }

    #[test]
    fn domain_allowlist_and_command_parser_validate_safely() {
        let allow = parse_allowlist_csv("github.com, *.canva.com, localhost");
        assert_eq!(allow, vec!["github.com", "canva.com", "localhost"]);
        assert!(check_domain_allowlist("https://github.com/M4QSZ", &allow).is_ok());
        assert!(check_domain_allowlist("https://www.canva.com/projects", &allow).is_ok());
        assert!(check_domain_allowlist("http://localhost:5173", &allow).is_ok());
        assert!(check_domain_allowlist("https://evil.example/phish", &allow).is_err());
        assert!(check_domain_allowlist("javascript:alert(1)", &[]).is_err());

        let sec = BrowserSecurityConfig {
            domain_allowlist: allow,
            ..Default::default()
        };
        assert!(parse_command_from_args(&json!({"action": "navigate", "url": "https://github.com"}), &sec).is_ok());
        assert!(parse_command_from_args(&json!({"action": "navigate", "url": "https://blocked.org"}), &sec).is_err());
        assert!(matches!(
            parse_command_from_args(&json!({"action": "click_element", "id": 3}), &sec).unwrap(),
            BrowserCommand::ClickElement { id: 3, .. }
        ));
        assert!(matches!(
            parse_command_from_args(&json!({"action": "type_into", "id": 2, "text": "hello", "submit": true}), &sec).unwrap(),
            BrowserCommand::TypeInto { id: 2, submit: true, .. }
        ));
    }
}
