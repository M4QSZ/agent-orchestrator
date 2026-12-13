import { I18N, homePath } from "./locale.js";

export const origin = "https://ckpit.pages.dev";
export const products = ["cockpit", "cluster", "kepler", "tess"];
export const locales = { en: "en_US", es: "es_ES" };

export function pageInfo(lang, product = "") {
  const path = homePath(lang) + (product ? product + "/" : "");
  const image = origin + "/images/" + (lang === "es" ? "" : "en/") + "cockpit-suite.jpg";
  return { path, url: origin + path, image, locale: locales[lang], alternate: locales[lang === "es" ? "en" : "es"] };
}

// The static HTML and the in-page locale switch use the same graph and URLs.
export function structuredData(lang, product = "", copy = I18N[lang]) {
  const { url, image } = pageInfo(lang, product);
  const home = origin + homePath(lang);
  const publisher = {
    "@type": "Organization", "@id": origin + "/#publisher", name: "Cockpit Suite",
    url: origin + "/", logo: origin + "/images/LogoCockpit.svg",
  };
  const site = {
    "@type": "WebSite", "@id": origin + "/#website", url: origin + "/",
    name: publisher.name, publisher: { "@id": publisher["@id"] }, inLanguage: ["en", "es"],
  };
  const page = {
    "@type": product ? "WebPage" : "CollectionPage", "@id": url + "#page", url,
    isPartOf: { "@id": site["@id"] }, name: copy.title, description: copy.description, inLanguage: lang, image,
  };
  if (product) {
    page.breadcrumb = {
      "@type": "BreadcrumbList",
      itemListElement: [
        { "@type": "ListItem", position: 1, name: site.name, item: home },
        { "@type": "ListItem", position: 2, name: copy.title, item: url },
      ],
    };
  } else {
    page.mainEntity = {
      "@type": "ItemList",
      itemListElement: products.map((id, i) => ({
        "@type": "ListItem", position: i + 1, url: pageInfo(lang, id).url, name: copy[id + "Guide"],
      })),
    };
  }
  return JSON.stringify({ "@context": "https://schema.org", "@graph": [publisher, site, page] }).replaceAll("<", "\\u003c");
}

export function updateMetadata(lang) {
  const info = pageInfo(lang);
  document.querySelector('link[rel="canonical"]').href = info.url;
  for (const [key, value] of Object.entries({
    url: info.url, image: info.image, locale: info.locale, "locale:alternate": info.alternate,
  })) {
    document.querySelector(`meta[property="og:${key}"]`).content = value;
  }
  const graph = document.querySelector('script[type="application/ld+json"]');
  if (graph) graph.textContent = structuredData(lang);
}
