"""CLI generador del Observatorio local de telemetría y benchmarks de Cockpit.

Uso:
  python3 scripts/build_observatory.py
"""
from __future__ import annotations

import json
from pathlib import Path

from observatory_lib.collect_all import collect_data
from observatory_lib.html_builder import build_html

REPO_ROOT = Path(__file__).resolve().parent.parent
OUT_HTML = REPO_ROOT / "docs" / "cockpit-observatory.html"


def main() -> None:
    data = collect_data(REPO_ROOT)
    OUT_HTML.parent.mkdir(parents=True, exist_ok=True)
    OUT_HTML.write_text(build_html(data), encoding="utf-8")
    print(f"Generated {OUT_HTML} ({OUT_HTML.stat().st_size:,} bytes)")
    print(
        json.dumps(
            {
                "real_total_tokens": data["real_total"],
                "real_api_usd": data["real_api_usd"],
                "real_cache_hit_pct": data["real_cache_hit"],
                "inflation_x_fixed": data["inflation_x"],
                "benchmarks": len(data["benchmarks"]),
                "tool_calls": data["total_tool_calls"],
                "evals": data["evals_total"],
                "cockpit_total_mb": data["procs"].get("cockpit_total_mb"),
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    main()
