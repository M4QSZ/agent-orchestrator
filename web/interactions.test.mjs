import test from "node:test";
import assert from "node:assert/strict";
import { setupPlayer } from "./demo.js";
import { setupGallery } from "./gallery.js";
import { bindLanguage, initialLanguage, translatePage } from "./locale.js";

// Small event doubles for offline tests. No browser, HTTP server or media decoder.
class Control extends EventTarget {
  constructor(dataset = {}, targets = {}) {
    super();
    this.dataset = dataset;
    this.targets = targets;
    this.children = [];
    this.attrs = new Map();
  }
  get src() { return this.getAttribute("src"); }
  set src(path) { this.setAttribute("src", path); }
  set poster(path) { this.setAttribute("poster", path); }
  get firstChild() { return this.children[0]; }
  getAttribute(key) { return this.attrs.get(key) ?? null; }
  setAttribute(key, value) { this.attrs.set(key, String(value)); }
  removeAttribute(key) { this.attrs.delete(key); }
  hasAttribute(key) { return this.attrs.has(key); }
  querySelector(key) { return this.targets[key] ?? null; }
  querySelectorAll(key) { return this.targets[key] ?? []; }
  cloneNode() { return new Control(); }
  append(...children) { this.children.push(...children); }
  appendChild(child) { this.append(child); }
  replaceChildren(...children) { this.children = children; }
  remove() { this.removed = true; }
  click() { this.dispatchEvent(new Event("click")); }
  focus() { document.activeElement = this; }
  showModal() { this.open = true; }
  close() { this.open = false; this.dispatchEvent(new Event("close")); }
}

function environment(t, hash = "") {
  const globals = {
    window: new EventTarget(),
    localStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {} },
    document: Object.assign(new Control(), {
      documentElement: { lang: "en" }, createElement: tag => Object.assign(new Control(), { tag }),
    }),
    location: new URL("https://example.invalid/" + hash),
    history: {
      state: null,
      pushState(state, _, url) { this.old = location.href; this.replaceState(state, _, url); },
      replaceState(state, _, url) { this.state = state; location.href = new URL(url, location).href; },
      back() { this.replaceState(null, "", this.old); window.dispatchEvent(new Event("hashchange")); },
    },
    fetch() { throw new Error("Unexpected network call"); },
  };
  for (const [name, value] of Object.entries(globals)) {
    const old = Object.getOwnPropertyDescriptor(globalThis, name);
    Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
    t.after(() => old ? Object.defineProperty(globalThis, name, old) : delete globalThis[name]);
  }
  window.location = location;
}

function switchTo(lang) {
  document.documentElement.lang = lang;
  window.dispatchEvent(new CustomEvent("cockpit:lang", { detail: lang }));
}

function player(t, hash) {
  environment(t, hash);
  document.documentElement.lang = initialLanguage();
  const ids = ["suite", "cockpit", "cluster"];
  const triggers = ids.map(demo => new Control({ demo }));
  const films = ids.map(film => new Control({ film }));
  const formats = ["auto", "16x9", "9x16"].map(formatChoice => new Control({ formatChoice }));
  const portrait = new EventTarget();
  portrait.matches = false;
  const video = Object.assign(new Control(), {
    paused: true, currentTime: 0, duration: 60, readyState: 0, playbackRate: 1, loads: 0,
    load() { this.loads++; this.error = null; this.paused = true; this.readyState = this.currentTime = 0; },
    play() { this.paused = false; return Promise.resolve(); },
    pause() { this.paused = true; },
    metadata() { this.readyState = 1; this.onloadedmetadata(); },
  });
  const title = new Control(), still = new Control(), screen = new Control();
  const retry = new Control(), error = new Control({}, { button: retry });
  const dialog = new Control({}, {
    video, "#movie-title": title, ".screen": screen, "#film-still": still, "#video-error": error,
    "[data-film]": films, "[data-format-choice]": formats,
  });
  setupPlayer(dialog, triggers, portrait);
  return { triggers, films, formats, portrait, video, title, screen, still, dialog, retry, error };
}

test("initial page defers playback, keyboard switches films, close releases resources and restores focus", t => {
  const { triggers, films, video, dialog, title } = player(t, "#cluster");
  switchTo("es");
  assert.equal(video.loads, 0);
  assert.equal(video.src, null);
  assert.equal(video.getAttribute("poster"), null);
  triggers[2].click();
  assert.equal(location.hash, "#demo-cluster");
  assert.equal(video.src, "/media/cluster-es-16x9.mp4");
  assert.equal(video.getAttribute("poster"), "/media/cluster-es.jpg");
  assert.equal(title.textContent, "Demo de Cluster");
  video.metadata();
  video.currentTime = 13;
  films[2].dispatchEvent(Object.assign(new Event("keydown"), { key: "ArrowRight" }));
  assert.equal(document.activeElement, films[0]);
  assert.equal(location.hash, "#demo-suite");
  assert.equal(video.src, "/media/suite-es-16x9.mp4");
  video.metadata();
  assert.equal(video.currentTime, 0);
  assert.equal(films.filter(btn => btn.getAttribute("aria-pressed") === "true").length, 1);
  dialog.close();
  assert.equal(video.paused, true);
  assert.equal(video.src, null);
  assert.equal(video.getAttribute("poster"), null);
  assert.equal(location.hash, "#cluster");
  assert.equal(document.activeElement, triggers[2]);
});

