/**
 * Flagship 24fps Marketing Launch Film Generator for Cockpit (16:9 Web Hero + 9:16 Reels/Shorts).
 *
 * - Real 24fps HTML5/CSS/Canvas motion graphics rendered via persistent headless Chrome CDP -> ffmpeg pipe
 * - 100% REAL Desktop (GPUI) and 1:1 Native-Parity Mobile captures across 6 live themes
 * - Built-in 120 BPM electronic launch soundtrack + frame-accurate SFX (or custom web/media/bgm.mp3 override),
 *   mastered to -14 LUFS via ffmpeg
 *
 * Usage: node scripts/build-promo-video.mjs
 */
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const imgDir = path.join(repo, "web", "images");
const mediaDir = path.join(repo, "web", "media");
const tmpDir = path.join(mediaDir, "tmp");
fs.mkdirSync(mediaDir, { recursive: true });
fs.mkdirSync(tmpDir, { recursive: true });

const FPS = 24;
const TOTAL_DUR = 40.0;
const TOTAL_FRAMES = Math.round(TOTAL_DUR * FPS);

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
        ]
      : ["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser"];
  return candidates.find((p) => p && fs.existsSync(p)) || null;
}

/* ============================================================================
 * 1. 120 BPM Electronic Launch Soundtrack + Synced SFX Synthesizer (48kHz Stereo)
 * ========================================================================== */

function writeWav16Stereo(outPath, left, right, sr) {
  const n = left.length;
  const dataBytes = n * 4;
  const buf = Buffer.alloc(44 + dataBytes);
  buf.write("RIFF", 0);
  buf.writeUInt32LE(36 + dataBytes, 4);
  buf.write("WAVE", 8);
  buf.write("fmt ", 12);
  buf.writeUInt32LE(16, 16);
  buf.writeUInt16LE(1, 20); // PCM
  buf.writeUInt16LE(2, 22); // stereo
  buf.writeUInt32LE(sr, 24);
  buf.writeUInt32LE(sr * 4, 28);
  buf.writeUInt16LE(4, 32);
  buf.writeUInt16LE(16, 34);
  buf.write("data", 36);
  buf.writeUInt32LE(dataBytes, 40);
  let off = 44;
  for (let i = 0; i < n; i++) {
    const l = Math.max(-1, Math.min(1, Math.tanh(left[i] * 0.92)));
    const r = Math.max(-1, Math.min(1, Math.tanh(right[i] * 0.92)));
    buf.writeInt16LE(Math.round(l * 32767), off);
    buf.writeInt16LE(Math.round(r * 32767), off + 2);
    off += 4;
  }
  fs.writeFileSync(outPath, buf);
}

