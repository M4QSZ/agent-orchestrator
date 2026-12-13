import { demoMedia } from "./demo.js";
import { readFileSync, existsSync, statSync } from "node:fs";
import test from "node:test";
import assert from "node:assert/strict";
import {
  SCENARIOS,
  PLATFORMS,
  SHOWCASE_THEMES,
  resolveShowcaseMedia,
  detectPlatformFromUA,
  buildSimulatedReply,
  validateBetaEmail,
  extractTimelineNodes,
} from "./showcase_logic.mjs";
import { PLANS, PLAN_PRICES, validatePricingRequest } from "./pricing.js";

test("detectPlatformFromUA maps desktop and mobile user agents accurately", () => {
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"), "windows");
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5)"), "macos");
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (X11; Ubuntu; Linux x86_64)"), "linux");
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (Linux; Android 14; Pixel 8)"), "android");
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X)"), "ios");
});

test("all 5 platforms define release artifacts and install commands", () => {
  for (const key of ["windows", "macos", "linux", "android", "ios"]) {
    assert.ok(PLATFORMS[key], `missing platform ${key}`);
    assert.ok(PLATFORMS[key].command.length > 5);
    assert.ok(PLATFORMS[key].artifact.length > 5);
  }
});

test("buildSimulatedReply handles empty prompts and Roblox paths", () => {
  assert.equal(buildSimulatedReply("   ", "code"), null);
  const rbx = buildSimulatedReply("Revisa game.Workspace.Lobby", "roblox");
  assert.ok(rbx);
  assert.equal(rbx.role, "assistant");
  assert.match(rbx.text, /RemoteEvent/);
  const gen = buildSimulatedReply("Mide latencia p95", "code");
  assert.ok(gen);
  assert.equal(gen.model, SCENARIOS.code.modelLabel);
});

test("validateBetaEmail accepts valid emails and rejects malformed values", () => {
  assert.equal(validateBetaEmail("dev@cockpit.app"), true);
  assert.equal(validateBetaEmail("bad-email"), false);
  assert.equal(validateBetaEmail(""), false);
});

test("resolveShowcaseMedia returns real desktop and mobile capture paths with safe fallbacks", () => {
  assert.equal(SHOWCASE_THEMES.length, 6);
  const both = resolveShowcaseMedia("tokyo-night", "both");
  assert.equal(both.desktop, "/images/desktop-tokyo-night.jpg");
  assert.equal(both.mobile, "/images/mobile-tokyo-night.png");
  const simple = resolveShowcaseMedia("tokyo-night", "simple");
  assert.equal(simple.desktop, "/images/desktop-simple-mode.jpg");
  assert.equal(simple.mobile, null);
  const phone = resolveShowcaseMedia("unknown-theme", "phone");
  assert.equal(phone.desktop, null);
  assert.equal(phone.mobile, "/images/mobile-cockpit-graphite.png");
  assert.match(PLATFORMS.macos.artifact, /\.dmg$/);
  assert.match(PLATFORMS.windows.command, /install\.ps1/);
  assert.equal(PLATFORMS.ios.artifact, "Cockpit-iOS.ipa");
  assert.match(PLATFORMS.ios.releaseUrl, /Cockpit-iOS\.ipa$/);
});

test("extractTimelineNodes extracts user prompt markers and Explorer pill stays hidden outside Roblox", () => {
  const nodes = extractTimelineNodes(SCENARIOS.code.turns);
  assert.equal(nodes.length, 3);
  assert.equal(nodes[0].ordinal, 1);
  assert.equal(SCENARIOS.code.showExplorerPill, false);
  assert.equal(SCENARIOS.roblox.showExplorerPill, true);
});

