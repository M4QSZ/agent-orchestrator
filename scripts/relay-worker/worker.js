// Cockpit Zero-Third-Party 4G Relay (Cloudflare Worker + Durable Object WebSocket Hibernation)
// Deploy once: cd scripts/relay-worker && npx wrangler deploy
// Routes phone/laptop 4G HTTPS requests -> Desktop PC outbound tunnel with zero port-forwarding or third-party VPN.
// - Self-hosted mode (no LICENSE_ED25519_PUBLIC_KEY_HEX): free personal relay with per-node secret pinning.
// - Managed Cloud mode (LICENSE_ED25519_PUBLIC_KEY_HEX set): strict paid `ckpt2` Ed25519 verification,
//   periodic revocation & device-slot check against BILLING_URL, WebSocket Hibernation ($0 idle DO cost),
//   per-minute burst protection, and per-tier daily request/bandwidth/push/ephemeral/webhook quotas.

import {
  PAID_RELAY_TIERS,
  RELAY_LIMITS_BY_TIER,
  UPGRADE_URL,
  checkAndConsumeQuota,
  checkMinuteBurst,
  freshDailyCounters,
  utcDayKey,
  verifyPaidRelayLicense,
} from "./relay_logic.mjs";

const MAX_BODY_BYTES = 4_500_000;
const PAIR_WINDOW_MS = 15 * 60 * 1000;
const PAIR_MAX_FAILS = 4;
const LICENSE_RECHECK_SECS = 6 * 3600;
const NEGATIVE_CACHE_SECS = 10 * 60;
const ALLOWED_FORWARD_PATHS = new Set([
  "/",
  "/v1/mesh",
  "/v1/pair",
  "/v1/logout",
  "/v1/state",
  "/v1/events",
  "/v1/hello",
  "/v1/prompt",
  "/v1/steer",
  "/v1/stop",
  "/v1/thread/config",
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
  "/v1/approvals",
  "/v1/approvals/decide",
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

function jsonReply(data, status = 200, extraHeaders = {}) {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      "content-type": "application/json; charset=utf-8",
      "cache-control": "no-store",
      "x-content-type-options": "nosniff",
      "x-frame-options": "DENY",
      "referrer-policy": "no-referrer",
      "strict-transport-security": "max-age=31536000; includeSubDomains",
      ...extraHeaders,
    },
  });
}

function constTimeEq(a, b) {
  if (typeof a !== "string" || typeof b !== "string" || a.length !== b.length || a.length === 0) {
    return false;
  }
  let diff = 0;
  for (let i = 0; i < a.length; i += 1) {
    diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  }
  return diff === 0;
}

async function verifyMetaSignature(rawBytes, sigHeader, appSecret) {
  if (!sigHeader || !sigHeader.startsWith("sha256=") || !appSecret) return false;
  const providedHex = sigHeader.slice(7).trim().toLowerCase();
  if (!/^[0-9a-f]{64}$/.test(providedHex)) return false;
  const enc = new TextEncoder();
  const key = await crypto.subtle.importKey(
    "raw",
    enc.encode(appSecret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const mac = new Uint8Array(await crypto.subtle.sign("HMAC", key, rawBytes));
  const expectedHex = Array.from(mac, (b) => b.toString(16).padStart(2, "0")).join("");
  return constTimeEq(expectedHex, providedHex);
}

async function readBodyLimited(request, maxBytes) {
  const clHeader = request.headers.get("content-length");
  if (clHeader !== null) {
    const cl = Number(clHeader);
    if (Number.isFinite(cl) && cl > maxBytes) {
      return { ok: false, status: 413, error: "payload demasiado grande" };
    }
  }
  if (!request.body) {
    return { ok: true, bytes: new Uint8Array(0) };
  }
  const reader = request.body.getReader();
  const chunks = [];
  let total = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      if (!value) continue;
      total += value.byteLength;
      if (total > maxBytes) {
        try {
          await reader.cancel();
        } catch {}
        return { ok: false, status: 413, error: "payload demasiado grande" };
      }
      chunks.push(value);
    }
  } finally {
    try {
      reader.releaseLock();
    } catch {}
  }
  const out = new Uint8Array(total);
  let offset = 0;
  for (const c of chunks) {
    out.set(c, offset);
    offset += c.byteLength;
  }
  return { ok: true, bytes: out };
}

async function readJsonLimited(request, maxBytes) {
  const res = await readBodyLimited(request, maxBytes);
  if (!res.ok) return res;
  try {
    const text = new TextDecoder().decode(res.bytes);
    return { ok: true, value: JSON.parse(text), byteLength: res.bytes.byteLength };
  } catch {
    return { ok: false, status: 400, error: "invalid json" };
  }
}