function buildSoundtrackWav(outMasterWav) {
  const sr = 48000;
  const n = Math.ceil(TOTAL_DUR * sr);
  const L = new Float32Array(n);
  const R = new Float32Array(n);
  const sfxL = new Float32Array(n);
  const sfxR = new Float32Array(n);

  // Deterministic PRNG for clean repeatable percussion/whooshes
  let seed = 0x51a7c0de;
  const rand = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return (seed / 0xffffffff) * 2 - 1;
  };

  // 4-bar chord loop in D minor / F major (2.0s per bar @ 120 BPM)
  const chords = [
    { bass: 73.42, pad: [146.83, 220.0, 261.63, 329.63, 349.23], arp: [293.66, 349.23, 440.0, 523.25, 659.25, 523.25, 440.0, 349.23] }, // Dm9
    { bass: 58.27, pad: [116.54, 174.61, 220.0, 261.63, 293.66], arp: [233.08, 293.66, 349.23, 440.0, 523.25, 440.0, 349.23, 293.66] }, // Bbmaj9
    { bass: 87.31, pad: [174.61, 220.0, 261.63, 329.63, 392.0], arp: [349.23, 440.0, 523.25, 659.25, 783.99, 659.25, 523.25, 440.0] }, // Fmaj9
    { bass: 65.41, pad: [130.81, 196.0, 246.94, 293.66, 329.63], arp: [261.63, 329.63, 392.0, 523.25, 587.33, 523.25, 392.0, 329.63] }, // Cadd9
  ];

  // 1. Lush warm stereo poly-synth pad + sidechain ducking + chord stabs
  const beatDur = 0.5;
  const barDur = 2.0;
  for (let i = 0; i < n; i++) {
    const t = i / sr;
    const barIdx = Math.floor(t / barDur);
    const barPos = (t % barDur) / barDur;
    const ch = chords[barIdx % 4];
    const nextCh = chords[(barIdx + 1) % 4];

    // Smooth crossfade near bar boundary
    const xf = barPos > 0.94 ? (barPos - 0.94) / 0.06 : 0;
    const beatPos = (t % beatDur) / beatDur;
    const hasKick = t >= 4.0 && t < 34.0;
    const duck = hasKick ? 0.42 + 0.58 * Math.min(1, beatPos / 0.34) : 1.0;

    // Energy curve over 40s launch arc
    let padGain = 0.11;
    if (t < 4.0) padGain = 0.08 + 0.05 * (t / 4.0);
    else if (t >= 22.0 && t < 34.0) padGain = 0.135;
    else if (t >= 34.0) padGain = 0.14 * Math.max(0, 1 - (t - 35.5) / 4.5);

    let pL = 0;
    let pR = 0;
    const twoPiT = 2 * Math.PI * t;
    for (let k = 0; k < ch.pad.length; k++) {
      const f = ch.pad[k] * (1 - xf) + nextCh.pad[k] * xf;
      const detL = f * 0.9982;
      const detR = f * 1.0018;
      // Soft saw-like harmonic warmth (1st + 2nd + gentle 3rd)
      const wL = Math.sin(twoPiT * detL) + 0.28 * Math.sin(twoPiT * detL * 2) + 0.09 * Math.sin(twoPiT * detL * 3);
      const wR = Math.sin(twoPiT * detR + 0.4) + 0.28 * Math.sin(twoPiT * detR * 2 + 0.2) + 0.09 * Math.sin(twoPiT * detR * 3);
      pL += wL;
      pR += wR;
    }
    const norm = (padGain * duck) / ch.pad.length;
    L[i] += pL * norm;
    R[i] += pR * norm;

    // Warm sub-bass groove (4s..37s)
    if (t >= 4.0 && t < 37.5) {
      const subFade = t > 34.0 ? Math.max(0, 1 - (t - 34.0) / 3.5) : 1.0;
      const subEnv = hasKick ? (0.35 + 0.65 * Math.min(1, beatPos / 0.25)) : 1.0;
      const sub = (Math.sin(twoPiT * ch.bass) + 0.22 * Math.sin(twoPiT * ch.bass * 2)) * 0.20 * subEnv * subFade;
      L[i] += sub;
      R[i] += sub;
    }
  }

  // Helper to add a stereo hit
  const addKick = (t0, amp = 0.56, targetL = L, targetR = R) => {
    const start = Math.floor(t0 * sr);
    const len = Math.floor(0.24 * sr);
    let phase = 0;
    for (let j = 0; j < len && start + j < n; j++) {
      const dt = j / sr;
      const freq = 42 + 108 * Math.exp(-dt * 34);
      phase += (2 * Math.PI * freq) / sr;
      const env = Math.exp(-dt * 12.5) * Math.min(1, dt / 0.0025);
      const click = dt < 0.006 ? Math.sin(2 * Math.PI * 1900 * dt) * (1 - dt / 0.006) * 0.16 : 0;
      const val = (Math.sin(phase) * env + click) * amp;
      targetL[start + j] += val;
      targetR[start + j] += val;
    }
  };

  const addSnare = (t0, amp = 0.19) => {
    const start = Math.floor(t0 * sr);
    const len = Math.floor(0.16 * sr);
    let lp = 0;
    for (let j = 0; j < len && start + j < n; j++) {
      const dt = j / sr;
      const raw = rand();
      lp = lp * 0.62 + raw * 0.38;
      const hp = raw - lp * 0.7;
      const body = Math.sin(2 * Math.PI * (185 - 55 * dt) * dt) * Math.exp(-dt * 28) * 0.45;
      const env = Math.exp(-dt * 22);
      const s = (hp * env * 0.72 + body) * amp;
      L[start + j] += s * 0.96;
      R[start + j] += s * 1.04;
    }
  };

  const addHat = (t0, amp = 0.075, decay = 48) => {
    const start = Math.floor(t0 * sr);
    const len = Math.floor(0.08 * sr);
    let prev = 0;
    for (let j = 0; j < len && start + j < n; j++) {
      const dt = j / sr;
      const raw = rand();
      const hp = raw - prev * 0.88;
      prev = raw;
      const s = hp * Math.exp(-dt * decay) * amp;
      L[start + j] += s * 0.92;
      R[start + j] += s * 1.08;
    }
  };

  const addPluck = (t0, freq, amp, pan) => {
    const start = Math.floor(t0 * sr);
    const len = Math.floor(0.45 * sr);
    const gL = Math.cos(((pan + 1) * Math.PI) / 4) * amp;
    const gR = Math.sin(((pan + 1) * Math.PI) / 4) * amp;
    for (let j = 0; j < len && start + j < n; j++) {
      const dt = j / sr;
      const atk = Math.min(1, dt / 0.004);
      const env = atk * Math.exp(-dt * 7.8);
      const bright = Math.exp(-dt * 18);
      const wave =
        Math.sin(2 * Math.PI * freq * dt) +
        0.38 * bright * Math.sin(2 * Math.PI * freq * 2 * dt) +
        0.16 * bright * Math.sin(2 * Math.PI * freq * 3 * dt);
      L[start + j] += wave * env * gL;
      R[start + j] += wave * env * gR;
    }
  };

  const addSubImpact = (t0, amp = 0.52) => {
    const start = Math.floor(t0 * sr);
    const len = Math.floor(0.95 * sr);
    let phase = 0;
    let lp = 0;
    for (let j = 0; j < len && start + j < n; j++) {
      const dt = j / sr;
      const freq = 34 + 78 * Math.exp(-dt * 14);
      phase += (2 * Math.PI * freq) / sr;
      const boom = Math.sin(phase) * Math.exp(-dt * 4.2) * Math.min(1, dt / 0.004);
      lp = lp * 0.85 + rand() * 0.15;
      const air = lp * Math.exp(-dt * 7.5) * 0.25;
      const v = (boom + air) * amp;
      sfxL[start + j] += v;
      sfxR[start + j] += v;
    }
  };

  const addWhoosh = (tCenter, amp = 0.22) => {
    const dur = 0.44;
    const start = Math.max(0, Math.floor((tCenter - 0.26) * sr));
    const len = Math.floor(dur * sr);
    let y1 = 0;
    let y2 = 0;
    for (let j = 0; j < len && start + j < n; j++) {
      const u = j / len; // 0..1
      const env = Math.sin(Math.PI * u) ** 1.6;
      const cutoff = 0.06 + 0.28 * Math.sin(Math.PI * u);
      const x = rand();
      y1 += cutoff * (x - y1);
      y2 += cutoff * (y1 - y2);
      const bp = y1 - y2;
      const pan = -0.35 + 0.7 * u;
      sfxL[start + j] += bp * env * amp * (1 - pan * 0.4);
      sfxR[start + j] += bp * env * amp * (1 + pan * 0.4);
    }
  };

  const addChime = (t0, freq, amp = 0.16, pan = 0) => {
    const start = Math.floor(t0 * sr);
    const len = Math.floor(0.42 * sr);
    const gL = (0.72 - pan * 0.22) * amp;
    const gR = (0.72 + pan * 0.22) * amp;
    for (let j = 0; j < len && start + j < n; j++) {
      const dt = j / sr;
      const env = Math.min(1, dt / 0.003) * Math.exp(-dt * 9.5);
      const fm = Math.sin(2 * Math.PI * freq * 2.0 * dt) * Math.exp(-dt * 14) * 1.1;
      const s = (Math.sin(2 * Math.PI * freq * dt + fm) + 0.22 * Math.sin(2 * Math.PI * freq * 3 * dt) * Math.exp(-dt * 18)) * env;
      sfxL[start + j] += s * gL;
      sfxR[start + j] += s * gR;
    }
  };

  // 2. Program beats, percussion & stereo arpeggio
  // Intro subtle tick pulse (0.0 .. 3.5s)
  for (let b = 0; b < 8; b++) {
    addHat(b * 0.5, 0.045 + b * 0.004, 65);
  }
  // Main groove (4.0 .. 34.0s = 60 beats)
  for (let b = 0; b < 60; b++) {
    const bt = 4.0 + b * 0.5;
    // Four-on-the-floor with subtle energy break right before climax (33.5s)
    if (bt < 33.5) addKick(bt, bt >= 22.0 ? 0.54 : 0.48);
    if (b % 2 === 1 && bt >= 10.0 && bt < 33.5) addSnare(bt, bt >= 22.0 ? 0.19 : 0.15);
    // 16th-note hats
    for (let sub = 0; sub < 4; sub++) {
      const ht = bt + sub * 0.125;
      if (ht >= 33.6) continue;
      if (ht < 8.0 && sub !== 2) continue;
      const vel = sub === 0 ? 0.05 : sub === 2 ? 0.08 : 0.036;
      addHat(ht, vel, sub === 2 ? 36 : 62);
    }
  }
  // Stereo pluck arpeggio (4.0 .. 34.0s, 8th notes; doubles to energetic 16ths in studios reel 22..28s)
  for (let step = 0; step < 120; step++) {
    const st = 4.0 + step * 0.25;
    if (st >= 34.0) break;
    const barIdx = Math.floor(st / barDur);
    const ch = chords[barIdx % 4];
    const freq = ch.arp[step % ch.arp.length] * (st >= 22.0 && st < 28.0 && step % 4 === 2 ? 2 : 1);
    const pan = step % 2 === 0 ? -0.45 : 0.45;
    const amp = st >= 22.0 && st < 28.0 ? 0.145 : st >= 10.0 ? 0.12 : 0.09;
    addPluck(st, freq, amp, pan);
    // Soft stereo delay echo (+0.375s)
    if (st + 0.375 < 37.5) addPluck(st + 0.375, freq, amp * 0.32, -pan);
  }
  // Warm crystalline lead melody accents in Voice & Mobile scenes
  const melody = [
    [10.0, 587.33], [11.0, 659.25], [11.5, 587.33], [12.0, 523.25], [13.5, 440.0],
    [14.0, 523.25], [15.0, 587.33], [28.0, 659.25], [29.0, 587.33], [30.0, 523.25], [31.2, 659.25], [32.0, 783.99], [34.0, 587.33],
  ];
  for (const [mt, mf] of melody) {
    addPluck(mt, mf, 0.13, 0.15);
    addPluck(mt + 0.25, mf, 0.04, -0.35);
  }

  // 3. Frame-accurate Launch SFX synced to visual cuts!
  addSubImpact(2.0, 0.46); // Hero desktop lands
  for (const cut of [4.0, 10.0, 16.0, 22.0, 28.0, 34.0]) {
    addWhoosh(cut, 0.20);
  }
  addChime(10.15, 880.0, 0.17, 0); // Live Voice activates
  // Theme wipe clicks/chimes (ascending pentatonic scale across 5 theme switches!)
  const themeChimes = [
    [16.65, 587.33, -0.3],
    [17.30, 659.25, -0.15],
    [17.95, 783.99, 0.0],
    [18.60, 880.00, 0.15],
    [19.25, 1046.5, 0.3],
    [19.70, 1174.66, 0.0],
  ];
  for (const [ct, cf, cp] of themeChimes) addChime(ct, cf, 0.13, cp);
  // Studio cascade subtle pops
  for (let s = 0; s < 6; s++) addChime(22.3 + s * 0.28, 523.25 + s * 65, 0.08, (s % 2 === 0 ? -0.25 : 0.25));
  // PC + Phone synchronized theme switch chime
  addChime(31.2, 987.77, 0.16, 0);
  // Finale impact
  addSubImpact(34.0, 0.55);
  addChime(34.05, 587.33, 0.14, -0.2);
  addChime(34.18, 880.0, 0.14, 0.2);

  // Check optional user custom music track (web/media/bgm.mp3 or .wav)
  const customBgm = [path.join(mediaDir, "bgm.mp3"), path.join(mediaDir, "bgm.wav")].find((p) => fs.existsSync(p));
  if (customBgm) {
    const sfxRaw = path.join(tmpDir, "sfx_only.wav");
    writeWav16Stereo(sfxRaw, sfxL, sfxR, sr);
    execFileSync(
      "ffmpeg",
      [
        "-y",
        "-t", TOTAL_DUR.toFixed(2), "-i", customBgm,
        "-i", sfxRaw,
        "-filter_complex",
        `[0:a]afade=t=in:st=0:d=0.6,afade=t=out:st=${(TOTAL_DUR - 2.4).toFixed(2)}:d=2.4,volume=0.82[m];[1:a]volume=0.95[s];[m][s]amix=inputs=2:duration=shortest,loudnorm=I=-14:TP=-1.5:LRA=8[out]`,
        "-map", "[out]", "-ar", "48000", "-ac", "2", outMasterWav,
      ],
      { stdio: "ignore" },
    );
    return;
  }

  // Mix synth music + SFX with smooth global intro/outro envelope
  for (let i = 0; i < n; i++) {
    const t = i / sr;
    const fIn = Math.min(1, t / 0.45);
    const fOut = t > TOTAL_DUR - 2.4 ? Math.max(0, (TOTAL_DUR - t) / 2.4) : 1.0;
    L[i] = (L[i] + sfxL[i]) * fIn * fOut;
    R[i] = (R[i] + sfxR[i]) * fIn * fOut;
  }
  const rawWav = path.join(tmpDir, "soundtrack_raw.wav");
  writeWav16Stereo(rawWav, L, R, sr);
  execFileSync(
    "ffmpeg",
    [
      "-y",
      "-i", rawWav,
      "-af", "highpass=f=28,aecho=0.85:0.78:32|64:0.15|0.10,loudnorm=I=-14:TP=-1.5:LRA=8",
      "-ar", "48000",
      "-ac", "2",
      outMasterWav,
    ],
    { stdio: "ignore" },
  );
}

/* ============================================================================
 * 2. Real 24fps Animated HTML5 Launch Film Player (16:9 & 9:16 Responsive)
 * ========================================================================== */

