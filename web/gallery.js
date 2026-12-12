import { capturePath } from "./showcase_logic.mjs";
import { I18N } from "./locale.js";

export function setupGallery(gallery, viewer, whenNear) {
  const choices = [...gallery.querySelectorAll("[data-shot]")];
  const button = gallery.querySelector(".shot");
  const failure = gallery.querySelector(".media-failure");
  const retry = failure.querySelector("button");
  const note = document.createElement("p");
  note.className = "feature-note";
  note.setAttribute("aria-live", "polite");
  gallery.querySelector(".feature-list").append(note);

  let current = choices[0];
  let image = button.querySelector("img");
  const template = image.cloneNode();
  const local = path => capturePath(path, document.documentElement.lang);
  const copy = () => I18N[document.documentElement.lang];
  let magnify;

  function describe() {
    const product = gallery.closest("section").querySelector("h2").textContent;
    const feature = current.querySelector(".feature-title").textContent;
    note.textContent = current.querySelector(".feature-copy").textContent;
    image.alt = product + " · " + feature;
    button.setAttribute("aria-label", copy().zoom + " · " + image.alt);
    failure.querySelector("p").textContent = current.dataset.shot ? copy().error : copy().empty;
    retry.textContent = current.dataset.shot ? copy().retry :
      choices.some(item => item.dataset.shot) ? copy().alternative : copy().fallbackDownload;
  }

  function finish(ok) {
    button.setAttribute("aria-busy", "false");
    button.hidden = !ok;
    failure.hidden = ok;
  }

  function select(choice, reload = false) {
    if (!reload && choice === current && image.hasAttribute("src") && !button.hidden) return;
    current = choice;
    for (const item of choices) item.setAttribute("aria-pressed", String(item === current));
    // A fresh element prevents an older request from showing the previous locale or selection.
    const next = template.cloneNode();
    image.replaceWith(next);
    image = next;
    describe();
    const full = local(current.dataset.shot);
    if (!full) return finish(false);
    button.hidden = false;
    failure.hidden = true;
    button.setAttribute("aria-busy", "true");
    next.onload = () => { if (next === image) finish(true); };
    next.onerror = () => {
      if (next !== image) return;
      if (next.getAttribute("src") !== full) next.src = full;
      else finish(false);
    };
    next.src = local(current.dataset.preview) || full;
  }

  function describeZoom() {
    const zoomed = magnify.getAttribute("aria-pressed") === "true";
    magnify.setAttribute("aria-label", (zoomed ? copy().zoomOut : copy().zoom) + " · " + image.alt);
  }

  function showFull() {
    const status = viewer.querySelector("#view-error");
    status.hidden = true;
    viewer.querySelector("h2").textContent = image.alt;
    describeZoom();
    const full = document.createElement("img");
    const preview = local(current.dataset.preview);
    full.alt = image.alt;
    full.decoding = "async";
    full.onerror = () => {
      if (magnify?.firstChild !== full) return;
      if (preview && full.getAttribute("src") !== preview) full.src = preview;
      else {
        magnify.hidden = true;
        status.hidden = false;
      }
    };
    magnify.hidden = false;
    magnify.replaceChildren(full);
    full.src = local(current.dataset.shot);
  }

  for (const choice of choices) choice.addEventListener("click", () => select(choice));
  retry.addEventListener("click", () => {
    const next = current.dataset.shot ? current : choices.find(item => item.dataset.shot);
    if (!next) return document.getElementById("descargar").scrollIntoView();
    select(next, true);
    next.focus({ preventScroll: true });
  });
  button.addEventListener("click", () => {
    if (!image.naturalWidth || button.getAttribute("aria-busy") === "true") return;
    magnify = document.createElement("button");
    magnify.type = "button";
    magnify.setAttribute("aria-pressed", "false");
    magnify.addEventListener("click", () => {
      const active = magnify.getAttribute("aria-pressed") === "true";
      magnify.setAttribute("aria-pressed", String(!active));
      describeZoom();
    });
    viewer.querySelector(".enlargement").replaceChildren(magnify);
    showFull();
    viewer.showModal();
  });
  viewer.addEventListener("close", () => {
    if (viewer.open) return;
    if (magnify) {
      viewer.querySelector("h2").textContent = "";
      magnify.remove();
      magnify = null;
    }
  });
  window.addEventListener("cockpit:lang", () => {
    if (image.hasAttribute("src")) select(current, true);
    else describe();
    if (viewer.open && magnify) showFull();
  });
  describe();
  whenNear(gallery, () => select(current), 180);
}