test("validatePricingRequest validates 5-tier catalog, PayPal, USDT, and Binance Pay ID rails", () => {
  assert.deepEqual(
    PLANS.map((p) => p.id),
    ["free", "cloud", "pro", "teams", "topup"],
  );
  assert.equal(PLAN_PRICES.cloud_monthly.usd, 8);
  assert.equal(PLAN_PRICES.cloud_yearly.usd, 69);
  assert.equal(PLAN_PRICES.pro_monthly.usd, 19);
  assert.equal(PLAN_PRICES.pro_yearly.usd, 169);
  assert.equal(PLAN_PRICES.teams_monthly.usd, 29);
  assert.equal(PLAN_PRICES.teams_yearly.usd, 279);
  assert.equal(PLAN_PRICES.topup_voice_150.usd, 10);

  assert.equal(validatePricingRequest({ email: "bad", rail: "paypal_kofi", reference: "" }).ok, false);
  const paypal = validatePricingRequest({ email: "dev@cockpit.app", rail: "paypal_kofi", reference: "" });
  assert.equal(paypal.ok, true);
  assert.match(paypal.orderId, /^ord_/);

  const usdt = validatePricingRequest({ email: "dev@cockpit.app", rail: "usdt_auto", reference: "" });
  assert.equal(usdt.ok, true);

  const missingRef = validatePricingRequest({ email: "dev@cockpit.app", rail: "binance_p2p", reference: "12" });
  assert.equal(missingRef.ok, false);
  const validBp = validatePricingRequest({ email: "dev@cockpit.app", rail: "binance_p2p", reference: "29481099" });
  assert.equal(validBp.ok, true);
  assert.equal(validBp.reference, "29481099");
});

