/**
 * Captures 100% REAL screenshots of Cockpit Desktop (GPUI native binary) across real themes
 * AND 100% REAL screenshots of Cockpit Mobile Web Client (crates/runtime/src/web_client.html)
 * at 390x844 @ 2x DPR using isolated synthetic demo data (zero user data/credentials).
 *
 * Usage:
 *   node scripts/capture-real-showcase.mjs [--mobile-only | --desktop-only] [--exe path/to/orchestrator-ui.exe]
 */
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const outDir = path.join(repo, "web", "images");
fs.mkdirSync(outDir, { recursive: true });

const args = process.argv.slice(2);
const mobileOnly = args.includes("--mobile-only");
const desktopOnly = args.includes("--desktop-only");
const launchVariantIdx = args.indexOf("--launch-variant");
const launchVariantId = launchVariantIdx !== -1 ? args[launchVariantIdx + 1] : null;
const holdWindow = args.includes("--hold");
const exeIdx = args.indexOf("--exe");
const desktopExe = path.resolve(
  exeIdx !== -1 && args[exeIdx + 1]
    ? args[exeIdx + 1]
    : path.join(repo, "target", "release", process.platform === "win32" ? "orchestrator-ui.exe" : "orchestrator-ui"),
);

export const FEATURED_THEMES = [
  { id: "cockpit-graphite", label: "Cockpit Graphite" },
  { id: "tokyo-night", label: "Tokyo Night" },
  { id: "catppuccin-mocha", label: "Catppuccin Mocha" },
  { id: "rose-pine", label: "Rosé Pine" },
  { id: "everforest-dark", label: "Everforest Dark" },
  { id: "paper-light", label: "Paper Light" },
];

function findHeadlessBrowser() {
  const candidates = process.platform === "win32"
    ? [
        path.join(process.env["ProgramFiles"] || "C:/Program Files", "Google/Chrome/Application/chrome.exe"),
        path.join(process.env["ProgramFiles(x86)"] || "C:/Program Files (x86)", "Google/Chrome/Application/chrome.exe"),
        path.join(process.env["LOCALAPPDATA"] || "", "Google/Chrome/Application/chrome.exe"),
        path.join(process.env["ProgramFiles(x86)"] || "C:/Program Files (x86)", "Microsoft/Edge/Application/msedge.exe"),
        path.join(process.env["ProgramFiles"] || "C:/Program Files", "Microsoft/Edge/Application/msedge.exe"),
      ]
    : process.platform === "darwin"
      ? [
          "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
          "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
          "/Applications/Chromium.app/Contents/MacOS/Chromium",
        ]
      : ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/usr/bin/microsoft-edge"];
  return candidates.find((p) => p && fs.existsSync(p)) || null;
}

function makeMobileDemoState(themeId) {
  return {
    host: "Workstation · 4G E2EE",
    active: "demo-mob-1",
    active_model: "Auto",
    pace: "Equilibrado",
    theme: { id: themeId, monochrome_accent: false },
    threads: [
      {
        id: "demo-mob-1",
        title: "Multi-AI Orchestration",
        project: "cockpit-app · 4G E2EE",
        running: false,
        needs_attention: "",
        turns: [
          {
            user: true,
            text: "Run core tests, audit the 4G relay diff, and build the Canva + macOS release.",
          },
          {
            user: false,
            model: "GPT-6.2 Sol",
            steps: 2,
            tokens: 1840,
            thinking: "Verified 353 unit tests across orchestrator-core and orchestrator-runtime; audited HMAC-SHA256 webhook & E2EE frame decode.",
            text: "All **353/353** unit tests passed with zero warnings.\n\n- **Encrypted 4G Relay:** `AES-256-GCM` verified over LAN & Cloudflare.\n- **Canva Studio 2026:** 12 editable `.pptx` slides + SVGs (`98/100` WCAG).\n- **Voice Coding:** Live Voice active on PC, Android & iOS.\n\n```rust\npub fn open_e2ee(key: &[u8; 32], msg: &[u8]) {\n    aes256_gcm_open(key, msg).unwrap()\n}\n```",
            modified_files: [
              { name: "release.yml", dir: ".github/workflows", stat: "+24" },
              { name: "worker.js", dir: "scripts/relay-worker", stat: "+18" },
            ],
          },
        ],
      },
      {
        id: "demo-mob-2",
        title: "Blender 3D + Roblox Audit",
        project: "studio-3d",
        running: false,
        needs_attention: "",
        turns: [
          { user: true, text: "Check triangle budget and PBR atlas before Roblox import." },
          { user: false, model: "Gemini 4 Neon", text: "Mesh validated: **8,420 tris**, 1 PBR atlas, origin `Z=0`. Ready for Studio." },
        ],
      },
    ],
  };
}

