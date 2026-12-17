import test from "node:test";
import assert from "node:assert/strict";
import { RelayRoom } from "./worker.js";

function makeMockState() {
  const store = new Map();
  return {
    store,
    storage: {
      async get(key) {
        return store.get(key);
      },
      async put(key, val) {
        store.set(key, val);
      },
    },
    getWebSockets() {
      return [];
    },
    acceptWebSocket() {},
  };
}

function makeFakePubHex() {
  return "a".repeat(64);
}

test("unlicensed desktop request in Managed Cloud mode cannot squat node_secret", async () => {
  const state = makeMockState();
  const room = new RelayRoom(state, { LICENSE_ED25519_PUBLIC_KEY_HEX: makeFakePubHex() });
  const req = new Request("https://relay.example/relay-status/ckpt-testnode1234", {
    method: "GET",
    headers: {
      "x-cockpit-secret": "s".repeat(48),
      // Missing paid license header
    },
  });
  const res = await room.fetch(req);
  assert.equal(res.status, 402);
  assert.equal(state.store.get("node_secret"), undefined, "node_secret MUST NOT be pinned before license verification");
});

test("wa-config requires >=16 char app_secret and wa-webhook fails closed & checks HMAC before quota", async () => {
  const state = makeMockState();
  const room = new RelayRoom(state, {});
  const secret = "d".repeat(48);

  // Reject missing/short app_secret in /wa-config/
  const badCfg = await room.fetch(
    new Request("https://relay.example/wa-config/ckpt-testnode1234", {
      method: "POST",
      headers: { "x-cockpit-secret": secret, "content-type": "application/json" },
      body: JSON.stringify({ verify_token: "verify1234", app_secret: "short" }),
    }),
  );
  assert.equal(badCfg.status, 400);

  // Fail closed when app_secret is unconfigured on POST /wa-webhook/
  const noSecretHook = await room.fetch(
    new Request("https://relay.example/wa-webhook/ckpt-testnode1234", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ entry: [] }),
    }),
  );
  assert.equal(noSecretHook.status, 403);

  // Configure valid app_secret (>=16 chars)
  const okCfg = await room.fetch(
    new Request("https://relay.example/wa-config/ckpt-testnode1234", {
      method: "POST",
      headers: { "x-cockpit-secret": secret, "content-type": "application/json" },
      body: JSON.stringify({
        verify_token: "verify123456",
        app_secret: "super-secret-meta-app-key-123456",
      }),
    }),
  );
  assert.equal(okCfg.status, 200);

  // Enable managed license cache so quota would be tracked if reached
  const nowSec = Math.floor(Date.now() / 1000);
  state.store.set("license_cache", { licId: "l1", valid: true, tier: "cloud", exp: nowSec + 3600, verifiedAt: nowSec });
  const managedRoom = new RelayRoom(state, { LICENSE_ED25519_PUBLIC_KEY_HEX: makeFakePubHex() });

  // Invalid HMAC MUST fail with 403 BEFORE consuming room quota
  const badSig = await managedRoom.fetch(
    new Request("https://relay.example/wa-webhook/ckpt-testnode1234", {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "x-hub-signature-256": "sha256=" + "0".repeat(64),
      },
      body: JSON.stringify({ entry: [] }),
    }),
  );
  assert.equal(badSig.status, 403);
  assert.equal(state.store.get("quota_daily"), undefined, "invalid HMAC must not consume room quota");
});

test("ephemeral SVG is sandboxed with CSP and forced as attachment", async () => {
  const state = makeMockState();
  const room = new RelayRoom(state, {});
  const secret = "e".repeat(48);

  const putRes = await room.fetch(
    new Request("https://relay.example/ephemeral-put/ckpt-testnode1234", {
      method: "POST",
      headers: {
        "x-cockpit-secret": secret,
        "x-file-name": "evil.svg",
      },
      body: "<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>",
    }),
  );
  assert.equal(putRes.status, 200);
  const putJson = await putRes.json();

  const getRes = await room.fetch(new Request(putJson.url, { method: "GET" }));
  assert.equal(getRes.status, 200);
  assert.equal(getRes.headers.get("content-security-policy"), "sandbox; default-src 'none'");
  assert.match(getRes.headers.get("content-disposition") || "", /^attachment; filename="evil\.svg"$/);
});