const COPY = {
  en: {
    s1Kicker: "RUST + GPUI · ZERO ELECTRON",
    s1H1: 'Every AI. <span class="grad">One Native App.</span>',
    s1Sub: "Claude, Codex, Antigravity, OpenCode, local Ollama &amp; any custom API — unified at native GPU speed.",
    s1Pills: ["Multi-AI + BYOK", "Code by Speaking", "18 Native Styles", "100% Local-First"],
    s2Kicker: "MULTI-AI ORCHESTRATION · BRING ANY MODEL",
    s2H2: "Your Subscriptions, Local Models &amp; Custom APIs",
    s2Pill: "Zero Markup · BYOK",
    s2Providers: ["Claude Code", "Codex CLI", "Antigravity", "OpenCode", "Ollama / LM Studio", "OpenRouter &amp; APIs"],
    s2Stats: [["-74%", "Prompt Tokens"], ["9 LSPs", "$0 Code Intel"], ["Auto", "Smart Routing"]],
    s3Kicker: "LIVE VOICE · HANDS-FREE CODING",
    s3H2: "Code by Speaking — On PC, Android &amp; iOS",
    s3Pills: ["Bidirectional Voice", "Instant Execution"],
    s3Badge: "Live Voice Active · Listening &amp; Dispatching",
    s3Prompt: "“Run all 353 tests, audit the Roblox UI, and build my 12-slide Canva carousel.”",
    s3Steps: [
      "353/353 Rust unit tests passed (0 warnings)",
      "Roblox ScreenGui layout &amp; 14 Luau rules verified",
      "Canva 12-slide editable .pptx pack exported",
    ],
    s4Kicker: "18 NATIVE PALETTES · WCAG AAA · SIMPLE MODE",
    s4H2: "Switch Visual Styles in One Click",
    s4Pill: "Dark · Pastel · Botanical · Light",
    s4Themes: [
      { name: "Cockpit Graphite", tag: "Neutral Dark · Real GPUI Capture", short: "Neutral", color: "#E4E4E7", img: "/images/desktop-cockpit-graphite.jpg" },
      { name: "Tokyo Night", tag: "Electric Blue · Real GPUI Capture", short: "Electric", color: "#7AA2F7", img: "/images/desktop-tokyo-night.jpg" },
      { name: "Catppuccin Mocha", tag: "Soft Mauve · Real GPUI Capture", short: "Pastel", color: "#CBA6F7", img: "/images/desktop-catppuccin-mocha.jpg" },
      { name: "Rosé Pine", tag: "Warm Rose · Real GPUI Capture", short: "Warm", color: "#EBBCBA", img: "/images/desktop-rose-pine.jpg" },
      { name: "Everforest Dark", tag: "Botanical Anti-Fatigue · Real GPUI Capture", short: "Botanical", color: "#A7C080", img: "/images/desktop-everforest-dark.jpg" },
      { name: "Paper Light", tag: "Crisp Daylight · Real GPUI Capture", short: "Daylight", color: "#38BDF8", img: "/images/desktop-paper-light.jpg" },
    ],
    s5Kicker: "ALL-IN-ONE CREATIVE &amp; ENGINEERING SUITE",
    s5H2: "Code, 3D, Music, Math, Video &amp; Design — Built In",
    s5Pill: "$0 Local MCP Bridges",
    s5Studios: [
      { badge: "3D &amp; Games", title: "Roblox Studio &amp; Blender 3D", desc: "Live $0 Roblox Explorer, Play watchlist, 14-rule Luau security audit &amp; Blender PBR/LOD/R15 rig pipeline.", tags: ["Live Explorer", "14-Rule Audit", "PBR + LODs"] },
      { badge: "Design", title: "Canva Template Studio 2026", desc: "20 parametric archetypes, editable .pptx &amp; SVG packs, palette cloning, WCAG checks &amp; live Canva MCP.", tags: ["Editable PPTX", "SVG &lt;=5 Colors", "Canva MCP"] },
      { badge: "Audio", title: "Music &amp; Audio Lab", desc: "Audio-to-MIDI transcription, REAPER/FL Studio DAW sync, LUFS mastering, stems separation &amp; Faust DSP.", tags: ["Audio-&gt;MIDI", "LUFS Master", "DAW + DSP"] },
      { badge: "Research", title: "Math &amp; Formal Proofs", desc: "Machine-checked Lean 4 proofs, Z3/SymPy/SAT solvers &amp; OEIS + arXiv + Mathlib novelty radar.", tags: ["Lean 4", "Z3 + SymPy", "OEIS/arXiv"] },
      { badge: "Video", title: "Video Media Studio", desc: "FFmpeg keyframe extraction, SRT/ASS subtitle indexing (50x fewer tokens) &amp; non-destructive cut lists.", tags: ["Keyframes", "SRT / ASS", "Cut Lists"] },
      { badge: "Business", title: "WhatsApp Business 2026", desc: "Meta Cloud API v23 + Coexistence, SQLite FTS5 search, Whisper voice notes &amp; human-in-the-loop drafts.", tags: ["Cloud API v23", "Whisper", "FTS5 CRM"] },
    ],
    s6Kicker: "ENCRYPTED WI-FI &amp; 4G RELAY · 1:1 MOBILE PARITY",
    s6H2: "Pick Up Right From Your Phone — Same Style",
    s6Pills: ["Android Kotlin", "iOS SwiftUI", "Mobile PWA"],
    s6Sync: "AES-256-GCM E2EE · Live Theme &amp; Chat Sync",
    s7H2: 'Your Multi-AI Workspace. <span class="grad">Everywhere.</span>',
    s7Sub: "Free local desktop app (source-available). Install in one command with your own accounts, local LLMs, or APIs.",
    s7Plats: [
      ["Windows", "Rust + GPUI (DirectX)", "ZIP · irm | iex"],
      ["macOS", "Rust + GPUI (Metal)", "DMG · Homebrew"],
      ["Linux", "Rust + GPUI (Vulkan)", "Tarball · curl | sh"],
      ["Android", "Native Kotlin + E2EE", "APK Ready"],
      ["iOS", "Native SwiftUI + CryptoKit", "SwiftUI + PWA"],
    ],
    s7Pills: ["github.com/M4QSZ/agent-orchestrator", "100% Local-First", "Free Desktop App"],
  },
  es: {
    s1Kicker: "RUST + GPUI · CERO ELECTRON",
    s1H1: 'Todas tus IAs. <span class="grad">Una App Nativa.</span>',
    s1Sub: "Claude, Codex, Antigravity, OpenCode, Ollama local y cualquier API propia — a velocidad nativa GPU.",
    s1Pills: ["Multi-IA + BYOK", "Programa Hablando", "18 Estilos Nativos", "100% Local-First"],
    s2Kicker: "ORQUESTACIÓN MULTI-IA · TRAE CUALQUIER MODELO",
    s2H2: "Tus Cuentas, Modelos Locales y APIs Propias",
    s2Pill: "Sin Sobreprecio · BYOK",
    s2Providers: ["Claude Code", "Codex CLI", "Antigravity", "OpenCode", "Ollama / LM Studio", "OpenRouter y APIs"],
    s2Stats: [["-74%", "Tokens Prompt"], ["9 LSPs", "Intel a $0"], ["Auto", "Ruteo Smart"]],
    s3Kicker: "VOZ EN VIVO · PROGRAMA MANOS LIBRES",
    s3H2: "Programa Hablando — En PC, Android e iOS",
    s3Pills: ["Voz Bidireccional", "Ejecución Real"],
    s3Badge: "Voz en Vivo Activa · Escuchando y Ejecutando",
    s3Prompt: "“Corre los 353 tests, audita la UI de Roblox y arma mi carrusel editable de Canva.”",
    s3Steps: [
      "353/353 tests unitarios Rust en verde (0 warnings)",
      "Layout ScreenGui de Roblox y 14 reglas Luau verificadas",
      "Pack editable de Canva (.pptx de 12 slides) exportado",
    ],
    s4Kicker: "18 PALETAS NATIVAS · WCAG AAA · MODO SENCILLO",
    s4H2: "Cambia de Estilo Visual en Un Clic",
    s4Pill: "Oscuro · Pastel · Botánico · Claro",
    s4Themes: [
      { name: "Cockpit Graphite", tag: "Oscuro Neutro · Captura GPUI Real", short: "Neutro", color: "#E4E4E7", img: "/images/desktop-cockpit-graphite.jpg" },
      { name: "Tokyo Night", tag: "Azul Eléctrico · Captura GPUI Real", short: "Eléctrico", color: "#7AA2F7", img: "/images/desktop-tokyo-night.jpg" },
      { name: "Catppuccin Mocha", tag: "Malva Suave · Captura GPUI Real", short: "Pastel", color: "#CBA6F7", img: "/images/desktop-catppuccin-mocha.jpg" },
      { name: "Rosé Pine", tag: "Rosa Cálido · Captura GPUI Real", short: "Cálido", color: "#EBBCBA", img: "/images/desktop-rose-pine.jpg" },
      { name: "Everforest Dark", tag: "Botánico Anti-Fatiga · Captura GPUI Real", short: "Botánico", color: "#A7C080", img: "/images/desktop-everforest-dark.jpg" },
      { name: "Paper Light", tag: "Luz de Día · Captura GPUI Real", short: "Claro", color: "#38BDF8", img: "/images/desktop-paper-light.jpg" },
    ],
    s5Kicker: "SUITE CREATIVA Y DE INGENIERÍA TODO EN UNO",
    s5H2: "Código, 3D, Música, Mate, Video y Diseño — Integrados",
    s5Pill: "Puentes MCP a $0",
    s5Studios: [
      { badge: "3D y Juegos", title: "Roblox Studio y Blender 3D", desc: "Explorer $0 en vivo, watchlist en Play, auditor Luau 14 reglas y pipeline Blender PBR/LOD/R15.", tags: ["Explorer Vivo", "14 Reglas", "PBR + LODs"] },
      { badge: "Diseño", title: "Canva Template Studio 2026", desc: "20 arquetipos paramétricos, .pptx y SVG editables, clon de paleta, WCAG y Canva MCP en vivo.", tags: ["PPTX Editable", "SVG &lt;=5 Colores", "Canva MCP"] },
      { badge: "Audio", title: "Laboratorio de Música y Audio", desc: "Audio a MIDI, sync con REAPER/FL Studio, mastering LUFS, stems separados y Faust DSP.", tags: ["Audio-&gt;MIDI", "Master LUFS", "DAW + DSP"] },
      { badge: "Ciencia", title: "Matemáticas y Pruebas Formales", desc: "Demostraciones verificadas en Lean 4, solvers Z3/SymPy/SAT y radar de novedad OEIS + arXiv.", tags: ["Lean 4", "Z3 + SymPy", "OEIS/arXiv"] },
      { badge: "Video", title: "Video Media Studio", desc: "Extracción de keyframes FFmpeg, subtítulos SRT/ASS (50x menos tokens) y cortes no destructivos.", tags: ["Keyframes", "SRT / ASS", "Cut Lists"] },
      { badge: "Negocio", title: "WhatsApp Business 2026", desc: "Meta Cloud API v23 + Coexistence, búsqueda SQLite FTS5, notas de voz Whisper y aprobación humana.", tags: ["Cloud API v23", "Whisper", "CRM FTS5"] },
    ],
    s6Kicker: "WI-FI CIFRADO Y RELAY 4G · PARIDAD MÓVIL 1:1",
    s6H2: "Sigue Desde Tu Teléfono — Mismo Estilo",
    s6Pills: ["Android Kotlin", "iOS SwiftUI", "PWA Móvil"],
    s6Sync: "AES-256-GCM E2EE · Sync en Vivo de Chats y Tema",
    s7H2: 'Tu Espacio Multi-IA. <span class="grad">En Todas Partes.</span>',
    s7Sub: "App local gratuita (source-available). Instala en un comando con tus propias cuentas, LLMs locales o APIs.",
    s7Plats: [
      ["Windows", "Rust + GPUI (DirectX)", "ZIP · irm | iex"],
      ["macOS", "Rust + GPUI (Metal)", "DMG · Homebrew"],
      ["Linux", "Rust + GPUI (Vulkan)", "Tarball · curl | sh"],
      ["Android", "Kotlin Nativo + E2EE", "APK Listo"],
      ["iOS", "SwiftUI + CryptoKit", "SwiftUI + PWA"],
    ],
    s7Pills: ["github.com/M4QSZ/agent-orchestrator", "100% Local-First", "App Local Gratuita"],
  },
};

