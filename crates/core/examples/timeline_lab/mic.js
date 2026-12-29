// Theme persistence (<meta name="color-scheme">) and live Web Audio microphone capture.

export function readScheme() {
  try {
    const v = localStorage.getItem("color-scheme");
    return v === "dark" || v === "light" ? v : "system";
  } catch {
    return "system";
  }
}

export function applyScheme(scheme, persist = true) {
  const metaVal = scheme === "system" ? "light dark" : scheme;
  document.querySelector('meta[name="color-scheme"]').content = metaVal;
  if (persist) {
    try {
      if (scheme === "system") localStorage.removeItem("color-scheme");
      else localStorage.setItem("color-scheme", scheme);
    } catch {}
  }
  document.querySelectorAll(".seg-btn").forEach((b) => {
    b.classList.toggle("active", b.dataset.scheme === scheme);
  });
}

export function resolvePalette() {
  const cssRgb = (varName) => {
    const tmp = document.createElement("span");
    tmp.style.color = `var(${varName})`;
    document.body.appendChild(tmp);
    const raw = getComputedStyle(tmp).color;
    tmp.remove();
    const m = raw.match(/[\d.]+/g) || [200, 200, 210];
    return [Number(m[0]), Number(m[1]), Number(m[2])];
  };
  const meta = document.querySelector('meta[name="color-scheme"]').content;
  const dark = meta === "dark" || (meta === "light dark" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  return {
    dark,
    fg: cssRgb("--fg"),
    primary: cssRgb("--primary"),
    voice: cssRgb("--voice"),
    err: cssRgb("--err"),
  };
}

export function createMicController({ onFrame, onStatus }) {
  let stream = null;
  let ctx = null;
  let raf = 0;
  let lastPush = 0;

  function stop() {
    cancelAnimationFrame(raf);
    stream?.getTracks().forEach((t) => t.stop());
    ctx?.close();
    stream = null;
    ctx = null;
  }

  async function toggle() {
    if (stream) {
      stop();
      onFrame({ mic_live: false, mode: "idle" });
      return;
    }
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      ctx = new AudioContext();
      const src = ctx.createMediaStreamSource(stream);
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 256;
      src.connect(analyser);
      const freq = new Uint8Array(analyser.frequencyBinCount);
      onFrame({ mode: "user_speaking", mic_live: true, mic_level: 0.25 });

      const pump = (ts) => {
        if (!stream) return;
        if (ts - lastPush >= 36) {
          lastPush = ts;
          analyser.getByteFrequencyData(freq);
          const bands = [];
          let sum = 0;
          for (let b = 0; b < 22; b++) {
            const idx = Math.min(freq.length - 1, Math.floor(Math.pow(b / 21, 1.45) * 48) + 1);
            const v = Math.min(1, (freq[idx] / 255) * 1.45);
            bands.push(Number(v.toFixed(3)));
            sum += v;
          }
          onFrame({
            mode: "user_speaking",
            mic_live: true,
            mic_level: Number(Math.min(1, (sum / 22) * 2.1).toFixed(3)),
            mic_bands: bands,
          });
        }
        raf = requestAnimationFrame(pump);
      };
      raf = requestAnimationFrame(pump);
    } catch {
      onStatus("Sin permiso mic · usando voz simulada");
      onFrame({ mode: "user_speaking", mic_live: false });
    }
  }

  return { toggle, stop };
}
