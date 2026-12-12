import { readFileSync, existsSync, statSync } from "node:fs";
import { createHash } from "node:crypto";
import test from "node:test";
import assert from "node:assert/strict";
import { I18N, themeTitle } from "./locale.js";
import { demoMedia, demoFromHash } from "./demo.js";
import { SHOWCASE_THEMES, resolveShowcaseMedia, capturePath } from "./showcase_logic.mjs";

const url = file => new URL(file, import.meta.url);
const read = file => readFileSync(url(file), "utf8");
const page = read("./index.html");
const sample = read("./observatory.html");
const css = read("./styles.css");

test("both pages, metadata and accessible labels have matching translations", () => {
  assert.deepEqual(Object.keys(I18N.en).sort(), Object.keys(I18N.es).sort());
  for (const html of [page, sample]) {
    for (const [, key] of html.matchAll(/data-(?:i18n|label|content)="([^"]+)"/g)) {
      for (const lang of ["es", "en"]) {
        const copy = I18N[lang][key];
        assert.equal(typeof copy, "string", lang + "." + key);
        assert.ok(copy.trim().length, key);
      }
    }
    for (const [tag, label] of html.matchAll(/<[^>]*aria-label="([^"]+)"[^>]*>/g)) {
      if (["Cockpit", "Cluster"].includes(label)) continue;
      assert.match(tag, /data-label=/, tag);
    }
    assert.match(html, /<title data-i18n=/);
    assert.ok(html.includes('data-lang="en"') && html.includes('data-lang="es"'));
  }
  for (const lang of ["en", "es"]) {
    const copy = I18N[lang];
    for (const key of ["iosIpaReady", "iosIpaReadyPrev", "iosIpaBuilding", "downloadBtn"]) {
      assert.match(copy[key]("v1", "v2"), /v1/);
    }
    assert.deepEqual(Object.keys(copy.platformNotes).sort(), ["android", "ios", "linux", "macos", "windows"]);
  }
  assert.equal(I18N.es.sampleView, "Ver captura");
  assert.equal(I18N.en.sampleView, "View screenshot");
});

test("localized theme descriptions preserve the 18 official names", () => {
  const { themes } = JSON.parse(read("./theme-tokens.json"));
  assert.equal(themes.length, 18);
  for (const theme of themes) {
    for (const lang of ["es", "en"]) assert.ok(themeTitle(theme, lang).startsWith(theme.name));
    if (!["OLED", "Original", "Retro", "Editorial"].includes(theme.tag)) {
      assert.notEqual(themeTitle(theme, "en"), themeTitle(theme, "es"), theme.id);
    }
  }
});