function buildFilmHtml(W, H, lang = "en") {
  const V = H > W; // vertical 9:16 Reels/Shorts layout
  const C = COPY[lang] || COPY.en;
  const provColors = ["#FFAB82", "#4ADE80", "#7AA2F7", "#CBA6F7", "#38BDF8", "#FACC15"];
  const studioAccents = ["#7AA2F7", "#CBA6F7", "#38BDF8", "#A7C080", "#FFAB82", "#4ADE80"];
  const studioIcons = [
    `<path d="M12 2 2 7l10 5 10-5-10-5ZM2 17l10 5 10-5M2 12l10 5 10-5"/>`,
    `<rect x="3" y="3" width="18" height="18" rx="3"/><path d="M3 9h18M9 21V9"/>`,
    `<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>`,
    `<path d="M4 19h16M5 15l4-8 4 5 3-6 3 9"/>`,
    `<rect x="2" y="5" width="15" height="14" rx="2"/><path d="m17 10 5-3v10l-5-3Z"/>`,
    `<path d="M21 11.5a8.38 8.38 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.38 8.38 0 0 1-3.8-.9L3 21l1.9-5.7a8.38 8.38 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.38 8.38 0 0 1 3.8-.9h.5a8.48 8.48 0 0 1 8 8Z"/>`,
  ];
  return `<!doctype html>
<html>
<head>
<meta charset="utf-8"/>
<style>
  *{box-sizing:border-box;margin:0;padding:0}
  html,body{
    width:${W}px;height:${H}px;overflow:hidden;background:#07080C;color:#F4F6FB;
    font-family:"Plus Jakarta Sans",-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;
    -webkit-font-smoothing:antialiased;position:relative;
  }
  .bg-canvas{position:absolute;inset:0;z-index:0}
  .scene{
    position:absolute;inset:0;z-index:2;opacity:0;pointer-events:none;
    display:flex;flex-direction:column;
    padding:${V ? "76px 52px 66px" : "44px 72px 40px"};
    will-change:opacity,transform;
  }
  .center-scene{align-items:center;justify-content:center;text-align:center}
  .kicker{
    font-size:${V ? "22px" : "15px"};font-weight:800;letter-spacing:.16em;text-transform:uppercase;
    color:#7AA2F7;display:inline-flex;align-items:center;gap:10px;
  }
  .kdot{width:8px;height:8px;border-radius:50%;background:currentColor;box-shadow:0 0 14px currentColor}
  .hero-h1{
    font-size:${V ? "82px" : "76px"};font-weight:800;line-height:1.03;letter-spacing:-0.035em;
    max-width:${V ? "960px" : "1340px"};margin-top:14px;
  }
  .grad{
    background:linear-gradient(100deg,#7AA2F7 0%,#CBA6F7 52%,#FFAB82 100%);
    -webkit-background-clip:text;background-clip:text;color:transparent;
  }
  .sub{
    font-size:${V ? "29px" : "22px"};color:#A9B2C6;line-height:1.42;font-weight:500;
    max-width:${V ? "900px" : "1040px"};margin-top:14px;
  }
  .pills{display:flex;flex-wrap:wrap;gap:10px;justify-content:center;margin-top:18px}
  .pill{
    font-size:${V ? "20px" : "15px"};font-weight:700;padding:${V ? "10px 20px" : "8px 16px"};
    border-radius:999px;background:rgba(255,255,255,0.065);border:1px solid rgba(255,255,255,0.14);
    color:#E7ECF6;backdrop-filter:blur(8px);
  }
  .pill.lit{
    background:rgba(122,162,247,0.22);border-color:#7AA2F7;color:#FFF;
    box-shadow:0 0 24px rgba(122,162,247,0.34);
  }

  /* Real GPUI Desktop window frame with specular sheen */
  .hero-stage-wrap{
    perspective:1800px;margin-top:${V ? "40px" : "24px"};
    width:${V ? "976px" : "980px"};flex-shrink:0;
  }
  .win-frame{
    width:100%;aspect-ratio:1344/841;border-radius:18px;overflow:hidden;position:relative;
    border:1px solid rgba(255,255,255,0.20);background:#0D0E13;
    box-shadow:0 40px 100px rgba(0,0,0,0.72), 0 0 0 1px rgba(255,255,255,0.06);
  }
  .win-frame img{width:100%;height:100%;object-fit:cover;display:block}
  .sheen{
    position:absolute;inset:0;pointer-events:none;
    background:linear-gradient(115deg,transparent 35%,rgba(255,255,255,0.16) 50%,transparent 65%);
    transform:translateX(-120%);
  }

  /* Header row inside feature scenes */
  .hdr-row{
    display:flex;flex-direction:${V ? "column" : "row"};
    justify-content:space-between;align-items:${V ? "flex-start" : "flex-end"};
    gap:14px;margin-bottom:${V ? "26px" : "20px"};flex-shrink:0;
  }
  .scene-h2{
    font-size:${V ? "54px" : "44px"};font-weight:800;letter-spacing:-0.03em;line-height:1.06;margin-top:8px;
  }

  /* Scene 2: Multi-AI + BYOK */
  .s2-body{
    flex:1;min-height:0;display:flex;flex-direction:${V ? "column" : "row"};
    align-items:center;justify-content:center;gap:${V ? "28px" : "36px"};
  }
  .s2-left{
    width:${V ? "100%" : "520px"};flex-shrink:0;display:flex;flex-direction:column;gap:14px;
  }
  .prov-grid{
    display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:11px;
  }
  .prov-chip{
    padding:${V ? "16px 18px" : "13px 16px"};border-radius:14px;
    background:rgba(255,255,255,0.05);border:1px solid rgba(255,255,255,0.12);
    display:flex;align-items:center;gap:10px;font-size:${V ? "21px" : "16px"};font-weight:700;
  }
  .prov-dot{width:10px;height:10px;border-radius:50%;flex-shrink:0}
  .prov-chip.on{
    background:rgba(122,162,247,0.15);border-color:rgba(122,162,247,0.75);
    box-shadow:0 8px 26px rgba(122,162,247,0.22);
  }
  .stat-strip{
    display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;margin-top:4px;
  }
  .stat-box{
    padding:12px 14px;border-radius:14px;background:rgba(255,255,255,0.045);
    border:1px solid rgba(255,255,255,0.10);
  }
  .stat-val{font-size:${V ? "28px" : "24px"};font-weight:800;color:#FFAB82;letter-spacing:-0.02em}
  .stat-lbl{font-size:${V ? "15px" : "12px"};color:#9EA8BD;margin-top:2px;font-weight:600}
  .s2-shot{flex:1;min-width:0;width:${V ? "100%" : "auto"}}

  /* Scene 3: Voice Coding (Live Voice) */
  .s3-body{
    flex:1;min-height:0;display:flex;flex-direction:${V ? "column" : "row"};
    align-items:center;justify-content:center;gap:${V ? "28px" : "34px"};
  }
  .voice-panel{
    width:${V ? "100%" : "600px"};flex-shrink:0;
    background:rgba(16,19,28,0.88);border:1px solid rgba(122,162,247,0.35);
    border-radius:24px;padding:${V ? "30px" : "28px"};
    box-shadow:0 28px 70px rgba(0,0,0,0.55), inset 0 1px 0 rgba(255,255,255,0.08);
    display:flex;flex-direction:column;gap:20px;
  }
  .voice-badge{
    display:inline-flex;align-items:center;gap:10px;align-self:flex-start;
    padding:7px 14px;border-radius:999px;background:rgba(74,222,128,0.14);
    border:1px solid rgba(74,222,128,0.45);color:#86EFAC;font-size:${V ? "18px" : "14px"};font-weight:700;
  }
  .wave-row{
    height:${V ? "108px" : "92px"};display:flex;align-items:center;justify-content:center;gap:${V ? "8px" : "7px"};
    padding:10px 14px;border-radius:16px;background:rgba(7,9,15,0.72);border:1px solid rgba(255,255,255,0.08);
  }
  .wbar{
    width:${V ? "12px" : "10px"};border-radius:999px;
    background:linear-gradient(180deg,#7AA2F7 0%,#CBA6F7 55%,#FFAB82 100%);
    box-shadow:0 0 16px rgba(122,162,247,0.4);
  }
  .transcript-box{
    font-size:${V ? "28px" : "24px"};font-weight:700;line-height:1.35;color:#F8FAFC;min-height:${V ? "118px" : "100px"};
  }
  .cursor{display:inline-block;width:3px;height:1em;background:#7AA2F7;vertical-align:-2px;margin-left:3px}
  .voice-steps{display:flex;flex-direction:column;gap:10px}
  .vstep{
    display:flex;align-items:center;gap:12px;padding:12px 15px;border-radius:12px;
    background:rgba(255,255,255,0.05);border:1px solid rgba(255,255,255,0.10);
    font-size:${V ? "20px" : "16px"};font-weight:600;color:#DCE4F5;opacity:0;transform:translateY(10px);
  }
  .vcheck{
    width:24px;height:24px;border-radius:50%;background:rgba(74,222,128,0.2);color:#4ADE80;
    display:inline-flex;align-items:center;justify-content:center;font-weight:800;font-size:14px;flex-shrink:0;
  }
  .s3-shot{flex:1;min-width:0;width:${V ? "100%" : "auto"}}

  /* Scene 4: 18 Themes Live Wipe + 6-Style Mosaic */
  .s4-stage{flex:1;min-height:0;position:relative;display:flex;align-items:center;justify-content:center}
  .wipe-wrap{
    position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:22px;
  }
  .wipe-frame{
    width:${V ? "100%" : "1260px"};max-width:100%;aspect-ratio:1344/841;border-radius:18px;
    overflow:hidden;position:relative;border:1.5px solid rgba(255,255,255,0.24);
    box-shadow:0 36px 96px rgba(0,0,0,0.68);background:#0E1016;
  }
  .wipe-img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;display:block}
  .wipe-beam{
    position:absolute;top:0;bottom:0;width:4px;z-index:8;
    background:linear-gradient(180deg,#7AA2F7,#FFFFFF,#FFAB82);
    box-shadow:0 0 28px 6px rgba(122,162,247,0.85);
  }
  .theme-hud{
    display:flex;align-items:center;gap:14px;padding:12px 22px;border-radius:999px;
    background:rgba(12,14,22,0.88);border:1px solid rgba(255,255,255,0.18);
  }
  .th-dot{width:16px;height:16px;border-radius:50%;box-shadow:0 0 14px currentColor}
  .th-name{font-size:${V ? "26px" : "22px"};font-weight:800;color:#FFF}
  .th-tag{font-size:${V ? "18px" : "15px"};color:#A6B0C6;font-weight:600}
  .mosaic-wrap{
    position:absolute;inset:0;display:grid;
    grid-template-columns:repeat(${V ? 2 : 3},minmax(0,1fr));
    gap:${V ? "18px" : "18px"};align-content:center;opacity:0;
  }
  .mcard{
    background:rgba(255,255,255,0.05);border:1.5px solid rgba(255,255,255,0.16);
    border-radius:15px;overflow:hidden;box-shadow:0 20px 50px rgba(0,0,0,0.52);
  }
  .mcard-img{width:100%;aspect-ratio:1344/841;object-fit:cover;display:block}
  .mcard-bar{
    display:flex;align-items:center;gap:9px;padding:${V ? "11px 13px" : "9px 13px"};
    background:rgba(10,12,18,0.92);font-size:${V ? "19px" : "16px"};font-weight:700;
  }
  .mcard-tag{margin-left:auto;font-size:${V ? "14px" : "12px"};color:#9CA6BC;background:rgba(255,255,255,0.08);padding:3px 9px;border-radius:999px}

  /* Scene 5: One Core. Every Studio (Roblox, Blender, Canva, Music, Math, Video, WhatsApp) */
  .studio-grid{
    flex:1;min-height:0;display:grid;
    grid-template-columns:repeat(${V ? 2 : 3},minmax(0,1fr));
    gap:${V ? "18px" : "20px"};align-content:center;
  }
  .scard{
    position:relative;border-radius:20px;padding:${V ? "26px 22px" : "26px 24px"};
    background:rgba(18,20,30,0.82);border:1.5px solid rgba(255,255,255,0.12);
    display:flex;flex-direction:column;gap:12px;overflow:hidden;
    box-shadow:0 22px 54px rgba(0,0,0,0.45);
  }
  .scard::before{
    content:"";position:absolute;inset:0;opacity:0;
    background:radial-gradient(circle at 18% 12%,var(--ac) 0%,transparent 65%);
  }
  .scard.active{border-color:var(--ac);box-shadow:0 24px 66px rgba(0,0,0,0.6),0 0 32px color-mix(in srgb,var(--ac) 28%,transparent)}
  .scard.active::before{opacity:.18}
  .scard-top{display:flex;align-items:center;justify-content:space-between;position:relative;z-index:1}
  .scard-ic{
    width:${V ? "48px" : "44px"};height:${V ? "48px" : "44px"};border-radius:13px;
    display:flex;align-items:center;justify-content:center;
    background:rgba(255,255,255,0.07);border:1px solid rgba(255,255,255,0.14);color:var(--ac);
  }
  .scard-ic svg{width:24px;height:24px}
  .scard-badge{
    font-size:${V ? "14px" : "12px"};font-weight:800;letter-spacing:.06em;text-transform:uppercase;
    padding:5px 11px;border-radius:999px;background:rgba(255,255,255,0.08);color:var(--ac);
  }
  .scard-title{font-size:${V ? "27px" : "24px"};font-weight:800;letter-spacing:-0.02em;position:relative;z-index:1}
  .scard-desc{font-size:${V ? "19px" : "16px"};color:#AEB8CE;line-height:1.42;position:relative;z-index:1}
  .scard-tags{display:flex;flex-wrap:wrap;gap:7px;margin-top:auto;padding-top:6px;position:relative;z-index:1}
  .stag{
    font-family:"JetBrains Mono",Consolas,monospace;font-size:${V ? "13px" : "12px"};font-weight:600;
    padding:4px 9px;border-radius:8px;background:rgba(255,255,255,0.06);color:#DCE4F5;
  }

  /* Scene 6: 1:1 PC + Phone Sync */
  .duo-stage{
    flex:1;min-height:0;display:flex;flex-direction:${V ? "column" : "row"};
    align-items:center;justify-content:center;gap:${V ? "18px" : "34px"};position:relative;
  }
  .duo-pc-wrap{
    width:${V ? "972px" : "1160px"};flex-shrink:0;position:relative;
  }
  .duo-pc{
    width:100%;aspect-ratio:1344/841;border-radius:18px;overflow:hidden;position:relative;
    border:1.5px solid rgba(255,255,255,0.22);box-shadow:0 36px 90px rgba(0,0,0,0.68);background:#121318;
  }
  .duo-pc img,.phone-screen img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover;display:block}
  .phone-bezel{
    width:${V ? "366px" : "362px"};height:${V ? "764px" : "756px"};
    border-radius:46px;padding:12px;background:#0C0D12;flex-shrink:0;
    border:3px solid rgba(255,255,255,0.24);
    box-shadow:0 38px 92px rgba(0,0,0,0.74), inset 0 0 0 2px rgba(255,255,255,0.06);
    position:relative;
  }
  .phone-screen{
    width:100%;height:100%;border-radius:34px;overflow:hidden;position:relative;background:#1A1B26;
  }
  .sync-pill{
    ${V ? "position:static;transform:none;order:1;" : "position:absolute;bottom:26px;left:50%;transform:translateX(-50%);"}
    z-index:10;
    display:inline-flex;align-items:center;gap:10px;padding:10px 20px;border-radius:999px;
    background:rgba(12,15,24,0.92);border:1.5px solid rgba(74,222,128,0.55);
    box-shadow:0 16px 40px rgba(0,0,0,0.6),0 0 26px rgba(74,222,128,0.22);
    font-size:${V ? "19px" : "15px"};font-weight:700;color:#E6FFF0;white-space:nowrap;
  }
  ${V ? "#s6_pc{order:0;} #s6_phone{order:2;}" : ""}
  .sync-dot{width:10px;height:10px;border-radius:50%;background:#4ADE80;box-shadow:0 0 12px #4ADE80}

  /* Scene 7: Finale CTA */
  .brand-lockup{display:flex;align-items:center;gap:18px;font-size:${V ? "50px" : "44px"};font-weight:800;letter-spacing:-0.03em}
  .plat-grid{
    display:grid;grid-template-columns:repeat(${V ? 2 : 5},minmax(0,1fr));
    gap:16px;width:100%;max-width:${V ? "880px" : "1540px"};margin:28px 0 24px;
  }
  .pcard{
    background:rgba(255,255,255,0.055);border:1px solid rgba(255,255,255,0.14);
    border-radius:18px;padding:${V ? "24px 18px" : "24px 18px"};
    display:flex;flex-direction:column;gap:6px;align-items:center;
  }
  ${V ? ".pcard:last-child:nth-child(odd){grid-column:1 / -1;width:54%;justify-self:center;}" : ""}
  .pname{font-size:${V ? "28px" : "23px"};font-weight:800;color:#FFF}
  .ptech{font-size:${V ? "18px" : "14px"};color:#9EA8BE}
  .ptag{margin-top:6px;font-size:${V ? "16px" : "13px"};font-weight:700;color:#7AA2F7;background:rgba(122,162,247,0.16);padding:4px 12px;border-radius:999px}
  .cmd-box{
    font-family:"JetBrains Mono",Consolas,monospace;font-size:${V ? "17px" : "19px"};font-weight:600;
    padding:16px 28px;border-radius:14px;background:#10131C;border:1.5px solid rgba(122,162,247,0.45);
    color:#E7F0FF;max-width:96%;
    ${V ? "white-space:normal;word-break:break-all;line-height:1.45;text-align:center;" : "white-space:nowrap;"}
  }
</style>
</head>
<body>
<canvas id="bg" class="bg-canvas" width="${W}" height="${H}"></canvas>

<!-- SCENE 1: COLD HOOK & 3D GPUI REVEAL (0.0 - 4.0s) -->
<section id="s1" class="scene center-scene">
  <div id="s1_k" class="kicker"><span class="kdot"></span>${C.s1Kicker}</div>
  <h1 id="s1_h" class="hero-h1">${C.s1H1}</h1>
  <p id="s1_s" class="sub">${C.s1Sub}</p>
  <div id="s1_p" class="pills">
    ${C.s1Pills.map((p, i) => `<span class="pill${i === 0 ? " lit" : ""}">${p}</span>`).join("")}
  </div>
  <div class="hero-stage-wrap">
    <div id="s1_win" class="win-frame">
      <img src="/images/desktop-cockpit-graphite.jpg"/>
      <div id="s1_sheen" class="sheen"></div>
    </div>
  </div>
</section>

<!-- SCENE 2: MULTI-AI + ANY API / LOCAL LLMS (4.0 - 10.0s) -->
<section id="s2" class="scene">
  <div class="hdr-row">
    <div>
      <div class="kicker"><span class="kdot"></span>${C.s2Kicker}</div>
      <h2 class="scene-h2">${C.s2H2}</h2>
    </div>
    <div class="pills" style="margin:0"><span class="pill lit">${C.s2Pill}</span></div>
  </div>
  <div class="s2-body">
    <div class="s2-left">
      <div class="prov-grid">
        ${C.s2Providers.map((pr, i) => `<div class="prov-chip" data-p="${i}"><span class="prov-dot" style="background:${provColors[i]}"></span>${pr}</div>`).join("")}
      </div>
      <div class="stat-strip">
        ${C.s2Stats.map(([v, l]) => `<div class="stat-box"><div class="stat-val">${v}</div><div class="stat-lbl">${l}</div></div>`).join("")}
      </div>
    </div>
    <div class="s2-shot">
      <div id="s2_win" class="win-frame"><img src="/images/desktop-cockpit-graphite.jpg"/></div>
    </div>
  </div>
</section>

<!-- SCENE 3: CODE BY SPEAKING — LIVE VOICE (10.0 - 16.0s) -->
<section id="s3" class="scene">
  <div class="hdr-row">
    <div>
      <div class="kicker" style="color:#4ADE80"><span class="kdot"></span>${C.s3Kicker}</div>
      <h2 class="scene-h2">${C.s3H2}</h2>
    </div>
    <div class="pills" style="margin:0">${C.s3Pills.map((p) => `<span class="pill">${p}</span>`).join("")}</div>
  </div>
  <div class="s3-body">
    <div class="voice-panel">
      <div class="voice-badge"><span class="kdot"></span>${C.s3Badge}</div>
      <div id="waveRow" class="wave-row"></div>
      <div class="transcript-box"><span id="vText"></span><span class="cursor"></span></div>
      <div class="voice-steps">
        ${C.s3Steps.map((st, i) => `<div class="vstep" id="vs${i}"><span class="vcheck">✓</span><span>${st}</span></div>`).join("")}
      </div>
    </div>
    <div class="s3-shot">
      <div id="s3_win" class="win-frame"><img src="/images/desktop-tokyo-night.jpg"/></div>
    </div>
  </div>
</section>

<!-- SCENE 4: 18 BUILT-IN VISUAL STYLES — LIVE WIPE INTO MOSAIC (16.0 - 22.0s) -->
<section id="s4" class="scene">
  <div class="hdr-row">
    <div>
      <div class="kicker" style="color:#CBA6F7"><span class="kdot"></span>${C.s4Kicker}</div>
      <h2 class="scene-h2">${C.s4H2}</h2>
    </div>
    <div class="pills" style="margin:0"><span class="pill">${C.s4Pill}</span></div>
  </div>
  <div class="s4-stage">
    <div id="s4_wipe" class="wipe-wrap">
      <div class="wipe-frame">
        <img id="wipeBase" class="wipe-img" src="/images/desktop-cockpit-graphite.jpg"/>
        <img id="wipeNext" class="wipe-img" src="/images/desktop-tokyo-night.jpg"/>
        <div id="wipeBeam" class="wipe-beam"></div>
      </div>
      <div class="theme-hud">
        <span id="thDot" class="th-dot" style="background:#7AA2F7;color:#7AA2F7"></span>
        <span id="thName" class="th-name">Tokyo Night</span>
        <span id="thTag" class="th-tag">${C.s4Themes[1].tag}</span>
      </div>
    </div>
    <div id="s4_mosaic" class="mosaic-wrap">
      ${C.s4Themes.map((th) => `<div class="mcard"><img class="mcard-img" src="${th.img}"/><div class="mcard-bar"><span class="prov-dot" style="background:${th.color}"></span>${th.name}<span class="mcard-tag">${th.short}</span></div></div>`).join("")}
    </div>
  </div>
</section>

<!-- SCENE 5: ONE CORE. EVERY STUDIO (22.0 - 28.0s) -->
<section id="s5" class="scene">
  <div class="hdr-row">
    <div>
      <div class="kicker" style="color:#FFAB82"><span class="kdot"></span>${C.s5Kicker}</div>
      <h2 class="scene-h2">${C.s5H2}</h2>
    </div>
    <div class="pills" style="margin:0"><span class="pill lit">${C.s5Pill}</span></div>
  </div>
  <div class="studio-grid">
    ${C.s5Studios.map((st, i) => `
    <div class="scard" data-sc="${i}" style="--ac:${studioAccents[i]}">
      <div class="scard-top"><div class="scard-ic"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">${studioIcons[i]}</svg></div><span class="scard-badge">${st.badge}</span></div>
      <div class="scard-title">${st.title}</div>
      <div class="scard-desc">${st.desc}</div>
      <div class="scard-tags">${st.tags.map((tg) => `<span class="stag">${tg}</span>`).join("")}</div>
    </div>`).join("")}
  </div>
</section>

<!-- SCENE 6: 1:1 PC + PHONE ENCRYPTED SYNC (28.0 - 34.0s) -->
<section id="s6" class="scene">
  <div class="hdr-row">
    <div>
      <div class="kicker" style="color:#4ADE80"><span class="kdot"></span>${C.s6Kicker}</div>
      <h2 class="scene-h2">${C.s6H2}</h2>
    </div>
    <div class="pills" style="margin:0">${C.s6Pills.map((p) => `<span class="pill">${p}</span>`).join("")}</div>
  </div>
  <div class="duo-stage">
    <div id="s6_pc" class="duo-pc-wrap">
      <div class="duo-pc">
        <img src="/images/desktop-tokyo-night.jpg"/>
        <img id="s6_pc_light" src="/images/desktop-paper-light.jpg" style="opacity:0"/>
      </div>
    </div>
    <div id="s6_phone" class="phone-bezel">
      <div class="phone-screen">
        <img src="/images/mobile-tokyo-night.png"/>
        <img id="s6_ph_light" src="/images/mobile-paper-light.png" style="opacity:0"/>
      </div>
    </div>
    <div id="s6_sync" class="sync-pill"><span class="sync-dot"></span>${C.s6Sync}</div>
  </div>
</section>

<!-- SCENE 7: FINALE CTA — ALL 5 PLATFORMS (34.0 - 40.0s) -->
<section id="s7" class="scene center-scene">
  <div id="s7_logo" class="brand-lockup">
    <svg viewBox="0 0 64 64" fill="currentColor" width="58" height="58">
      <path d="M8 8H44L56 20H20V36L8 24Z"/><path d="M56 56H20L8 44H44V28L56 40Z"/>
    </svg>
    <span>Cockpit</span>
  </div>
  <h2 id="s7_h" class="hero-h1" style="font-size:${V ? "64px" : "60px"}">${C.s7H2}</h2>
  <p id="s7_s" class="sub">${C.s7Sub}</p>
  <div class="plat-grid">
    ${C.s7Plats.map(([nm, tc, tg], i) => `<div class="pcard" data-pl="${i}"><div class="pname">${nm}</div><div class="ptech">${tc}</div><div class="ptag">${tg}</div></div>`).join("")}
  </div>
  <div id="s7_cmd" class="cmd-box">curl -fsSL https://raw.githubusercontent.com/M4QSZ/agent-orchestrator/main/scripts/install.sh | sh</div>
  <div id="s7_p" class="pills">
    ${C.s7Pills.map((p, i) => `<span class="pill${i === 0 ? " lit" : ""}">${p}</span>`).join("")}
  </div>
</section>

<script>
const W = ${W}, H = ${H};
const bgCanvas = document.getElementById("bg");
const ctx = bgCanvas.getContext("2d");

// Populate 28 live voice waveform bars
const waveRow = document.getElementById("waveRow");
const waveBars = [];
for (let i = 0; i < 28; i++) {
  const b = document.createElement("div");
  b.className = "wbar";
  waveRow.appendChild(b);
  waveBars.push(b);
}

const THEMES = ${JSON.stringify(C.s4Themes)};
const VOICE_PROMPT = ${JSON.stringify(C.s3Prompt)};

const clamp = (x, a = 0, b = 1) => Math.max(a, Math.min(b, x));
const easeOut = (x) => 1 - Math.pow(1 - clamp(x), 3);
const easeInOut = (x) => { const k = clamp(x); return k < 0.5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2; };

function sceneVis(t, t0, t1) {
  const fade = 0.34;
  if (t < t0 - 0.05 || t > t1 + 0.05) return 0;
  const fin = t0 === 0 ? Math.min(1, t / 0.25) : clamp((t - t0) / fade);
  const fout = t1 >= 40 ? 1 : clamp((t1 - t) / fade);
  return Math.min(fin, fout);
}

function drawBg(t) {
  ctx.fillStyle = "#07080D";
  ctx.fillRect(0, 0, W, H);
  // Subtle animated studio ambient orbs synced to scene palette
  const orbs = [
    { x: W * (0.20 + 0.07 * Math.sin(t * 0.45)), y: H * (0.18 + 0.06 * Math.cos(t * 0.35)), r: Math.max(W, H) * 0.45, c: "rgba(122,162,247,0.16)" },
    { x: W * (0.82 + 0.06 * Math.cos(t * 0.40)), y: H * (0.80 + 0.05 * Math.sin(t * 0.50)), r: Math.max(W, H) * 0.46, c: "rgba(203,166,247,0.13)" },
    { x: W * (0.50 + 0.08 * Math.sin(t * 0.25)), y: H * (0.52 + 0.06 * Math.cos(t * 0.30)), r: Math.max(W, H) * 0.36, c: "rgba(255,171,130,0.08)" },
  ];
  for (const o of orbs) {
    const g = ctx.createRadialGradient(o.x, o.y, 0, o.x, o.y, o.r);
    g.addColorStop(0, o.c);
    g.addColorStop(1, "rgba(7,8,13,0)");
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, W, H);
  }
  // Faint architectural studio dot grid
  ctx.fillStyle = "rgba(255,255,255,0.032)";
  const step = 48;
  const ox = (t * 8) % step;
  for (let x = ox; x < W; x += step) {
    for (let y = 24; y < H; y += step) {
      ctx.fillRect(x, y, 1.5, 1.5);
    }
  }
}

const scenes = [
  { el: document.getElementById("s1"), a: 0, b: 4.0 },
  { el: document.getElementById("s2"), a: 4.0, b: 10.0 },
  { el: document.getElementById("s3"), a: 10.0, b: 16.0 },
  { el: document.getElementById("s4"), a: 16.0, b: 22.0 },
  { el: document.getElementById("s5"), a: 22.0, b: 28.0 },
  { el: document.getElementById("s6"), a: 28.0, b: 34.0 },
  { el: document.getElementById("s7"), a: 34.0, b: 40.2 },
];

window.__seek = function (t) {
  drawBg(t);
  for (const sc of scenes) {
    const v = sceneVis(t, sc.a, sc.b);
    sc.el.style.opacity = v.toFixed(4);
    sc.el.style.display = v > 0.001 ? "flex" : "none";
  }

  // SCENE 1 (0..4s): Kinetic Hero + 3D GPUI Window Drop + Specular Sheen
  if (t <= 4.1) {
    const pK = easeOut((t - 0.05) / 0.45);
    const pH = easeOut((t - 0.25) / 0.55);
    const pS = easeOut((t - 0.65) / 0.55);
    const pP = easeOut((t - 1.05) / 0.50);
    const pW = easeOut((t - 1.55) / 0.90);
    document.getElementById("s1_k").style.opacity = pK;
    document.getElementById("s1_k").style.transform = \`translateY(\${(1 - pK) * 18}px)\`;
    document.getElementById("s1_h").style.opacity = pH;
    document.getElementById("s1_h").style.transform = \`translateY(\${(1 - pH) * 28}px) scale(\${0.95 + 0.05 * pH})\`;
    document.getElementById("s1_s").style.opacity = pS;
    document.getElementById("s1_s").style.transform = \`translateY(\${(1 - pS) * 20}px)\`;
    document.getElementById("s1_p").style.opacity = pP;
    const win = document.getElementById("s1_win");
    win.style.opacity = pW;
    win.style.transform = \`rotateX(\${(1 - pW) * 18}deg) translateY(\${(1 - pW) * 65}px) scale(\${0.92 + 0.08 * pW + clamp((t - 2.4) / 1.6) * 0.02})\`;
    const sheenP = clamp((t - 2.15) / 1.15);
    document.getElementById("s1_sheen").style.transform = \`translateX(\${-120 + sheenP * 260}%)\`;
  }

  // SCENE 2 (4..10s): Multi-AI + BYOK Provider Cascade
  if (t >= 3.9 && t <= 10.1) {
    const lt = t - 4.0;
    const activeIdx = Math.floor(lt / 0.85) % 6;
    document.querySelectorAll(".prov-chip").forEach((el, idx) => {
      const p = easeOut((lt - idx * 0.14) / 0.42);
      el.style.opacity = p;
      el.style.transform = \`translateY(\${(1 - p) * 16}px)\`;
      el.classList.toggle("on", idx === activeIdx || lt > 5.0);
    });
    const w = document.getElementById("s2_win");
    w.style.transform = \`scale(\${1.0 + 0.03 * clamp(lt / 6.0)})\`;
  }

  // SCENE 3 (10..16s): Live Voice Coding Waveform + Streaming Transcript + Steps
  if (t >= 9.9 && t <= 16.1) {
    const lt = Math.max(0, t - 10.0);
    // Live speech envelope bursts
    const speaking = lt < 3.6 ? (0.45 + 0.55 * Math.abs(Math.sin(lt * 5.2))) : 0.16;
    for (let i = 0; i < waveBars.length; i++) {
      const center = 1 - Math.abs(i - 13.5) / 14;
      const wave = 0.25 + 0.75 * Math.abs(Math.sin(lt * 11.0 + i * 0.52) * Math.cos(lt * 4.7 - i * 0.27));
      const hPct = Math.round(14 + 82 * center * wave * speaking);
      waveBars[i].style.height = hPct + "%";
    }
    const chars = Math.floor(clamp((lt - 0.2) / 3.1) * VOICE_PROMPT.length);
    document.getElementById("vText").textContent = VOICE_PROMPT.slice(0, chars);
    [0, 1, 2].forEach((idx) => {
      const p = easeOut((lt - (3.2 + idx * 0.55)) / 0.45);
      const el = document.getElementById("vs" + idx);
      el.style.opacity = p;
      el.style.transform = \`translateY(\${(1 - p) * 14}px)\`;
    });
    document.getElementById("s3_win").style.transform = \`scale(\${1.03 - 0.03 * clamp(lt / 6.0)})\`;
  }

  // SCENE 4 (16..22s): Live Horizontal Theme Wipe -> 6-Theme Mosaic
  if (t >= 15.9 && t <= 22.1) {
    const lt = Math.max(0, t - 16.0);
    const wipeWrap = document.getElementById("s4_wipe");
    const mosWrap = document.getElementById("s4_mosaic");
    if (lt < 3.65) {
      const segDur = 0.65; // 5 live wipes from 0.20s to 3.45s
      const segRaw = clamp((lt - 0.20) / (segDur * 5)) * 5;
      const segIdx = Math.min(4, Math.floor(segRaw));
      const frac = easeInOut(segRaw - segIdx);
      const curT = THEMES[segIdx];
      const nxtT = THEMES[segIdx + 1];
      document.getElementById("wipeBase").src = curT.img;
      const nextImg = document.getElementById("wipeNext");
      nextImg.src = nxtT.img;
      const pct = (frac * 100).toFixed(2);
      nextImg.style.clipPath = \`inset(0 \${(100 - frac * 100).toFixed(2)}% 0 0)\`;
      const beam = document.getElementById("wipeBeam");
      beam.style.left = pct + "%";
      beam.style.opacity = frac > 0.02 && frac < 0.98 ? "1" : "0";
      const shown = frac > 0.42 ? nxtT : curT;
      document.getElementById("thDot").style.background = shown.color;
      document.getElementById("thDot").style.color = shown.color;
      document.getElementById("thName").textContent = shown.name;
      document.getElementById("thTag").textContent = shown.tag;
      const fadeOut = lt > 3.35 ? clamp((3.65 - lt) / 0.30) : 1;
      wipeWrap.style.opacity = fadeOut;
      wipeWrap.style.transform = \`scale(\${1 - (1 - fadeOut) * 0.06})\`;
      mosWrap.style.opacity = 1 - fadeOut;
      mosWrap.style.transform = \`scale(\${0.94 + (1 - fadeOut) * 0.06})\`;
    } else {
      wipeWrap.style.opacity = 0;
      mosWrap.style.opacity = 1;
      mosWrap.style.transform = \`scale(\${1 + clamp((lt - 3.65) / 2.35) * 0.025})\`;
    }
  }

  // SCENE 5 (22..28s): Staggered 6-Studio Showcase Sweep
  if (t >= 21.9 && t <= 28.1) {
    const lt = Math.max(0, t - 22.0);
    const activeSc = Math.floor((lt - 0.5) / 0.82);
    document.querySelectorAll(".scard").forEach((el, idx) => {
      const p = easeOut((lt - idx * 0.14) / 0.42);
      el.style.opacity = p;
      el.style.transform = \`translateY(\${(1 - p) * 24}px) scale(\${0.96 + 0.04 * p})\`;
      el.classList.toggle("active", idx === activeSc || lt > 5.2);
    });
  }

  // SCENE 6 (28..34s): 1:1 PC + Phone Slide-In & Live Simultaneous Theme Flip
  if (t >= 27.9 && t <= 34.1) {
    const lt = Math.max(0, t - 28.0);
    const pPc = easeOut(lt / 0.75);
    const pPh = easeOut((lt - 0.20) / 0.80);
    const pSy = easeOut((lt - 0.75) / 0.45);
    document.getElementById("s6_pc").style.opacity = pPc;
    document.getElementById("s6_pc").style.transform = \`translateX(\${(1 - pPc) * -48}px) scale(\${0.96 + 0.04 * pPc})\`;
    document.getElementById("s6_phone").style.opacity = pPh;
    document.getElementById("s6_phone").style.transform = \`translateX(\${(1 - pPh) * 48}px) scale(\${0.96 + 0.04 * pPh})\`;
    document.getElementById("s6_sync").style.opacity = pSy;
    // Live simultaneous Tokyo Night -> Paper Light flip at lt = 3.2s (t = 31.2s)!
    const flip = easeInOut((lt - 3.2) / 0.65);
    document.getElementById("s6_pc_light").style.opacity = flip.toFixed(4);
    document.getElementById("s6_ph_light").style.opacity = flip.toFixed(4);
  }

  // SCENE 7 (34..40s): Finale CTA + 5 Platforms Cascade
  if (t >= 33.9) {
    const lt = Math.max(0, t - 34.0);
    const pL = easeOut(lt / 0.55);
    const pH = easeOut((lt - 0.25) / 0.55);
    const pS = easeOut((lt - 0.55) / 0.50);
    const pC = easeOut((lt - 1.35) / 0.50);
    document.getElementById("s7_logo").style.opacity = pL;
    document.getElementById("s7_logo").style.transform = \`scale(\${0.88 + 0.12 * pL})\`;
    document.getElementById("s7_h").style.opacity = pH;
    document.getElementById("s7_h").style.transform = \`translateY(\${(1 - pH) * 20}px)\`;
    document.getElementById("s7_s").style.opacity = pS;
    document.querySelectorAll(".pcard").forEach((el, idx) => {
      const p = easeOut((lt - (0.75 + idx * 0.12)) / 0.42);
      el.style.opacity = p;
      el.style.transform = \`translateY(\${(1 - p) * 20}px)\`;
    });
    document.getElementById("s7_cmd").style.opacity = pC;
    document.getElementById("s7_p").style.opacity = easeOut((lt - 1.65) / 0.45);
  }
};
window.__seek(0);
</script>
</body>
</html>`;
}

