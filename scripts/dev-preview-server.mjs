#!/usr/bin/env node
/**
 * Servidor local de vista previa para Cockpit (puerto 3000).
 * Sirve la web de descarga + mockup fiel (`web/`) en `/`,
 * un Observatorio ficticio (`web/observatory.html`) en `/observatory`
 * y `/health` en JSON sin dependencias externas de npm.
 */

import http from "node:http";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { buildSite, output } from "./build-site.mjs";
import {
  summarizeStallsJsonl,
  summarizeTelemetryJsonl,
  summarizeUsageJsonl,
} from "../web/performance_logic.mjs";

buildSite();
const REAL_WEB_DIR = fs.realpathSync(output);
const OBSERVATORY_HTML = path.join(REAL_WEB_DIR, "observatory.html");
const PERFORMANCE_HTML = path.join(REAL_WEB_DIR, "performance.html");
const PORT = Number(process.env.PORT || 3000);
const HOST = "127.0.0.1";

function cockpitDataDir() {
  if (process.platform === "win32") {
    return path.join(process.env.LOCALAPPDATA || path.join(os.homedir(), "AppData", "Local"), "agent-orchestrator");
  }
  if (process.platform === "darwin") {
    return path.join(os.homedir(), "Library", "Application Support", "agent-orchestrator");
  }
  return path.join(process.env.XDG_STATE_HOME || path.join(os.homedir(), ".local", "state"), "agent-orchestrator");
}

function readTailText(filePath, maxBytes = 12 * 1024 * 1024) {
  try {
    const st = fs.statSync(filePath);
    if (!st.isFile() || st.size === 0) return { text: "", bytes: 0 };
    if (st.size <= maxBytes) {
      return { text: fs.readFileSync(filePath, "utf8"), bytes: st.size };
    }
    const fd = fs.openSync(filePath, "r");
    try {
      const buf = Buffer.alloc(maxBytes);
      fs.readSync(fd, buf, 0, maxBytes, st.size - maxBytes);
      const raw = buf.toString("utf8");
      const firstNl = raw.indexOf("\n");
      return { text: firstNl >= 0 ? raw.slice(firstNl + 1) : raw, bytes: st.size };
    } finally {
      fs.closeSync(fd);
    }
  } catch {
    return { text: "", bytes: 0 };
  }
}

function dirFootprint(dirPath, maxDepth = 2) {
  let bytes = 0;
  let files = 0;
  function walk(cur, depth) {
    if (depth > maxDepth) return;
    let entries;
    try {
      entries = fs.readdirSync(cur, { withFileTypes: true });
    } catch {
      return;
    }
    for (const ent of entries) {
      const full = path.join(cur, ent.name);
      if (ent.isFile()) {
        files += 1;
        try {
          bytes += fs.statSync(full).size;
        } catch {
          // Ignore transient files.
        }
      } else if (ent.isDirectory()) {
        walk(full, depth + 1);
      }
    }
  }
  walk(dirPath, 0);
  return { bytes, files };
}

function collectLocalMetrics() {
  const dir = cockpitDataDir();
  if (!fs.existsSync(dir)) return { ok: false, error: "Cockpit data directory not found" };

  let resources = null;
  try {
    const resRaw = fs.readFileSync(path.join(dir, "resources.json"), "utf8");
    resources = JSON.parse(resRaw);
  } catch {
    // Optional file.
  }

  const usageFile = readTailText(path.join(dir, "usage_events.jsonl"));
  const telemetryFile = readTailText(path.join(dir, "telemetry.jsonl"));
  const stallsFile = readTailText(path.join(dir, "ui_stalls.jsonl"));

  const disk = {};
  for (const name of ["workspace.db", "workspace.db-wal", "usage_events.jsonl", "telemetry.jsonl", "ui_stalls.jsonl"]) {
    try {
      const st = fs.statSync(path.join(dir, name));
      if (st.isFile()) disk[name] = { bytes: st.size };
    } catch {
      // Optional file.
    }
  }
  disk["updates/"] = dirFootprint(path.join(dir, "updates"));
  disk["bg_delegates/"] = dirFootprint(path.join(dir, "bg_delegates"));

  return {
    ok: true,
    generatedAt: Date.now(),
    dataDir: path.basename(dir),
    resources,
    usage: usageFile.text ? summarizeUsageJsonl(usageFile.text) : null,
    telemetry: telemetryFile.text ? summarizeTelemetryJsonl(telemetryFile.text) : null,
    stalls: stallsFile.text ? summarizeStallsJsonl(stallsFile.text) : { total: 0, last24h: 0, maxStallMs: 0, recent: [] },
    disk,
  };
}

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
  ".txt": "text/plain; charset=utf-8",
  ".xml": "application/xml; charset=utf-8",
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

  if (urlPath === "/api/local-metrics") {
    const payload = collectLocalMetrics();
    res.writeHead(payload.ok ? 200 : 404, {
      "Content-Type": "application/json; charset=utf-8",
      "Cache-Control": "no-store",
    });
    res.end(JSON.stringify(payload));
    return;
  }

  if (urlPath === "/observatory" || urlPath === "/observatory/") {
    if (fs.existsSync(OBSERVATORY_HTML)) {
      serveFile(req, res, OBSERVATORY_HTML);
      return;
    }
  }

  if (urlPath === "/performance" || urlPath === "/performance/") {
    if (fs.existsSync(PERFORMANCE_HTML)) {
      serveFile(req, res, PERFORMANCE_HTML);
      return;
    }
  }

  if (urlPath.endsWith("/")) urlPath += "index.html";
  const rel = urlPath.replace(/^\/+/, "");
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

  res.writeHead(404, { "Content-Type": "text/html; charset=utf-8" });
  res.end(fs.readFileSync(path.join(REAL_WEB_DIR, "404.html")));
});

server.listen(PORT, HOST, () => {
  console.log(`Cockpit web & showcase server listening on http://${HOST}:${PORT}`);
});
