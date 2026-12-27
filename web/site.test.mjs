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

test("the canonical home, sharing metadata and legacy redirect use the same short host", () => {
  const home = "https://ckpit.pages.dev/";
  assert.ok(page.includes('<link rel="canonical" href="' + home + '">'));
  assert.ok(page.includes('<meta property="og:url" content="' + home + '">'));
  assert.ok(page.includes('property="og:image" content="' + home + 'images/en/cockpit-suite.jpg"'));
  assert.equal(read("../scripts/cockpit-web-redirect/_redirects").trim(), "/* " + home + ":splat 301");
  if (existsSync(url("./_redirects"))) assert.ok(!read("./_redirects").includes("/* " + home));
});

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

test("localized theme descriptions preserve the 23 official names", () => {
  const { themes } = JSON.parse(read("./theme-tokens.json"));
  assert.equal(themes.length, 23);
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

test("the developer links match the two portfolios and local portraits", () => {
  const profiles = [...page.matchAll(/<a class="developer" href="([^"]+)"[\s\S]*?<\/a>/g)];
  assert.equal(profiles.length, 2);
  for (const [name, href] of [
    ["Miguel Quevedo", "https://m4qsz.github.io/"],
    ["Emelie Rowland", "https://emelie-portfolio.emelie-fve03.workers.dev/#inicio"],
  ]) {
    const profile = profiles.find(([html]) => html.includes(">" + name + "</h3>"));
    assert.equal(profile?.[1], href, name);
    const html = profile[0];
    assert.match(html, /target="_blank" rel="noopener noreferrer"/);
    const portrait = "/images/" + name.toLowerCase().replace(" ", "-") + ".webp";
    assert.ok(html.includes('src="' + portrait + '"') && statSync(url("." + portrait)).size);
    assert.match(html, /data-i18n="viewPortfolio"/);
  }
  for (const section of ["nav", "footer"]) {
    const content = page.split("<" + section)[1].split("</" + section + ">")[0];
    assert.match(content, /href="#developers" data-i18n="developers"/);
  }
  assert.equal(I18N.es.viewPortfolio, "Ver portafolio");
  assert.equal(I18N.en.viewPortfolio, "View portfolio");
});

test("news uses the local release headings and date in both languages", () => {
  assert.deepEqual([...page.matchAll(/<time datetime="([^"]+)"[^>]*>[^<]+<\/time><h3>([^<]+)<\/h3>/g)]
    .map(m => [m[1], m[2]]), [
    ["2026-12-21", "Cockpit v0.2.156"], ["2026-12-16", "Cluster v0.2.57"],
    ["2026-12-14", "Kepler &amp; Tess v0.7.9"], ["2026-12-13", "Cockpit Suite"],
    ["2026-12-12", "Cockpit Suite"],
  ]);
  assert.match(I18N.es.cpNews, /foto de fondo/);
  assert.match(I18N.en.cpNews, /background photo/);
  assert.match(I18N.es.clNews, /icono para cada proyecto/);
  assert.match(I18N.en.clNews, /icon for each project/);
  assert.match(I18N.es.ktNews, /Liquid Glass/);
  assert.match(I18N.en.ktNews, /Liquid Glass/);
});

test("the eclipse and each product have one fixed, independently pausable sky", () => {
  const owned = [...page.matchAll(/<(?:section|div) class="scene (\w+)" data-universe="(\w+)"/g)];
  assert.deepEqual(owned.map(m => m[2]), ["eclipse", "orbit", "aurora", "atlas", "ember"]);
  for (const [app, sky] of Object.entries({ cockpit: "orbit", cluster: "aurora", kepler: "atlas", tess: "ember" })) {
    assert.ok(page.includes('class="floating ' + app + '" href="#' + app + '"'));
    const section = page.split('class="product" id="' + app + '"')[1].split("</section>")[0];
    assert.ok(section.includes('data-universe="' + sky + '"'));
    assert.ok(section.includes('id="' + app + '-features"'));
    assert.equal((section.match(/class="motion-toggle"/g) || []).length, 1);
  }
  const app = read("./app.js");
  const motion = read("./motion.js");
  assert.doesNotMatch(page + app + motion, /data-sky=|cockpit_suite_universe|scene-menu/);
  assert.match(app, /setupMotion\(t\)/);
  assert.match(motion, /prefers-reduced-motion: reduce/);
  assert.ok(read("./images/eclipse.svg").includes('viewBox="-400 -300 2400 1600"'));
  assert.match(css, /\.universe \.nebula\s*\{[^}]+inset: 50% auto auto 50%/);
});

test("feature links and localized product descriptions remain usable without opening a film", () => {
  const ids = [...page.matchAll(/\sid="([^"]+)"/g)].map(m => m[1]);
  assert.equal(new Set(ids).size, ids.length);
  for (const [, hash] of page.matchAll(/href="#([^"]+)"/g)) assert.ok(ids.includes(hash), hash);
  const topics = [...page.matchAll(/<details id="((?:cockpit|cluster|kepler|tess|tools)-[^"]+)">[\s\S]*?<\/details>/g)];
  assert.ok(topics.length >= 38);
  for (const [block, id] of topics) {
    const terms = [...block.matchAll(/data-i18n="([^"]+)"/g)].map(m => m[1]);
    assert.equal(terms.length, 2, id);
    const key = terms[1];
    assert.notEqual(I18N.en[key], I18N.es[key]);
    assert.ok(block.includes(I18N.en[key].replaceAll("&", "&amp;")), id);
  }
  assert.equal((page.match(/<button id="[^"]+" type="button" data-shot/g) || []).length, 8);
  assert.ok(page.includes('aria-controls="finder"'));
  for (const lang of ["en", "es"]) {
    assert.match(I18N[lang].tessScope, /terminal/);
    assert.match(I18N[lang].keplerScope, /device|dispositivo/);
    assert.match(I18N[lang].restricted, /private|privado/);
  }
});

test("film scores differ by product and match between language and aspect variants", { skip: process.env.CHECK_SITE_ASSETS !== "1" }, () => {
  // For our fast-start MP4s the AAC track is interleaved with the pictures.
  // Read its sample table to compare only the encoded music, not the whole file.
  function find(buffer, type) {
    const children = [];
    for (let pos = 0; pos + 8 <= buffer.length;) {
      const size = buffer.readUInt32BE(pos);
      assert.ok(size >= 8 && pos + size <= buffer.length);
      if (buffer.toString("ascii", pos + 4, pos + 8) === type) children.push(buffer.subarray(pos + 8, pos + size));
      pos += size;
    }
    return children;
  }
  function soundtrack(path) {
    const file = readFileSync(url(path));
    assert.ok(file.indexOf("moov") < file.indexOf("mdat"));
    const tracks = find(find(file, "moov")[0], "trak").map(t => find(t, "mdia")[0]);
    const audio = tracks.find(t => find(t, "hdlr")[0].toString("ascii", 8, 12) === "soun");
    const table = find(find(audio, "minf")[0], "stbl")[0];
    const offsets = find(table, "stco")[0], sizes = find(table, "stsz")[0], map = find(table, "stsc")[0];
    const hash = createHash("sha256");
    let sample = 0, entry = 0;
    for (let i = 0; i < offsets.readUInt32BE(4); i++) {
      if (entry + 1 < map.readUInt32BE(4) && map.readUInt32BE(20 + entry * 12) <= i + 1) entry++;
      const start = offsets.readUInt32BE(8 + i * 4);
      let length = 0;
      for (let j = 0; j < map.readUInt32BE(12 + entry * 12); j++, sample++) {
        length += sizes.readUInt32BE(4) || sizes.readUInt32BE(12 + sample * 4);
      }
      hash.update(file.subarray(start, start + length));
    }
    assert.equal(sample, sizes.readUInt32BE(8));
    assert.ok(sample > 0);
    return hash.digest("hex");
  }
  const scores = new Set();
  for (const id of ["suite", "cockpit", "cluster"]) {
    const variants = new Set();
    for (const lang of ["en", "es"]) for (const format of ["16x9", "9x16"]) {
      variants.add(soundtrack("." + demoMedia(id, lang, format).src));
    }
    assert.equal(variants.size, 1, id);
    scores.add([...variants][0]);
  }
  assert.equal(scores.size, 3);
});

test("suite app colours match the website, native pickers and desktop themes", () => {
  const selected = JSON.parse(read("./theme-tokens.json")).themes.filter(t => t.category === "suite");
  assert.equal(selected.length, 5);
  const swift = read("../ios/CockpitMobile/Core/CockpitTheme.swift");
  const kotlin = read("../android/app/src/main/java/com/cockpit/mobile/CockpitTheme.kt");
  const hues = new Map([...read("../crates/ui/src/theme/presets.rs")
    .matchAll(/const (\w+): u32 = (0x[\da-fA-F]{6});/g)].map(([, key, value]) => [key, value]));
  const rust = read("../crates/ui/src/theme/suite_presets.rs")
    .replace(/signature_hues::(\w+)/g, (_, key) => hues.get(key));
  for (const t of selected) {
    const scope = t.id === "suite-obliterate" ? ":root" : "#" + t.name.toLowerCase();
    const block = css.split(scope + " {")[1].split("}")[0];
    assert.ok(block.includes((scope === ":root" ? "--page-accent: " : "--tone: ") + t.primary), t.id);
    const colours = ["sidebar", "sidebar_border", "sidebar_accent", "bg", "card", "secondary", "border",
      "fg", "muted", "primary", "primary_fg", "ok", "warn", "err", "sel"].map(k => t[k].replace("#", "0x"));
    for (const src of [swift, kotlin, rust]) {
      const entry = src.split('"' + t.id + '"')[1]?.split("ThemeSpec")[0];
      assert.ok(entry, "Missing " + t.id);
      for (const colour of colours) assert.ok(entry.includes(colour), t.id + " missing " + colour);
    }
  }
});
