// Cockpit Zero-Third-Party 4G Relay (Cloudflare Worker, $0 free tier: 100k req/day)
// Deploy once: cd scripts/relay-worker && npx wrangler deploy
// Routes phone/laptop 4G HTTPS requests -> Desktop PC outbound tunnel with zero port-forwarding or third-party VPN.
// Supports BOTH WebSocket (/tunnel/<node_id>) and HTTP Long-Poll (/tunnel-poll + /tunnel-reply)
// with per-node secret pinning, edge anti-CSRF, per-IP OTP rate limiting, and anti-SSRF validation.

const MAX_BODY_BYTES = 4_500_000;
const PAIR_WINDOW_MS = 15 * 60 * 1000;
const PAIR_MAX_FAILS = 6;
const ALLOWED_FORWARD_PATHS = new Set([
  "/",
  "/v1/mesh",
  "/v1/pair",
  "/v1/state",
  "/v1/hello",
  "/v1/prompt",
  "/v1/steer",
  "/v1/stop",
  "/v1/diff",
  "/v1/attachment",
  "/v1/peers",
  "/v1/stats",
  "/v1/sync/pull",
  "/v1/sync/push",
  "/v1/device/pending",
  "/v1/device/request",
  "/v1/device/respond",
  "/v1/device/responses",
  "/v1/push/register",
  "/v1/peer-link/propose",
  "/v1/peer-link/exchange",
]);

function isPublicHttpsWebhook(raw) {
  if (!raw || typeof raw !== "string") return false;
  try {
    const u = new URL(raw.trim());
    if (u.protocol !== "https:" || u.username || u.password) return false;
    const h = u.hostname.toLowerCase();
    if (!h || h === "localhost" || h.endsWith(".local") || h.endsWith(".internal") || h.endsWith(".localhost")) {
      return false;
    }
    if (/^\d+\.\d+\.\d+\.\d+$/.test(h)) {
      const [a, b] = h.split(".").map(Number);
      if (a === 10 || a === 127 || a === 0 || (a === 169 && b === 254) || (a === 192 && b === 168) || (a === 172 && b >= 16 && b <= 31) || (a === 100 && b >= 64 && b <= 127)) {
        return false;
      }
    }
    if (h.startsWith("[") || h.includes(":")) return false;
    return h.includes(".");
  } catch {
    return false;
  }
}

function isAllowedBrowserOrigin(request, url, forwardPath) {
  const sfs = request.headers.get("sec-fetch-site");
  if (sfs) {
    const low = sfs.trim().toLowerCase();
    const ok = low === "same-origin" || (low === "none" && request.method === "GET" && forwardPath === "/");
    if (!ok) return false;
  }
  const orig = request.headers.get("origin");
  if (orig && orig.trim().toLowerCase() !== url.origin.toLowerCase()) {
    return false;
  }
  return true;
}

function jsonReply(data, status = 200) {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "cache-control": "no-store",
      "x-content-type-options": "nosniff",
      "x-frame-options": "DENY",
      "referrer-policy": "no-referrer",
      "strict-transport-security": "max-age=31536000; includeSubDomains",
    },
  });
}

export class RelayRoom {
  constructor(state, env) {
    this.state = state;
    this.env = env;
    this.pcSocket = null;
    this.pollWaiter = null;
    this.queuedRequests = [];
    this.pending = new Map();
    this.pairFailsByIp = new Map();
    this.lastSeen = 0;
  }

  async verifyOrPinSecret(request) {
    const provided = (request.headers.get("x-cockpit-secret") || "").trim();
    if (provided.length < 32 || provided.length > 256) return false;
    if (this.env && this.env.RELAY_SECRET) {
      const globalSecret = String(this.env.RELAY_SECRET);
      if (provided.length !== globalSecret.length) return false;
      let gdiff = 0;
      for (let i = 0; i < globalSecret.length; i++) {
        gdiff |= globalSecret.charCodeAt(i) ^ provided.charCodeAt(i);
      }
      if (gdiff !== 0) return false;
    }
    const stored = await this.state.storage.get("node_secret");
    if (!stored) {
      await this.state.storage.put("node_secret", provided);
      return true;
    }
    if (stored.length !== provided.length) return false;
    let diff = 0;
    for (let i = 0; i < stored.length; i++) {
      diff |= stored.charCodeAt(i) ^ provided.charCodeAt(i);
    }
    return diff === 0;
  }