async function hashClientIp(clientIp, salt) {
  const enc = new TextEncoder();
  const data = enc.encode(`cockpit-client-ip-v1:${salt}:${clientIp}`);
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", data));
  return Array.from(digest.slice(0, 16), (b) => b.toString(16).padStart(2, "0")).join("");
}

function buildSafeTunnelHeaders(rawHeaders, cleanSubPath, isBlindMesh) {
  const outHeaders = new Headers();
  const lowerMap = new Map();
  if (rawHeaders && typeof rawHeaders === "object") {
    for (const [k, v] of Object.entries(rawHeaders)) {
      if (typeof v === "string") {
        lowerMap.set(k.toLowerCase(), v);
      }
    }
  }
  const rawCt = (lowerMap.get("content-type") || "").trim();
  if (cleanSubPath === "/") {
    outHeaders.set("content-type", "text/html; charset=utf-8");
    outHeaders.set(
      "content-security-policy",
      "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'",
    );
  } else {
    const lowCt = rawCt.toLowerCase();
    const isDangerousHtmlOrSvg =
      lowCt.includes("text/html") ||
      lowCt.includes("application/xhtml") ||
      lowCt.includes("image/svg+xml");
    if (!rawCt || isDangerousHtmlOrSvg) {
      outHeaders.set(
        "content-type",
        cleanSubPath === "/v1/attachment"
          ? "application/octet-stream"
          : "text/plain; charset=utf-8",
      );
    } else if (!/[\r\n]/.test(rawCt)) {
      outHeaders.set("content-type", rawCt);
    } else {
      outHeaders.set("content-type", "application/json; charset=utf-8");
    }
    outHeaders.set("content-security-policy", "default-src 'none'; sandbox");
  }
  const etag = lowerMap.get("etag");
  if (etag && etag.length <= 128 && !/[\r\n]/.test(etag)) {
    outHeaders.set("etag", etag);
  }
  const ce = (lowerMap.get("content-encoding") || "").trim().toLowerCase();
  if (ce === "gzip" || ce === "br" || ce === "deflate") {
    outHeaders.set("content-encoding", ce);
  }
  const vary = lowerMap.get("vary");
  if (vary && vary.length <= 128 && !/[\r\n]/.test(vary)) {
    outHeaders.set("vary", vary);
  }
  const retryAfter = lowerMap.get("retry-after");
  if (retryAfter && /^[0-9]{1,8}$/.test(retryAfter.trim())) {
    outHeaders.set("retry-after", retryAfter.trim());
  }
  if (cleanSubPath === "/v1/attachment") {
    const disp = lowerMap.get("content-disposition");
    if (disp && disp.length <= 200 && !/[\r\n]/.test(disp)) {
      outHeaders.set("content-disposition", disp);
    }
  }
  outHeaders.set("cache-control", "no-store");
  outHeaders.set("x-content-type-options", "nosniff");
  outHeaders.set("x-frame-options", "DENY");
  outHeaders.set("referrer-policy", "no-referrer");
  outHeaders.set("strict-transport-security", "max-age=31536000; includeSubDomains");
  if (isBlindMesh) outHeaders.set("x-cockpit-mesh", "e2ee-v1");
  return outHeaders;
}

function extractNodeId(pathname) {
  const m = pathname.match(
    /^\/(?:tunnel|tunnel-poll|tunnel-reply|push-register|push-notify|ephemeral-put|ephemeral|wa-config|wa-webhook|wa-pull|wa-ack|relay-status|n)\/([a-zA-Z0-9_-]{8,64})(?:\/|$)/,
  );
  return m ? m[1] : "";
}

function extractLicenseHeader(request) {
  const direct = (request.headers.get("x-cockpit-license") || "").trim();
  if (direct) return direct;
  const auth = (request.headers.get("authorization") || "").trim();
  if (/^Bearer\s+ckpt2\./i.test(auth)) {
    return auth.replace(/^Bearer\s+/i, "").trim();
  }
  return "";
}

export class RelayRoom {
  constructor(state, env) {
    this.state = state;
    this.env = env;
    this.pollWaiter = null;
    this.queuedRequests = [];
    this.pending = new Map();
    this.pairFailsByIp = new Map();
    this.ephemeralFiles = new Map();
    this.lastSeen = 0;
    this.quotaCache = null;
    this.quotaDirtyCount = 0;
    this.minuteWindow = null;
    this.licenseCacheMem = null;
  }

  isManagedMode() {
    return Boolean(this.env && String(this.env.LICENSE_ED25519_PUBLIC_KEY_HEX || "").trim().length === 64);
  }

