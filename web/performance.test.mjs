import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  REPORT_SNAPSHOT,
  estimateMonthlySavings,
  formatBytes,
  formatCompactNumber,
  formatPct,
  summarizeStallsJsonl,
  summarizeTelemetryJsonl,
  summarizeUsageJsonl,
} from "./performance_logic.mjs";

const read = path => readFileSync(new URL(path, import.meta.url), "utf8");

test("performance HTML follows modern-web-guidance accessibility and CSP rules", () => {
  const html = read("./performance.html");
  assert.match(html, /<meta name="color-scheme" content="dark light">/);
  assert.match(html, /focusgroup="tablist nomemory"/);
  assert.match(html, /hidden="until-found"/);
  assert.doesNotMatch(html, /role="tab"[^>]*aria-controls=/);
  assert.match(html, /tabindex="0" role="region" aria-labelledby="cap-runtime" class="table-wrapper"/);
  assert.doesNotMatch(html, /\u2014| \u2013 /);
});

test("summarizeUsageJsonl computes global and 7-day KV-Cache hit rate accurately", () => {
  const now = 1798220000;
  const sample = [
    JSON.stringify({ ts_utc: now - 3600, model_key: "AGY \u00C2\u00B7 Gemini Neon", input: 100, cache: 900, output: 50, api_cost_usd: 0.5 }),
    JSON.stringify({ ts_utc: now - 10 * 86400, model_key: "Codex", input: 200, cache: 800, output: 60, api_cost_usd: 1.0 }),
    "malformed line ignored",
  ].join("\n");
  const out = summarizeUsageJsonl(sample, now);
  assert.equal(out.events, 2);
  assert.equal(out.events7d, 1);
  assert.equal(out.totalCache, 1700);
  assert.equal(out.totalInput, 300);
  assert.equal(Math.round(out.hitPct * 10), 850);
  assert.equal(Math.round(out.hitPct7d * 10), 900);
  assert.equal(out.models[0].model, "AGY · Gemini Neon");
});

test("summarizeTelemetryJsonl aggregates compression, ui_jank, and tool runs", () => {
  const sample = [
    JSON.stringify({ kind: "token_saving", source: "cli_shim", raw_bytes: 10000, kept_bytes: 200, est_tokens_saved: 2450 }),
    JSON.stringify({ kind: "token_saving", source: "read_dedup", raw_bytes: 2000, kept_bytes: 100, est_tokens_saved: 475 }),
    JSON.stringify({ kind: "ui_jank", ts_utc: 100, slow_frames: 1, max_frame_ms: 120, redraws_10s: 80 }),
    JSON.stringify({ kind: "ui_jank", ts_utc: 110, slow_frames: 0, max_frame_ms: 40, redraws_10s: 76 }),
    JSON.stringify({ kind: "tool_run", ok: true, latency_ms: 12 }),
    JSON.stringify({ kind: "tool_run", ok: true, latency_ms: 28 }),
    JSON.stringify({ kind: "tool_run", ok: false, latency_ms: 100 }),
  ].join("\n");
  const out = summarizeTelemetryJsonl(sample);
  assert.equal(out.savingRuns, 2);
  assert.equal(out.totalTokensSaved, 2925);
  assert.equal(out.sources[0].source, "cli_shim");
  assert.ok(out.compressionPct > 97);
  assert.equal(out.avgRedraws10s, 78);
  assert.equal(out.maxFrameMsRecent, 120);
  assert.equal(out.toolRuns, 3);
  assert.equal(out.medianToolMs, 28);
});

test("summarizeStallsJsonl tracks 24h count and peak stall", () => {
  const nowMs = Date.parse("2026-12-25T17:00:00Z");
  const sample = [
    JSON.stringify({ ts: "2026-12-25T16:30:00Z", source: "main_thread_lag", stall_ms: 660, running_threads: 2 }),
    JSON.stringify({ ts: "2026-12-20T12:00:00Z", source: "apply_runtime_events", stall_ms: 4200, running_threads: 1 }),
  ].join("\n");
  const out = summarizeStallsJsonl(sample, nowMs);
  assert.equal(out.total, 2);
  assert.equal(out.last24h, 1);
  assert.equal(out.maxStallMs, 4200);
});

test("estimateMonthlySavings and formatters return consistent non-negative numbers", () => {
  const est = estimateMonthlySavings({ turnsPerDay: 60, cliRunsPerDay: 20, avgPromptTokens: 20000, cacheHitPct: 92 });
  assert.equal(est.monthlyTurns, 1800);
  assert.ok(est.kvTokensCached > 30_000_000);
  assert.ok(est.cliTokensSaved === 7_200_000);
  assert.ok(est.estimatedMonthlyUsd > 80);
  assert.equal(formatCompactNumber(4363655444), "4.36B");
  assert.equal(formatBytes(25269604), "24.10 MB");
  assert.equal(formatPct(92.74), "92.7%");
  assert.equal(REPORT_SNAPSHOT.phases.length, 4);
  assert.ok(REPORT_SNAPSHOT.weeklyCommits.length >= 20);
});
