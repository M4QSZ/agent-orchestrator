"""Rutas de datos multiplataforma, tarifas de modelos, formateadores y medición de RAM viva."""
from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path


def app_data_dir() -> Path:
    """Devuelve el directorio de datos de Cockpit en Windows, macOS o Linux."""
    if os.name == "nt":
        base = os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local")
        return Path(base) / "agent-orchestrator"
    if sys.platform == "darwin":
        return Path.home() / "Library" / "Application Support" / "agent-orchestrator"
    xdg = os.environ.get("XDG_DATA_HOME")
    base = Path(xdg) if xdg else (Path.home() / ".local" / "share")
    return base / "agent-orchestrator"


def api_rates_per_1m(model_hint: str) -> tuple[float, float, float]:
    """Devuelve tarifas aproximadas `(input, output, cache_read)` en USD por millón de tokens."""
    low = model_hint.lower()
    if "opus-5-5" in low or "opus 5.5" in low or low.endswith("opus"):
        return (4.0, 20.0, 0.40)
    if "fable" in low:
        return (6.0, 30.0, 0.60)
    if "sonnet" in low:
        return (2.0, 10.0, 0.20)
    if "haiku" in low:
        return (0.25, 1.25, 0.025)
    if "astra" in low:
        return (9.0, 45.0, 0.90)
    if "terra" in low:
        return (3.0, 15.0, 0.30)
    if "sol" in low:
        return (2.0, 10.0, 0.20)
    if "luna" in low:
        return (0.25, 1.25, 0.025)
    if "carbon" in low:
        return (4.0, 20.0, 0.20)
    if "neon" in low:
        return (3.0, 15.0, 0.15)
    if "argon" in low or "g1-pro" in low:
        return (4.0, 20.0, 0.20)
    if "hydrogen" in low:
        return (1.0, 5.0, 0.05)
    if "3.8-flash" in low or "3.8 flash" in low:
        return (0.15, 0.60, 0.015)
    if any(k in low for k in ("deepseek", "big-pickle", "nemotron", "free")):
        return (0.20, 0.80, 0.02)
    return (2.0, 10.0, 0.20)


def real_cost_usd(model_hint: str, inp: int, out: int, cache: int) -> float:
    """Calcula costo API equivalente respetando la convención de caché por proveedor."""
    ir, or_, cr = api_rates_per_1m(model_hint)
    low = model_hint.lower()
    input_includes_cache = low.startswith("codex") or "gpt-" in low
    non_cached = max(0, inp - min(cache, inp)) if input_includes_cache else inp
    return (non_cached * ir + out * or_ + cache * cr) / 1_000_000.0


def cache_saved_usd(model_hint: str, cache: int) -> float:
    """Estima el ahorro en USD obtenido por lecturas servidas desde KV-Cache."""
    ir, _, cr = api_rates_per_1m(model_hint)
    return cache * max(0.0, ir - cr) / 1_000_000.0


def fmt_num(n: float | int) -> str:
    """Formatea contadores grandes con sufijos `k`, `M` o `B`."""
    n = float(n)
    if abs(n) >= 1_000_000_000:
        return f"{n / 1_000_000_000:.2f}B"
    if abs(n) >= 1_000_000:
        return f"{n / 1_000_000:.2f}M"
    if abs(n) >= 1_000:
        return f"{n / 1_000:.1f}k"
    return f"{int(round(n))}"


def fmt_usd(x: float) -> str:
    """Formatea cantidades monetarias en USD."""
    if x >= 1000:
        return f"${x:,.0f}"
    if x >= 10:
        return f"${x:,.2f}"
    return f"${x:.2f}"


def fmt_ms(ms: float) -> str:
    """Formatea latencias en `ms`, `s` o `min`."""
    if ms <= 0:
        return "0 ms"
    if ms < 1000:
        return f"{int(round(ms))} ms"
    sec = ms / 1000.0
    if sec < 60:
        return f"{sec:.1f} s"
    return f"{sec / 60.0:.1f} min"


def measure_live_processes() -> dict:
    """Mide memoria RAM real (MB) de procesos Cockpit/CLI en Windows, macOS o Linux."""
    info = {
        "cockpit_ui_mb": None,
        "cockpit_mcp_mb": None,
        "cockpit_total_mb": None,
        "agy_mb": None,
        "opencode_mb": None,
    }
    ui_mb = mcp_mb = agy_mb = oc_mb = 0.0
    try:
        if os.name == "nt":
            ps = (
                "Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'orchestrator-ui|agy|opencode' } | "
                "Select-Object Name, WorkingSetSize, CommandLine | ConvertTo-Json -Compress"
            )
            raw = subprocess.check_output(
                ["powershell", "-NoProfile", "-Command", ps],
                text=True,
                timeout=8,
                stderr=subprocess.DEVNULL,
            ).strip()
            if not raw:
                return info
            rows = json.loads(raw)
            if isinstance(rows, dict):
                rows = [rows]
            for r in rows:
                name = (r.get("Name") or "").lower()
                cmd = (r.get("CommandLine") or "").lower()
                mb = float(r.get("WorkingSetSize") or 0) / (1024 * 1024)
                if "orchestrator-ui" in name:
                    if "--mcp" in cmd:
                        mcp_mb += mb
                    else:
                        ui_mb += mb
                elif name.startswith("agy"):
                    agy_mb += mb
                elif name.startswith("opencode"):
                    oc_mb += mb
        else:
            raw = subprocess.check_output(
                ["ps", "-eo", "rss=,comm=,args="],
                text=True,
                timeout=6,
                stderr=subprocess.DEVNULL,
            )
            for line in raw.splitlines():
                parts = line.strip().split(None, 2)
                if len(parts) < 2:
                    continue
                mb = float(parts[0]) / 1024.0
                name = parts[1].lower()
                cmd = (parts[2] if len(parts) > 2 else "").lower()
                if "orchestrator-ui" in name or "orchestrator-ui" in cmd:
                    if "--mcp" in cmd:
                        mcp_mb += mb
                    else:
                        ui_mb += mb
                elif name.startswith("agy"):
                    agy_mb += mb
                elif name.startswith("opencode"):
                    oc_mb += mb
    except Exception:
        return info

    if ui_mb > 0:
        info["cockpit_ui_mb"] = round(ui_mb, 1)
    if mcp_mb > 0:
        info["cockpit_mcp_mb"] = round(mcp_mb, 1)
    if ui_mb + mcp_mb > 0:
        info["cockpit_total_mb"] = round(ui_mb + mcp_mb, 1)
    if agy_mb > 0:
        info["agy_mb"] = round(agy_mb, 1)
    if oc_mb > 0:
        info["opencode_mb"] = round(oc_mb, 1)
    return info