  getActiveDesktopSocket() {
    try {
      const sockets = this.state.getWebSockets("desktop");
      if (sockets && sockets.length > 0) {
        return sockets[sockets.length - 1];
      }
    } catch {}
    return null;
  }

  closeAllDesktopSockets(code = 1000, reason = "replaced") {
    try {
      const sockets = this.state.getWebSockets("desktop");
      for (const ws of sockets) {
        try {
          ws.close(code, reason);
        } catch {}
      }
    } catch {}
  }

  async webSocketMessage(ws, message) {
    this.lastSeen = Date.now();
    try {
      const text = typeof message === "string" ? message : new TextDecoder().decode(message);
      if (!text) return;
      const msg = JSON.parse(text);
      if (msg && msg.type === "ping") {
        ws.send(JSON.stringify({ type: "pong", ts: Date.now() }));
        return;
      }
      if (msg && msg.req_id) {
        const resolver = this.pending.get(msg.req_id);
        if (resolver) {
          this.pending.delete(msg.req_id);
          resolver(msg);
        }
      }
    } catch {}
  }

  async webSocketClose(ws, code, reason) {
    try {
      ws.close(code || 1000, reason || "closed");
    } catch {}
  }

  async webSocketError(ws) {
    try {
      ws.close(1011, "error");
    } catch {}
  }

  purgeExpiredEphemeral() {
    const now = Date.now();
    for (const [k, v] of this.ephemeralFiles.entries()) {
      if (!v || v.expiresAt <= now || v.remaining <= 0) {
        this.ephemeralFiles.delete(k);
      }
    }
  }

  async verifyOrPinSecret(request) {
    const provided = (request.headers.get("x-cockpit-secret") || "").trim();
    if (provided.length < 32 || provided.length > 256) return false;
    if (this.env && this.env.RELAY_SECRET) {
      const globalSecret = String(this.env.RELAY_SECRET);
      if (!constTimeEq(globalSecret, provided)) return false;
    }
    const stored = await this.state.storage.get("node_secret");
    if (!stored) {
      await this.state.storage.put("node_secret", provided);
      return true;
    }
    return constTimeEq(stored, provided);
  }

  /**
   * Authenticates desktop PC requests without allowing unauthenticated room squatting:
   * - Validates secret syntax + optional global RELAY_SECRET + already-pinned node_secret first.
   * - Runs verifyManagedDesktopAccess() BEFORE verifyOrPinSecret() ever pins a new node_secret!
   */
  async authenticateDesktop(request, nodeId) {
    const provided = (request.headers.get("x-cockpit-secret") || "").trim();
    if (provided.length < 32 || provided.length > 256) {
      return { ok: false, status: 403, error: "invalid tunnel secret" };
    }
    if (this.env && this.env.RELAY_SECRET) {
      const globalSecret = String(this.env.RELAY_SECRET);
      if (!constTimeEq(globalSecret, provided)) {
        return { ok: false, status: 403, error: "invalid tunnel secret" };
      }
    }
    const existingSecret = await this.state.storage.get("node_secret");
    if (existingSecret && !constTimeEq(existingSecret, provided)) {
      return { ok: false, status: 403, error: "invalid tunnel secret" };
    }
    const lic = await this.verifyManagedDesktopAccess(request, nodeId);
    if (!lic.ok) {
      return lic;
    }
    if (!(await this.verifyOrPinSecret(request))) {
      return { ok: false, status: 403, error: "invalid tunnel secret" };
    }
    return lic;
  }

  async getCachedLicense() {
    if (this.licenseCacheMem) return this.licenseCacheMem;
    const stored = await this.state.storage.get("license_cache");
    if (stored) this.licenseCacheMem = stored;
    return stored || null;
  }

  async setCachedLicense(entry) {
    this.licenseCacheMem = entry;
    await this.state.storage.put("license_cache", entry);
  }

