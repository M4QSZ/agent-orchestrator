#!/usr/bin/env node
/**
 * Servidor local de vista previa para Cockpit (puerto 3000).
 * Sirve la web de descarga + mockup fiel (`web/`) en `/`,
 * el Observatorio de Telemetría (`docs/cockpit-observatory.html`) en `/observatory`
 * y `/health` en JSON sin dependencias externas de npm.
 */

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT_DIR = path.resolve(__dirname, "..");
const WEB_DIR = path.join(ROOT_DIR, "web");
const DOCS_DIR = path.join(ROOT_DIR, "docs");
const OBSERVATORY_HTML = path.join(DOCS_DIR, "cockpit-observatory.html");
const PORT = Number(process.env.PORT || 3000);
const HOST = "0.0.0.0";

const MIME_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".md": "text/plain; charset=utf-8",
};

function serveFile(res, filePath) {
  const ext = path.extname(filePath).toLowerCase();
  res.writeHead(200, { "Content-Type": MIME_TYPES[ext] || "application/octet-stream" });
  fs.createReadStream(filePath).pipe(res);
}

const server = http.createServer((req, res) => {
  const urlPath = (req.url || "/").split("?")[0];

  if (urlPath === "/health") {
    res.writeHead(200, { "Content-Type": "application/json; charset=utf-8" });
    res.end(JSON.stringify({ ok: true, service: "cockpit-web", port: PORT }));
    return;
  }

  if (urlPath === "/observatory" || urlPath === "/observatory/") {
    if (fs.existsSync(OBSERVATORY_HTML)) {
      serveFile(res, OBSERVATORY_HTML);
      return;
    }
  }

  const rel = urlPath === "/" ? "index.html" : urlPath.replace(/^\/+/, "");
  const webCandidate = path.resolve(WEB_DIR, rel);
  if (
    webCandidate.startsWith(WEB_DIR + path.sep) &&
    fs.existsSync(webCandidate) &&
    fs.statSync(webCandidate).isFile()
  ) {
    serveFile(res, webCandidate);
    return;
  }

  const docsCandidate = path.resolve(DOCS_DIR, rel);
  if (
    docsCandidate.startsWith(DOCS_DIR + path.sep) &&
    fs.existsSync(docsCandidate) &&
    fs.statSync(docsCandidate).isFile()
  ) {
    serveFile(res, docsCandidate);
    return;
  }

  res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
  res.end("Not Found");
});

server.listen(PORT, HOST, () => {
  console.log(`Cockpit web & showcase server listening on http://${HOST}:${PORT}`);
});