/* ============================================================================
 * 3. Persistent CDP Frame Capture -> FFmpeg Pipe Renderer
 * ========================================================================== */

async function renderFormat(browser, baseUrl, W, H, lang, audioWav, outMp4, posterOut) {
  const cdpPort = 9411 + Math.floor(Math.random() * 400);
  const profileDir = path.join(tmpDir, `chrome-film-${W}x${H}-${process.pid}`);
  fs.rmSync(profileDir, { recursive: true, force: true });
  fs.mkdirSync(profileDir, { recursive: true });

  const chrome = spawn(
    browser,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-sandbox",
      "--hide-scrollbars",
      `--remote-debugging-port=${cdpPort}`,
      `--user-data-dir=${profileDir}`,
      "about:blank",
    ],
    { stdio: "ignore", windowsHide: true },
  );

  const ff = spawn(
    "ffmpeg",
    [
      "-y",
      "-f", "image2pipe",
      "-vcodec", "mjpeg",
      "-framerate", String(FPS),
      "-i", "pipe:0",
      "-i", audioWav,
      "-map", "0:v:0",
      "-map", "1:a:0",
      "-c:v", "libx264",
      "-preset", "medium",
      "-crf", "20",
      "-pix_fmt", "yuv420p",
      "-c:a", "aac",
      "-b:a", "192k",
      "-movflags", "+faststart",
      "-shortest",
      outMp4,
    ],
    { stdio: ["pipe", "ignore", "pipe"], windowsHide: true },
  );
  let ffErr = "";
  ff.stderr.on("data", (d) => { ffErr += d.toString(); });
  const ffDone = new Promise((resolve, reject) => {
    ff.on("exit", (code) => (code === 0 ? resolve() : reject(new Error(`ffmpeg exited ${code}: ${ffErr.slice(-500)}`))));
    ff.on("error", reject);
  });

  try {
    let page = null;
    for (let i = 0; i < 45; i++) {
      try {
        const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
        if (r.ok) {
          const list = await r.json();
          page = list.find((t) => t.type === "page");
          if (page) break;
        }
      } catch {}
      await new Promise((r) => setTimeout(r, 150));
    }
    if (!page) throw new Error(`CDP target failed to start for ${W}x${H}`);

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
    await send("Emulation.setDeviceMetricsOverride", { width: W, height: H, deviceScaleFactor: 1, mobile: false });
    await send("Page.navigate", { url: `${baseUrl}/film?w=${W}&h=${H}&lang=${lang}` });
    await new Promise((r) => setTimeout(r, 800));
    // Ensure every real screenshot is fully decoded before frame 0
    await send("Runtime.evaluate", {
      awaitPromise: true,
      expression: `Promise.all(Array.from(document.images).map(i => i.complete ? (i.decode ? i.decode().catch(()=>{}) : null) : new Promise(r => { i.onload = i.onerror = r; })))`,
    });

    const posterFrame = Math.round(3.2 * FPS);
    const tStart = Date.now();
    for (let f = 0; f < TOTAL_FRAMES; f++) {
      const t = f / FPS;
      await send("Runtime.evaluate", { expression: `window.__seek(${t.toFixed(4)})` });
      const shot = await send("Page.captureScreenshot", { format: "jpeg", quality: 92 });
      const buf = Buffer.from(shot.data, "base64");
      if (posterOut && f === posterFrame) {
        fs.writeFileSync(posterOut, buf);
      }
      if (!ff.stdin.write(buf)) {
        await new Promise((r) => ff.stdin.once("drain", r));
      }
      if ((f + 1) % 240 === 0 || f === TOTAL_FRAMES - 1) {
        const sec = ((Date.now() - tStart) / 1000).toFixed(1);
        console.log(`[${W}x${H}] frame ${f + 1}/${TOTAL_FRAMES} (${sec}s)`);
      }
    }
    ff.stdin.end();
    ws.close();
    await ffDone;
  } finally {
    try { chrome.kill(); } catch {}
    await new Promise((r) => setTimeout(r, 300));
    try { fs.rmSync(profileDir, { recursive: true, force: true }); } catch {}
  }
}