  dispatchToDesktop(envelope) {
    if (this.pcSocket) {
      this.pcSocket.send(JSON.stringify(envelope));
      return true;
    }
    if (this.pollWaiter) {
      const waiter = this.pollWaiter;
      this.pollWaiter = null;
      waiter.resolve(envelope);
      return true;
    }
    // Desktop is in between long-poll cycles (within 35s heartbeat window): queue briefly.
    if (Date.now() - this.lastSeen < 35000 && this.queuedRequests.length < 16) {
      this.queuedRequests.push(envelope);
      return true;
    }
    return false;
  }

  async fetch(request) {
    const url = new URL(request.url);

    // 1a. Desktop PC outbound WebSocket tunnel: wss://<worker>/tunnel/<node_id>
    if (url.pathname.startsWith("/tunnel/")) {
      if (!(await this.verifyOrPinSecret(request))) {
        return new Response(JSON.stringify({ error: "invalid tunnel secret" }), {
          status: 403,
          headers: { "content-type": "application/json" },
        });
      }
      if (request.headers.get("Upgrade") !== "websocket") {
        return new Response("Expected WebSocket", { status: 426 });
      }
      const pair = new WebSocketPair();
      const [client, server] = Object.values(pair);
      server.accept();
      if (this.pcSocket) {
        try { this.pcSocket.close(1000, "replaced"); } catch {}
      }
      this.pcSocket = server;
      this.lastSeen = Date.now();
      server.addEventListener("message", (evt) => {
        try {
          const msg = JSON.parse(evt.data);
          const resolver = this.pending.get(msg.req_id);
          if (resolver) {
            this.pending.delete(msg.req_id);
            resolver(msg);
          }
        } catch {}
      });
      server.addEventListener("close", () => {
        if (this.pcSocket === server) this.pcSocket = null;
      });
      return new Response(null, { status: 101, webSocket: client });
    }

    // 1b. Desktop PC outbound HTTP Long-Poll tunnel: GET /tunnel-poll/<node_id>
    if (url.pathname.startsWith("/tunnel-poll/")) {
      if (!(await this.verifyOrPinSecret(request))) {
        return new Response(JSON.stringify({ error: "invalid tunnel secret" }), {
          status: 403,
          headers: { "content-type": "application/json" },
        });
      }
      this.lastSeen = Date.now();
      if (this.queuedRequests.length > 0) {
        const next = this.queuedRequests.shift();
        return new Response(JSON.stringify(next), {
          status: 200,
          headers: { "content-type": "application/json", "cache-control": "no-store" },
        });
      }
      if (this.pollWaiter) {
        try { this.pollWaiter.resolve(null); } catch {}
        this.pollWaiter = null;
      }
      const req = await new Promise((resolve) => {
        const timer = setTimeout(() => {
          if (this.pollWaiter && this.pollWaiter.resolve === resolve) {
            this.pollWaiter = null;
          }
          resolve(null);
        }, 22000);
        this.pollWaiter = {
          resolve: (val) => {
            clearTimeout(timer);
            resolve(val);
          },
        };
      });
      this.lastSeen = Date.now();
      if (!req) {
        return new Response("", { status: 204 });
      }
      return new Response(JSON.stringify(req), {
        status: 200,
        headers: { "content-type": "application/json", "cache-control": "no-store" },
      });
    }

    // 1c. Desktop PC posts tunnel response: POST /tunnel-reply/<node_id>
    if (url.pathname.startsWith("/tunnel-reply/")) {
      if (!(await this.verifyOrPinSecret(request))) {
        return new Response(JSON.stringify({ error: "invalid tunnel secret" }), {
          status: 403,
          headers: { "content-type": "application/json" },
        });
      }
      this.lastSeen = Date.now();
      try {
        const msg = await request.json();
        const resolver = this.pending.get(msg.req_id);
        if (resolver) {
          this.pending.delete(msg.req_id);
          resolver(msg);
        }
        return new Response(JSON.stringify({ ok: true }), {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      } catch {
        return new Response(JSON.stringify({ error: "bad reply json" }), {
          status: 400,
          headers: { "content-type": "application/json" },
        });
      }
    }

    // 1d. Register mobile push target (Android/iOS webhook/token) for background alerts
    if (url.pathname.startsWith("/push-register/")) {
      if (!(await this.verifyOrPinSecret(request))) {
        return new Response(JSON.stringify({ error: "invalid tunnel secret" }), {
          status: 403,
          headers: { "content-type": "application/json" },
        });
      }
      try {
        const reg = await request.json();
        const existing = (await this.state.storage.get("push_targets")) || [];
        const filtered = existing.filter((x) => x.device_id !== reg.device_id);
        const rawHook = String(reg.webhook_url || "").trim().slice(0, 512);
        const safeHook = rawHook && isPublicHttpsWebhook(rawHook) ? rawHook : "";
        filtered.push({
          device_id: String(reg.device_id || "").slice(0, 80),
          platform: String(reg.platform || "mobile").slice(0, 24),
          push_token: String(reg.push_token || "").slice(0, 512),
          webhook_url: safeHook,
          updated_at: Date.now(),
        });
        await this.state.storage.put("push_targets", filtered.slice(-12));
        return new Response(JSON.stringify({ ok: true, count: filtered.length }), {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      } catch {
        return new Response(JSON.stringify({ error: "bad push registration json" }), {
          status: 400,
          headers: { "content-type": "application/json" },
        });
      }
    }

    // 1e. Desktop triggers mobile push notification (approval needed / long run finished)
    if (url.pathname.startsWith("/push-notify/")) {
      if (!(await this.verifyOrPinSecret(request))) {
        return new Response(JSON.stringify({ error: "invalid tunnel secret" }), {
          status: 403,
          headers: { "content-type": "application/json" },
        });
      }
      try {
        const evt = await request.json();
        const targets = (await this.state.storage.get("push_targets")) || [];
        let delivered = 0;
        for (const t of targets) {
          if (t.webhook_url && isPublicHttpsWebhook(t.webhook_url)) {
            try {
              await fetch(t.webhook_url, {
                method: "POST",
                redirect: "manual",
                headers: { "content-type": "application/json" },
                body: JSON.stringify({
                  title: evt.title || "Cockpit",
                  body: evt.body || "",
                  kind: evt.kind || "info",
                  platform: t.platform,
                }),
              });
              delivered++;
            } catch {}
          }
        }
        return new Response(JSON.stringify({ ok: true, delivered, targets: targets.length }), {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      } catch {
        return new Response(JSON.stringify({ error: "bad push notify json" }), {
          status: 400,
          headers: { "content-type": "application/json" },
        });
      }
    }

    // 2. Android / Laptop / Web client sends blind E2EE (/v1/mesh) or HTTPS request to /n/<node_id>/...
    const rawSubPath = url.pathname.replace(/^\/n\/[^/]+/, "");
    if (request.method === "GET" && rawSubPath === "") {
      return Response.redirect(`${url.origin}${url.pathname}/`, 302);
    }
    const cleanSubPath = rawSubPath || "/";
    if (cleanSubPath.includes("..") || cleanSubPath.includes("\\") || !ALLOWED_FORWARD_PATHS.has(cleanSubPath)) {
      return jsonReply({ error: "ruta no permitida" }, 404);
    }
    if (!isAllowedBrowserOrigin(request, url, cleanSubPath)) {
      return jsonReply({ error: "cross-origin request blocked" }, 403);
    }
    const forwardPath = cleanSubPath + url.search;
    const isBlindMesh = cleanSubPath === "/v1/mesh";
    // Optional strict zero-knowledge mode: set STRICT_E2EE="1" in wrangler.toml to block plaintext /v1/* routes.
    if (
      this.env &&
      this.env.STRICT_E2EE === "1" &&
      !isBlindMesh &&
      cleanSubPath !== "/v1/pair"
    ) {
      return jsonReply({ error: "Cockpit Mesh requiere cifrado E2EE (/v1/mesh)" }, 426);
    }
    const clientIp = request.headers.get("cf-connecting-ip") || "unknown";
    if (cleanSubPath === "/v1/pair" && request.method === "POST") {
      const nowMs = Date.now();
      const rec = this.pairFailsByIp.get(clientIp);
      if (rec && rec.until > nowMs && rec.fails >= PAIR_MAX_FAILS) {
        return jsonReply({ error: "Demasiados intentos fallidos. Espera 15 minutos." }, 429);
      }
      if (rec && rec.until <= nowMs) {
        this.pairFailsByIp.delete(clientIp);
      }
    }
    const contentLen = Number(request.headers.get("content-length") || "0");
    if (contentLen > MAX_BODY_BYTES) {
      return jsonReply({ error: "payload demasiado grande" }, 413);
    }
    const bodyText = request.method === "GET" || request.method === "HEAD" ? "" : await request.text();
    if (bodyText.length > MAX_BODY_BYTES) {
      return jsonReply({ error: "payload demasiado grande" }, 413);
    }
    const reqId = crypto.randomUUID();
    const headers = {};
    for (const [k, v] of request.headers.entries()) {
      const low = k.toLowerCase();
      // Blind E2EE envelopes carry auth inside AES-256-GCM ciphertext; never forward Bearer tokens in headers.
      if (isBlindMesh) {
        if (low === "content-type") headers[low] = v;
      } else if (low === "authorization" || low === "content-type" || low === "if-none-match") {
        headers[low] = v;
      }
    }

    const envelope = {
      req_id: reqId,
      method: request.method,
      path: forwardPath || "/",
      headers,
      body: bodyText,
    };

    const responsePromise = new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(reqId);
        reject(new Error("timeout"));
      }, 16000);
      this.pending.set(reqId, (msg) => {
        clearTimeout(timer);
        resolve(msg);
      });
    });

    if (!this.dispatchToDesktop(envelope)) {
      this.pending.delete(reqId);
      return jsonReply({ error: "PC offline en Cockpit Mesh" }, 503);
    }

    try {
      const res = await responsePromise;
      const status = res.status || 200;
      if (cleanSubPath === "/v1/pair" && request.method === "POST") {
        if (status === 200) {
          this.pairFailsByIp.delete(clientIp);
        } else if (status === 403 || status === 429) {
          const prev = this.pairFailsByIp.get(clientIp);
          const fails = (prev && prev.until > Date.now() ? prev.fails : 0) + 1;
          this.pairFailsByIp.set(clientIp, { fails, until: Date.now() + PAIR_WINDOW_MS });
          if (this.pairFailsByIp.size > 512) {
            const nowMs = Date.now();
            for (const [k, v] of this.pairFailsByIp.entries()) {
              if (v.until <= nowMs) this.pairFailsByIp.delete(k);
            }
          }
        }
      }
      const outHeaders = new Headers(res.headers || {});
      outHeaders.set("cache-control", "no-store");
      outHeaders.set("x-content-type-options", "nosniff");
      outHeaders.set("x-frame-options", "DENY");
      outHeaders.set("referrer-policy", "no-referrer");
      outHeaders.set("strict-transport-security", "max-age=31536000; includeSubDomains");
      if (cleanSubPath === "/") {
        outHeaders.set(
          "content-security-policy",
          "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'",
        );
      }
      if (isBlindMesh) outHeaders.set("x-cockpit-mesh", "e2ee-v1");
      const bytes = res.body_b64
        ? Uint8Array.from(atob(res.body_b64), (c) => c.charCodeAt(0))
        : (res.body || "");
      return new Response(status === 304 ? null : bytes, { status, headers: outHeaders });
    } catch {
      return jsonReply({ error: "PC no respondió a tiempo" }, 504);
    }
  }
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const match = url.pathname.match(/^\/(?:tunnel|tunnel-poll|tunnel-reply|push-register|push-notify|n)\/([a-zA-Z0-9_-]{8,64})(?:\/|$)/);
    if (!match) {
      return jsonReply({ ok: true, service: "cockpit-relay" });
    }
    const nodeId = match[1];
    if (env && env.ALLOWED_NODES) {
      const allowed = String(env.ALLOWED_NODES)
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      if (allowed.length > 0 && !allowed.includes(nodeId)) {
        return jsonReply({ error: "node not authorized on this relay" }, 403);
      }
    }
    const id = env.RELAY_ROOMS.idFromName(nodeId);
    const stub = env.RELAY_ROOMS.get(id);
    return stub.fetch(request);
  },
};