async function captureRealMobileScreenshots() {
  const browser = findHeadlessBrowser();
  if (!browser) throw new Error("Chrome/Edge headless not found for real mobile captures.");
  const rawHtml = fs.readFileSync(path.join(repo, "crates/runtime/src/web_client.html"), "utf8");
  const patchedHtml = rawHtml.replace(
    "<script>",
    `<script>try{localStorage.setItem("cockpit_web_token_v1:","demo-showcase-token");localStorage.setItem("cockpit_web_theme_v1","sync");}catch{}</script>\n<script>`,
  );

  let currentTheme = "cockpit-graphite";
  const server = http.createServer((req, res) => {
    const u = new URL(req.url || "/", "http://127.0.0.1");
    if (u.pathname === "/") {
      res.writeHead(200, { "content-type": "text/html; charset=utf-8", "cache-control": "no-store" });
      res.end(patchedHtml);
      return;
    }
    if (u.pathname === "/v1/state") {
      res.writeHead(200, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
      res.end(JSON.stringify(makeMobileDemoState(currentTheme)));
      return;
    }
    res.writeHead(404);
    res.end("{}");
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const port = server.address().port;
  const baseUrl = `http://127.0.0.1:${port}/`;
  const cdpPort = 9341 + (process.pid % 400);
  const tmpProfile = path.join(repo, "target", "showcase", `chrome-mobile-${process.pid}`);
  fs.rmSync(tmpProfile, { recursive: true, force: true });
  fs.mkdirSync(tmpProfile, { recursive: true });

  const chrome = spawn(
    browser,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-sandbox",
      "--hide-scrollbars",
      `--remote-debugging-port=${cdpPort}`,
      `--user-data-dir=${tmpProfile}`,
      "about:blank",
    ],
    { stdio: "ignore", windowsHide: true },
  );

  try {
    let targets = null;
    for (let i = 0; i < 45; i++) {
      try {
        const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
        if (r.ok) {
          targets = await r.json();
          if (targets.some((t) => t.type === "page")) break;
        }
      } catch {}
      await new Promise((r) => setTimeout(r, 150));
    }
    const page = targets && targets.find((t) => t.type === "page");
    if (!page) throw new Error("CDP target unavailable for mobile capture.");

    const ws = new WebSocket(page.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
    let cid = 1;
    const send = (method, params = {}) =>
      new Promise((resolve, reject) => {
        const id = cid++;
        const onMsg = (ev) => {
          const m = JSON.parse(ev.data);
          if (m.id === id) {
            ws.removeEventListener("message", onMsg);
            if (m.error) reject(new Error(m.error.message));
            else resolve(m.result);
          }
        };
        ws.addEventListener("message", onMsg);
        ws.send(JSON.stringify({ id, method, params }));
      });

    await send("Page.enable");
    await send("Emulation.setDeviceMetricsOverride", {
      width: 390,
      height: 844,
      deviceScaleFactor: 2,
      mobile: true,
    });

    for (const th of FEATURED_THEMES) {
      currentTheme = th.id;
      const pngOut = path.join(outDir, `mobile-${th.id}.png`);
      await send("Page.navigate", { url: `${baseUrl}?theme=${encodeURIComponent(th.id)}` });
      await new Promise((r) => setTimeout(r, 550));
      await send("Runtime.evaluate", {
        expression: `(() => { const f = document.getElementById("feed"); if (f) f.scrollTop = 0; })()`,
      });
      await new Promise((r) => setTimeout(r, 150));
      const ready = await send("Runtime.evaluate", {
        expression: 'Boolean(document.getElementById("feed")?.innerText.trim() && document.getElementById("feed")?.getClientRects().length)',
      });
      if (!ready.result.value) throw new Error("Demo thread missing. Refusing to capture the pairing screen.");
      const shot = await send("Page.captureScreenshot", { format: "png" });
      fs.writeFileSync(pngOut, Buffer.from(shot.data, "base64"));
      console.log(`Captured REAL 1:1 mobile UI (${th.id}) 780x1688 -> ${path.relative(repo, pngOut)}`);
    }
    ws.close();
  } finally {
    try { chrome.kill(); } catch {}
    server.close();
    await new Promise((r) => setTimeout(r, 350));
    try { fs.rmSync(tmpProfile, { recursive: true, force: true }); } catch {}
  }
}

function makeDesktopShowcaseWorkspace(demoRoot, variant) {
  const projectNames = ["cockpit-app", "canva-studio", "studio-3d", "whatsapp-crm"];
  const projects = projectNames.map((n) => {
    const dir = path.join(demoRoot, "projects", n);
    fs.mkdirSync(dir, { recursive: true });
    return dir;
  });

  const isSimple = variant.id === "simple-mode";
  const threads = [
    {
      id: "00000000-0000-4000-8000-000000000001",
      title: isSimple ? "Diseñar pack editable de Instagram" : "Multi-AI Orchestration & Release Check",
      working_dir: projects[0],
      last_kind: "CodexCli",
      last_model_label: "GPT-6.2 Sol",
      queue_paused: true,
      turns: isSimple
        ? [
            {
              id: 1,
              is_user: true,
              user_text: "Mejora mi presentación de Canva para Instagram y prepárame el comparativo Antes y Después.",
              markdown_text: "",
              kind: "CodexCli",
              model_label: "Auto",
              working_dir: projects[0],
              was_active: false,
            },
            {
              id: 2,
              is_user: false,
              user_text: "",
              markdown_text:
                "¡Listo! Importé tu diseño conservando tus fotos y tu logo intactos:\n\n- **Contraste WCAG 2.1:** corregido en 4 bloques de texto (`96/100`).\n- **Safe-zones Instagram/Reels:** títulos centrados sin solapes.\n- **Tipografías nativas Canva Free:** `Playfair Display` + `DM Sans`.\n\nTienes el comparativo **Antes / Después** en el panel Media y el `.pptx` listo para arrastrar a Canva en 2 segundos.",
              kind: "Antigravity",
              model_label: "Gemini 4 Neon",
              working_dir: projects[0],
              was_active: false,
            },
          ]
        : [
            {
              id: 1,
              is_user: true,
              user_text: "Audit the encrypted 4G relay, run all Rust tests, and build the macOS + Canva Studio release.",
              markdown_text: "",
              kind: "CodexCli",
              model_label: "GPT-6.2 Sol",
              working_dir: projects[0],
              was_active: false,
            },
            {
              id: 2,
              is_user: false,
              user_text: "",
              markdown_text:
                "All **353/353** unit tests pass across `orchestrator-core` and `orchestrator-runtime` with zero warnings.\n\n- **Encrypted Mobile Sync:** AES-256-GCM over LAN (`TCP 47823`) + Cloudflare 4G Relay (`worker.js`).\n- **macOS Release Pipeline:** `.dmg` + `.icns` + ad-hoc `codesign` configured in `.github/workflows/release.yml`.\n- **Zero-Token Code Intel:** `fs_fast_context` & `fs_skeleton` saved **74% prompt tokens** on this run.\n\n```rust\npub fn verify_e2ee_frame(key: &[u8; 32], frame: &[u8]) -> Result<Vec<u8>, MeshError> {\n    aes256_gcm_open(key, frame)\n}\n```",
              kind: "CodexCli",
              model_label: "GPT-6.2 Sol",
              working_dir: projects[0],
              was_active: false,
              tools: [
                ["fs_fast_context", "crates/runtime/src/remote_server"],
                ["cockpit_rts", "353/353 unit tests passed"],
              ],
              modified_files: [
                { path: ".github/workflows/release.yml", snippet: "+build-macos: .dmg + .icns + ad-hoc codesign" },
                { path: "scripts/relay-worker/worker.js", snippet: "+HMAC-SHA256 + E2EE 4G relay" },
              ],
            },
          ],
    },
    {
      id: "00000000-0000-4000-8000-000000000002",
      title: "Canva Studio · 12 Editable Templates",
      working_dir: projects[1],
      last_kind: "Antigravity",
      last_model_label: "Gemini 4 Neon",
      queue_paused: true,
      turns: [
        {
          id: 3,
          is_user: true,
          user_text: "Clone the warm editorial palette from my screenshot and build a 12-slide Instagram carousel pack.",
          markdown_text: "",
          kind: "Antigravity",
          model_label: "Gemini 4 Neon",
          working_dir: projects[1],
          was_active: false,
        },
        {
          id: 4,
          is_user: false,
          user_text: "",
          markdown_text:
            "Generated `editorial_pack.pptx` using 12 parametric archetypes + 12 Canva-recolorable SVGs (`<=5` flat colors) + Etsy mockup cover & clickable delivery PDF.\n\n- **WCAG 2.1 Audit:** `98/100` contrast & safe-zone score\n- **Zero-overlap layout:** verified across 1080×1080 & 1080×1920\n- **Ready for Canva Free/Pro:** drag & drop `.pptx` or live-edit via Canva MCP.",
          kind: "Antigravity",
          model_label: "Gemini 4 Neon",
          working_dir: projects[1],
          was_active: false,
          tools: [
            ["cockpit_canva_studio", "extract_style -> editorial palette"],
            ["cockpit_canva_studio", "build_pptx (12 slides, 0 warnings)"],
          ],
        },
      ],
    },
    {
      id: "00000000-0000-4000-8000-000000000003",
      title: "Blender 3D + Roblox Explorer Audit",
      working_dir: projects[2],
      last_kind: "ClaudeCode",
      last_model_label: "Claude Sonnet 5.5",
      queue_paused: true,
      turns: [
        {
          id: 5,
          is_user: true,
          user_text: "Audit ScreenGui mobile layout and check RemoteEvent security.",
          markdown_text: "",
          kind: "ClaudeCode",
          model_label: "Claude Sonnet 5.5",
          working_dir: projects[2],
          was_active: false,
        },
        {
          id: 6,
          is_user: false,
          user_text: "",
          markdown_text:
            "14/14 Luau security rules passed; 0 overlapping UI elements on `16:9` and `19.5:9` viewports.\n\n- **Blender Mesh Budget:** 8,420 tris, 1 PBR atlas, origin Z=0\n- **Roblox Explorer Live:** Client/Server watchlist attached with zero dropped frames.",
          kind: "ClaudeCode",
          model_label: "Claude Sonnet 5.5",
          working_dir: projects[2],
          was_active: false,
          tools: [
            ["cockpit_roblox_audit", "ui_audit + deps_graph (14/14 OK)"],
            ["cockpit_blender_audit", "topology_xray + lods"],
          ],
        },
      ],
    },
    {
      id: "00000000-0000-4000-8000-000000000004",
      title: "WhatsApp Business · Voice Notes & CRM",
      working_dir: projects[3],
      last_kind: "CodexCli",
      last_model_label: "GPT-6.2 Sol",
      queue_paused: true,
      turns: [
        {
          id: 7,
          is_user: true,
          user_text: "Sync webhook messages, transcribe voice notes, and draft replies for approval.",
          markdown_text: "",
          kind: "CodexCli",
          model_label: "GPT-6.2 Sol",
          working_dir: projects[3],
          was_active: false,
        },
        {
          id: 8,
          is_user: false,
          user_text: "",
          markdown_text: "3 inbound messages indexed in local SQLite FTS5, 1 voice note transcribed via Whisper, 2 drafts awaiting your confirmation.",
          kind: "CodexCli",
          model_label: "GPT-6.2 Sol",
          working_dir: projects[3],
          was_active: false,
        },
      ],
    },
  ];

  const activeThreadId = variant.activeThreadId || threads[0].id;
  const activeWorkingDir = variant.activeWorkingDirIdx != null ? projects[variant.activeWorkingDirIdx] : projects[0];

  return {
    open_projects: projects,
    active_working_dir: activeWorkingDir,
    active_thread_id: activeThreadId,
    auto_mode: true,
    coordinator_mode: true,
    simple_mode: isSimple,
    theme_preset: variant.themeId,
    theme_monochrome_accent: false,
    theme_high_contrast: false,
    ui_language: isSimple ? "es" : "en",
    threads,
  };
}

function captureWindowWindows(pid, outJpg) {
  const psScript = `
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
public static class WinCap {
  public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int nWidth, int nHeight, bool bRepaint);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hAfter, int X, int Y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public static IntPtr FindVisibleMain(uint targetPid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p = 0;
      GetWindowThreadProcessId(h, out p);
      if (p == targetPid && IsWindowVisible(h)) {
        var sb = new StringBuilder(128);
        GetWindowText(h, sb, sb.Capacity);
        if (sb.Length > 0) { found = h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
[WinCap]::SetProcessDPIAware() | Out-Null
$hwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 60; $i++) {
  $hwnd = [WinCap]::FindVisibleMain(${pid})
  if ($hwnd -ne [IntPtr]::Zero) { break }
  Start-Sleep -Milliseconds 250
}
if ($hwnd -eq [IntPtr]::Zero) { throw "Visible window handle not found for PID ${pid}" }
Start-Sleep -Milliseconds 2400
[WinCap]::ShowWindow($hwnd, 9) | Out-Null
[WinCap]::MoveWindow($hwnd, 80, 64, 1360, 850, $true) | Out-Null
[WinCap]::SetWindowPos($hwnd, [IntPtr](-1), 80, 64, 1360, 850, 0x0040) | Out-Null
[WinCap]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 900
$rect = New-Object RECT
[WinCap]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
$w = [Math]::Max(1, $rect.Right - $rect.Left)
$h = [Math]::Max(1, $rect.Bottom - $rect.Top)
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$gfx = [System.Drawing.Graphics]::FromImage($bmp)
$gfx.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)), [System.Drawing.CopyPixelOperation]::SourceCopy)
$gfx.Dispose()
# Crop subtle Win11 invisible shadow border (8px left/right/bottom)
$cropL = 8; $cropT = 1; $cropR = 8; $cropB = 8
$cw = [Math]::Max(100, $w - $cropL - $cropR)
$ch = [Math]::Max(100, $h - $cropT - $cropB)
$cropped = $bmp.Clone((New-Object System.Drawing.Rectangle($cropL, $cropT, $cw, $ch)), $bmp.PixelFormat)
$bmp.Dispose()
$nonBlack = 0
for ($sx = 40; $sx -lt $cw - 40; $sx += [Math]::Max(1, [int]($cw / 12))) {
  for ($sy = 40; $sy -lt $ch - 40; $sy += [Math]::Max(1, [int]($ch / 10))) {
    $c = $cropped.GetPixel($sx, $sy)
    if ($c.R -gt 12 -or $c.G -gt 12 -or $c.B -gt 12) { $nonBlack++ }
  }
}
if ($nonBlack -lt 6) {
  $cropped.Dispose()
  throw "Captured frame appears black (nonBlack=$nonBlack)"
}
$jpegCodec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq 'image/jpeg' } | Select-Object -First 1
$ep = New-Object System.Drawing.Imaging.EncoderParameters(1)
$ep.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter([System.Drawing.Imaging.Encoder]::Quality, [long]92)
$cropped.Save('${outJpg.replace(/'/g, "''")}', $jpegCodec, $ep)
$cropped.Dispose()
Write-Output "CAPTURED \${cw}x\${ch}"
`;
  const tmpPs = path.join(repo, "target", "showcase", `cap_${pid}.ps1`);
  fs.mkdirSync(path.dirname(tmpPs), { recursive: true });
  fs.writeFileSync(tmpPs, psScript, "utf8");
  try {
    const out = execFileSync("powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", tmpPs], {
      encoding: "utf8",
      timeout: 35000,
    });
    return out.trim();
  } finally {
    try { fs.unlinkSync(tmpPs); } catch {}
  }
}

const DESKTOP_VARIANTS = [
  { id: "cockpit-graphite", themeId: "cockpit-graphite", activeThreadId: "00000000-0000-4000-8000-000000000001", activeWorkingDirIdx: 0 },
  { id: "tokyo-night", themeId: "tokyo-night", activeThreadId: "00000000-0000-4000-8000-000000000003", activeWorkingDirIdx: 2 },
  { id: "catppuccin-mocha", themeId: "catppuccin-mocha", activeThreadId: "00000000-0000-4000-8000-000000000002", activeWorkingDirIdx: 1 },
  { id: "rose-pine", themeId: "rose-pine", activeThreadId: "00000000-0000-4000-8000-000000000004", activeWorkingDirIdx: 3 },
  { id: "everforest-dark", themeId: "everforest-dark", activeThreadId: "00000000-0000-4000-8000-000000000001", activeWorkingDirIdx: 0 },
  { id: "paper-light", themeId: "paper-light", activeThreadId: "00000000-0000-4000-8000-000000000001", activeWorkingDirIdx: 0 },
  { id: "simple-mode", themeId: "cockpit-graphite", activeThreadId: "00000000-0000-4000-8000-000000000001", activeWorkingDirIdx: 0 },
];

function positionWindowWindows(pid) {
  const psScript = `
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
public static class WinPos {
  public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int X, int Y, int nWidth, int nHeight, bool bRepaint);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hAfter, int X, int Y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public static IntPtr FindVisibleMain(uint targetPid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p = 0;
      GetWindowThreadProcessId(h, out p);
      if (p == targetPid && IsWindowVisible(h)) {
        var sb = new StringBuilder(128);
        GetWindowText(h, sb, sb.Capacity);
        if (sb.Length > 0) { found = h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
[WinPos]::SetProcessDPIAware() | Out-Null
$hwnd = [IntPtr]::Zero
for ($i = 0; $i -lt 60; $i++) {
  $hwnd = [WinPos]::FindVisibleMain(${pid})
  if ($hwnd -ne [IntPtr]::Zero) { break }
  Start-Sleep -Milliseconds 250
}
if ($hwnd -eq [IntPtr]::Zero) { throw "Visible window not found for PID ${pid}" }
Start-Sleep -Milliseconds 2200
[WinPos]::ShowWindow($hwnd, 9) | Out-Null
[WinPos]::MoveWindow($hwnd, 80, 64, 1360, 850, $true) | Out-Null
[WinPos]::SetWindowPos($hwnd, [IntPtr](-1), 80, 64, 1360, 850, 0x0040) | Out-Null
[WinPos]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 700
$rect = New-Object RECT
[WinPos]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
$x = $rect.Left + 8
$y = $rect.Top + 1
$w = [Math]::Max(100, ($rect.Right - $rect.Left) - 16)
$h = [Math]::Max(100, ($rect.Bottom - $rect.Top) - 9)
Write-Output "{\`"pid\`":${pid},\`"x\`":$x,\`"y\`":$y,\`"width\`":$w,\`"height\`":$h}"
`;
  const tmpPs = path.join(repo, "target", "showcase", `pos_${pid}.ps1`);
  fs.mkdirSync(path.dirname(tmpPs), { recursive: true });
  fs.writeFileSync(tmpPs, psScript, "utf8");
  try {
    return execFileSync("powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", tmpPs], {
      encoding: "utf8",
      timeout: 35000,
    }).trim();
  } finally {
    try { fs.unlinkSync(tmpPs); } catch {}
  }
}

async function launchShowcaseVariant(variantId) {
  if (!fs.existsSync(desktopExe)) {
    throw new Error(`Compiled Cockpit binary missing: ${desktopExe}. Run cargo build --release -p orchestrator-ui first.`);
  }
  const variant = DESKTOP_VARIANTS.find((v) => v.id === variantId);
  if (!variant) {
    throw new Error(`Unknown showcase variant: ${variantId}`);
  }
  const demoRoot = path.join(repo, "target", "showcase", `profile-${variant.id}`);
  fs.rmSync(demoRoot, { recursive: true, force: true });
  const demoUser = path.join(demoRoot, "user");
  const localData = path.join(demoUser, "AppData", "Local");
  const appData = path.join(localData, "agent-orchestrator");
  fs.mkdirSync(appData, { recursive: true });

  const ws = makeDesktopShowcaseWorkspace(demoRoot, variant);
  fs.writeFileSync(path.join(appData, "workspace_state.json"), JSON.stringify(ws, null, 2));
  fs.writeFileSync(path.join(appData, "onboarding_done.json"), "{}");

  const env = Object.fromEntries(
    Object.entries(process.env).filter(
      ([k]) => !/(API_KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL|^COCKPIT_|^CODEX_|^CLAUDE_|^ANTHROPIC_|^OPENAI_|^AGY_)/i.test(k),
    ),
  );
  Object.assign(env, {
    USERPROFILE: demoUser,
    HOME: demoUser,
    LOCALAPPDATA: localData,
    APPDATA: path.join(demoUser, "AppData", "Roaming"),
    COCKPIT_ALLOW_MULTI_INSTANCE: "1",
    COCKPIT_SHOWCASE: "1",
    RUST_LOG: "error",
  });

  const child = spawn(desktopExe, [], {
    cwd: ws.active_working_dir,
    env,
    windowsHide: false,
    stdio: "ignore",
  });
  const cleanup = () => {
    try { process.kill(child.pid); } catch {}
  };
  process.on("SIGINT", () => { cleanup(); process.exit(0); });
  process.on("SIGTERM", () => { cleanup(); process.exit(0); });
  const rectJson = positionWindowWindows(child.pid);
  console.log(rectJson);
  if (holdWindow) {
    await new Promise((r) => setTimeout(r, 45000));
    cleanup();
  }
}

async function captureRealDesktopScreenshots() {
  if (process.platform !== "win32") {
    console.log("Desktop automated capture currently targets Windows; skipping.");
    return;
  }
  if (!fs.existsSync(desktopExe)) {
    throw new Error(`Compiled Cockpit binary missing: ${desktopExe}. Run cargo build --release -p orchestrator-ui first.`);
  }

  for (const variant of DESKTOP_VARIANTS) {
    const demoRoot = path.join(repo, "target", "showcase", `profile-${variant.id}`);
    fs.rmSync(demoRoot, { recursive: true, force: true });
    const demoUser = path.join(demoRoot, "user");
    const localData = path.join(demoUser, "AppData", "Local");
    const appData = path.join(localData, "agent-orchestrator");
    fs.mkdirSync(appData, { recursive: true });

    const ws = makeDesktopShowcaseWorkspace(demoRoot, variant);
    fs.writeFileSync(path.join(appData, "workspace_state.json"), JSON.stringify(ws, null, 2));
    fs.writeFileSync(path.join(appData, "onboarding_done.json"), "{}");

    const env = Object.fromEntries(
      Object.entries(process.env).filter(
        ([k]) => !/(API_KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL|^COCKPIT_|^CODEX_|^CLAUDE_|^ANTHROPIC_|^OPENAI_|^AGY_)/i.test(k),
      ),
    );
    Object.assign(env, {
      USERPROFILE: demoUser,
      HOME: demoUser,
      LOCALAPPDATA: localData,
      APPDATA: path.join(demoUser, "AppData", "Roaming"),
      COCKPIT_ALLOW_MULTI_INSTANCE: "1",
      COCKPIT_SHOWCASE: "1",
      RUST_LOG: "error",
    });

    const child = spawn(desktopExe, [], { cwd: ws.active_working_dir, env, windowsHide: false, stdio: "ignore" });
    try {
      const jpgOut = path.join(outDir, `desktop-${variant.id}.jpg`);
      const info = captureWindowWindows(child.pid, jpgOut);
      if (variant.id === "cockpit-graphite") {
        fs.copyFileSync(jpgOut, path.join(outDir, "cockpit-windows-demo.jpg"));
      }
      console.log(`Captured REAL desktop UI (${variant.id}) ${info} -> ${path.relative(repo, jpgOut)}`);
    } finally {
      try {
        process.kill(child.pid);
      } catch {}
      await new Promise((r) => setTimeout(r, 450));
    }
  }
}

async function main() {
  if (launchVariantId) {
    await launchShowcaseVariant(launchVariantId);
    return;
  }
  if (!desktopOnly) await captureRealMobileScreenshots();
  if (!mobileOnly) await captureRealDesktopScreenshots();
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
