import { cpSync, mkdirSync, readFileSync, writeFileSync, rmSync, lstatSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { homePath, I18N } from "../web/locale.js";
import { origin, pageInfo, products, structuredData } from "../web/seo.js";
import { guides } from "./site-guides.mjs";

const root = fileURLToPath(new URL("../", import.meta.url));
const source = join(root, "web");
export const output = join(root, "dist", "website");
const languages = ["en", "es"];
const escape = s => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
const graph = (...args) => `<script type="application/ld+json">${structuredData(...args)}</script>`;

function attribute(tag, name, value) {
  const attr = name + '="' + escape(value) + '"';
  const existing = new RegExp(` ${name}="[^"]*"`);
  return existing.test(tag) ? tag.replace(existing, () => " " + attr) : tag.slice(0, -1) + " " + attr + ">";
}

// The same plain-text slots are used by translatePage in the browser. Reject
// nested markup in a translation slot rather than silently dropping content.
export function renderHome(template, lang) {
  const copy = I18N[lang];
  const { url, image, locale, alternate } = pageInfo(lang);
  let replaced = 0;
  const html = template.replace('<html lang="en">', `<html lang="${lang}">`)
    .replace(/<([a-z0-9]+)([^>]*\bdata-i18n="([^"]+)"[^>]*)>[^<]*<\/\1>/g, (_, tag, attrs, key) => {
      replaced++;
      return `<${tag}${attrs}>${escape(copy[key])}</${tag}>`;
    });
  if (replaced !== template.match(/data-i18n=/g).length) throw new Error("Translation slots must contain plain text");
  return html
    .replace(/<[^>]*\bdata-(label|content)="([^"]+)"[^>]*>/g, (tag, kind, key) =>
      attribute(tag, kind === "label" ? "aria-label" : "content", copy[key]))
    .replace(/<(?:button|a) [^>]*data-lang="(\w+)"[^>]*>/g, (tag, value) =>
      tag.startsWith("<a ") ? attribute(tag, "aria-current", value === lang ? "page" : "false")
        : attribute(tag, "aria-pressed", String(value === lang)))
    .replace(/<a [^>]*data-guide="(\w+)"[^>]*>/g, (tag, id) => attribute(tag, "href", pageInfo(lang, id).path))
    .replace('href="/observatory"', `href="/observatory?lang=${lang}"`)
    .replace('href="/performance"', `href="/performance?lang=${lang}"`)
    .replace(I18N.en.iosAppleUrl, copy.iosAppleUrl)
    .replace('alt="Cockpit · Code review"', `alt="Cockpit · ${escape(copy.cockpitView0)}"`)
    .replace('alt="Cluster · Task board"', `alt="Cluster · ${escape(copy.clusterView0)}"`)
    .replace(/<link rel="canonical"[^>]*>/, tag => attribute(tag, "href", url))
    .replace(/<meta property="og:(url|image|locale|locale:alternate)"[^>]*>/g, (tag, key) =>
      attribute(tag, "content", { url, image, locale, "locale:alternate": alternate }[key]))
    .replace("<!-- structured-data -->", () => graph(lang));
}

