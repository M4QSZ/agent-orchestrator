"""Generadores de gráficas SVG y filas HTML para tablas comparativas y de telemetría."""
from __future__ import annotations

import html

from .metrics import fmt_ms, fmt_num, fmt_usd


def render_svg_bars(items: list[tuple[str, float, str]], aria_label: str, caption: str) -> str:
    """Renderiza un gráfico de barras horizontal en SVG accesible."""
    if not items:
        return "<p>Sin datos registrados aún.</p>"
    max_val = max(v for _, v, _ in items) or 1.0
    row_h, pad_top, label_w, bar_max_w, val_w = 34, 10, 190, 420, 110
    total_w = label_w + bar_max_w + val_w + 20
    total_h = pad_top + len(items) * row_h + 10
    rows_svg = []
    for idx, (label, val, val_str) in enumerate(items):
        y = pad_top + idx * row_h
        bw = max(3.0, (val / max_val) * bar_max_w)
        rows_svg.append(
            f'<g transform="translate(0,{y})">'
            f'<text x="{label_w - 12}" y="18" text-anchor="end" class="svg-label">{html.escape(label[:26])}</text>'
            f'<rect x="{label_w}" y="4" width="{bar_max_w}" height="20" rx="3" class="svg-track"/>'
            f'<rect x="{label_w}" y="4" width="{bw:.1f}" height="20" rx="3" class="svg-bar"/>'
            f'<text x="{label_w + bw + 8:.1f}" y="18" class="svg-val">{html.escape(val_str)}</text>'
            f"</g>"
        )
    return (
        f'<figure class="chart-fig">'
        f'<svg role="img" aria-label="{html.escape(aria_label)}" viewBox="0 0 {total_w} {total_h}" class="bar-svg">'
        f'<title>{html.escape(aria_label)}</title>'
        f'{"".join(rows_svg)}'
        f"</svg>"
        f"<figcaption>{html.escape(caption)}</figcaption>"
        f"</figure>"
    )


def build_bench_rows(benchmarks: list[dict]) -> str:
    """Genera las filas HTML de la tabla de benchmarks por modelo."""
    rows = []
    for b in benchmarks:
        status_cls = "st-good" if b["pass_pct"] >= 85 else ("st-warn" if b["pass_pct"] >= 60 else "st-bad")
        status_sym = "✓" if b["pass_pct"] >= 85 else ("▲" if b["pass_pct"] >= 60 else "✕")
        err_short = html.escape(b["last_err"][:58] + ("…" if len(b["last_err"]) > 58 else "")) if b["last_err"] else "Sin error reciente"
        rows.append(
            "<tr>"
            f'<th scope="row" data-value="{html.escape(b["label"])}">{html.escape(b["label"])}</th>'
            f'<td data-value="{html.escape(b["kind"])}">{html.escape(b["kind"])}</td>'
            f'<td data-value="{html.escape(b["tier"])}">{html.escape(b["tier"])}</td>'
            f'<td class="num" data-value="{b["coding"]:.1f}">{b["coding"]:.0f}</td>'
            f'<td class="num" data-value="{b["reasoning"]:.1f}">{b["reasoning"]:.0f}</td>'
            f'<td class="num" data-value="{b["runs"]}">{b["runs"]}</td>'
            f'<td class="num {status_cls}" data-value="{b["pass_pct"]:.1f}"><span aria-hidden="true">{status_sym}</span> {b["pass_pct"]:.1f}%</td>'
            f'<td class="num" data-value="{b["avg_lat_ms"]}">{fmt_ms(b["avg_lat_ms"])}</td>'
            f'<td class="muted-cell" data-value="{html.escape(b["last_err"])}">{err_short}</td>'
            "</tr>"
        )
    return "".join(rows)


