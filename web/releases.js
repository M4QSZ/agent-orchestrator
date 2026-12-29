import { PLATFORMS } from "./showcase_logic.mjs";
import { I18N } from "./locale.js";

// The static card is the fallback; a newer GitHub release replaces its version, date and notes.
export function renderCockpitNews(state) {
  const card = document.getElementById("cockpit-news");
  const release = state.latestRelease;
  if (!card || !release?.tag_name || !release.published_at) return;
  const title = card.querySelector("h3");
  const shown = title.textContent.split(" v")[1] || "";
  const version = release.tag_name.replace(/^v/, "");
  if (version.localeCompare(shown, undefined, { numeric: true }) < 0) return;
  if (version === shown && !card.dataset.live) return;
  card.dataset.live = "true";
  title.textContent = "Cockpit v" + version;
  const time = card.querySelector("time");
  time.dateTime = release.published_at.slice(0, 10);
  time.removeAttribute("data-i18n");
  time.textContent = new Date(release.published_at).toLocaleDateString(state.lang, { year: "numeric", month: "short", day: "numeric" });
  const notes = String(release.body || "").split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.startsWith("- ") || line.startsWith("* "))
    .slice(0, 3)
    .map((line) => line.slice(2).replaceAll("**", "").replaceAll("`", "").trim())
    .join(" ");
  const text = card.querySelector("p");
  text.removeAttribute("data-i18n");
  text.lang = notes ? "en" : state.lang;
  text.textContent = notes || I18N[state.lang].newsFallback;
}

let releasesRequested = false;

export async function loadIosRelease(state, { renderDownloadPanel, renderIosReleaseStatus }) {
  if (releasesRequested) return;
  releasesRequested = true;
  try {
    const response = await fetch("https://api.github.com/repos/M4QSZ/agent-orchestrator/releases?per_page=8");
    if (!response.ok) return;
    const releases = await response.json();
    if (!Array.isArray(releases) || releases.length === 0) return;

    state.latestRelease = releases[0];
    renderCockpitNews(state);
    const latestTag = releases[0]?.tag_name || null;
    state.platformReleases = {};
    for (const [pid, pl] of Object.entries(PLATFORMS)) {
      for (const rel of releases) {
        if (!Array.isArray(rel?.assets)) continue;
        const match = rel.assets.find((asset) => asset.name === pl.artifact && asset.state === "uploaded");
        if (match?.browser_download_url) {
          state.platformReleases[pid] = { url: match.browser_download_url, tag: rel.tag_name };
          break;
        }
      }
    }
    renderDownloadPanel();

    for (const rel of releases) {
      if (!Array.isArray(rel?.assets)) continue;
      const ipa = rel.assets.find((asset) => asset.name === "Cockpit-iOS.ipa" && asset.state === "uploaded");
      if (ipa?.browser_download_url) {
        state.iosIpa = {
          status: "ready",
          url: ipa.browser_download_url,
          tag: rel.tag_name,
          latestTag,
        };
        renderIosReleaseStatus();
        return;
      }
    }

    state.iosIpa = {
      status: "building",
      url: releases[0]?.html_url || "https://github.com/M4QSZ/agent-orchestrator/releases/latest",
      tag: null,
      latestTag,
    };
    renderIosReleaseStatus();
  } catch {
    // Keep the direct latest/download/Cockpit-iOS.ipa URL usable if GitHub's API is unavailable.
  }
}