test("closing a shared suite trailer returns to a clean home URL without losing the query", t => {
  const { dialog } = player(t, "?lang=es&ref=site#demo-suite");
  assert.ok(dialog.open);
  dialog.close();
  assert.equal(location.href, "https://example.invalid/?lang=es&ref=site");
});

test("time, pause, speed and language survive consecutive changes before metadata arrives", t => {
  const { video, formats, portrait, dialog, title } = player(t, "#demo-cockpit");
  assert.ok(dialog.open);
  video.metadata();
  video.currentTime = 22.5;
  video.playbackRate = 1.5;
  portrait.matches = true;
  portrait.dispatchEvent(new Event("change"));
  assert.equal(video.src, "/media/cockpit-en-9x16.mp4");
  const stale = video.onloadedmetadata;
  switchTo("es");
  stale();
  assert.equal(video.src, "/media/cockpit-es-9x16.mp4");
  assert.equal(title.textContent, "Demo de Cockpit");
  video.metadata();
  assert.equal(video.currentTime, 22.5);
  assert.equal(video.paused, false);
  assert.equal(video.playbackRate, 1.5);
  video.pause();
  formats[1].click();
  assert.equal(video.preload, "metadata");
  video.duration = 12;
  video.metadata();
  assert.equal(video.currentTime, 11.95);
  assert.equal(video.paused, true);
  assert.equal(video.src, "/media/cockpit-es-16x9.mp4");
  portrait.dispatchEvent(new Event("change"));
  assert.equal(video.src, "/media/cockpit-es-16x9.mp4");
  location.hash = "#ios";
  window.dispatchEvent(new Event("hashchange"));
  assert.equal(dialog.open, false);
  assert.equal(location.hash, "#ios");
});

test("player errors show the correct local capture, allow retry and ignore stale events", t => {
  const { video, screen, still, error, retry, films } = player(t, "#demo-cluster");
  video.error = {};
  video.onerror();
  assert.equal(still.src, "/images/en/cluster-board.png");
  assert.match(still.alt, /Task board/);
  assert.equal(error.hidden, false);
  const stale = video.onerror;
  switchTo("es");
  video.error = {};
  stale();
  assert.equal(error.hidden, true);
  video.onerror();
  assert.equal(still.src, "/images/cluster-board.png");
  assert.match(still.alt, /Tablero/);
  still.onerror();
  assert.equal(screen.hidden, true);
  retry.click();
  assert.equal(screen.hidden, false);
  assert.equal(video.hidden, false);
  assert.equal(video.paused, false);
  assert.equal(error.hidden, true);
  films[0].click();
  assert.equal(video.src, "/media/suite-es-16x9.mp4");
});

test("language switches work without localStorage, including labels, metadata and the sample link", t => {
  environment(t, "?lang=es&sky=atlas#demo-suite");
  Object.defineProperty(globalThis, "localStorage", { configurable: true, get() { throw Error("disabled"); } });
  const en = new Control({ lang: "en" }), es = new Control({ lang: "es" });
  const label = new Control({ label: "close" }), text = new Control({ i18n: "sampleProjects" });
  const meta = new Control({ content: "summary" }), link = new Control();
  link.setAttribute("href", "/#vista-real");
  document.targets = {
    "[data-lang]": [en, es], "[data-label]": [label], "[data-i18n]": [text],
    "[data-content]": [meta], "[data-local-link]": [link],
  };
  translatePage(initialLanguage());
  bindLanguage(translatePage);
  assert.equal(es.getAttribute("aria-pressed"), "true");
  assert.equal(label.getAttribute("aria-label"), "Cerrar");
  assert.equal(text.textContent, "Proyectos de ejemplo");
  assert.match(meta.content, /^Explora /);
  assert.equal(link.href, "/es/#vista-real");
  assert.equal(location.pathname, "/es/");
  assert.equal(initialLanguage(), "es");
  en.click();
  assert.equal(location.pathname, "/");
  assert.equal(location.search, "?sky=atlas");
  assert.equal(location.hash, "#demo-suite");
  assert.equal(label.getAttribute("aria-label"), "Close");
  assert.equal(text.textContent, "Sample projects");
  assert.equal(link.href, "/#vista-real");
});

