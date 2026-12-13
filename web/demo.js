import { capturePath } from "./showcase_logic.mjs";
import { I18N } from "./locale.js";

const films = {
  suite: { still: "/images/cockpit-suite.jpg", alt: "suiteAlt" },
  cockpit: { still: "/images/desktop-cockpit-graphite.jpg", alt: "cockpitView0" },
  cluster: { still: "/images/cluster-board.png", alt: "clusterView0" },
};

export function demoFromHash(hash) {
  if (hash === "#demo") return "suite";
  return /^#demo-(suite|cockpit|cluster)$/.exec(hash)?.[1] ?? null;
}

export function demoMedia(id, lang, format) {
  if (!Object.hasOwn(films, id) || !["en", "es"].includes(lang) || !["16x9", "9x16"].includes(format)) {
    throw new RangeError("Invalid demo selection");
  }
  const base = `/media/${id}-${lang}`;
  const t = I18N[lang];
  const title = t[id + "Film"];
  return {
    src: `${base}-${format}.mp4`,
    poster: base + ".jpg",
    still: capturePath(films[id].still, lang),
    alt: id === "suite" ? t.suiteAlt : title + " · " + t[films[id].alt],
    title,
  };
}

// One native player keeps volume, mute and the platform's keyboard and fullscreen controls.
export function setupPlayer(dialog, triggers, portrait) {
  const video = dialog.querySelector("video");
  const title = dialog.querySelector("#movie-title");
  const screen = dialog.querySelector(".screen");
  const still = dialog.querySelector("#film-still");
  const error = dialog.querySelector("#video-error");
  const choices = [...dialog.querySelectorAll("[data-film]")];
  const formats = [...dialog.querySelectorAll("[data-format-choice]")];
  let active = null;
  let preferred = "auto";
  let pendingTime = null;
  let speed = 1;
  let opener;

  function clearStill() {
    still.onerror = null;
    still.hidden = true;
    still.removeAttribute("src");
    screen.hidden = false;
    error.hidden = true;
  }

  function render(id, { start = false, retry = false } = {}) {
    if (!dialog.open) return;
    const format = preferred === "auto" ? (portrait.matches ? "9x16" : "16x9") : preferred;
    const lang = document.documentElement.lang;
    const media = demoMedia(id, lang, format);
    title.dataset.i18n = id + "Film";
    title.textContent = media.title;
    video.lang = lang;
    screen.dataset.format = format;
    for (const button of choices) button.setAttribute("aria-pressed", String(button.dataset.film === id));
    for (const button of formats) button.setAttribute("aria-pressed", String(button.dataset.formatChoice === preferred));
    if (!retry && video.getAttribute("src") === media.src) return;

    // A second change can arrive before the first source has metadata.
    const keepPosition = active === id && !retry && !video.error;
    const resume = start || !video.paused;
    pendingTime = keepPosition ? (pendingTime ?? video.currentTime) : 0;
    if (video.readyState >= 1) speed = video.playbackRate;
    active = id;
    clearStill();
    video.hidden = false;
    video.onloadedmetadata = () => {
      if (!dialog.open || video.getAttribute("src") !== media.src) return;
      if (pendingTime > 0) {
        const end = Number.isFinite(video.duration) ? Math.max(0, video.duration - 0.05) : pendingTime;
        video.currentTime = Math.min(pendingTime, end);
      }
      pendingTime = null;
      video.playbackRate = speed;
    };
    video.onerror = () => {
      if (!dialog.open || video.getAttribute("src") !== media.src || !video.error) return;
      pendingTime = null;
      video.hidden = true;
      still.alt = media.alt;
      still.onerror = () => {
        if (still.getAttribute("src") === media.still) screen.hidden = true;
      };
      still.hidden = false;
      still.src = media.still;
      error.hidden = false;
    };
    video.preload = pendingTime > 0 && !resume ? "metadata" : "none";
    video.poster = media.poster;
    video.src = media.src;
    video.load();
    if (resume) video.play().catch(() => { /* Native play remains available. */ });
  }

  function open(id) {
    if (!dialog.open) {
      preferred = "auto";
      dialog.showModal();
    }
    render(id, { start: true });
  }

  function bindPicker(buttons, choose) {
    buttons.forEach((button, index) => {
      button.addEventListener("click", () => choose(button));
      button.addEventListener("keydown", event => {
        const length = buttons.length;
        const next = {
          ArrowLeft: (index + length - 1) % length, ArrowRight: (index + 1) % length,
          Home: 0, End: length - 1,
        }[event.key];
        if (!Number.isInteger(next) || event.altKey || event.metaKey || event.ctrlKey) return;
        event.preventDefault();
        buttons[next].focus();
        buttons[next].click();
      });
    });
  }

  bindPicker(choices, button => {
    const id = button.dataset.film;
    if (active === id) return;
    history.replaceState(history.state, "", "#demo-" + id);
    render(id, { start: true });
  });
  bindPicker(formats, button => {
    preferred = button.dataset.formatChoice;
    render(active);
  });
  for (const trigger of triggers) {
    trigger.addEventListener("click", () => {
      opener = trigger;
      const id = trigger.dataset.demo;
      history.pushState({ ...history.state, demoFrom: location.hash }, "", "#demo-" + id);
      open(id);
    });
  }
  error.querySelector("button").addEventListener("click", () => {
    render(active, { start: true, retry: true });
    video.focus();
  });
  dialog.addEventListener("close", () => {
    if (dialog.open) return;
    video.pause();
    video.onerror = video.onloadedmetadata = null;
    video.removeAttribute("src");
    video.removeAttribute("poster");
    video.preload = "none";
    video.removeAttribute("lang");
    video.load();
    still.alt = "";
    clearStill();
    if (demoFromHash(location.hash)) {
      if (typeof history.state?.demoFrom === "string") history.back();
      else history.replaceState(history.state, "", active === "suite" ? location.pathname + location.search : "#" + active);
    }
    active = pendingTime = null;
    speed = 1;
    opener?.focus({ preventScroll: true });
    opener = null;
  });
  const syncHash = () => {
    const id = demoFromHash(location.hash);
    // Going back from a demo can restore an earlier lang query parameter.
    const url = new URL(location.href);
    if (url.searchParams.has("lang") && url.searchParams.get("lang") !== document.documentElement.lang) {
      url.searchParams.set("lang", document.documentElement.lang);
      history.replaceState(history.state, "", url);
    }
    if (id) open(id);
    else if (dialog.open) dialog.close();
  };
  window.addEventListener("hashchange", syncHash);
  window.addEventListener("cockpit:lang", () => { if (active) render(active); });
  portrait.addEventListener("change", () => { if (active && preferred === "auto") render(active); });
  syncHash();
}