def build_comp_rows(d: dict, cockpit_ui_mb: float, cockpit_mcp_mb: float, cockpit_tot_mb: float, agy_mb: float, oc_mb: float) -> str:
    """Genera la matriz comparativa honesta entre Cockpit y otros IDEs/CLIs."""
    comp_rows = [
        ("Motores en un solo chat", "4 CLIs (Claude, Codex, AGY, OpenCode) + modelos $0", "API propia / BYOK (sin cuotas CLI nativas)", "Solo ecosistema Google + modelos integrados", "1 solo proveedor por CLI", "st-good", "▲ Mejor", 1),
        ("Memoria RAM medida en escritorio", f"{cockpit_tot_mb:.0f} MB ({cockpit_ui_mb:.0f} UI + {cockpit_mcp_mb:.0f} MCP) en Rust + GPUI", "~900 a 1,800 MB típico (Electron / Chromium)", f"~900+ MB IDE completo ({agy_mb:.0f} MB solo daemon CLI)", f"~80 a {oc_mb:.0f} MB solo terminal", "st-good", "▲ Mejor vs IDE", 1),
        ("Ahorro en 3D / Roblox / Math / Music", "Nativo $0: Hunyuan3D-2.1/TRELLIS.2, auditor Luau 14 reglas, Lean/Z3/MIDI", "No integrado (requiere MCPs y scripts manuales)", "Solo vía plugins / skills manuales", "Solo vía MCPs externos", "st-good", "▲ Mejor", 1),
        ("Persistencia anti-apagón y Multi-PC", "sync_all + .bak + 15 backups + /recover + LAN/4G sin apps extra", "Guardado IDE estándar, sin espejo P2P móvil/Laptop", "Historial local / nube Google", "JSONL local, sin UI remota multi-PC", "st-good", "▲ Mejor", 1),
        ("Guiar en vivo (steer mid-run)", "Burbuja en chat + doble check ✓✓ al leer por MCP", "Cola / stop-and-edit según versión", "Mensajes en cola en agente", "Solo interrumpir o encolar", "st-good", "▲ Mejor", 1),
        ("Editor de código, Tab-autocomplete y LSP inline", "Sin editor embebido (sí salto directo archivo:L al editor externo)", "Editor completo + Tab predictivo + diff inline", "Editor completo + navegador + sidecars", "Sin editor (terminal puro)", "st-bad", "▼ Peor", -1),
        ("Filtros CLI y ahorro real de tokens", f"Shims PATH + PreToolUse activos en build/test + auto-compact KV-safe; read_file nativo ({d['read_file_calls']:,}) aún fuera de fs_read_range ({d['fs_read_range_calls']})", "Indexado semántico y edit apply siempre activos (sin filtro CLI)", "Herramientas nativas siempre activas", "Herramientas nativas (sin shims de compresión ni auto-failover multi-motor)", "st-warn", "≈ Mixto", 0),
        ("Auto-Failover y salud Pre-Flight de cuotas", "Auto-Failover en caliente + Pre-Flight de cuotas/auth entre 4 motores", "Cambio manual de modelo en misma API", "Solo cuotas Google", "Se detiene al agotar límite del proveedor", "st-good", "▲ Mejor", 1),
        ("Estabilidad y madurez operativa", f"Pre-beta: {d['evals_total']} fallos en evals.jsonl, frágil ante cambios de CLIs", "Maduro en producción, soporte oficial 24/7", "Respaldo directo Google, integrado sin wrapper CLI", "CLIs oficiales de Anthropic / OpenAI", "st-bad", "▼ Peor", -1),
        ("Ecosistema de extensiones y distribución", f"0 extensiones, CI GitHub Actions multi-OS (sin firma/auto-updater, {d['exe_mb']} MB)", "Miles de extensiones VS Code, auto-updater", "Plugins oficiales y auto-updater", "Instalador npm / binario oficial", "st-bad", "▼ Peor", -1),
        ("Precisión de telemetría y medición de ahorro", "Delta real + file-lock JSONL + self-heal `}{` + TokenSaving activos; requiere muestra de varios días", "Dashboard maduro de uso por equipo", "Cuotas y métricas nativas", "Métricas exactas directo del proveedor", "st-warn", "≈ En mejora", 0),
    ]
    out = []
    for dim, ck, cur, agy, cli, cls, verd, rank in comp_rows:
        out.append(
            "<tr>"
            f'<th scope="row" data-value="{html.escape(dim)}">{html.escape(dim)}</th>'
            f'<td data-value="{html.escape(ck)}">{html.escape(ck)}</td>'
            f'<td data-value="{html.escape(cur)}">{html.escape(cur)}</td>'
            f'<td data-value="{html.escape(agy)}">{html.escape(agy)}</td>'
            f'<td data-value="{html.escape(cli)}">{html.escape(cli)}</td>'
            f'<td class="{cls}" data-value="{rank}">{html.escape(verd)}</td>'
            "</tr>"
        )
    return "".join(out)