test("lazy gallery and open zoom follow the active locale, including retries and stale previews", t => {
  environment(t);
  const choice = new Control({ shot: "/images/cluster-board.png", preview: "/previews/cluster-board.webp" },
    { ".feature-title": new Control(), ".feature-copy": new Control() });
  choice.targets[".feature-title"].textContent = "Task board";
  const shot = new Control(), retry = new Control();
  const failure = new Control({}, { p: new Control(), button: retry });
  let image = new Control();
  function replace(node) { image = node; node.replaceWith = replace; }
  replace(image);
  shot.targets.img = image;
  const gallery = new Control({}, {
    "[data-shot]": [choice], ".shot": shot, ".media-failure": failure, ".feature-list": new Control(),
  });
  gallery.closest = () => new Control({}, { h2: { textContent: "Cluster" } });
  const zoom = new Control(), status = new Control(), title = new Control();
  const viewer = new Control({}, { ".enlargement": zoom, "#view-error": status, h2: title });
  let near;
  setupGallery(gallery, viewer, (_, callback) => { near = callback; });
  assert.equal(image.src, null);
  near();
  assert.equal(image.src, "/previews/en/cluster-board.webp");
  const stale = image.onerror;
  image.naturalWidth = 800;
  image.onload();
  shot.click();
  assert.ok(viewer.open);
  assert.equal(zoom.firstChild.firstChild.src, "/images/en/cluster-board.png");
  zoom.firstChild.click();
  choice.targets[".feature-title"].textContent = "Tablero";
  switchTo("es");
  stale();
  assert.equal(image.src, "/previews/cluster-board.webp");
  assert.equal(title.textContent, "Cluster · Tablero");
  assert.match(zoom.firstChild.getAttribute("aria-label"), /Ajustar captura/);
  assert.equal(zoom.firstChild.firstChild.src, "/images/cluster-board.png");
  image.onerror();
  assert.equal(image.src, "/images/cluster-board.png");
  image.onerror();
  assert.equal(failure.hidden, false);
  retry.click();
  assert.equal(image.src, "/previews/cluster-board.webp");
  assert.equal(failure.hidden, true);
  switchTo("en");
  image.onerror();
  assert.equal(image.src, "/images/en/cluster-board.png");
  zoom.firstChild.firstChild.onerror();
  assert.equal(zoom.firstChild.firstChild.src, "/previews/en/cluster-board.webp");
  zoom.firstChild.firstChild.onerror();
  assert.equal(status.hidden, false);
});

test("checkout language changes preserve typed inputs, validation and an in-flight order", async t => {
  environment(t, "#planes");
  const root = new Control();
  document.getElementById = () => root;
  window.COCKPIT_BILLING_URL = "https://billing.invalid";
  let reply, requests = 0;
  globalThis.fetch = () => {
    requests++;
    return new Promise(resolve => { reply = resolve; });
  };
  await import("./pricing.js?form");
  const [left, form] = root.children[2].children;
  const [plan, address, reference, submit, feedback] = form.children;
  const email = address.children[1];
  const select = plan.children[1];
  const send = () => form.dispatchEvent(new Event("submit", { cancelable: true }));
  email.value = "bad";
  send();
  assert.match(feedback.textContent, /Enter a valid email/);
  switchTo("es");
  assert.match(feedback.textContent, /Escribe un correo/);
  assert.equal(email.value, "bad");
  assert.equal(select.value, "pro_monthly");
  assert.equal(requests, 0);
  left.children[2].children[2].click();
  assert.match(reference.children[1].placeholder, /número de orden/);
  email.value = "sample@example.invalid";
  reference.children[1].value = "00001234";
  send();
  assert.equal(submit.disabled, true);
  switchTo("en");
  assert.match(submit.textContent, /^Preparing/);
  reply({ ok: true, json: async () => ({ order_id: "sample-id" }) });
  await new Promise(resolve => setImmediate(resolve));
  assert.match(feedback.textContent, /Registered sample-id/);
  assert.equal(submit.disabled, false);
  switchTo("es");
  assert.match(feedback.textContent, /Registrado sample-id/);
  assert.match(submit.textContent, /Registrar orden/);
  assert.equal(requests, 1);
});

test("language switches do not lose the displayed license or repeat a claim", async t => {
  environment(t, "?checkout=success&claim=dummy");
  const root = new Control();
  document.getElementById = () => root;
  window.COCKPIT_BILLING_URL = "https://billing.invalid";
  let requests = 0;
  globalThis.fetch = async () => {
    requests++;
    return { ok: true, json: async () => ({ status: "paid", license_token: "sample-license" }) };
  };
  await import("./pricing.js?claim");
  await new Promise(resolve => setImmediate(resolve));
  const feedback = root.children[2].children[1].children[4];
  assert.match(feedback.firstChild.textContent, /Payment confirmed/);
  switchTo("es");
  assert.match(feedback.firstChild.textContent, /Pago confirmado/);
  assert.equal(feedback.children[1].firstChild.textContent, "sample-license");
  assert.equal(requests, 1);
});
