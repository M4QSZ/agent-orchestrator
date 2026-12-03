import test from "node:test";
import assert from "node:assert/strict";
import {
  RELAY_LIMITS_BY_TIER,
  checkAndConsumeQuota,
  checkMinuteBurst,
  verifyPaidRelayLicense,
} from "./relay_logic.mjs";

function toBase64Url(bytes) {
  let bin = "";
  for (let i = 0; i < bytes.length; i += 1) bin += String.fromCharCode(bytes[i]);
  return btoa(bin).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/g, "");
}

function bytesToHex(bytes) {
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

async function mintTestCkpt2(payload) {
  const kp = await crypto.subtle.generateKey({ name: "Ed25519" }, true, ["sign", "verify"]);
  const pubHex = bytesToHex(new Uint8Array(await crypto.subtle.exportKey("raw", kp.publicKey)));
  const encPayload = toBase64Url(new TextEncoder().encode(JSON.stringify(payload)));
  const input = new TextEncoder().encode(`ckpt2.${encPayload}`);
  const sig = new Uint8Array(await crypto.subtle.sign({ name: "Ed25519" }, kp.privateKey, input));
  return { token: `ckpt2.${encPayload}.${toBase64Url(sig)}`, publicKeyHex: pubHex, privateKey: kp.privateKey };
}

async function signWithKey(payload, privateKey) {
  const encPayload = toBase64Url(new TextEncoder().encode(JSON.stringify(payload)));
  const input = new TextEncoder().encode(`ckpt2.${encPayload}`);
  const sig = new Uint8Array(await crypto.subtle.sign({ name: "Ed25519" }, privateKey, input));
  return `ckpt2.${encPayload}.${toBase64Url(sig)}`;
}

test("verifyPaidRelayLicense accepts valid Cloud/Pro/Teams keys and blocks free, top-up, expired, and tampered keys", async () => {
  const now = 1_800_000_000;
  const { token: cloudToken, publicKeyHex, privateKey } = await mintTestCkpt2({
    lic: "lic_1",
    sub: "a@b.com",
    plan: "cloud_monthly",
    tier: "cloud",
    exp: now + 86400,
    max_devices: 3,
  });

  const missing = await verifyPaidRelayLicense("", publicKeyHex, now);
  assert.equal(missing.ok, false);
  assert.equal(missing.status, 402);

  const okCloud = await verifyPaidRelayLicense(cloudToken, publicKeyHex, now + 60);
  assert.equal(okCloud.ok, true);
  assert.equal(okCloud.tier, "cloud");
  assert.equal(okCloud.limits.maxRequestsPerDay, 15_000);

  // Free top-up-only key (exp: 0, tier: free) MUST be rejected from Managed 4G Relay.
  const freeTopupToken = await signWithKey(
    { lic: "lic_2", sub: "a@b.com", plan: "free", tier: "free", exp: 0, voice_min_mo: 0 },
    privateKey,
  );
  const rejFree = await verifyPaidRelayLicense(freeTopupToken, publicKeyHex, now + 60);
  assert.equal(rejFree.ok, false);
  assert.equal(rejFree.status, 402);

  // Expired paid key MUST be rejected.
  const rejExp = await verifyPaidRelayLicense(cloudToken, publicKeyHex, now + 90_000);
  assert.equal(rejExp.ok, false);
  assert.equal(rejExp.status, 402);

  // Tampered signature MUST be rejected (flip first char of sig so actual signature bytes always change).
  const sigParts = cloudToken.split(".");
  sigParts[2] = `${sigParts[2][0] === "A" ? "B" : "A"}${sigParts[2].slice(1)}`;
  const tampered = sigParts.join(".");
  const rejTamper = await verifyPaidRelayLicense(tampered, publicKeyHex, now + 60);
  assert.equal(rejTamper.ok, false);
  assert.equal(rejTamper.status, 403);
});

test("checkAndConsumeQuota enforces daily tier limits and rolls over at UTC midnight", () => {
  const limits = RELAY_LIMITS_BY_TIER.cloud;
  const day1 = Date.UTC(2026, 11, 3, 23, 59, 0);
  const day2 = Date.UTC(2026, 11, 4, 0, 1, 0);

  let counters = null;
  const r1 = checkAndConsumeQuota(counters, limits, "forward", 1024, day1);
  assert.equal(r1.ok, true);
  counters = r1.counters;
  assert.equal(counters.requests, 1);
  assert.equal(counters.bytes, 1024);

  counters.requests = limits.maxRequestsPerDay;
  const blocked = checkAndConsumeQuota(counters, limits, "forward", 100, day1);
  assert.equal(blocked.ok, false);
  assert.equal(blocked.limit, limits.maxRequestsPerDay);

  const reset = checkAndConsumeQuota(counters, limits, "forward", 100, day2);
  assert.equal(reset.ok, true);
  assert.equal(reset.rolledOver, true);
  assert.equal(reset.counters.requests, 1);

  const nearBw = { ...reset.counters, bytes: limits.maxBytesPerDay - 10 };
  const blockedBw = checkAndConsumeQuota(nearBw, limits, "ephemeral", 100, day2);
  assert.equal(blockedBw.ok, false);
});

test("checkMinuteBurst caps per-minute flood and resets next minute", () => {
  const t1 = 1_800_000_000_000;
  let win = null;
  for (let i = 0; i < 60; i += 1) {
    const r = checkMinuteBurst(win, 60, t1);
    assert.equal(r.ok, true);
    win = r.window;
  }
  const over = checkMinuteBurst(win, 60, t1);
  assert.equal(over.ok, false);
  assert.ok(over.retryAfterSecs >= 1);

  const nextMin = checkMinuteBurst(win, 60, t1 + 60_000);
  assert.equal(nextMin.ok, true);
  assert.equal(nextMin.window.count, 1);
});
