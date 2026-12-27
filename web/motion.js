// Every scene has a permanent owner. Only visible scenes participate in a frame.
export function setupMotion(t) {
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const fine = matchMedia("(hover: hover) and (pointer: fine)");
  const controls = document.querySelectorAll(".motion-toggle");
  const key = "cockpit_web_pause";
  let paused = false;
  try { paused = localStorage.getItem(key) === "1"; } catch {}
  let frame = 0;
  const visible = new Set();
  const scenes = new Map();
  const atlas = document.querySelector('[data-universe="atlas"]');
  const trace = atlas.querySelector(".trace");
  const line = trace.querySelector("path");
  const star = trace.querySelector("circle");
  // Same coordinates as the vertices in both atlas SVGs.
  const points = [[3,395],[128,258],[304,304],[343,151],[500,101],[567,180],[687,149],[1160,6],[1210,158],[1130,194],[1310,270],[1480,185],[1530,290],[1630,279],[1365,300],[1501,504],[1417,570],[1478,701],[1260,749],[1207,677],[1075,807],[875,775],[764,953],[1,741],[151,643],[289,740],[399,669],[537,741],[605,900],[716,904],[206,339],[165,462],[306,541],[369,471],[377,387],[302,304]];

  function drawTrace({ pointer, rect }) {
    if (!pointer) return trace.classList.remove("active");
    const x = pointer.x - rect.left, y = pointer.y - rect.top;
    const w = rect.width, h = rect.height;
    let a, b, first = Infinity, second = Infinity;
    for (const [u, v] of points) {
      const px = u * w / 1600, py = v * h / 960;
      const d = (x - px) ** 2 + (y - py) ** 2;
      if (d >= second) continue;
      if (d < first) {
        [a, b, first, second] = [[px, py], a, d, first];
      } else {
        b = [px, py];
        second = d;
      }
    }
    trace.setAttribute("viewBox", [0, 0, w, h].join(" "));
    line.setAttribute("d", "M" + a + "L" + x + "," + y + "L" + b);
    star.setAttribute("cx", x);
    star.setAttribute("cy", y);
    trace.classList.add("active");
  }

  function paint() {
    frame = 0;
    // Read bounds together before touching styles. Never translate the title or the eclipse.
    for (const view of visible) view.rect = view.scene.getBoundingClientRect();
    for (const view of visible) {
      const { scene, pointer, rect, layers } = view;
      const scroll = Math.max(-500, Math.min(500, innerHeight / 2 - rect.top - rect.height / 2));
      const dx = pointer ? ((pointer.x - rect.left) / rect.width - .5) * 26 : 0;
      const dy = pointer ? ((pointer.y - rect.top) / rect.height - .5) * 18 : 0;
      for (const layer of layers) {
        const x = Math.round(dx * layer.depth);
        const y = Math.round(dy * layer.depth + scroll * layer.drift);
        if (x === layer.x && y === layer.y) continue;
        layer.x = x;
        layer.y = y;
        layer.el.style.transform = "translate3d(" + x + "px," + y + "px,0)";
      }
      if (scene === atlas) drawTrace(view);
    }
  }
  function schedule() {
    if (visible.size && !frame) frame = requestAnimationFrame(paint);
  }
  function sync() {
    const enabled = !paused && !reduced.matches && !document.hidden;
    const running = enabled && !document.querySelector("dialog[open]");
    document.documentElement.classList.toggle("motion-enabled", enabled);
    visible.clear();
    for (const view of scenes.values()) {
      const active = running && view.inView;
      view.scene.classList.toggle("moving", active);
      if (active) visible.add(view);
      else view.pointer = null;
      if (reduced.matches) {
        for (const layer of view.layers) {
          layer.el.style.removeProperty("transform");
          layer.x = layer.y = undefined;
        }
      }
    }
    if (!atlas.classList.contains("moving")) trace.classList.remove("active");
    for (const control of controls) {
      control.hidden = reduced.matches;
      control.dataset.label = paused ? "resume" : "pause";
      control.setAttribute("aria-label", t(control.dataset.label));
    }
    if (!visible.size && frame) {
      cancelAnimationFrame(frame);
      frame = 0;
    }
    schedule();
  }
  // The sticky bar covers the last part of the previous scene at an anchor.
  // Edge contact alone also counts as intersection in the browser.
  const header = document.getElementById("site-header");
  let observer, barHeight;
  function observeScenes() {
    if (!("IntersectionObserver" in window) || barHeight === header.offsetHeight) return;
    barHeight = header.offsetHeight;
    observer?.disconnect();
    observer = new IntersectionObserver((entries, source) => {
      if (source !== observer) return;
      for (const entry of entries) scenes.get(entry.target).inView = entry.isIntersecting;
      sync();
    }, { rootMargin: "-" + (barHeight + 1) + "px 0px -1px" });
    for (const scene of scenes.keys()) observer.observe(scene);
  }
  for (const scene of document.querySelectorAll(".scene")) {
    const layers = [
      [".starfield", -.38, .046], [".polar", .66, .05], [".ringed", .9, -.055],
      [".belt", 1.1, -.09], [".system", .62, 0], [".copper", .46, .04],
      [".ember-disc, .ember-moons", -.65, .042],
    ].flatMap(([selector, depth, drift]) =>
      Array.from(scene.querySelectorAll(selector), el => ({ el, depth, drift })));
    const view = { scene, layers, inView: !("IntersectionObserver" in window), pointer: null };
    scenes.set(scene, view);
    scene.addEventListener("pointermove", event => {
      if (!visible.has(view) || !fine.matches || event.pointerType === "touch") return;
      view.pointer = { x: event.clientX, y: event.clientY };
      schedule();
    }, { passive: true });
    scene.addEventListener("pointerleave", () => { view.pointer = null; schedule(); });
  }
  for (const control of controls) {
    control.addEventListener("click", () => {
      paused = !paused;
      try { localStorage.setItem(key, paused ? "1" : "0"); } catch {}
      sync();
    });
  }
  observeScenes();
  if ("ResizeObserver" in window) new ResizeObserver(observeScenes).observe(header);
  const modals = new MutationObserver(sync);
  for (const dialog of document.querySelectorAll("dialog")) {
    modals.observe(dialog, { attributes: true, attributeFilter: ["open"] });
  }
  window.addEventListener("scroll", schedule, { passive: true });
  window.addEventListener("resize", schedule);
  document.addEventListener("visibilitychange", sync);
  reduced.addEventListener("change", sync);
  sync();
}