test("gallery, theme, zoom and fallback paths are isolated by language", () => {
  const files = new Set();
  for (const [, path] of page.matchAll(/data-(?:shot|preview)="([^"]+)"/g)) files.add(path);
  for (const id of ["suite", "cockpit", "cluster"]) {
    const es = demoMedia(id, "es", "16x9");
    const en = demoMedia(id, "en", "9x16");
    assert.equal(en.still, capturePath(es.still, "en"));
    assert.notEqual(en.title, es.title);
    assert.notEqual(en.alt, es.alt);
    files.add(es.still);
  }
  for (const theme of SHOWCASE_THEMES) {
    for (const mode of ["desktop", "phone", "both", "simple"]) {
      const es = resolveShowcaseMedia(theme, mode, "es");
      const en = resolveShowcaseMedia(theme, mode, "en");
      for (const [key, path] of Object.entries(es)) {
        if (!path) { assert.equal(en[key], null); continue; }
        files.add(path);
        assert.equal(en[key], path.replace("/images/", "/images/en/"));
      }
    }
  }
  assert.equal(files.size, 26);
  const missing = [];
  for (const path of files) {
    assert.equal(capturePath(path, "es"), path);
    const en = capturePath(path, "en");
    assert.equal(en, path.replace(/(images|previews)\//, "$1/en/"));
    assert.equal(capturePath(en, "en"), en);
    assert.ok(statSync(url("." + path)).size, path);
    if (existsSync(url("." + en))) assert.ok(statSync(url("." + en)).size, en);
    else missing.push(en);
  }
  if (process.env.CHECK_SITE_ASSETS === "1") assert.deepEqual(missing, [], "Missing images " + missing.join(", "));
});

test("each entry point has a selector, deep link and no initial video or poster", () => {
  const ids = ["suite", "cockpit", "cluster"];
  for (const attr of ["demo", "film"]) {
    assert.deepEqual([...page.matchAll(new RegExp('data-' + attr + '="([^"]+)"', 'g'))].map(m => m[1]), ids);
  }
  assert.equal(demoFromHash("#demo"), "suite");
  for (const id of ids) assert.equal(demoFromHash("#demo-" + id), id);
  for (const hash of ["#cockpit", "#ios", "#demo-", "#demo-other", "#demo-cluster/"]) {
    assert.equal(demoFromHash(hash), null);
  }
  assert.throws(() => demoMedia("../a", "en", "16x9"), RangeError);
  assert.doesNotMatch(page, /<video[^>]*(?:src|poster)=|<source\b|<link[^>]*\/media\//);
  assert.match(page, /<video[^>]*playsinline controls preload="none"/);
  assert.equal([...page.matchAll(/data-format-choice=/g)].length, 3);
  assert.match(css, /\.screen video, \.screen img[^}]*object-fit: contain/);
});

test("portrait mode constrains the video independently of the selector", () => {
  assert.match(css, /\.screen\[data-format="9x16"\][^}]*9 \/ 16/);
  assert.match(css, /\.screen video, \.screen img[^}]*aspect-ratio: var\(--ratio\)/);
  assert.doesNotMatch(css, /#demo[^{]*\{[^}]*max-width:[^}]*dvh/);
  assert.match(css, /@media \(max-height: 480px\)[^{]+\{[\s\S]*?\.movie-tools/);
});

test("the three pixel sheets are original, locally deferred and motion-aware", () => {
  const expected = { estrella: "24cb8993337a", robot: "afecf78d7974", gato: "1808e7ee0f0b" };
  for (const [id, prefix] of Object.entries(expected)) {
    const path = "/images/pet-" + id + ".png";
    const png = readFileSync(url("." + path));
    assert.equal(createHash("sha256").update(png).digest("hex").slice(0, 12), prefix);
    assert.equal(png.readUInt32BE(16), 480);
    assert.equal(png.readUInt32BE(20), 480);
    assert.ok(css.split("\n").some(line => line.includes("#demo[open]") && line.includes(path)));
  }
  assert.match(css, /prefers-reduced-motion: no-preference\) \{\s*\.motion-enabled #demo\[open\][^}]*pet-idle 740ms steps\(4/);
  assert.match(css, /h1, h2, h3, \.tagline[^}]*Plus Jakarta Sans[^}]*font-weight: 800;[^}]*text-stroke: [\d.]+em currentColor/);
});

test("news uses the local release headings and date in both languages", () => {
  assert.deepEqual([...page.matchAll(/<time datetime="([^"]+)"[^>]*>[^<]+<\/time><h3>([^<]+)<\/h3>/g)]
    .map(m => [m[1], m[2]]), [
    ["2026-12-12", "Cockpit Suite"], ["2026-12-12", "Cockpit v0.2.94"],
    ["2026-12-12", "Cluster v0.2.41"], ["2026-12-12", "Kepler &amp; Tess v0.5.2"],
  ]);
  assert.match(I18N.es.cpNews, /guardar reglas en un chat/);
  assert.match(I18N.en.cpNews, /save rules for one chat/);
  assert.match(I18N.es.clNews, /botones del asistente y Borradores/);
  assert.match(I18N.en.clNews, /assistant and Drafts buttons/);
  assert.match(I18N.es.ktNews, /reducir movimiento/);
  assert.match(I18N.en.ktNews, /Reduce Motion/);
});