def build_day_rows(by_day: list[dict]) -> str:
    """Genera las filas de actividad diaria verificada."""
    return "".join(
        "<tr>"
        f'<th scope="row">{html.escape(r["day"])}</th>'
        f'<td class="num">{r["turns"]}</td>'
        f'<td class="num">{fmt_num(r["tokens"])}</td>'
        f'<td class="num">{fmt_usd(r["cost"])}</td>'
        f'<td class="num">{r["tools"]:,}</td>'
        "</tr>"
        for r in by_day
    )


def build_proj_rows(by_project: list[dict]) -> str:
    """Genera las filas de gasto equivalente por proyecto."""
    return "".join(
        "<tr>"
        f'<th scope="row">{html.escape(p["project"])}</th>'
        f'<td class="num">{p["turns"]}</td>'
        f'<td class="num">{fmt_num(p["tokens"])}</td>'
        f'<td class="num">{fmt_usd(p["cost"])}</td>'
        f'<td class="num">{fmt_usd(p["cache_saved"])}</td>'
        "</tr>"
        for p in by_project
    )


def build_telemetry_rows(d: dict, saved_tok_total: int, saved_hits_total: int) -> str:
    """Genera las filas de cobertura de telemetría local."""
    shim_tok = d["savings_by_source"].get("cli_shim", {}).get("tokens", 0)
    shim_hits = d["savings_by_source"].get("cli_shim", {}).get("hits", 0)
    spec = [
        ("Tokens reales por turno (delta AGY/Codex)", "usage_events.jsonl", "Corregido", "st-good", "✓ Activo", "Resta el contador acumulado de sesiones reanudadas para eliminar inflación y falsas alertas."),
        ("Costo API exacto por motor", "accounts/", "Corregido", "st-good", "✓ Activo", "Separa convención OpenAI/Codex (input incluye cache) de Antigravity/Claude (input sin cache)."),
        ("Filtro CLI automático (PreToolUse + shims PATH)", "cli_filter/ + cli_shims/", "Activo", "st-good", f"✓ {shim_hits} hits ({fmt_num(shim_tok)} tok)", "Reescribe Bash en Claude vía PreToolUse e intercepta cargo/npm/pnpm/yarn/pytest/vitest/jest/tsc por PATH con guarda COCKPIT_FILTER_ACTIVE=1."),
        ("Ahorro real medido en bytes y tokens", "TelemetryEvent::TokenSaving", "Activo", "st-good", f"✓ {saved_hits_total} ev · {fmt_num(saved_tok_total)} tok", "Registra ahorro exacto de cli_shim, cli_filter, read_dedup y fs_compact con file-lock atómico y recuperación de líneas `}{`."),
        ("Auto-compactación KV-cache safe", "compact_context/ + app", "Activo (sin log TokenSaving)", "st-warn", "▲ Sin métrica directa", "Mantiene KV-cache caliente y dispara auto-rebase al superar 260k tok, enfriarse caché o llegar al límite de turnos."),
        ("Latencia real por herramienta y desempaquetado MCP", "TelemetryEvent::ToolRun", "Activo", "st-good", "✓ Activo", "Mide ms reales en MCP y entre pasos de agente, y resuelve call_mcp_tool al nombre real de la tool."),
        ("Benchmarks empíricos por modelo", "benchmarks.json", "Activo", "st-good", "✓ Activo", f"{len(d['benchmarks'])} modelos medidos con tasa de éxito, latencia promedio y último error."),
        ("Aceptación de diffs y regresiones", "telemetry.jsonl + evals.jsonl", "Activo", "st-warn", "▲ Parcial", f"{d['diff_acc']} hunks aceptados / {d['diff_rej']} rechazados ({d['diff_events']} eventos)."),
        ("Telemetría de ahorro en 3D y Failover de cuotas", "QuotaFailover + cloud_3d", "Instrumentado", "st-warn", f"▲ {d['quota_failovers']} failovers", "El hook existe en Rust (Auto-Failover en caliente + Pre-Flight activos); acumulará eventos al agotar cuotas o generar assets 3D."),
    ]
    return "".join(
        "<tr>"
        f'<th scope="row">{html.escape(name)}</th>'
        f'<td><code>{html.escape(src)}</code></td>'
        f'<td>{html.escape(when)}</td>'
        f'<td class="{cls}">{html.escape(st)}</td>'
        f'<td>{html.escape(desc)}</td>'
        "</tr>"
        for name, src, when, cls, st, desc in spec
    )
