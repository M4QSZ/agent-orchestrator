/**
 * Extracts all 23 real Cockpit GPUI theme palettes from crates/ui/src/theme/
 * into web/theme-tokens.json so the landing page & promo video stay 100% in sync with the native app.
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const sources = [
  path.join(repo, "crates/ui/src/theme/suite_presets.rs"),
  path.join(repo, "crates/ui/src/theme/presets_catalog.rs"),
  path.join(repo, "crates/ui/src/theme/presets_catalog_warm.rs"),
];

const tags = {
  "cockpit-graphite": "Original",
  "obsidian-oled": "OLED",
  "github-dimmed": "Suave 8h+",
  "tokyo-night": "Favorito",
  "tokyo-storm": "Cian",
  "catppuccin-mocha": "Mauve",
  "one-dark-pro": "Clásico",
  "dracula": "Vibrante",
  "nord": "Ártico",
  "gruvbox-dark": "Retro",
  "kanagawa-wave": "Editorial",
  "rose-pine": "Elegante",
  "everforest-dark": "Anti-fatiga",
  "ayu-mirage": "Ámbar",
  "monokai-pro": "Clásico",
  "paper-light": "Claro base",
  "tokyo-day": "Claro técnico",
  "catppuccin-latte": "Claro pastel"
};

const hues = new Map([...fs.readFileSync(path.join(repo, "crates/ui/src/theme/presets.rs"), "utf8")
  .matchAll(/const (\w+): u32 = (0x[\da-fA-F]{6});/g)].map(([, key, value]) => [key, value]));

function resolveHues(src) {
  return src.replace(/signature_hues::(\w+)/g, (_, key) => {
    if (!hues.has(key)) throw new Error("Unknown theme colour " + key);
    return hues.get(key);
  });
}

function parseThemeBlocks(src) {
  src = resolveHues(src);
  const blocks = [];
  const re = /&ThemeSpec\s*\{([\s\S]*?)\n\s*\}/g;
  let m;
  while ((m = re.exec(src)) !== null) {
    const body = m[1];
    const strField = (k) => {
      const r = new RegExp(`\\b${k}:\\s*"([^"]*)"`);
      const hit = body.match(r);
      return hit ? hit[1] : "";
    };
    const boolField = (k) => {
      const r = new RegExp(`\\b${k}:\\s*(true|false)`);
      const hit = body.match(r);
      return hit ? hit[1] === "true" : true;
    };
    const hexField = (k) => {
      const r = new RegExp(`\\b${k}:\\s*0x([0-9a-fA-F]{6})`);
      const hit = body.match(r);
      return hit ? `#${hit[1].toLowerCase()}` : "#18181c";
    };
    const catMatch = body.match(/\bcategory:\s*ThemeCategory::(\w+)/);
    const id = strField("id");
    if (!id) continue;
    blocks.push({
      id,
      name: strField("name"),
      short_name: strField("short_name"),
      category: catMatch ? catMatch[1].toLowerCase() : "neutral",
      is_dark: boolField("is_dark"),
      tag: tags[id] ?? "De la suite",
      sidebar: hexField("sidebar"),
      sidebar_border: hexField("sidebar_border"),
      sidebar_accent: hexField("sidebar_accent"),
      bg: hexField("bg"),
      card: hexField("card"),
      secondary: hexField("secondary"),
      border: hexField("border"),
      fg: hexField("fg"),
      muted: hexField("muted"),
      primary: hexField("primary"),
      primary_fg: hexField("primary_fg"),
      ok: hexField("ok"),
      warn: hexField("warn"),
      err: hexField("err"),
      sel: hexField("sel"),
    });
  }
  return blocks;
}

const order = [
  "suite-cockpit",
  "suite-cluster",
  "suite-kepler",
  "suite-tess",
  "suite-obliterate",
  "cockpit-graphite",
  "obsidian-oled",
  "github-dimmed",
  "tokyo-night",
  "tokyo-storm",
  "catppuccin-mocha",
  "one-dark-pro",
  "dracula",
  "nord",
  "gruvbox-dark",
  "kanagawa-wave",
  "rose-pine",
  "everforest-dark",
  "ayu-mirage",
  "monokai-pro",
  "paper-light",
  "tokyo-day",
  "catppuccin-latte",
];

const all = sources.flatMap((file) => parseThemeBlocks(fs.readFileSync(file, "utf8")));
all.sort((a, b) => {
  const ia = order.indexOf(a.id);
  const ib = order.indexOf(b.id);
  return (ia === -1 ? 999 : ia) - (ib === -1 ? 999 : ib);
});

const outPath = path.join(repo, "web/theme-tokens.json");
fs.writeFileSync(
  outPath,
  JSON.stringify({ generated_from: "crates/ui/src/theme/", count: all.length, themes: all }, null, 2) + "\n",
);
console.log(`Exported ${all.length} real Cockpit themes -> ${outPath}`);
