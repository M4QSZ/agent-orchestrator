/**
 * Pure Ed25519 `ckpt2` paid-license verification, tier quota tables, daily accounting,
 * and per-minute burst rate limiting for Cockpit Managed 4G Relay.
 * Zero external dependencies — runs identically on Cloudflare Workers and Node 20+.
 */

export const UPGRADE_URL = "https://cockpit-web.pages.dev/#planes";

export const PAID_RELAY_TIERS = new Set(["cloud", "pro", "teams"]);

export const RELAY_LIMITS_BY_TIER = {
  cloud: {
    maxRequestsPerDay: 15_000,
    maxBytesPerDay: 250 * 1024 * 1024,
    maxPushPerDay: 100,
    maxEphemeralPerDay: 30,
    maxWaWebhooksPerDay: 500,
    maxLongPollsPerDay: 2_400,
    maxReqPerMin: 180,
  },
  pro: {
    maxRequestsPerDay: 50_000,
    maxBytesPerDay: 1024 * 1024 * 1024,
    maxPushPerDay: 500,
    maxEphemeralPerDay: 150,
    maxWaWebhooksPerDay: 2_000,
    maxLongPollsPerDay: 4_800,
    maxReqPerMin: 300,
  },
  teams: {
    maxRequestsPerDay: 150_000,
    maxBytesPerDay: 3 * 1024 * 1024 * 1024,
    maxPushPerDay: 1_500,
    maxEphemeralPerDay: 500,
    maxWaWebhooksPerDay: 5_000,
    maxLongPollsPerDay: 8_000,
    maxReqPerMin: 600,
  },
};