function renderGuide(lang, id) {
  const es = lang === "es";
  const site = I18N[lang];
  const product = guides[id];
  const page = product[lang];
  const home = homePath(lang);
  const { url, locale, image, alternate } = pageInfo(lang, id);
  const title = escape(page.title), description = escape(page.description);
  const scope = page.scope || (id === "cluster" ? site.restricted : site[id + "Scope"] + " " + site.restricted);
  return `<!doctype html>
<html lang="${lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="theme-color" content="#08091b">
  <title>${title}</title>
  <meta name="description" content="${description}">
  <meta name="robots" content="index,follow,max-image-preview:large,max-snippet:-1,max-video-preview:-1">
  <link rel="canonical" href="${url}">
  ${[...languages, "x-default"].map(key => `<link rel="alternate" hreflang="${key}" href="${pageInfo(key === "x-default" ? "en" : key, id).url}">`).join("\n  ")}
  <meta property="og:site_name" content="Cockpit Suite">
  <meta property="og:type" content="article">
  <meta property="og:title" content="${title}">
  <meta property="og:description" content="${description}">
  <meta property="og:url" content="${url}">
  <meta property="og:locale" content="${locale}">
  <meta property="og:locale:alternate" content="${alternate}">
  <meta property="og:image" content="${image}">
  <meta property="og:image:alt" content="${escape(site.suiteAlt)}">
  <meta name="twitter:card" content="summary_large_image">
  <link rel="icon" href="/images/LogoCockpit.svg" type="image/svg+xml">
  <link rel="preload" href="/fonts/jakarta-latin.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="stylesheet" href="/styles.css">
  <link rel="stylesheet" href="/guides.css">
  ${graph(lang, id, page)}
</head>
<body class="suite guide" data-product="${id}">
  <a class="skip" href="#main">${site.skip}</a>
  <header class="container guide-header">
    <a class="brand" href="${home}"><img src="/images/LogoCockpit.svg" width="40" height="40" alt="">Cockpit Suite</a>
    <nav class="lang-switch" aria-label="${site.language}">
      ${languages.map(key => `<a lang="${key}" hreflang="${key}" href="${pageInfo(key, id).path}" aria-current="${key === lang ? "page" : "false"}">${key.toUpperCase()}</a>`).join("\n      ")}
    </nav>
  </header>
  <main class="container" id="main">
    <article>
      <div class="guide-intro">
        <div>
          <a class="guide-product" href="${home}#${id}">
            <img src="/images/${product.icon}.svg" alt="" width="60" height="60">
            ${product.name}${["kepler", "tess"].includes(id) ? " · " + site.early : ""}
          </a>
          <h1>${escape(site[id + "Guide"])}</h1>
          <p>${escape(page.intro)}</p>
        </div>
        <section class="guide-example">
          <small>${es ? "Ejemplo" : "Example"}</small>
          <h2>${escape(page.example)}</h2>
          <dl>${page.rows.map(([k, v]) => `<div><dt>${escape(k)}</dt><dd>${escape(v)}</dd></div>`).join("")}</dl>
          <p>${escape(page.note)}</p>
        </section>
      </div>
      <ol class="guide-steps">
        ${page.steps.map(([heading, body]) => `<li><h2>${escape(heading)}</h2><p>${escape(body)}</p></li>`).join("\n        ")}
      </ol>
      <div class="guide-end">
        <p>${escape(scope)}</p>
        <a class="btn-primary" href="${home}#${page.link}">${escape(page.cta)}</a>
      </div>
    </article>
    <nav class="related">
      <h2>${es ? "Más guías de Cockpit Suite" : "More Cockpit Suite guides"}</h2>
      ${products.filter(key => key !== id).map(key => `<a href="${pageInfo(lang, key).path}"><strong>${guides[key].name}</strong>${escape(site[key + "Guide"])}<span aria-hidden="true">↗</span></a>`).join("\n      ")}
    </nav>
  </main>
</body>
</html>
`;
}

export function sitePages() {
  const template = readFileSync(join(source, "index.html"), "utf8");
  const pages = new Map();
  for (const lang of languages) {
    pages.set(homePath(lang), renderHome(template, lang));
    for (const id of products) pages.set(pageInfo(lang, id).path, renderGuide(lang, id));
  }
  return pages;
}

export function sitemap(pages) {
  const entries = Array.from(pages.keys(), path => `  <url><loc>${origin}${path}</loc></url>`);
  return `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${entries.join("\n")}
</urlset>
`;
}

export function buildSite() {
  const pages = sitePages();
  rmSync(output, { recursive: true, force: true });
  cpSync(source, output, {
    recursive: true,
    filter(file) {
      const name = basename(file);
      const entry = lstatSync(file);
      if (name.startsWith(".") || name.endsWith(".test.mjs") || entry.isSymbolicLink()) return false;
      return entry.isDirectory() || /^(?:_redirects|_headers|OFL\.txt|robots\.txt)$|\.(?:html|js|mjs|css|json|svg|jpg|png|webp|woff2|mp4|webm)$/.test(name);
    },
  });
  for (const [path, html] of pages) {
    mkdirSync(join(output, path), { recursive: true });
    writeFileSync(join(output, path, "index.html"), html);
  }
  mkdirSync(join(output, "performance"), { recursive: true });
  writeFileSync(join(output, "performance", "index.html"), readFileSync(join(source, "performance.html"), "utf8"));
  writeFileSync(join(output, "sitemap.xml"), sitemap(pages));
  return pages.size;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  console.log(`Built ${buildSite()} indexable pages in dist/website`);
}
