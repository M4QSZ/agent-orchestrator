"""Recolección de `telemetry.jsonl`, `benchmarks.json`, `evals.jsonl` y métricas del repositorio."""
from __future__ import annotations

import collections
import datetime
import glob
import json
import os
from pathlib import Path

from .collect_usage import collect_usage_metrics
from .metrics import app_data_dir, measure_live_processes


def _parse_telemetry(app: Path) -> dict:
    tool_counts = collections.Counter()
    tool_fail = collections.Counter()
    tool_lat_nonzero = 0
    diff_acc = diff_rej = diff_events = burn_anomalies = quota_failovers = 0
    savings_by_source = collections.defaultdict(lambda: {"tokens": 0, "bytes": 0, "hits": 0})
    daily_tools = collections.Counter()

    tel_path = app / "telemetry.jsonl"
    if tel_path.is_file():
        decoder = json.JSONDecoder()
        for raw_line in tel_path.read_text(encoding="utf-8", errors="replace").splitlines():
            line = raw_line.strip()
            if not line:
                continue
            objs = []
            try:
                objs.append(json.loads(line))
            except Exception:
                idx, n = 0, len(line)
                while idx < n:
                    while idx < n and line[idx].isspace():
                        idx += 1
                    if idx >= n:
                        break
                    try:
                        obj, end = decoder.raw_decode(line, idx)
                        if isinstance(obj, dict):
                            objs.append(obj)
                        idx = end
                    except Exception:
                        break
            for d in objs:
                k = d.get("kind")
                ts = int(d.get("ts_utc", 0) or 0)
                if k == "tool_run":
                    t = d.get("tool", "unknown")
                    tool_counts[t] += 1
                    if not d.get("ok", True):
                        tool_fail[t] += 1
                    if int(d.get("latency_ms", 0) or 0) > 0:
                        tool_lat_nonzero += 1
                    if ts > 0:
                        day = datetime.datetime.fromtimestamp(ts, datetime.timezone.utc).strftime("%Y-%m-%d")
                        daily_tools[day] += 1
                elif k == "diff_feedback":
                    diff_events += 1
                    h = max(1, int(d.get("hunks", 1)))
                    if d.get("accepted"):
                        diff_acc += h
                    else:
                        diff_rej += h
                elif k == "burn_anomaly":
                    burn_anomalies += 1
                elif k == "quota_failover":
                    quota_failovers += 1
                elif k == "token_saving":
                    src = d.get("source", "other")
                    savings_by_source[src]["tokens"] += int(d.get("est_tokens_saved", 0))
                    savings_by_source[src]["bytes"] += max(0, int(d.get("raw_bytes", 0)) - int(d.get("kept_bytes", 0)))
                    savings_by_source[src]["hits"] += 1

    return {
        "total_tool_calls": sum(tool_counts.values()),
        "top_tools": tool_counts.most_common(12),
        "run_command_calls": tool_counts.get("run_command", 0) + tool_counts.get("Bash", 0),
        "read_file_calls": tool_counts.get("read_file", 0) + tool_counts.get("Read", 0),
        "fs_read_range_calls": tool_counts.get("fs_read_range", 0) + tool_counts.get("mcp_cockpit_fs_read_range", 0),
        "tool_fail_total": sum(tool_fail.values()),
        "tool_lat_nonzero": tool_lat_nonzero,
        "diff_acc": diff_acc,
        "diff_rej": diff_rej,
        "diff_events": diff_events,
        "burn_anomalies": burn_anomalies,
        "quota_failovers": quota_failovers,
        "savings_by_source": dict(savings_by_source),
        "daily_tools": daily_tools,
    }


def _parse_benchmarks(app: Path) -> list[dict]:
    entries = []
    b_path = app / "benchmarks.json"
    if b_path.is_file():
        b_raw = json.loads(b_path.read_text(encoding="utf-8", errors="replace"))
        for k, v in b_raw.get("entries", {}).items():
            runs = int(v.get("measured_runs", 0))
            passed = int(v.get("pass_runs", 0))
            pass_pct = (passed / runs * 100.0) if runs > 0 else 0.0
            entries.append(
                {
                    "key": k,
                    "label": v.get("label", k),
                    "kind": v.get("kind", ""),
                    "tier": v.get("cost_tier", ""),
                    "coding": float(v.get("coding_score", 0)),
                    "reasoning": float(v.get("reasoning_score", 0)),
                    "speed": float(v.get("speed_score", 0)),
                    "runs": runs,
                    "pass": passed,
                    "pass_pct": round(pass_pct, 1),
                    "avg_lat_ms": int(v.get("avg_latency_ms", 0)),
                    "avg_tokens": int(v.get("avg_tokens", 0)),
                    "last_err": (v.get("last_error") or "").strip(),
                    "last_tested": v.get("last_tested_iso", ""),
                }
            )
    entries.sort(key=lambda x: (-x["runs"], -x["coding"]))
    return entries


def _parse_evals(app: Path) -> dict:
    by_cat = collections.Counter()
    by_model = collections.Counter()
    by_proj = collections.Counter()
    total = 0
    ev_path = app / "evals.jsonl"
    if ev_path.is_file():
        for line in ev_path.read_text(encoding="utf-8", errors="replace").splitlines():
            line = line.strip()
            if not line:
                continue
            try:
                d = json.loads(line)
            except Exception:
                continue
            total += 1
            by_cat[d.get("category", "Other")] += 1
            by_model[d.get("model_key", "unknown")] += 1
            by_proj[d.get("project", "unknown")] += 1
    return {
        "evals_total": total,
        "evals_by_cat": dict(by_cat.most_common()),
        "evals_by_model": dict(by_model.most_common()),
        "evals_by_proj": dict(by_proj.most_common()),
    }


def collect_data(repo_root: Path) -> dict:
    """Agrega todas las fuentes reales locales para generar el observatorio HTML."""
    app = app_data_dir()
    usage = collect_usage_metrics(app)
    by_day_raw = usage.pop("by_day_raw")
    tel = _parse_telemetry(app)
    daily_tools = tel.pop("daily_tools")
    evals = _parse_evals(app)
    benchmarks = _parse_benchmarks(app)

    read_dedup_keys = 0
    rd_path = app / "read_dedup.json"
    if rd_path.is_file():
        try:
            read_dedup_keys = len(json.loads(rd_path.read_text(encoding="utf-8", errors="replace")))
        except Exception:
            pass

    rs_files = glob.glob(str(repo_root / "crates" / "**" / "*.rs"), recursive=True)
    rs_loc = sum(sum(1 for _ in open(f, encoding="utf-8", errors="replace")) for f in rs_files)
    bin_name = "orchestrator-ui.exe" if os.name == "nt" else "orchestrator-ui"
    exe_path = repo_root / "target" / "release" / bin_name
    exe_mb = round(exe_path.stat().st_size / (1024 * 1024), 2) if exe_path.is_file() else 0.0

    return {
        "generated_at": datetime.datetime.now().strftime("%Y-%m-%d %H:%M"),
        **usage,
        "by_day": [{"day": k, **v, "tools": daily_tools.get(k, 0)} for k, v in sorted(by_day_raw.items())],
        **tel,
        "read_dedup_keys": read_dedup_keys,
        **evals,
        "benchmarks": benchmarks,
        "rust_files": len(rs_files),
        "rust_loc": rs_loc,
        "exe_mb": exe_mb,
        "procs": measure_live_processes(),
    }
