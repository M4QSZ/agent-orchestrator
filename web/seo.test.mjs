import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import { sitePages, sitemap } from "../scripts/build-site.mjs";
import { I18N } from "./locale.js";
import { origin, products } from "./seo.js";

const pages = sitePages();
const read = path => readFileSync(new URL(path, import.meta.url), "utf8");

test("the sitemap lists only the ten canonical pages and robots points to it", () => {
  const map = sitemap(pages);
  const urls = Array.from(map.matchAll(/<loc>([^<]+)<\/loc>/g), m => m[1]);
  const paths = ["", "cockpit/", "cluster/", "kepler/", "tess/"];
  assert.deepEqual(urls, ["/", "/es/"].flatMap(root => paths.map(p => origin + root + p)));
  assert.match(read("robots.txt"), /^User-agent: \*\s+Allow: \/(\s+)Sitemap: https:\/\/ckpit\.pages\.dev\/sitemap\.xml\s*$/);
  for (const file of ["404.html", "observatory.html"]) assert.match(read(file), /name="robots" content="noindex,follow"/);
});

test("all pages have unique search snippets, reciprocal language links and localized structured data before JS", () => {
  const titles = new Set(), descriptions = new Set();
  for (const [path, html] of pages) {
    const lang = path.startsWith("/es/") ? "es" : "en";
    const en = path.replace(/^\/es\//, "/");
    assert.ok(html.includes(`<html lang="${lang}">`));
    assert.equal(html.match(/<h1\b/g).length, 1);
    assert.equal(html.match(/rel="canonical"/g).length, 1);
    assert.ok(html.includes(`rel="canonical" href="${origin + path}"`));
    assert.ok(html.includes(`property="og:url" content="${origin + path}"`));
    assert.match(html, /name="robots" content="index,follow,max-image-preview:large/);
    for (const [code, href] of [["en", en], ["es", "/es" + en], ["x-default", en]]) {
      assert.ok(pages.has(href));
      assert.ok(html.includes(`rel="alternate" hreflang="${code}" href="${origin + href}"`));
    }
    const data = JSON.parse(html.match(/<script type="application\/ld\+json">(.+?)<\/script>/)[1]);
    const page = data["@graph"].find(item => item.url === origin + path && item.inLanguage === lang);
    assert.equal(page.name, html.match(/<title[^>]*>([^<]+)<\/title>/)[1]);
    assert.equal(page.description, html.match(/<meta name="description"[^>]*content="([^"]+)"/)[1]);
    assert.ok(existsSync(new URL("." + new URL(page.image).pathname, import.meta.url)));
    assert.ok(page.image.includes("/en/") === (lang === "en"));
    titles.add(page.name);
    descriptions.add(page.description);
    if (en !== "/") {
      assert.equal(page.breadcrumb.itemListElement.at(-1).item, page.url);
      assert.equal(html.match(/<li><h2>/g).length, 4);
    }
  }
  assert.equal(titles.size, pages.size);
  assert.equal(descriptions.size, pages.size);
});

test("both home pages link to their own guides and all local navigation targets exist", () => {
  for (const [base, lang] of [["/", "en"], ["/es/", "es"]]) {
    const home = pages.get(base);
    assert.ok(home.includes(I18N[lang].suiteIntro));
    assert.ok(home.includes(I18N[lang].developersTitle));
    for (const id of products) {
      const path = base + id + "/";
      assert.ok(home.includes(`href="${path}"`));
      assert.ok(pages.get(path).includes(I18N[lang][id + "Guide"]));
    }
  }
  for (const [path, html] of pages) {
    for (const [, href] of html.matchAll(/<a [^>]*href="(\/[^"]*)"/g)) {
      const url = new URL(href, origin);
      if (url.pathname === "/observatory" || url.pathname === "/performance") continue;
      const dest = pages.get(url.pathname);
      assert.ok(dest, path + " links to " + href);
      if (url.hash) assert.ok(dest.includes(`id="${url.hash.slice(1)}"`), href);
    }
  }
});

test("the Google verification file has an exact internal rewrite, not an HTML redirect", () => {
  const [, file, stem] = read("_redirects").match(/^\/(google[a-f0-9]+\.html) \/(google[a-f0-9]+) 200$/m);
  assert.equal(file, stem + ".html");
  assert.equal(read(file), "google-site-verification: " + file);
});
