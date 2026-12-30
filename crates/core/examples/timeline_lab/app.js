import { applyScheme, createMicController, readScheme, resolvePalette } from "/mic.js";
import { createRailController } from "/rail.js";

const SVG_NS = "http://www.w3.org/2000/svg";
const RAIL_W = 36;
const SVG_H = 260;

const state = {
  turns: [],
  latest: null,
  lastSeq: 0,
  displayAfter: null,
  paused: false,
  reduceMotion: window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  closeTimer: 0,
  rects: { before: [], after: [] },
  kbdSlot: { before: 10, after: 10 },
  cardSlot: { before: -1, after: -1 },
  cardPlaying: { before: null, after: null },
  pal: null,
  pendingPatch: null,
  flushUrgent: false,
  lastSendTs: 0,
  inFlight: false,
};

const $ = (id) => document.getElementById(id);
const lerp = (a, b, t) => a + (b - a) * t;

function mixRgb(a, b, t) {
  const k = Math.max(0, Math.min(1, t));
  return [
    Math.round(a[0] + (b[0] - a[0]) * k),
    Math.round(a[1] + (b[1] - a[1]) * k),
    Math.round(a[2] + (b[2] - a[2]) * k),
  ];
}

function getPalette() {
  if (!state.pal) state.pal = resolvePalette();
  return state.pal;
}

// Coalesced input sender: prevents flooding POSTs and never races SSE frame order.
function sendInput(patch, immediate = false) {
  state.pendingPatch = { ...(state.pendingPatch || {}), ...patch };
  if (immediate) {
    state.flushUrgent = true;
    flushInput();
  }
}

