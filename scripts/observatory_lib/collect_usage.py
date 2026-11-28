"""Depuración de `usage_events.jsonl` y `usage_stats.json` eliminando doble conteo acumulado."""
from __future__ import annotations

import collections
import datetime
import json
from pathlib import Path

from .metrics import cache_saved_usd, real_cost_usd


def collect_usage_metrics(app: Path) -> dict:
    """Lee y de-acumula `usage_events.jsonl` más estadísticas históricas de `usage_stats.json`."""
    usage_events = []
    ue_path = app / "usage_events.jsonl"
    if ue_path.is_file():
        for line in ue_path.read_text(encoding="utf-8", errors="replace").splitlines():
            line = line.strip()
            if not line:
                continue
            try:
                usage_events.append(json.loads(line))
            except Exception:
                pass

    sessions: dict[tuple[str, str], list[list[int]]] = collections.defaultdict(list)
    by_model = collections.defaultdict(
        lambda: {"turns": 0, "sessions": 0, "in": 0, "out": 0, "cache": 0, "cost": 0.0, "cache_saved": 0.0, "is_free": False}
    )
    by_project = collections.defaultdict(lambda: {"turns": 0, "tokens": 0, "cost": 0.0, "cache_saved": 0.0})
    by_category = collections.defaultdict(lambda: {"turns": 0, "tokens": 0, "cost": 0.0})
    by_day = collections.defaultdict(lambda: {"turns": 0, "tokens": 0, "cost": 0.0})
    latencies = []
    raw_tokens_sum = 0
    raw_cost_sum = 0.0

    for e in sorted(usage_events, key=lambda x: x.get("ts_utc", 0)):
        m = e.get("model_key", "unknown")
        p = (e.get("project") or "Sin proyecto").strip() or "Sin proyecto"
        cat = (e.get("task_category") or "").strip()
        i, o, c = int(e.get("input", 0)), int(e.get("output", 0)), int(e.get("cache", 0))
        ts = int(e.get("ts_utc", 0))
        raw_tokens_sum += i + o + c
        raw_cost_sum += float(e.get("api_cost_usd", 0.0))

        is_cum = m.startswith("AGY") or m.startswith("Codex")
        di, do, dc = i, o, c
        new_sess = True
        if is_cum and (i > 0 or o > 0 or c > 0):
            cands = sessions[(m, p)]
            best_idx = None
            best_score = -1
            for idx, (pi, po, pc, pts) in enumerate(cands):
                if i >= pi and o >= po and c >= pc and (ts - pts) < 86400 * 2:
                    score = pc + pi
                    if score > best_score:
                        best_score = score
                        best_idx = idx
            if best_idx is not None:
                pi, po, pc, _ = cands[best_idx]
                di, do, dc = i - pi, o - po, c - pc
                cands[best_idx] = [i, o, c, ts]
                new_sess = False
            else:
                cands.append([i, o, c, ts])

        cost = real_cost_usd(m, di, do, dc)
        csav = cache_saved_usd(m, dc)
        bm = by_model[m]
        bm["turns"] += 1
        if new_sess:
            bm["sessions"] += 1
        bm["in"] += di
        bm["out"] += do
        bm["cache"] += dc
        bm["cost"] += cost
        bm["cache_saved"] += csav
        bm["is_free"] = bool(e.get("is_free")) or any(k in m.lower() for k in ("free", "opencode", "copilot"))

        bp = by_project[p]
        bp["turns"] += 1
        bp["tokens"] += di + do + dc
        bp["cost"] += cost
        bp["cache_saved"] += csav

        if cat:
            bc = by_category[cat]
            bc["turns"] += 1
            bc["tokens"] += di + do + dc
            bc["cost"] += cost

        if ts > 0:
            day = datetime.datetime.fromtimestamp(ts, datetime.timezone.utc).strftime("%Y-%m-%d")
            bd = by_day[day]
            bd["turns"] += 1
            bd["tokens"] += di + do + dc
            bd["cost"] += cost

        lat = int(e.get("latency_ms", 0) or 0)
        if lat > 0:
            latencies.append(lat)

    usage_stats = {}
    us_path = app / "usage_stats.json"
    if us_path.is_file():
        usage_stats = json.loads(us_path.read_text(encoding="utf-8", errors="replace"))
    opencode_free_turns = sum(
        int(v.get("turns", 0)) for k, v in usage_stats.items() if any(x in k.lower() for x in ("free", "opencode"))
    )
    claude_reported_usd = sum(
        float(v.get("cost", 0.0)) for k, v in usage_stats.items() if k.startswith("Claude") and v.get("has_cost")
    )
    claude_reported_turns = sum(int(v.get("turns", 0)) for k, v in usage_stats.items() if k.startswith("Claude"))

    real_in = sum(v["in"] for v in by_model.values())
    real_out = sum(v["out"] for v in by_model.values())
    real_cache = sum(v["cache"] for v in by_model.values())
    real_total = real_in + real_out + real_cache
    real_api_usd = sum(v["cost"] for v in by_model.values())
    real_cache_saved_usd = sum(v["cache_saved"] for v in by_model.values())
    real_cache_hit = (real_cache / max(1, real_in + real_cache)) * 100.0
    inflation_x = raw_tokens_sum / max(1, real_total)

    latencies.sort()
    p50_ms = latencies[len(latencies) // 2] if latencies else 0
    p95_ms = latencies[min(len(latencies) - 1, int(len(latencies) * 0.95))] if latencies else 0

    return {
        "usage_events_turns": len(usage_events),
        "usage_stats_total_turns": sum(int(v.get("turns", 0)) for v in usage_stats.values()),
        "real_in": real_in,
        "real_out": real_out,
        "real_cache": real_cache,
        "real_total": real_total,
        "real_cache_hit": round(real_cache_hit, 1),
        "real_api_usd": round(real_api_usd, 2),
        "real_cache_saved_usd": round(real_cache_saved_usd, 2),
        "raw_tokens_sum": raw_tokens_sum,
        "raw_cost_sum": round(raw_cost_sum, 2),
        "inflation_x": round(inflation_x, 1),
        "opencode_free_turns": opencode_free_turns,
        "claude_reported_usd": round(claude_reported_usd, 2),
        "claude_reported_turns": claude_reported_turns,
        "p50_ms": p50_ms,
        "p95_ms": p95_ms,
        "lat_samples": len(latencies),
        "by_model": sorted(
            [
                {
                    "model": m,
                    **v,
                    "cache_hit": round(v["cache"] / max(1, v["in"] + v["cache"]) * 100.0, 1),
                }
                for m, v in by_model.items()
            ],
            key=lambda x: -x["cost"],
        ),
        "by_project": sorted(
            [{"project": k, **v} for k, v in by_project.items()],
            key=lambda x: -x["cost"],
        ),
        "by_category": sorted(
            [{"category": k, **v} for k, v in by_category.items()],
            key=lambda x: -x["cost"],
        ),
        "by_day_raw": by_day,
    }