test("suite navigation, dialogs and gallery controls have unique targets", () => {
  const page = readFileSync(new URL("./index.html", import.meta.url), "utf8");
  const ids = Array.from(page.matchAll(/\bid="([^"]+)"/g), m => m[1]);
  const targets = new Set(ids);
  assert.equal(targets.size, ids.length);
  for (const anchor of ["cockpit", "cluster", "kepler", "tess", "code", "developers", "planes", "descargar", "vista-real", "demo", "ios"]) {
    assert.ok(targets.has(anchor), anchor);
  }
  for (const [, refs] of page.matchAll(/(?:href="#|aria-controls="|aria-labelledby="|aria-describedby=")([^"]+)"/g)) {
    for (const id of refs.split(/\s+/)) assert.ok(targets.has(id), "Missing target #" + id);
  }
});

test("local art, fonts and release media use the suite paths", () => {
  const files = new Set();
  for (const file of ["index.html", "styles.css"]) {
    const source = readFileSync(new URL(file, import.meta.url), "utf8");
    for (const [, path] of source.matchAll(/["']\/(images\/[^#"'\s]+|fonts\/[^"'\s]+|cockpit-mark\.svg)/g)) files.add(path);
  }
  for (const path of files) assert.ok(existsSync(new URL(path, import.meta.url)), path);
  // The owner supplies these files separately. Check every route now and
  // require the complete set when preparing the package for publication.
  const media = new Set();
  for (const id of ["suite", "cockpit", "cluster"]) {
    for (const lang of ["en", "es"]) {
      for (const format of ["16x9", "9x16"]) {
        const { src, poster } = demoMedia(id, lang, format);
        assert.equal(src, `/media/${id}-${lang}-${format}.mp4`);
        assert.equal(poster, `/media/${id}-${lang}.jpg`);
        media.add(src);
        media.add(poster);
      }
    }
  }
  assert.equal(media.size, 18);
  const missing = [];
  for (const path of media) {
    const url = new URL("." + path, import.meta.url);
    if (existsSync(url)) assert.ok(statSync(url).size > 0, path);
    else missing.push(path);
  }
  if (process.env.CHECK_SITE_ASSETS === "1") assert.deepEqual(missing, [], "Missing media " + missing.join(", "));
});

test("the interactive universe keeps all four app links accessible and its artwork local", () => {
  const page = readFileSync(new URL("./index.html", import.meta.url), "utf8");
  const hero = page.match(/<section class="scene universe"[\s\S]+?<\/section>/)?.[0];
  assert.ok(hero);
  assert.match(hero, /class="sky" aria-hidden="true"/);
  assert.match(hero, /<button[^>]+class="motion-toggle"[^>]+aria-label="[^"]+"/);
  for (const name of ["Cockpit", "Cluster", "Kepler", "Tess"]) {
    const id = name.toLowerCase();
    const link = hero.split(`href="#${id}">`).at(-1).split("</a>")[0];
    assert.ok(link.includes(`<span class="app-label">${name}</span>`));
    const asset = ["Kepler", "Tess"].includes(name) ? id : "Logo" + name;
    assert.ok(link.includes(`src="/images/${asset}.svg"`));
  }
  const css = readFileSync(new URL("./styles.css", import.meta.url), "utf8");
  const art = new Set(Array.from((page + css).matchAll(/["'](\/images\/[\w-]+\.svg)["']/g), m => m[1]));
  assert.ok(art.size > 0);
  for (const path of art) {
    const svg = readFileSync(new URL("." + path, import.meta.url), "utf8");
    assert.match(svg, /<svg\b[^>]*\bviewBox=/, path);
    assert.doesNotMatch(svg, /<(?:image|script|foreignObject)\b|href=["'][^#]/i, path);
    const ids = new Set(Array.from(svg.matchAll(/\bid="([^"]+)"/g), m => m[1]));
    for (const [, id] of svg.matchAll(/(?:url\(#|href="#)([\w-]+)/g)) {
      assert.ok(ids.has(id), path + " missing #" + id);
    }
  }
});

test("five interactive scenes with local artwork and no theme selector", () => {
  const page = readFileSync(new URL("index.html", import.meta.url), "utf8");
  const scenes = [...page.matchAll(/data-universe="(\w+)"/g)];
  assert.deepEqual(scenes.map(m => m[1]), ["eclipse", "orbit", "aurora", "atlas", "ember"]);
  assert.doesNotMatch(page, /data-sky=|scene-menu/);
  for (const app of ["kepler", "tess"]) {
    assert.ok(page.includes(`/releases/tag/${app}-v`));
    assert.ok(page.includes(`/images/${app}.svg`));
  }
  assert.doesNotMatch(page, /app-icons\.svg|Noobie/i);
  assert.ok(page.includes("https://github.com/M4QSZ/Agenda-Equipo/releases/latest"));
  for (const app of ["Cockpit", "Cluster"]) {
    const logo = readFileSync(new URL("images/Logo" + app + ".svg", import.meta.url), "utf8");
    assert.match(logo, /viewBox="0 0 512 512"/);
    assert.doesNotMatch(logo, /<image|data:image/i);
  }
});

test("Each orbit keeps its logo between two synchronized halves", () => {
  const html = readFileSync(new URL("index.html", import.meta.url), "utf8");
  const systems = [...html.matchAll(/<span class="system"[^>]*>([\s\S]+?)\n\s*<\/span>/g)];
  assert.equal(systems.length, 8);
  for (const [, system] of systems) {
    assert.match(system, /class="track far"[\s\S]*?<img src="\/images\/(?:LogoCockpit|LogoCluster|kepler|tess)\.svg"[\s\S]*?class="track near"/);
  }
  assert.doesNotMatch(html, /class="orbits"/);
});

test("Full-size gallery assets and presentation films are deferred", () => {
  const html = readFileSync(new URL("index.html", import.meta.url), "utf8");
  // Only the two native lazy-loaded portraits can appear as raster sources in the markup.
  for (const [tag, src] of html.matchAll(/<(?:img|video) [^>]*\bsrc="([^"]+\.(?:png|jpg|webp|mp4))"[^>]*>/gi)) {
    assert.match(tag, /^<img [^>]*loading="lazy"/);
    assert.match(src, /^\/images\/(?:miguel-quevedo|emelie-rowland)\.webp$/);
  }
  assert.match(html, /<video [^>]*preload="none"/);
  const shots = [...html.matchAll(/data-shot="([^"]+)"(?: data-preview="([^"]+)")?/g)];
  assert.equal(shots.length, 8);
  for (const [, full, preview] of shots) {
    const bytes = path => readFileSync(new URL("." + path, import.meta.url)).length;
    assert.ok(bytes(full) > 0);
    if (!full.includes("mobile")) assert.ok(preview && bytes(preview) < bytes(full), full);
  }
});