async function flushInput() {
  if (state.inFlight || !state.pendingPatch) return;
  const payload = state.pendingPatch;
  state.pendingPatch = null;
  state.flushUrgent = false;
  state.inFlight = true;
  state.lastSendTs = performance.now();
  try {
    await fetch("/api/input", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
  } catch {}
  state.inFlight = false;
  if (state.pendingPatch && state.flushUrgent) flushInput();
}

function buildFeed(container, turns) {
  container.innerHTML = "";
  turns.forEach((t) => {
    const el = document.createElement("div");
    el.className = "turn";
    el.dataset.slot = String(t.index);
    const pills = [];
    if (t.files_modified > 0) pills.push(`<span class="mini-pill">${t.files_modified} arch.</span>`);
    if (t.tool_steps >= 3) pills.push(`<span class="mini-pill">${t.tool_steps} pasos</span>`);
    if (t.kind === "error") pills.push(`<span class="mini-pill err">Error</span>`);
    if (t.kind === "running") pills.push(`<span class="mini-pill run">En curso</span>`);
    const voiceHtml = t.voice_note_file
      ? `<button type="button" class="voice-bubble" data-voice-slot="${t.index}">
           <span class="voice-play-ico">▶</span>
           <span class="voice-bars" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></span>
           <span>${t.voice_note_file} · ${t.voice_duration}</span>
         </button>`
      : "";
    el.innerHTML = `
      <div class="turn-head"><span class="turn-title">#${t.index + 1} · ${t.title}</span><span class="mono">${t.timestamp}</span></div>
      <div class="turn-prompt">${t.user_prompt}</div>
      <div class="turn-reply">${t.assistant_reply}</div>
      ${voiceHtml}
      ${pills.length ? `<div class="turn-pills">${pills.join("")}</div>` : ""}`;
    el.addEventListener("click", (ev) => {
      if (!ev.target.closest(".voice-bubble")) sendInput({ active_slot: t.index }, true);
    });
    const vb = el.querySelector(".voice-bubble");
    if (vb) {
      vb.addEventListener("click", (ev) => {
        ev.stopPropagation();
        const cur = state.latest?.playing_voice_slot;
        sendInput({ playing_voice_slot: cur === t.index ? null : t.index, active_slot: t.index }, true);
      });
    }
    container.appendChild(el);
  });
}

function initSvgBars(side, count) {
  const svg = $(`svg-${side}`);
  svg.innerHTML = "";
  state.rects[side] = [];
  for (let i = 0; i < count; i++) {
    const r = document.createElementNS(SVG_NS, "rect");
    svg.appendChild(r);
    state.rects[side].push(r);
  }
}

function barColor(bar, pal, side) {
  let base = pal.fg;
  if (bar.kind === "error") base = pal.err;
  else if (bar.kind === "running" || bar.is_active) base = pal.primary;
  else if (bar.is_starred) base = pal.dark ? [251, 191, 36] : [217, 119, 6];
  let col = mixRgb(base, pal.primary, bar.primary_mix);
  col = mixRgb(col, pal.voice, bar.voice_mix);
  if (side === "after") {
    const a = Math.max(0.14, Math.min(1.0, bar.opacity));
    return `rgba(${col[0]},${col[1]},${col[2]},${a.toFixed(3)})`;
  }
  let alphaScale = pal.dark ? 0.36 : 0.34;
  if (bar.kind === "error") alphaScale = 0.85;
  else if (bar.kind === "running" || bar.is_active) alphaScale = 0.96;
  else if (bar.kind === "modified") alphaScale = pal.dark ? 0.62 : 0.56;
  else if (bar.is_landmark) alphaScale = pal.dark ? 0.48 : 0.44;
  const bright = bar.primary_mix > 0.25 || bar.voice_mix > 0.25;
  const a = Math.max(0.18, Math.min(1.0, bar.opacity * (bright ? 1.0 : Math.max(alphaScale, bar.opacity))));
  return `rgba(${col[0]},${col[1]},${col[2]},${a.toFixed(3)})`;
}

function paintSvg(side, frame) {
  if (state.rects[side].length !== frame.bars.length) initSvgBars(side, frame.bars.length);
  const pal = getPalette();
  const stackTop = (SVG_H - frame.total_height) * 0.5;
  frame.bars.forEach((bar, i) => {
    const r = state.rects[side][i];
    const x = side === "after" ? 4.0 : (RAIL_W - bar.width) * 0.5;
    r.setAttribute("x", x.toFixed(2));
    r.setAttribute("y", (stackTop + bar.y_offset - bar.height * 0.5).toFixed(2));
    r.setAttribute("width", bar.width.toFixed(2));
    r.setAttribute("height", bar.height.toFixed(2));
    r.setAttribute("rx", (bar.height * 0.5).toFixed(2));
    r.setAttribute("fill", barColor(bar, pal, side));
  });
}

function syncUiMeta(pair) {
  $("before-avg").textContent = `${pair.before.avg_width.toFixed(1)}px`;
  $("after-avg").textContent = `${pair.after.avg_width.toFixed(1)}px`;
  $("before-h").textContent = `${Math.round(pair.before.total_height)}px`;
  $("after-h").textContent = `${Math.round(pair.after.total_height)}px`;

  const dw = Math.round(((pair.after.avg_width - pair.before.avg_width) / Math.max(0.1, pair.before.avg_width)) * 100);
  const dh = Math.round(((pair.after.total_height - pair.before.total_height) / Math.max(1, pair.before.total_height)) * 100);
  $("delta-w").textContent = `${dw >= 0 ? "+" : ""}${dw}%`;
  $("delta-h").textContent = `${dh >= 0 ? "+" : ""}${dh}%`;
  $("spring-readout").textContent =
    `expand: ${pair.after.expand.toFixed(2)} · audio_wake: ${pair.after.audio_wake.toFixed(2)} · pitch: ${pair.after.slot_pitch.toFixed(1)}px`;

  document.querySelectorAll("#mode-row .chip[data-mode]").forEach((b) => {
    b.classList.toggle("active", b.dataset.mode === pair.mode);
  });
  $("real-mic-btn").classList.toggle("live", pair.mic_live);
  $("real-mic-btn").textContent = pair.mic_live ? "Detener micrófono" : "Usar micrófono real";

  document.querySelectorAll(".turn").forEach((el) => {
    const idx = Number(el.dataset.slot);
    el.classList.toggle("active", idx === pair.active_slot);
    el.classList.toggle("voice-playing", pair.playing_voice_slot === idx);
    const ico = el.querySelector(".voice-play-ico");
    const vb = el.querySelector(".voice-bubble");
    if (ico && vb) {
      const playing = pair.playing_voice_slot === idx;
      ico.textContent = playing ? "■" : "▶";
      vb.classList.toggle("playing", playing);
    }
  });
}

function ingestFrame(pair) {
  if (pair.seq && pair.seq < state.lastSeq) return;
  state.lastSeq = pair.seq || state.lastSeq;
  state.latest = pair;
  if (!state.displayAfter || state.displayAfter.bars.length !== pair.after.bars.length) {
    state.displayAfter = structuredClone(pair.after);
  }
  paintSvg("before", pair.before);
  syncUiMeta(pair);
}

// VSync 60/120Hz display loop removes localhost SSE jitter on the Adaptive rail.
let lastRafTs = 0;
function rafTick(ts) {
  const dt = Math.min(0.05, Math.max(0.001, (ts - (lastRafTs || ts)) / 1000));
  lastRafTs = ts;
  if (state.pendingPatch && ts - state.lastSendTs >= 22) flushInput();
  if (state.latest && state.displayAfter) {
    const target = state.latest.after;
    const cur = state.displayAfter;
    const alpha = state.reduceMotion ? 1.0 : 1.0 - Math.exp(-32 * dt);
    cur.total_height = lerp(cur.total_height, target.total_height, alpha);
    cur.slot_pitch = lerp(cur.slot_pitch, target.slot_pitch, alpha);
    for (let i = 0; i < target.bars.length; i++) {
      const d = cur.bars[i];
      const s = target.bars[i];
      d.width = lerp(d.width, s.width, alpha);
      d.height = lerp(d.height, s.height, alpha);
      d.y_offset = lerp(d.y_offset, s.y_offset, alpha);
      d.opacity = lerp(d.opacity, s.opacity, alpha);
      d.primary_mix = lerp(d.primary_mix, s.primary_mix, alpha);
      d.voice_mix = lerp(d.voice_mix, s.voice_mix, alpha);
      d.kind = s.kind;
      d.is_active = s.is_active;
      d.is_landmark = s.is_landmark;
      d.is_starred = s.is_starred;
    }
    paintSvg("after", cur);
  }
  requestAnimationFrame(rafTick);
}

async function boot() {
  applyScheme(readScheme(), false);
  const mic = createMicController({
    onFrame: (p) => sendInput(p, false),
    onStatus: (msg) => { $("live-status").textContent = msg; },
  });
  const rails = createRailController({ $, state, sendInput });

  window.addEventListener("storage", (e) => {
    if (e.key === "color-scheme") { state.pal = null; applyScheme(readScheme(), false); }
  });
  window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => { state.pal = null; });
  window.matchMedia("(prefers-reduced-motion: reduce)").addEventListener("change", (e) => {
    state.reduceMotion = e.matches;
    $("reduce-motion-chk").checked = e.matches;
    sendInput({ reduce_motion: e.matches }, true);
  });

  document.querySelectorAll(".seg-btn").forEach((b) => {
    b.onclick = () => { applyScheme(b.dataset.scheme); state.pal = null; if (state.latest) paintSvg("before", state.latest.before); };
  });
  $("pause-btn").onclick = () => {
    state.paused = !state.paused;
    $("pause-btn").textContent = state.paused ? "Reanudar animaciones" : "Pausar animaciones";
    sendInput({ paused: state.paused }, true);
  };
  document.querySelectorAll("#mode-row .chip[data-mode]").forEach((b) => {
    b.onclick = () => { if (b.dataset.mode !== "user_speaking") mic.stop(); sendInput({ mode: b.dataset.mode }, true); };
  });
  $("real-mic-btn").onclick = mic.toggle;
  $("compact-range").oninput = (e) => {
    const v = Number(e.target.value);
    $("compact-val").textContent = `${v.toFixed(2)}×`;
    sendInput({ compact_scale: v }, false);
  };
  $("sync-hover-chk").onchange = (e) => sendInput({ sync_hover: e.target.checked }, true);
  $("reduce-motion-chk").checked = state.reduceMotion;
  $("reduce-motion-chk").onchange = (e) => { state.reduceMotion = e.target.checked; sendInput({ reduce_motion: e.target.checked }, true); };

  const init = await fetch("/api/init").then((r) => r.json());
  state.turns = init.turns;
  buildFeed($("feed-before"), init.turns);
  buildFeed($("feed-after"), init.turns);
  initSvgBars("before", init.turns.length);
  initSvgBars("after", init.turns.length);
  rails.wireRail("before");
  rails.wireRail("after");
  if (state.reduceMotion) sendInput({ reduce_motion: true }, true);
  ingestFrame(init.frame);
  requestAnimationFrame(rafTick);

  const es = new EventSource("/api/stream");
  es.onmessage = (ev) => ingestFrame(JSON.parse(ev.data));
  es.onerror = () => { $("live-status").textContent = "Reconectando Rust…"; };
  es.onopen = () => { $("live-status").textContent = "Rust 60Hz"; };
}

boot();