async function main() {
  const browser = findHeadlessBrowser();
  if (!browser) throw new Error("Chrome/Edge headless required to render flagship launch video.");

  console.log("Synthesizing 120 BPM launch soundtrack + frame-accurate SFX (-14 LUFS)...");
  const masterAudio = path.join(tmpDir, "launch_soundtrack_master.wav");
  buildSoundtrackWav(masterAudio);
  console.log("Soundtrack ready.");

  // Serve film HTML + real images over localhost
  const server = http.createServer((req, res) => {
    const u = new URL(req.url || "/", "http://127.0.0.1");
    if (u.pathname === "/film") {
      const W = Number(u.searchParams.get("w") || 1920);
      const H = Number(u.searchParams.get("h") || 1080);
      const lang = u.searchParams.get("lang") === "es" ? "es" : "en";
      res.writeHead(200, { "content-type": "text/html; charset=utf-8", "cache-control": "no-store" });
      res.end(buildFilmHtml(W, H, lang));
      return;
    }
    if (u.pathname.startsWith("/images/")) {
      const file = path.join(imgDir, path.basename(u.pathname));
      if (fs.existsSync(file)) {
        const ext = path.extname(file).toLowerCase();
        res.writeHead(200, { "content-type": ext === ".png" ? "image/png" : "image/jpeg" });
        fs.createReadStream(file).pipe(res);
        return;
      }
    }
    res.writeHead(404);
    res.end("Not found");
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const baseUrl = `http://127.0.0.1:${server.address().port}`;

  const onlyArg = process.argv.find((a) => a.startsWith("--only="))?.split("=")[1] || "all";
  const langArg = process.argv.find((a) => a.startsWith("--lang="))?.split("=")[1] === "es" ? "es" : "en";
  const suffix = langArg === "es" ? "-es" : "";
  try {
    if (onlyArg === "all" || onlyArg === "16x9") {
      const mp4_16 = path.join(mediaDir, `cockpit-showcase${suffix}-16x9.mp4`);
      const poster = path.join(mediaDir, `cockpit-showcase${suffix}-poster.jpg`);
      await renderFormat(browser, baseUrl, 1920, 1080, langArg, masterAudio, mp4_16, poster);
      console.log(`Built 16:9 flagship launch video (${langArg}) -> ${path.relative(repo, mp4_16)}`);
    }
    if (onlyArg === "all" || onlyArg === "9x16") {
      const mp4_9 = path.join(mediaDir, `cockpit-showcase${suffix}-9x16.mp4`);
      await renderFormat(browser, baseUrl, 1080, 1920, langArg, masterAudio, mp4_9, null);
      console.log(`Built 9:16 flagship Reels video (${langArg}) -> ${path.relative(repo, mp4_9)}`);
    }
  } finally {
    server.close();
    try { fs.rmSync(tmpDir, { recursive: true, force: true }); } catch {}
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