test("proxied /v1/* responses strip unsafe headers, rewrite text/html, add sandbox CSP, and pass client hash on /v1/pair", async () => {
  const state = makeMockState();
  const room = new RelayRoom(state, {});
  let seenEnvelope = null;
  room.dispatchToDesktop = (env) => {
    seenEnvelope = env;
    const resolver = room.pending.get(env.req_id);
    if (resolver) {
      room.pending.delete(env.req_id);
      resolver({
        req_id: env.req_id,
        status: 403,
        headers: {
          "content-type": "text/html; charset=utf-8",
          "set-cookie": "session=hijacked",
          "x-evil": "1",
        },
        body: "<h1>xss</h1>",
      });
    }
    return true;
  };

  const res = await room.fetch(
    new Request("https://relay.example/n/ckpt-testnode1234/v1/pair", {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "cf-connecting-ip": "203.0.113.55",
      },
      body: JSON.stringify({ otp: "00000000" }),
    }),
  );
  assert.equal(res.status, 403);
  assert.equal(res.headers.get("set-cookie"), null);
  assert.equal(res.headers.get("x-evil"), null);
  assert.equal(res.headers.get("content-type"), "text/plain; charset=utf-8");
  assert.equal(res.headers.get("content-security-policy"), "default-src 'none'; sandbox");
  assert.equal(res.headers.get("x-content-type-options"), "nosniff");
  assert.match(seenEnvelope.headers["x-cockpit-client-hash"] || "", /^[0-9a-f]{32}$/);

  // 3 more failed attempts (total 4 == PAIR_MAX_FAILS) -> 5th attempt is rate-limited at worker (429)
  for (let i = 0; i < 3; i += 1) {
    const r = await room.fetch(
      new Request("https://relay.example/n/ckpt-testnode1234/v1/pair", {
        method: "POST",
        headers: { "content-type": "application/json", "cf-connecting-ip": "203.0.113.55" },
        body: JSON.stringify({ otp: "00000000" }),
      }),
    );
    assert.equal(r.status, 403);
  }
  const locked = await room.fetch(
    new Request("https://relay.example/n/ckpt-testnode1234/v1/pair", {
      method: "POST",
      headers: { "content-type": "application/json", "cf-connecting-ip": "203.0.113.55" },
      body: JSON.stringify({ otp: "12345678" }),
    }),
  );
  assert.equal(locked.status, 429);
});

test("stream-limited body reader rejects oversized chunked upload without Content-Length", async () => {
  const state = makeMockState();
  const room = new RelayRoom(state, {});
  const secret = "f".repeat(48);
  const bigChunk = new Uint8Array(20_000);
  const stream = new ReadableStream({
    start(controller) {
      controller.enqueue(bigChunk);
      controller.close();
    },
  });
  const req = new Request("https://relay.example/wa-config/ckpt-testnode1234", {
    method: "POST",
    headers: { "x-cockpit-secret": secret, "content-type": "application/json" },
    body: stream,
    duplex: "half",
  });
  const res = await room.fetch(req);
  assert.equal(res.status, 413);
});

test("tunnel forwards if-none-match and safe etag/content-encoding/vary headers on 304", async () => {
  const state = makeMockState();
  const room = new RelayRoom(state, {});
  const secret = "g".repeat(48);
  await room.fetch(
    new Request("https://relay.example/relay-status/ckpt-testnode1234", {
      method: "GET",
      headers: { "x-cockpit-secret": secret },
    }),
  );
  room.dispatchToDesktop = (envelope) => {
    assert.equal(envelope.headers["if-none-match"], '"rev-9-t1-p0"');
    assert.equal(envelope.headers["accept-encoding"], "gzip");
    const cb = room.pending.get(envelope.req_id);
    if (cb) {
      room.pending.delete(envelope.req_id);
      cb({
        req_id: envelope.req_id,
        status: 304,
        headers: { etag: '"rev-9-t1-p0"', vary: "Accept-Encoding" },
        body: "",
      });
    }
    return true;
  };
  const res = await room.fetch(
    new Request("https://relay.example/n/ckpt-testnode1234/v1/state", {
      method: "GET",
      headers: {
        authorization: "Bearer test-token",
        "if-none-match": '"rev-9-t1-p0"',
        "accept-encoding": "gzip",
      },
    }),
  );
  assert.equal(res.status, 304);
  assert.equal(res.headers.get("etag"), '"rev-9-t1-p0"');
  assert.equal(res.headers.get("vary"), "Accept-Encoding");
});