  /**
   * Enforces paid `ckpt2` Ed25519 verification + periodic online revocation/device-slot check
   * when LICENSE_ED25519_PUBLIC_KEY_HEX is configured (Managed Cloud mode).
   */
  async verifyManagedDesktopAccess(request, nodeId) {
    if (!this.isManagedMode()) {
      return { ok: true, managed: false, tier: "self_host", limits: null };
    }
    const pubHex = String(this.env.LICENSE_ED25519_PUBLIC_KEY_HEX || "").trim();
    const rawToken = extractLicenseHeader(request);
    const nowSec = Math.floor(Date.now() / 1000);
    const edge = await verifyPaidRelayLicense(rawToken, pubHex, nowSec);
    if (!edge.ok) {
      return edge;
    }

    const billingBase = String(this.env.BILLING_URL || "").trim().replace(/\/+$/, "");
    const cached = await this.getCachedLicense();
    const sameLic = cached && cached.licId === edge.licId;
    if (sameLic && cached.valid === false && nowSec - cached.verifiedAt < NEGATIVE_CACHE_SECS) {
      return {
        ok: false,
        status: 403,
        error: cached.reason || "License revoked or device limit exceeded.",
        upgrade_url: UPGRADE_URL,
      };
    }

    const needsOnlineCheck =
      Boolean(billingBase) &&
      (!sameLic ||
        cached.valid !== true ||
        nowSec - Number(cached.verifiedAt || 0) >= LICENSE_RECHECK_SECS);

    let activeTier = edge.tier;
    let activeExp = edge.exp;

    if (needsOnlineCheck) {
      const deviceHeader = (request.headers.get("x-cockpit-device-id") || "").trim().slice(0, 80);
      const deviceId = deviceHeader || `relay:${nodeId}`;
      try {
        const res = await fetch(`${billingBase}/v1/licenses/verify`, {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ token: rawToken, device_id: deviceId }),
        });
        const data = await res.json().catch(() => ({}));
        if (res.status === 401 || res.status === 402 || res.status === 403 || data?.valid === false) {
          const reason = String(data?.reason || data?.error || "License rejected by billing server.");
          await this.setCachedLicense({
            licId: edge.licId,
            valid: false,
            reason,
            tier: "free",
            exp: 0,
            verifiedAt: nowSec,
          });
          this.closeAllDesktopSockets(4003, "license_revoked");
          return { ok: false, status: 403, error: reason, upgrade_url: UPGRADE_URL };
        }
        if (res.ok && data?.valid === true) {
          const serverTier = String(data.tier || edge.tier).toLowerCase();
          if (!PAID_RELAY_TIERS.has(serverTier) || !data?.entitlements?.managed_relay) {
            const reason = "Subscription expired or does not include Managed 4G Relay.";
            await this.setCachedLicense({
              licId: edge.licId,
              valid: false,
              reason,
              tier: serverTier,
              exp: 0,
              verifiedAt: nowSec,
            });
            this.closeAllDesktopSockets(4002, "plan_required");
            return { ok: false, status: 402, error: reason, upgrade_url: UPGRADE_URL };
          }
          activeTier = serverTier;
          activeExp = Number(data.expires_at || edge.exp);
          await this.setCachedLicense({
            licId: edge.licId,
            valid: true,
            tier: activeTier,
            exp: activeExp,
            verifiedAt: nowSec,
          });
        }
      } catch {
        // Transient network error to billing server: trust valid cryptographic Ed25519 signature briefly
        // so paying users are never dropped by a momentary blip, but recheck soon.
        await this.setCachedLicense({
          licId: edge.licId,
          valid: true,
          tier: edge.tier,
          exp: edge.exp,
          verifiedAt: nowSec - LICENSE_RECHECK_SECS + 600,
        });
      }
    } else if (sameLic && cached.valid === true) {
      activeTier = PAID_RELAY_TIERS.has(cached.tier) ? cached.tier : edge.tier;
      activeExp = Math.min(edge.exp, Number(cached.exp || edge.exp));
      if (nowSec > activeExp) {
        this.closeAllDesktopSockets(4002, "license_expired");
        return {
          ok: false,
          status: 402,
          error: "Cockpit subscription expired. Renew to keep Managed 4G Relay active.",
          upgrade_url: UPGRADE_URL,
        };
      }
    } else if (!billingBase) {
      await this.setCachedLicense({
        licId: edge.licId,
        valid: true,
        tier: edge.tier,
        exp: edge.exp,
        verifiedAt: nowSec,
      });
    }

    return {
      ok: true,
      managed: true,
      tier: activeTier,
      licId: edge.licId,
      exp: activeExp,
      limits: RELAY_LIMITS_BY_TIER[activeTier] || RELAY_LIMITS_BY_TIER.cloud,
    };
  }

  /**
   * Checks cached room license for inbound mobile (`/n/<node_id>`) & Meta webhook traffic.
   */
  async verifyRoomPaidState() {
    if (!this.isManagedMode()) {
      return { ok: true, managed: false, tier: "self_host", limits: null };
    }
    const cached = await this.getCachedLicense();
    const nowSec = Math.floor(Date.now() / 1000);
    if (!cached || cached.valid !== true || !PAID_RELAY_TIERS.has(cached.tier) || nowSec > Number(cached.exp || 0)) {
      return {
        ok: false,
        status: 402,
        error: "Host PC requires an active Cockpit Cloud/Pro/Teams license for Managed 4G Relay.",
        upgrade_url: UPGRADE_URL,
      };
    }
    return {
      ok: true,
      managed: true,
      tier: cached.tier,
      limits: RELAY_LIMITS_BY_TIER[cached.tier] || RELAY_LIMITS_BY_TIER.cloud,
    };
  }

  async consumeRoomQuota(limits, kind, byteCount = 0, forcePersist = false) {
    if (!limits) return { ok: true, counters: this.quotaCache };
    const nowMs = Date.now();

    if (kind === "forward") {
      const burst = checkMinuteBurst(this.minuteWindow, limits.maxReqPerMin, nowMs);
      this.minuteWindow = burst.window;
      if (!burst.ok) {
        return {
          ok: false,
          status: 429,
          error: `Rate limit exceeded (${limits.maxReqPerMin} req/min). Retry in ${burst.retryAfterSecs}s.`,
          retryAfterSecs: burst.retryAfterSecs,
        };
      }
    }

    if (!this.quotaCache) {
      this.quotaCache = (await this.state.storage.get("quota_daily")) || freshDailyCounters(utcDayKey(nowMs));
    }
    const res = checkAndConsumeQuota(this.quotaCache, limits, kind, byteCount, nowMs);
    if (!res.ok) {
      return {
        ok: false,
        status: 429,
        error: res.reason,
        quota_limit: res.limit,
        quota_used: res.used,
        resets_at_utc: res.resetsAt,
      };
    }
    this.quotaCache = res.counters;
    this.quotaDirtyCount += 1;
    if (forcePersist || res.rolledOver || kind !== "forward" || this.quotaDirtyCount >= 10) {
      this.quotaDirtyCount = 0;
      await this.state.storage.put("quota_daily", this.quotaCache);
    }
    return { ok: true, counters: this.quotaCache };
  }

  dispatchToDesktop(envelope) {
    const ws = this.getActiveDesktopSocket();
    if (ws) {
      try {
        ws.send(JSON.stringify(envelope));
        return true;
      } catch {
        try { ws.close(1011, "send_failed"); } catch {}
      }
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
    const nodeId = extractNodeId(url.pathname);

    // 0. Authenticated Relay status & daily quota inspection: GET /relay-status/<node_id>
    if (url.pathname.startsWith("/relay-status/") && request.method === "GET") {
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      const day = utcDayKey();
      const storedQ = this.quotaCache || (await this.state.storage.get("quota_daily")) || freshDailyCounters(day);
      const counters = storedQ.day === day ? storedQ : freshDailyCounters(day);
      return jsonReply({
        ok: true,
        managed: lic.managed,
        tier: lic.tier,
        ws_connected: Boolean(this.getActiveDesktopSocket()),
        quota: counters,
        limits: lic.limits,
      });
    }

    // 1a. Desktop PC outbound WebSocket tunnel (Hibernation API -> $0 idle cost): wss://<worker>/tunnel/<node_id>
    if (url.pathname.startsWith("/tunnel/")) {
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      if ((request.headers.get("Upgrade") || "").toLowerCase() !== "websocket") {
        return new Response("Expected WebSocket", { status: 426 });
      }
      const pair = new WebSocketPair();
      const [client, server] = Object.values(pair);
      this.closeAllDesktopSockets(1000, "replaced");
      this.state.acceptWebSocket(server, ["desktop"]);
      try {
        server.serializeAttachment({ nodeId, tier: lic.tier, connectedAt: Date.now() });
      } catch {}
      this.lastSeen = Date.now();
      return new Response(null, { status: 101, webSocket: client });
    }

    // 1b. Desktop PC outbound HTTP Long-Poll fallback tunnel: GET /tunnel-poll/<node_id>
    if (url.pathname.startsWith("/tunnel-poll/")) {
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      const q = await this.consumeRoomQuota(lic.limits, "long_poll", 0);
      if (!q.ok) return jsonReply(q, q.status || 429);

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
        let waiter;
        const timer = setTimeout(() => {
          if (this.pollWaiter === waiter) {
            this.pollWaiter = null;
          }
          resolve(null);
        }, 22000);
        waiter = {
          resolve: (val) => {
            clearTimeout(timer);
            if (this.pollWaiter === waiter) {
              this.pollWaiter = null;
            }
            resolve(val);
          },
        };
        this.pollWaiter = waiter;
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
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      this.lastSeen = Date.now();
      const parsed = await readJsonLimited(request, MAX_BODY_BYTES * 2);
      if (!parsed.ok) {
        return jsonReply({ error: parsed.error || "bad reply json" }, parsed.status || 400);
      }
      const msg = parsed.value;
      const resolver = this.pending.get(msg.req_id);
      if (resolver) {
        this.pending.delete(msg.req_id);
        resolver(msg);
      }
      return jsonReply({ ok: true });
    }

    // 1d. Register mobile push target (Android/iOS webhook/token) for background alerts
    if (url.pathname.startsWith("/push-register/")) {
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      const parsed = await readJsonLimited(request, 16_384);
      if (!parsed.ok) {
        return jsonReply({ error: parsed.error || "bad push registration json" }, parsed.status || 400);
      }
      const reg = parsed.value || {};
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
      return jsonReply({ ok: true, count: filtered.length });
    }

    // 1e. Desktop triggers mobile push notification (approval needed / long run finished)
    if (url.pathname.startsWith("/push-notify/")) {
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      const q = await this.consumeRoomQuota(lic.limits, "push", 0, true);
      if (!q.ok) return jsonReply(q, q.status || 429);
      const parsed = await readJsonLimited(request, 32_768);
      if (!parsed.ok) {
        return jsonReply({ error: parsed.error || "bad push notify json" }, parsed.status || 400);
      }
      const evt = parsed.value || {};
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
            delivered += 1;
          } catch {}
        }
      }
      return jsonReply({ ok: true, delivered, targets: targets.length });
    }

    // 1f. Ephemeral 5-min TTL file staging for Canva MCP `import-design-from-url` (1-click upload)
    if (url.pathname.startsWith("/ephemeral-put/") && request.method === "POST") {
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      this.purgeExpiredEphemeral();
      const rawName = (request.headers.get("x-file-name") || "template.pptx").trim();
      const safeName = rawName.replace(/[^a-zA-Z0-9._-]/g, "_").slice(0, 96) || "template.pptx";
      const ext = (safeName.split(".").pop() || "").toLowerCase();
      const mimeMap = {
        pptx: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        svg: "image/svg+xml",
        png: "image/png",
        pdf: "application/pdf",
      };
      const mime = mimeMap[ext];
      if (!mime) {
        return jsonReply({ error: "solo se permiten archivos .pptx, .svg, .png o .pdf" }, 400);
      }
      const bodyRes = await readBodyLimited(request, MAX_BODY_BYTES);
      if (!bodyRes.ok) {
        return jsonReply({ error: "archivo excede el límite de 4.5 MB" }, bodyRes.status || 413);
      }
      const bytes = bodyRes.bytes;
      if (bytes.byteLength === 0 || bytes.byteLength > MAX_BODY_BYTES) {
        return jsonReply({ error: "tamaño de archivo inválido" }, 413);
      }
      const q = await this.consumeRoomQuota(lic.limits, "ephemeral", bytes.byteLength, true);
      if (!q.ok) return jsonReply(q, q.status || 429);

      const rnd = new Uint8Array(24);
      crypto.getRandomValues(rnd);
      const token = Array.from(rnd, (b) => b.toString(16).padStart(2, "0")).join("");
      const ttlSecs = Math.min(Math.max(Number(request.headers.get("x-ttl-secs") || "300"), 60), 600);
      if (this.ephemeralFiles.size >= 8) {
        const oldestKey = this.ephemeralFiles.keys().next().value;
        if (oldestKey) this.ephemeralFiles.delete(oldestKey);
      }
      this.ephemeralFiles.set(token, {
        bytes,
        mime,
        name: safeName,
        expiresAt: Date.now() + ttlSecs * 1000,
        remaining: 6,
      });
      return jsonReply({
        ok: true,
        url: `${url.origin}/ephemeral/${nodeId}/${token}/${safeName}`,
        expires_in_secs: ttlSecs,
        max_downloads: 6,
      });
    }

    if (url.pathname.startsWith("/ephemeral/") && (request.method === "GET" || request.method === "HEAD")) {
      this.purgeExpiredEphemeral();
      const parts = url.pathname.split("/").filter(Boolean); // ["ephemeral", nodeId, token, filename?]
      const token = parts[2] || "";
      const entry = this.ephemeralFiles.get(token);
      if (!entry || entry.expiresAt <= Date.now() || entry.remaining <= 0) {
        this.ephemeralFiles.delete(token);
        return jsonReply({ error: "enlace efímero expirado o no encontrado" }, 404);
      }
      if (request.method === "GET") {
        entry.remaining -= 1;
        if (entry.remaining <= 0) {
          this.ephemeralFiles.delete(token);
        }
      }
      const disposition =
        entry.mime === "image/svg+xml"
          ? `attachment; filename="${entry.name}"`
          : `inline; filename="${entry.name}"`;
      return new Response(request.method === "HEAD" ? null : entry.bytes, {
        status: 200,
        headers: {
          "content-type": entry.mime,
          "content-disposition": disposition,
          "content-security-policy": "sandbox; default-src 'none'",
          "cache-control": "no-store",
          "x-content-type-options": "nosniff",
          "x-frame-options": "DENY",
          "referrer-policy": "no-referrer",
        },
      });
    }

    // 1g. WhatsApp Business Cloud API Webhook (24/7 Durable Object queue + HMAC-SHA256 verification)
    if (url.pathname.startsWith("/wa-config/") && request.method === "POST") {
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      const parsed = await readJsonLimited(request, 16_384);
      if (!parsed.ok) {
        return jsonReply({ error: parsed.error || "bad wa-config json" }, parsed.status || 400);
      }
      const body = parsed.value || {};
      const prev = (await this.state.storage.get("wa_config")) || {};
      const verify_token = String(body.verify_token ?? prev.verify_token ?? "").trim().slice(0, 256);
      const app_secret = String(body.app_secret ?? prev.app_secret ?? "").trim().slice(0, 256);
      if (verify_token.length < 8) {
        return jsonReply({ error: "verify_token debe tener al menos 8 caracteres" }, 400);
      }
      if (app_secret.length < 16) {
        return jsonReply({ error: "app_secret es obligatorio y debe tener al menos 16 caracteres" }, 400);
      }
      await this.state.storage.put("wa_config", {
        verify_token,
        app_secret,
        updated_at: Date.now(),
      });
      return jsonReply({
        ok: true,
        webhook_url: `${url.origin}/wa-webhook/${nodeId}`,
        hmac_enabled: true,
      });
    }

    if (url.pathname.startsWith("/wa-webhook/")) {
      const roomAuth = await this.verifyRoomPaidState();
      if (!roomAuth.ok) {
        return jsonReply({ error: roomAuth.error, upgrade_url: roomAuth.upgrade_url }, roomAuth.status || 402);
      }
      const storedCfg = (await this.state.storage.get("wa_config")) || {};
      const verifyToken = storedCfg.verify_token || (this.env && this.env.WHATSAPP_VERIFY_TOKEN) || "";
      const appSecret = storedCfg.app_secret || (this.env && this.env.WHATSAPP_APP_SECRET) || "";

      if (request.method === "GET") {
        const mode = url.searchParams.get("hub.mode") || "";
        const token = url.searchParams.get("hub.verify_token") || "";
        const challenge = url.searchParams.get("hub.challenge") || "";
        if (mode === "subscribe" && verifyToken && constTimeEq(token, verifyToken) && challenge) {
          return new Response(challenge, {
            status: 200,
            headers: { "content-type": "text/plain; charset=utf-8", "cache-control": "no-store" },
          });
        }
        return jsonReply({ error: "webhook verification failed" }, 403);
      }

      if (request.method === "POST") {
        if (!appSecret || appSecret.length < 16) {
          return jsonReply({ error: "webhook app_secret no configurado" }, 403);
        }
        const bodyRes = await readBodyLimited(request, MAX_BODY_BYTES);
        if (!bodyRes.ok) {
          return jsonReply({ error: bodyRes.error || "payload demasiado grande" }, bodyRes.status || 413);
        }
        const rawBytes = bodyRes.bytes;
        if (rawBytes.byteLength === 0 || rawBytes.byteLength > MAX_BODY_BYTES) {
          return jsonReply({ error: "payload inválido" }, 400);
        }
        const sig = request.headers.get("x-hub-signature-256") || "";
        const valid = await verifyMetaSignature(rawBytes, sig, appSecret);
        if (!valid) {
          return jsonReply({ error: "invalid X-Hub-Signature-256" }, 403);
        }
        const q = await this.consumeRoomQuota(roomAuth.limits, "wa_webhook", rawBytes.byteLength, true);
        if (!q.ok) return jsonReply(q, q.status || 429);

        let payload;
        try {
          payload = JSON.parse(new TextDecoder().decode(rawBytes));
        } catch {
          return jsonReply({ error: "invalid webhook json" }, 400);
        }
        const inbox = (await this.state.storage.get("wa_inbox")) || [];
        inbox.push({
          id: crypto.randomUUID(),
          received_at: Date.now(),
          payload,
        });
        const capped = inbox.slice(-250);
        await this.state.storage.put("wa_inbox", capped);
        return jsonReply({ ok: true, queued: capped.length }, 200);
      }
      return jsonReply({ error: "method not allowed" }, 405);
    }

    if (url.pathname.startsWith("/wa-pull/") && request.method === "GET") {
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      const inbox = (await this.state.storage.get("wa_inbox")) || [];
      const autoAck = url.searchParams.get("ack") === "1";
      if (autoAck && inbox.length > 0) {
        await this.state.storage.put("wa_inbox", []);
      }
      return jsonReply({
        ok: true,
        count: inbox.length,
        acknowledged: autoAck,
        events: inbox,
      });
    }

    if (url.pathname.startsWith("/wa-ack/") && request.method === "POST") {
      const lic = await this.authenticateDesktop(request, nodeId);
      if (!lic.ok) return jsonReply({ error: lic.error, upgrade_url: lic.upgrade_url }, lic.status || 402);
      const parsed = await readJsonLimited(request, 65_536);
      if (!parsed.ok) {
        return jsonReply({ error: parsed.error || "bad wa-ack json" }, parsed.status || 400);
      }
      const body = parsed.value || {};
      const inbox = (await this.state.storage.get("wa_inbox")) || [];
      if (body.all === true) {
        await this.state.storage.put("wa_inbox", []);
        return jsonReply({ ok: true, remaining: 0 });
      }
      const ids = new Set(Array.isArray(body.ids) ? body.ids.map(String) : []);
      const remaining = inbox.filter((ev) => !ids.has(String(ev.id)));
      await this.state.storage.put("wa_inbox", remaining);
      return jsonReply({ ok: true, remaining: remaining.length });
    }

    // 2. Android / iOS / Laptop / Web client sends blind E2EE (/v1/mesh) or HTTPS request to /n/<node_id>/...
    const roomAuth = await this.verifyRoomPaidState();
    if (!roomAuth.ok) {
      return jsonReply({ error: roomAuth.error, upgrade_url: roomAuth.upgrade_url }, roomAuth.status || 402);
    }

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
    let bodyText = "";
    let bodyByteLen = 0;
    if (request.method !== "GET" && request.method !== "HEAD") {
      const bodyRes = await readBodyLimited(request, MAX_BODY_BYTES);
      if (!bodyRes.ok) {
        return jsonReply({ error: bodyRes.error || "payload demasiado grande" }, bodyRes.status || 413);
      }
      bodyByteLen = bodyRes.bytes.byteLength;
      bodyText = new TextDecoder().decode(bodyRes.bytes);
    }

    const q = await this.consumeRoomQuota(roomAuth.limits, "forward", bodyByteLen);
    if (!q.ok) {
      const extra = q.retryAfterSecs ? { "retry-after": String(q.retryAfterSecs) } : {};
      return jsonReply(q, q.status || 429, extra);
    }

    const reqId = crypto.randomUUID();
    const headers = {};
    for (const [k, v] of request.headers.entries()) {
      const low = k.toLowerCase();
      if (isBlindMesh) {
        if (low === "content-type" || low === "accept-encoding") headers[low] = v;
      } else if (
        low === "authorization" ||
        low === "content-type" ||
        low === "if-none-match" ||
        low === "accept-encoding"
      ) {
        headers[low] = v;
      }
    }
    if (cleanSubPath === "/v1/pair" || cleanSubPath === "/v1/peer-link/exchange") {
      headers["x-cockpit-client-hash"] = await hashClientIp(clientIp, nodeId);
    }

    const envelope = {
      req_id: reqId,
      method: request.method,
      path: forwardPath || "/",
      headers,
      body: bodyText,
    };

    let responseTimer = null;
    const responsePromise = new Promise((resolve, reject) => {
      responseTimer = setTimeout(() => {
        this.pending.delete(reqId);
        reject(new Error("timeout"));
      }, 16000);
      this.pending.set(reqId, (msg) => {
        clearTimeout(responseTimer);
        resolve(msg);
      });
    });

    if (!this.dispatchToDesktop(envelope)) {
      clearTimeout(responseTimer);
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
      const outHeaders = buildSafeTunnelHeaders(res.headers, cleanSubPath, isBlindMesh);
      const bytes = res.body_b64
        ? Uint8Array.from(atob(res.body_b64), (c) => c.charCodeAt(0))
        : (res.body || "");
      const resByteLen = typeof bytes === "string" ? bytes.length : bytes.byteLength;
      if (roomAuth.limits && resByteLen > 0 && this.quotaCache) {
        this.quotaCache.bytes += resByteLen;
      }
      return new Response(status === 304 ? null : bytes, { status, headers: outHeaders });
    } catch {
      return jsonReply({ error: "PC no respondió a tiempo" }, 504);
    }
  }
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const match = url.pathname.match(
      /^\/(?:tunnel|tunnel-poll|tunnel-reply|push-register|push-notify|ephemeral-put|ephemeral|wa-config|wa-webhook|wa-pull|wa-ack|relay-status|n)\/([a-zA-Z0-9_-]{8,64})(?:\/|$)/,
    );
    if (!match) {
      const managed = Boolean(env && String(env.LICENSE_ED25519_PUBLIC_KEY_HEX || "").trim().length === 64);
      return jsonReply({
        ok: true,
        service: "cockpit-relay",
        version: "2.0",
        managed_license_gate: managed,
        hibernation_ws: true,
      });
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
