#!/usr/bin/env node
/**
 * Servidor local de vista previa para Cockpit (puerto 3000).
 * Sirve la web de descarga + mockup fiel (`web/`) en `/`,
 * un Observatorio ficticio (`web/observatory.html`) en `/observatory`
 * y `/health` en JSON sin dependencias externas de npm.
 */

import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT_DIR = path.resolve(__dirname, "..");
const WEB_DIR = path.join(ROOT_DIR, "web");
const REAL_WEB_DIR = fs.realpathSync(WEB_DIR);
const OBSERVATORY_HTML = path.join(REAL_WEB_DIR, "observatory.html");
const PORT = Number(process.env.PORT || 3000);
const HOST = "127.0.0.1";

const MIME_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".webp": "image/webp",
  ".woff2": "font/woff2",
  ".mp4": "video/mp4",
  ".webm": "video/webm",
  ".md": "text/plain; charset=utf-8",
};

function serveFile(req, res, filePath) {
  let stat;
  try {
    stat = fs.statSync(filePath);
    if (!stat.isFile()) {
      res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
      res.end("Not Found");
      return;
    }
  } catch (err) {
    const code = err && err.code === "ENOENT" ? 404 : 500;
    res.writeHead(code, { "Content-Type": "text/plain; charset=utf-8" });
    res.end(code === 404 ? "Not Found" : "Internal Server Error");
    return;
  }

  const ext = path.extname(filePath).toLowerCase();
  const mime = MIME_TYPES[ext] || "application/octet-stream";
  const range = req.headers.range;
  if (range && (ext === ".mp4" || ext === ".webm")) {
    const match = /^bytes=(\d*)-(\d*)$/.exec(range.trim());
    if (match && (match[1] !== "" || match[2] !== "")) {
      let start;
      let end;
      if (match[1] === "") {
        // Suffix byte range: `bytes=-N` means last N bytes.
        const suffixLen = Number(match[2]);
        if (!Number.isFinite(suffixLen) || suffixLen <= 0 || stat.size === 0) {
          res.writeHead(416, { "Content-Range": `bytes */${stat.size}` });
          res.end();
          return;
        }
        start = Math.max(0, stat.size - suffixLen);
        end = stat.size - 1;
      } else {
        start = Number(match[1]);
        end = match[2] !== "" ? Math.min(Number(match[2]), stat.size - 1) : stat.size - 1;
      }
      if (!Number.isFinite(start) || !Number.isFinite(end) || start > end || start >= stat.size) {
        res.writeHead(416, { "Content-Range": `bytes */${stat.size}` });
        res.end();
        return;
      }
      const stream = fs.createReadStream(filePath, { start, end });
      stream.on("error", () => {
        if (!res.headersSent) {
          res.writeHead(500, { "Content-Type": "text/plain; charset=utf-8" });
        }
        res.end("Internal Server Error");
      });
      res.writeHead(206, {
        "Content-Type": mime,
        "Accept-Ranges": "bytes",
        "Content-Range": `bytes ${start}-${end}/${stat.size}`,
        "Content-Length": end - start + 1,
      });
      stream.pipe(res);
      return;
    }
  }
  const stream = fs.createReadStream(filePath);
  stream.on("error", () => {
    if (!res.headersSent) {
      res.writeHead(500, { "Content-Type": "text/plain; charset=utf-8" });
    }
    res.end("Internal Server Error");
  });
  res.writeHead(200, {
    "Content-Type": mime,
    "Accept-Ranges": "bytes",
    "Content-Length": stat.size,
  });
  stream.pipe(res);
}

const server = http.createServer((req, res) => {
  let urlPath;
  try {
    urlPath = decodeURIComponent((req.url || "/").split("?")[0]);
  } catch {
    res.writeHead(400, { "Content-Type": "text/plain; charset=utf-8" });
    res.end("Bad Request");
    return;
  }

  if (urlPath === "/health") {
    res.writeHead(200, { "Content-Type": "application/json; charset=utf-8" });
    res.end(JSON.stringify({ ok: true, service: "cockpit-web", port: PORT }));
    return;
  }

  if (urlPath === "/observatory" || urlPath === "/observatory/") {
    if (fs.existsSync(OBSERVATORY_HTML)) {
      serveFile(req, res, OBSERVATORY_HTML);
      return;
    }
  }

  const rel = urlPath === "/" ? "index.html" : urlPath.replace(/^\/+/, "");
  const webCandidate = path.resolve(REAL_WEB_DIR, rel);
  if (webCandidate.startsWith(REAL_WEB_DIR + path.sep)) {
    try {
      const resolvedPath = fs.realpathSync(webCandidate);
      if (
        resolvedPath.startsWith(REAL_WEB_DIR + path.sep) &&
        fs.statSync(resolvedPath).isFile()
      ) {
        serveFile(req, res, resolvedPath);
        return;
      }
    } catch {
      // Missing or unreadable target falls through to 404.
    }
  }

  res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
  res.end("Not Found");
});

server.listen(PORT, HOST, () => {
  console.log(`Cockpit web & showcase server listening on http://${HOST}:${PORT}`);
});
