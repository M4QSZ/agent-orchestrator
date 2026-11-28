import test from "node:test";
import assert from "node:assert/strict";
import {
  SCENARIOS,
  PLATFORMS,
  detectPlatformFromUA,
  buildSimulatedReply,
  validateBetaEmail,
  extractTimelineNodes,
} from "./showcase_logic.mjs";
import { validatePricingRequest } from "./pricing.js";

test("detectPlatformFromUA maps desktop and mobile user agents accurately", () => {
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"), "windows");
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5)"), "macos");
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (X11; Ubuntu; Linux x86_64)"), "linux");
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (Linux; Android 14; Pixel 8)"), "android");
  assert.equal(detectPlatformFromUA("Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X)"), "ios");
});

test("all 5 platforms define release artifacts and install commands", () => {
  for (const key of ["windows", "macos", "linux", "android", "ios"]) {
    assert.ok(PLATFORMS[key], `missing platform ${key}`);
    assert.ok(PLATFORMS[key].command.length > 5);
    assert.ok(PLATFORMS[key].artifact.length > 5);
  }
});

test("buildSimulatedReply handles empty prompts and Roblox paths", () => {
  assert.equal(buildSimulatedReply("   ", "code"), null);
  const rbx = buildSimulatedReply("Revisa game.Workspace.Lobby", "roblox");
  assert.ok(rbx);
  assert.equal(rbx.role, "assistant");
  assert.match(rbx.text, /RemoteEvent/);
  const gen = buildSimulatedReply("Mide latencia p95", "code");
  assert.ok(gen);
  assert.equal(gen.model, SCENARIOS.code.modelLabel);
});

test("validateBetaEmail accepts valid emails and rejects malformed values", () => {
  assert.equal(validateBetaEmail("dev@cockpit.app"), true);
  assert.equal(validateBetaEmail("bad-email"), false);
  assert.equal(validateBetaEmail(""), false);
});

test("extractTimelineNodes extracts user prompt markers and Explorer pill stays hidden outside Roblox", () => {
  const nodes = extractTimelineNodes(SCENARIOS.code.turns);
  assert.equal(nodes.length, 3);
  assert.equal(nodes[0].ordinal, 1);
  assert.equal(SCENARIOS.code.showExplorerPill, false);
  assert.equal(SCENARIOS.roblox.showExplorerPill, true);
});

test("validatePricingRequest validates USDT auto and manual Venezuela payment references", () => {
  assert.equal(validatePricingRequest({ email: "bad", rail: "usdt_auto", reference: "" }).ok, false);
  const usdt = validatePricingRequest({ email: "dev@cockpit.app", rail: "usdt_auto", reference: "" });
  assert.equal(usdt.ok, true);
  assert.match(usdt.orderId, /^ord_/);

  const missingRef = validatePricingRequest({ email: "dev@cockpit.app", rail: "pago_movil", reference: "12" });
  assert.equal(missingRef.ok, false);
  const validPm = validatePricingRequest({ email: "dev@cockpit.app", rail: "pago_movil", reference: "482910" });
  assert.equal(validPm.ok, true);
  assert.equal(validPm.reference, "482910");
});
