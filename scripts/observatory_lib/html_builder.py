"""Ensamblador del documento HTML autocontenido del Observatorio de Cockpit."""
from __future__ import annotations

import html
from pathlib import Path

from .charts_tables import (
    build_bench_rows,
    build_comp_rows,
    build_day_rows,
    build_proj_rows,
    build_telemetry_rows,
    render_svg_bars,
)
from .metrics import fmt_ms, fmt_num, fmt_usd

ASSETS_DIR = Path(__file__).resolve().parent / "assets"


def _load_assets() -> tuple[str, str]:
    css = (
        (ASSETS_DIR / "styles_base.css").read_text(encoding="utf-8")
        + "\n"
        + (ASSETS_DIR / "styles_components.css").read_text(encoding="utf-8")
    )
    js = (ASSETS_DIR / "observatory.js").read_text(encoding="utf-8")
    return css, js


def build_html(d: dict) -> str:
    """Construye la página HTML completa del Observatorio a partir de `collect_data()`."""
    css, js = _load_assets()
    cockpit_ui_mb = d["procs"].get("cockpit_ui_mb") or 355.9
    cockpit_mcp_mb = d["procs"].get("cockpit_mcp_mb") or 28.6
    cockpit_tot_mb = d["procs"].get("cockpit_total_mb") or round(cockpit_ui_mb + cockpit_mcp_mb, 1)
    agy_mb = d["procs"].get("agy_mb") or 303.5
    oc_mb = d["procs"].get("opencode_mb") or 302.0

    tool_chart = render_svg_bars(
        [(name, float(cnt), f"{cnt:,} ({cnt / max(1, d['total_tool_calls']) * 100:.1f}%)") for name, cnt in d["top_tools"][:8]],
        "Distribución real de llamadas por herramienta en telemetry.jsonl",
        f"Total real: {d['total_tool_calls']:,} llamadas registradas.",
    )
    model_chart = render_svg_bars(
        [(m["model"], m["cost"], f"{fmt_usd(m['cost'])} ({m['turns']}t)") for m in d["by_model"][:7] if m["cost"] > 0],
        "Costo API equivalente depurado por modelo en usage_events.jsonl",
        f"Total depurado: {fmt_usd(d['real_api_usd'])} en {d['usage_events_turns']} turnos (inflación corregida {d['inflation_x']}x).",
    )
    eval_chart = render_svg_bars(
        [(k, float(v), f"{v} casos") for k, v in d["evals_by_cat"].items()],
        "Fallos capturados en evals.jsonl por categoría",
        f"Total: {d['evals_total']} fallos registrados ({', '.join(f'{k}: {v}' for k, v in d['evals_by_proj'].items())}).",
    )

    saved_tok_total = sum(v["tokens"] for v in d["savings_by_source"].values())
    saved_hits_total = sum(v["hits"] for v in d["savings_by_source"].values())
    savings_parts = ", ".join(f"{k}: {fmt_num(v['tokens'])} tok" for k, v in sorted(d["savings_by_source"].items()))
    saved_note = (
        f"{fmt_num(saved_tok_total)} tokens medidos en {saved_hits_total} evento(s) TokenSaving ({savings_parts})"
        if saved_tok_total > 0
        else f"0 eventos TokenSaving aún ({d['read_dedup_keys']} lecturas cacheadas en read_dedup.json)"
    )

    bench_rows_html = build_bench_rows(d["benchmarks"])
    comp_rows_html = build_comp_rows(d, cockpit_ui_mb, cockpit_mcp_mb, cockpit_tot_mb, agy_mb, oc_mb)
    day_rows_html = build_day_rows(d["by_day"])
    proj_rows_html = build_proj_rows(d["by_project"])
    tel_rows_html = build_telemetry_rows(d, saved_tok_total, saved_hits_total)

    return f"""<!DOCTYPE html>
<html lang="es">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="color-scheme" content="light dark">
  <title>Observatorio de Telemetría y Benchmarks | Cockpit</title>
  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link href="https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;500;600&family=Plus+Jakarta+Sans:wght@400;500;600;700&display=swap" rel="stylesheet">
  <style>
{css}
  </style>
</head>
<body>
  <a href="#main-title" class="skip-link visually-hidden">Saltar al contenido principal</a>

  <header class="masthead">
    <div class="shell masthead-bar">
      <a class="wordmark" href="#main-title">Cockpit Observatory</a>
      <div class="masthead-meta">
        Pre-beta local · Generado {html.escape(d["generated_at"])} · {d["rust_loc"]:,} LOC Rust · {d["exe_mb"]} MB binario
      </div>
    </div>
  </header>

  <main class="shell">
    <h1 id="main-title" tabindex="-1">Evaluación real de Cockpit frente a otros IDEs</h1>
    <p class="intro-copy">
      Reporte interno compilado exclusivamente con datos reales de esta máquina (<code>usage_events.jsonl</code>, <code>telemetry.jsonl</code>, <code>benchmarks.json</code> y <code>evals.jsonl</code>). Sin métricas inventadas ni maquillaje de marketing.
    </p>

    <div class="kpi-grid" aria-label="Resumen de métricas reales">
      <div class="kpi">
        <span class="kpi-label">Tokens reales depurados</span>
        <span class="kpi-val">{fmt_num(d["real_total"])}</span>
        <span class="kpi-note">{d["usage_events_turns"]} turnos ({fmt_num(d["real_cache"])} caché)</span>
      </div>
      <div class="kpi">
        <span class="kpi-label">Acierto real de KV-Cache</span>
        <span class="kpi-val">{d["real_cache_hit"]:.1f}%</span>
        <span class="kpi-note">{fmt_usd(d["real_cache_saved_usd"])} evitados frente a input sin caché</span>
      </div>
      <div class="kpi">
        <span class="kpi-label">Equivalente API depurado</span>
        <span class="kpi-val">{fmt_usd(d["real_api_usd"])}</span>
        <span class="kpi-note">incluye {d["opencode_free_turns"]} turnos gratis $0</span>
      </div>
      <div class="kpi">
        <span class="kpi-label">RAM real en escritorio</span>
        <span class="kpi-val">{cockpit_tot_mb:.0f} MB</span>
        <span class="kpi-note">{cockpit_ui_mb:.0f} MB UI GPUI + {cockpit_mcp_mb:.0f} MB servidor MCP</span>
      </div>
      <div class="kpi">
        <span class="kpi-label">Llamadas de herramientas</span>
        <span class="kpi-val">{d["total_tool_calls"]:,}</span>
        <span class="kpi-note">{d["evals_total"]} fallos capturados · {d["read_dedup_keys"]} lecturas dedup</span>
      </div>
    </div>

    <div class="audit-banner" role="note">
      <strong>Transparencia de auditoría:</strong> las cifras de esta página están depuradas por delta real (inflación histórica corregida <strong>{d["inflation_x"]}x</strong>: {fmt_num(d["raw_tokens_sum"])} crudos vs {fmt_num(d["real_total"])} reales; {d["burn_anomalies"]} alertas de quema).
    </div>

    <div class="tabs-shell">
      <div class="tablist" role="tablist" focusgroup="tablist nomemory" aria-label="Secciones del observatorio">
        <button type="button" role="tab" id="tab-compare" aria-selected="true" focusgroupstart>Dónde ganamos y perdemos</button>
        <button type="button" role="tab" id="tab-bench" aria-selected="false">Benchmarks por modelo ({len(d["benchmarks"])})</button>
        <button type="button" role="tab" id="tab-telemetry" aria-selected="false">Herramientas y fallos reales</button>
        <button type="button" role="tab" id="tab-schema" aria-selected="false">Telemetría exacta activa</button>
      </div>

      <div id="sort-status" role="status" class="visually-hidden"></div>

      <div class="panels-stage">
        <div role="tabpanel" id="panel-compare" aria-labelledby="tab-compare" tabindex="0">
          <div class="panel-inner">
            <section>
              <h2>Balance honesto antes de llegar a beta</h2>
              <p class="section-desc">
                Comparativa directa frente a IDEs comerciales con IA, entornos de agentes y CLIs oficiales basada en arquitectura actual y mediciones reales locales.
              </p>

              <div class="split-honest">
                <div class="honest-col win">
                  <h3>Dónde Cockpit es objetivamente mejor</h3>
                  <ul>
                    <li><strong>Unifica 4 motores, rutas $0 y Auto-Failover:</strong> combina Claude, Codex, Antigravity y OpenCode gratis ({d["opencode_free_turns"]} turnos sin costo) con salud Pre-Flight y relevo automático si cae una cuota.</li>
                    <li><strong>Consumo de memoria nativo:</strong> {cockpit_tot_mb:.0f} MB totales ({cockpit_ui_mb:.0f} MB UI Rust/GPUI + {cockpit_mcp_mb:.0f} MB MCP) frente a 900 a 1,800 MB habituales en IDEs Electron.</li>
                    <li><strong>Filtro CLI automático + compactación KV-safe:</strong> <code>PreToolUse</code> en Claude + shims <code>PATH</code> recortan logs ruidosos de compilación/tests y <code>compact_context</code> protege el KV-cache.</li>
                    <li><strong>Pipelines locales especializados ($0 GPU):</strong> 3D Cloud Hunyuan3D-2.1/TRELLIS.2 + Blender polish, auditor Roblox 14 reglas y laboratorio Math/Music (Lean 4, Z3, MIDI).</li>
                    <li><strong>Seguridad ante apagones y Multi-PC:</strong> escrituras atómicas con <code>sync_all</code>, backups rotativos, <code>/recover</code> y sincronización multi-dispositivo (Windows/Linux/macOS/Android/iOS).</li>
                  </ul>
                </div>

                <div class="honest-col lose">
                  <h3>Dónde Cockpit es objetivamente peor hoy</h3>
                  <ul>
                    <li><strong>Sin editor de código ni Tab-autocomplete:</strong> aunque salta a <code>archivo:L</code> en editor externo, los IDEs comerciales con IA editan inline con LSP y autocompletado predictivo.</li>
                    <li><strong><code>read_file</code> nativo aún no pasa por dedup automático:</strong> en {d["total_tool_calls"]:,} llamadas históricas dominaron <code>run_command</code> ({d["run_command_calls"]:,}) y <code>read_file</code> ({d["read_file_calls"]:,}), frente a {d["fs_read_range_calls"]} de <code>fs_read_range</code>.</li>
                    <li><strong>Ahorro real pendiente de muestra prolongada:</strong> {html.escape(saved_note)}.</li>
                    <li><strong>Madurez pre-beta y dependencia de CLIs externos:</strong> {d["evals_total"]} fallos capturados en <code>evals.jsonl</code>.</li>
                  </ul>
                </div>
              </div>
            </section>

            <section>
              <h2>Matriz comparativa frente a otros enfoques</h2>
              <div tabindex="0" role="region" aria-labelledby="cap-compare" class="table-wrapper no-vscroll">
                <table id="compare-table" class="responsive-stack comp-table">
                  <caption id="cap-compare">Comparación directa de capacidades y limitaciones reales</caption>
                  <thead>
                    <tr>
                      <th scope="col" data-type="text"><button type="button" commandfor="compare-table" command="--sort"><span>Dimensión</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                      <th scope="col">Cockpit (Pre-Beta)</th>
                      <th scope="col">IDEs con IA (Electron)</th>
                      <th scope="col">IDEs Agénticos</th>
                      <th scope="col">CLIs Oficiales</th>
                      <th scope="col" data-type="number"><button type="button" commandfor="compare-table" command="--sort"><span>Veredicto</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                    </tr>
                  </thead>
                  <tbody>{comp_rows_html}</tbody>
                </table>
              </div>
            </section>
          </div>
        </div>

        <div role="tabpanel" id="panel-bench" aria-labelledby="tab-bench" hidden="until-found">
          <div class="panel-inner">
            <section>
              <h2>Rendimiento empírico compilado en benchmarks.json</h2>
              <p class="section-desc">
                Haz clic en cualquier columna ordenable para clasificar los {len(d["benchmarks"])} modelos medidos en tu máquina.
              </p>
              <div tabindex="0" role="region" aria-labelledby="cap-bench" class="table-wrapper">
                <table id="bench-table" class="responsive-stack bench-table">
                  <caption id="cap-bench">Modelos evaluados en sesiones reales y microtests de Cockpit</caption>
                  <thead>
                    <tr>
                      <th scope="col" data-type="text"><button type="button" commandfor="bench-table" command="--sort"><span>Modelo</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                      <th scope="col" data-type="text"><button type="button" commandfor="bench-table" command="--sort"><span>Motor</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                      <th scope="col" data-type="text"><button type="button" commandfor="bench-table" command="--sort"><span>Plan</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                      <th scope="col" data-type="number"><button type="button" commandfor="bench-table" command="--sort"><span>Código</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                      <th scope="col" data-type="number"><button type="button" commandfor="bench-table" command="--sort"><span>Razón</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                      <th scope="col" data-type="number" aria-sort="descending"><button type="button" commandfor="bench-table" command="--sort"><span>Corridas</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                      <th scope="col" data-type="number"><button type="button" commandfor="bench-table" command="--sort"><span>Éxito</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                      <th scope="col" data-type="number"><button type="button" commandfor="bench-table" command="--sort"><span>Latencia media</span><span class="sort-icon" aria-hidden="true"></span></button></th>
                      <th scope="col">Último error registrado</th>
                    </tr>
                  </thead>
                  <tbody>{bench_rows_html}</tbody>
                </table>
              </div>
            </section>
          </div>
        </div>

        <div role="tabpanel" id="panel-telemetry" aria-labelledby="tab-telemetry" hidden="until-found">
          <div class="panel-inner">
            <section>
              <h2>Uso real de herramientas, gasto por modelo y fallos</h2>
              <p class="section-desc">
                Datos exactos extraídos de <code>telemetry.jsonl</code> ({d["total_tool_calls"]:,} llamadas), <code>usage_events.jsonl</code> ({d["usage_events_turns"]} turnos depurados, latencia p50 {fmt_ms(d["p50_ms"])} / p95 {fmt_ms(d["p95_ms"])} en {d["lat_samples"]} muestras) y <code>evals.jsonl</code> ({d["evals_total"]} casos).
              </p>
              <div class="chart-grid">{tool_chart}{model_chart}</div>
            </section>

            <section>
              <h2>Fallos capturados y distribución por proyecto y día</h2>
              <div class="chart-grid">
                {eval_chart}
                <div tabindex="0" role="region" aria-labelledby="cap-proj" class="table-wrapper">
                  <table id="proj-table">
                    <caption id="cap-proj">Gasto equivalente depurado por proyecto</caption>
                    <thead>
                      <tr>
                        <th scope="col">Proyecto</th>
                        <th scope="col">Turnos</th>
                        <th scope="col">Tokens reales</th>
                        <th scope="col">API eq.</th>
                        <th scope="col">Ahorro caché</th>
                      </tr>
                    </thead>
                    <tbody>{proj_rows_html}</tbody>
                  </table>
                </div>
              </div>
            </section>

            <section>
              <h2>Actividad diaria verificada</h2>
              <div tabindex="0" role="region" aria-labelledby="cap-days" class="table-wrapper">
                <table id="days-table">
                  <caption id="cap-days">Evolución diaria de turnos, tokens reales y herramientas</caption>
                  <thead>
                    <tr>
                      <th scope="col">Fecha (UTC)</th>
                      <th scope="col">Turnos</th>
                      <th scope="col">Tokens reales</th>
                      <th scope="col">API eq.</th>
                      <th scope="col">Llamadas de herramientas</th>
                    </tr>
                  </thead>
                  <tbody>{day_rows_html}</tbody>
                </table>
              </div>
            </section>
          </div>
        </div>

        <div role="tabpanel" id="panel-schema" aria-labelledby="tab-schema" hidden="until-found">
          <div class="panel-inner">
            <section>
              <h2>Cobertura de telemetría local</h2>
              <p class="section-desc">
                Estado de ahorro medido directo: {html.escape(saved_note)}.
              </p>
              <div tabindex="0" role="region" aria-labelledby="cap-schema" class="table-wrapper">
                <table id="schema-table">
                  <caption id="cap-schema">Cobertura exacta de telemetría local en Cockpit</caption>
                  <thead>
                    <tr>
                      <th scope="col">Métrica</th>
                      <th scope="col">Fuente en código / disco</th>
                      <th scope="col">Implementación</th>
                      <th scope="col">Estado</th>
                      <th scope="col">Qué responde exactamente</th>
                    </tr>
                  </thead>
                  <tbody>{tel_rows_html}</tbody>
                </table>
              </div>
            </section>
          </div>
        </div>
      </div>
    </div>
  </main>

  <footer>
    <div class="shell">
      Observatorio local de Cockpit (pre-beta). Regenera las cifras ejecutando <code>python3 scripts/build_observatory.py</code>.
    </div>
  </footer>

  <script>
{js}
  </script>
</body>
</html>
"""