export function hexToBytes(hex) {
  const clean = String(hex || "").trim().toLowerCase();
  if (clean.length === 0 || clean.length % 2 !== 0 || !/^[0-9a-f]+$/.test(clean)) {
    throw new Error("Invalid hex byte string.");
  }
  const out = new Uint8Array(clean.length / 2);
  for (let i = 0; i < out.length; i += 1) {
    out[i] = parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

export function fromBase64Url(str) {
  const pad = str.length % 4 === 0 ? "" : "=".repeat(4 - (str.length % 4));
  const b64 = String(str || "").replaceAll("-", "+").replaceAll("_", "/") + pad;
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

const pubKeyCache = new Map();
async function importEd25519PublicKey(publicKeyHex) {
  const clean = String(publicKeyHex || "").trim().toLowerCase();
  if (pubKeyCache.has(clean)) return pubKeyCache.get(clean);
  const pub = hexToBytes(clean);
  if (pub.length !== 32) {
    throw new Error("LICENSE_ED25519_PUBLIC_KEY_HEX must be 32 bytes (64 hex chars).");
  }
  const key = await crypto.subtle.importKey("raw", pub, { name: "Ed25519" }, false, ["verify"]);
  pubKeyCache.set(clean, key);
  return key;
}

/**
 * Verifies a `ckpt2.<payload>.<sig>` license token strictly for Managed 4G Relay access.
 * Rejects missing tokens, forged signatures, expired subscriptions, AND free / top-up-only keys.
 */
export async function verifyPaidRelayLicense(
  token,
  publicKeyHex,
  nowSec = Math.floor(Date.now() / 1000),
) {
  const raw = String(token || "").trim();
  if (!raw) {
    return {
      ok: false,
      status: 402,
      error: "Paid Cockpit Cloud, Pro, or Teams license (`ckpt2`) required for Managed 4G Relay.",
      upgrade_url: UPGRADE_URL,
    };
  }
  const parts = raw.split(".");
  if (parts.length !== 3 || parts[0] !== "ckpt2") {
    return {
      ok: false,
      status: 403,
      error: "Invalid ckpt2 license token format.",
      upgrade_url: UPGRADE_URL,
    };
  }
  try {
    const pubKey = await importEd25519PublicKey(publicKeyHex);
    const sigBytes = fromBase64Url(parts[2]);
    if (sigBytes.length !== 64) {
      return { ok: false, status: 403, error: "Invalid Ed25519 signature length." };
    }
    const signingInput = new TextEncoder().encode(`${parts[0]}.${parts[1]}`);
    const validSig = await crypto.subtle.verify({ name: "Ed25519" }, pubKey, sigBytes, signingInput);
    if (!validSig) {
      return { ok: false, status: 403, error: "Invalid Ed25519 license signature." };
    }
    const payload = JSON.parse(new TextDecoder().decode(fromBase64Url(parts[1])));
    const tier = String(payload?.tier || "").trim().toLowerCase();
    if (!PAID_RELAY_TIERS.has(tier)) {
      return {
        ok: false,
        status: 402,
        error: "Managed 4G Relay requires Cockpit Cloud, Pro, or Teams (top-up / free keys use Wi-Fi LAN or self-hosted relay).",
        upgrade_url: UPGRADE_URL,
      };
    }
    const exp = Number(payload?.exp || 0);
    if (!Number.isFinite(exp) || exp <= 0 || nowSec > exp) {
      return {
        ok: false,
        status: 402,
        error: "Cockpit subscription license has expired. Renew to re-enable Managed 4G Relay.",
        upgrade_url: UPGRADE_URL,
      };
    }
    return {
      ok: true,
      tier,
      licId: String(payload?.lic || ""),
      email: String(payload?.sub || ""),
      plan: String(payload?.plan || tier),
      exp,
      maxDevices: Math.max(1, Number(payload?.max_devices || 3)),
      limits: RELAY_LIMITS_BY_TIER[tier] || RELAY_LIMITS_BY_TIER.cloud,
    };
  } catch {
    return { ok: false, status: 403, error: "Corrupted or unverifiable license token." };
  }
}

export function utcDayKey(nowMs = Date.now()) {
  return new Date(nowMs).toISOString().slice(0, 10);
}

export function nextUtcMidnightIso(nowMs = Date.now()) {
  const d = new Date(nowMs);
  return new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate() + 1)).toISOString();
}

export function freshDailyCounters(day) {
  return {
    day,
    requests: 0,
    bytes: 0,
    push: 0,
    ephemeral: 0,
    waWebhooks: 0,
    longPolls: 0,
  };
}

/**
 * Checks and consumes daily fair-use quota for a single relay action.
 * Automatically resets counters at 00:00 UTC.
 */
export function checkAndConsumeQuota(prevCounters, limits, kind, byteCount = 0, nowMs = Date.now()) {
  const day = utcDayKey(nowMs);
  const c = prevCounters && prevCounters.day === day
    ? { ...prevCounters }
    : freshDailyCounters(day);
  if (!limits) {
    return { ok: true, counters: c, rolledOver: !prevCounters || prevCounters.day !== day };
  }
  const safeBytes = Math.max(0, Number(byteCount || 0));
  const resetsAt = nextUtcMidnightIso(nowMs);

  if (kind === "forward") {
    if (c.requests + 1 > limits.maxRequestsPerDay) {
      return {
        ok: false,
        reason: `Daily 4G Relay request quota reached (${limits.maxRequestsPerDay.toLocaleString("en-US")} req/day).`,
        limit: limits.maxRequestsPerDay,
        used: c.requests,
        resetsAt,
      };
    }
    if (c.bytes + safeBytes > limits.maxBytesPerDay) {
      return {
        ok: false,
        reason: `Daily 4G Relay bandwidth quota reached (${Math.round(limits.maxBytesPerDay / (1024 * 1024))} MB/day).`,
        limit: limits.maxBytesPerDay,
        used: c.bytes,
        resetsAt,
      };
    }
    c.requests += 1;
    c.bytes += safeBytes;
  } else if (kind === "push") {
    if (c.push + 1 > limits.maxPushPerDay) {
      return {
        ok: false,
        reason: `Daily push notification quota reached (${limits.maxPushPerDay}/day).`,
        limit: limits.maxPushPerDay,
        used: c.push,
        resetsAt,
      };
    }
    c.push += 1;
  } else if (kind === "ephemeral") {
    if (c.ephemeral + 1 > limits.maxEphemeralPerDay) {
      return {
        ok: false,
        reason: `Daily Canva ephemeral staging quota reached (${limits.maxEphemeralPerDay}/day).`,
        limit: limits.maxEphemeralPerDay,
        used: c.ephemeral,
        resetsAt,
      };
    }
    if (c.bytes + safeBytes > limits.maxBytesPerDay) {
      return {
        ok: false,
        reason: "Daily 4G Relay bandwidth quota reached.",
        limit: limits.maxBytesPerDay,
        used: c.bytes,
        resetsAt,
      };
    }
    c.ephemeral += 1;
    c.bytes += safeBytes;
  } else if (kind === "wa_webhook") {
    if (c.waWebhooks + 1 > limits.maxWaWebhooksPerDay) {
      return {
        ok: false,
        reason: `Daily WhatsApp webhook quota reached (${limits.maxWaWebhooksPerDay}/day).`,
        limit: limits.maxWaWebhooksPerDay,
        used: c.waWebhooks,
        resetsAt,
      };
    }
    if (c.bytes + safeBytes > limits.maxBytesPerDay) {
      return {
        ok: false,
        reason: "Daily 4G Relay bandwidth quota reached.",
        limit: limits.maxBytesPerDay,
        used: c.bytes,
        resetsAt,
      };
    }
    c.waWebhooks += 1;
    c.bytes += safeBytes;
  } else if (kind === "long_poll") {
    if (c.longPolls + 1 > limits.maxLongPollsPerDay) {
      return {
        ok: false,
        reason: "Daily HTTP long-poll fallback limit reached. Update Cockpit to use WebSocket Hibernation relay.",
        limit: limits.maxLongPollsPerDay,
        used: c.longPolls,
        resetsAt,
      };
    }
    c.longPolls += 1;
  }

  return { ok: true, counters: c, rolledOver: !prevCounters || prevCounters.day !== day };
}

/**
 * Checks per-minute burst limit for a Durable Object room.
 */
export function checkMinuteBurst(prevWindow, maxReqPerMin, nowMs = Date.now()) {
  if (!maxReqPerMin || maxReqPerMin <= 0) {
    return { ok: true, window: prevWindow || { minuteBucket: 0, count: 0 } };
  }
  const bucket = Math.floor(nowMs / 60_000);
  if (!prevWindow || prevWindow.minuteBucket !== bucket) {
    return { ok: true, window: { minuteBucket: bucket, count: 1 } };
  }
  if (prevWindow.count >= maxReqPerMin) {
    return {
      ok: false,
      window: prevWindow,
      retryAfterSecs: Math.max(1, 60 - Math.floor((nowMs % 60_000) / 1000)),
    };
  }
  return { ok: true, window: { minuteBucket: bucket, count: prevWindow.count + 1 } };
}
