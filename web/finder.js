// Index the translated content on first use, including collapsed details.
export function setupFinder(t) {
  const dialog = document.getElementById("finder");
  const input = dialog.querySelector("input");
  const list = document.getElementById("matches");
  const status = document.getElementById("match-count");
  const opener = document.querySelector(".search-trigger");
  const normalize = value => value.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();
  const label = item => item.querySelector("summary span, .feature-title, h2").textContent;
  const items = [...document.querySelectorAll(".topic-grid details, .studios details, [data-shot], #developers, #descargar, #planes")];
  let entries;

  function reveal() {
    const target = document.getElementById(location.hash.slice(1));
    if (!items.includes(target)) return;
    if (target.matches("details")) target.open = true;
    if (target.matches("[data-shot]")) target.click();
    const focus = target.querySelector("summary, h2") || target;
    if (dialog.open) dialog.close();
    focus.focus({ preventScroll: true });
    target.scrollIntoView({ block: "start" });
  }
  function showMatches() {
    const words = normalize(input.value).split(/\s+/).filter(Boolean);
    const matches = entries.filter(entry => words.length
      ? words.every(word => entry.index.includes(word))
      : entry.suggested);
    if (words.length) {
      const score = entry => words.filter(word => normalize(entry.title).includes(word)).length;
      matches.sort((a, b) => score(b) - score(a));
    }
    const links = matches.map(({ item, group, title }) => {
      const link = document.createElement("a");
      link.href = "#" + item.id;
      const badge = document.createElement("span");
      badge.textContent = group;
      link.append(badge, title);
      link.addEventListener("click", event => {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
        event.preventDefault();
        if (location.hash !== link.hash) history.pushState(null, "", link.hash);
        reveal();
      });
      return link;
    });
    list.replaceChildren(...links);
    list.scrollTop = 0;
    status.textContent = !words.length ? t("suggested") :
      matches.length ? t("matches") + " " + matches.length : t("noMatches");
  }

  function open() {
    if (document.querySelector("dialog[open]")) return;
    entries = items.map(item => {
      const section = item.closest(".product");
      const group = item.id === "developers" ? t("developers") : section?.querySelector("h2").textContent || "Cockpit";
      const title = label(item);
      const body = item.querySelector(".developer-list, p, .feature-copy")?.textContent || "";
      const context = item.id === "descargar" ? Object.values(t("platformNotes")).join(" ") : "";
      const suggested = item.matches(".topic-grid details:first-child, #descargar, #planes");
      return { item, group, title, suggested, index: normalize([group, title, body, context].join(" ")) };
    });
    input.value = "";
    showMatches();
    dialog.showModal();
    input.focus();
  }

  opener.addEventListener("click", open);
  input.addEventListener("input", showMatches);
  dialog.addEventListener("keydown", event => {
    if (event.key === "Enter" && event.target === input) {
      event.preventDefault();
      list.firstElementChild?.click();
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (event.target === input) list.firstElementChild?.focus();
      else if (list.contains(event.target)) {
        const next = event.key === "ArrowDown" ? event.target.nextElementSibling : event.target.previousElementSibling;
        (next || input).focus();
      }
    }
  });
  document.addEventListener("keydown", event => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k" && !event.altKey && !event.shiftKey) {
      if (document.querySelector("dialog[open]")) return;
      event.preventDefault();
      open();
    }
  });
  window.addEventListener("hashchange", reveal);
  if (location.hash) reveal();
}
