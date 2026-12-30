package com.cockpit.mobile

import android.graphics.Color
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject
import java.text.NumberFormat
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean

internal fun CockpitActivity.showPerformanceSheet() {
    val hostName = cleanMobileDeviceName(snapshot.optString("host").takeIf { it.isNotBlank() } ?: node?.host)
    val numFmt = NumberFormat.getNumberInstance(Locale.getDefault()).apply { maximumFractionDigits = 1 }
    fun fmtLong(v: Long): String = if (v >= 0L) numFmt.format(v) else "—"
    fun optNum(obj: JSONObject?, key: String): Double? {
        if (obj == null || !obj.has(key) || obj.isNull(key)) return null
        val v = obj.optDouble(key, Double.NaN)
        return if (v.isFinite() && v >= 0.0) v else null
    }

    showSheet(uiText("Session & performance", "Sesión y rendimiento"), hostName.ifBlank { null }) { dialog, body ->
        val thread = threads().find { it.optString("id") == selected }
        val usage = thread?.optJSONObject("token_usage")

        val tokenCard = column().apply {
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 14)
            setPadding(dp(14), dp(12), dp(14), dp(12))
        }
        val tokenHdr = row().apply { gravity = Gravity.CENTER_VERTICAL }
        tokenHdr.addView(
            text(uiText("Chat tokens", "Tokens del chat"), 14, CockpitTheme.ink, bold = true),
            LinearLayout.LayoutParams(0, -2, 1f),
        )
        tokenHdr.addView(text(usage?.let { fmtLong(it.optLong("total", -1L)) } ?: "—", 18, CockpitTheme.ink, bold = true))
        tokenCard.addView(tokenHdr, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

        val tokenGrid = row().apply {
            setPadding(0, dp(10), 0, 0)
            background = cardDrawable(Color.TRANSPARENT, Color.TRANSPARENT, 0)
        }
        fun tokenCell(label: String, value: String, valueColor: Int = CockpitTheme.ink) = column().apply {
            gravity = Gravity.CENTER_HORIZONTAL
            addView(text(label, 11, CockpitTheme.muted))
            addView(text(value, 14, valueColor, bold = true).apply { setPadding(0, dp(3), 0, 0) })
        }
        tokenGrid.addView(tokenCell(uiText("Input", "Entrada"), usage?.let { fmtLong(it.optLong("input", -1L)) } ?: "—"), LinearLayout.LayoutParams(0, -2, 1f))
        tokenGrid.addView(tokenCell(uiText("Output", "Salida"), usage?.let { fmtLong(it.optLong("output", -1L)) } ?: "—"), LinearLayout.LayoutParams(0, -2, 1f))
        tokenGrid.addView(tokenCell(uiText("Cache", "Caché"), usage?.let { fmtLong(it.optLong("cache", -1L)) } ?: "—", CockpitTheme.connectedGreen), LinearLayout.LayoutParams(0, -2, 1f))
        tokenCard.addView(tokenGrid, LinearLayout.LayoutParams(-1, -2))
        body.addView(tokenCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

        val perfCard = column().apply {
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 14)
            setPadding(dp(14), dp(12), dp(14), dp(12))
        }
        val perfHdr = row().apply { gravity = Gravity.CENTER_VERTICAL }
        perfHdr.addView(
            text(uiText("PC performance", "Rendimiento del equipo"), 14, CockpitTheme.ink, bold = true),
            LinearLayout.LayoutParams(0, -2, 1f),
        )
        val statusTv = text(uiText("Loading…", "Cargando…"), 12, CockpitTheme.muted)
        perfHdr.addView(statusTv)
        perfCard.addView(perfHdr, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

        class MetricRow(val root: LinearLayout, val fill: View, val pctTv: TextView, val detailTv: TextView)
        fun makeMetricRow(label: String): MetricRow {
            val box = column().apply { visibility = View.GONE }
            val line = row().apply { gravity = Gravity.CENTER_VERTICAL }
            line.addView(text(label, 13, CockpitTheme.ink, bold = true), LinearLayout.LayoutParams(dp(48), -2))
            val track = android.widget.FrameLayout(this).apply {
                background = cardDrawable(CockpitTheme.border, Color.TRANSPARENT, 4)
            }
            val fill = View(this).apply {
                background = cardDrawable(CockpitTheme.accent, Color.TRANSPARENT, 4)
            }
            track.addView(fill, android.widget.FrameLayout.LayoutParams(0, dp(6)))
            line.addView(track, LinearLayout.LayoutParams(0, dp(6), 1f).apply { marginEnd = dp(10) })
            val pctTv = text("—", 13, CockpitTheme.ink, bold = true).apply { gravity = Gravity.END }
            line.addView(pctTv, LinearLayout.LayoutParams(dp(50), -2))
            box.addView(line, LinearLayout.LayoutParams(-1, -2))
            val detailTv = text("", 11, CockpitTheme.muted).apply {
                setPadding(dp(48), dp(2), 0, 0)
                visibility = View.GONE
            }
            box.addView(detailTv, LinearLayout.LayoutParams(-1, -2))
            perfCard.addView(box, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })
            return MetricRow(box, fill, pctTv, detailTv)
        }

        val cpuRow = makeMetricRow("CPU")
        val gpuRow = makeMetricRow("GPU")
        val ramRow = makeMetricRow("RAM")
        val diskRow = makeMetricRow(uiText("Disk", "Disco"))

        fun bindMetric(r: MetricRow, pct: Double?, detail: String? = null) {
            if (pct == null) {
                r.root.visibility = View.GONE
                return
            }
            val clamped = pct.coerceIn(0.0, 100.0)
            r.root.visibility = View.VISIBLE
            r.pctTv.text = "${numFmt.format(clamped)}%"
            val barColor = when {
                clamped >= 90.0 -> CockpitTheme.dangerRed
                clamped >= 75.0 -> CockpitTheme.workingAmber
                else -> CockpitTheme.accent
            }
            r.fill.background = cardDrawable(barColor, Color.TRANSPARENT, 4)
            val parentTrack = r.fill.parent as? View
            parentTrack?.post {
                val w = ((parentTrack.width * clamped) / 100.0).toInt().coerceAtLeast(if (clamped > 0.0) dp(3) else 0)
                r.fill.layoutParams = android.widget.FrameLayout.LayoutParams(w, dp(6))
            }
            if (!detail.isNullOrBlank()) {
                r.detailTv.text = detail
                r.detailTv.visibility = View.VISIBLE
            } else {
                r.detailTv.visibility = View.GONE
            }
        }

        body.addView(perfCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

        val alive = AtomicBoolean(true)
        var pollTask: Runnable? = null
        fun schedulePoll(delayMs: Long) {
            val task = Runnable {
                val target = node
                if (!alive.get() || isDestroyed || !dialog.isShowing || target == null) return@Runnable
                worker.execute {
                    val res = runCatching { callNode(target, "/v1/performance") }.getOrNull()
                    ui.post {
                        if (!alive.get() || isDestroyed || !dialog.isShowing) return@post
                        val cpu = optNum(res, "cpu_pct")
                        val gpu = optNum(res, "gpu_pct")
                        val ram = optNum(res, "ram_used_pct")
                        val ramUsed = optNum(res, "ram_used_gb")
                        val ramFree = optNum(res, "ram_free_gb")
                        val disk = optNum(res, "disk_used_pct")
                        val diskFree = optNum(res, "disk_free_gb")
                        val hasAny = listOf(cpu, gpu, ram, ramUsed, ramFree, disk, diskFree).any { it != null }
                        statusTv.text = if (hasAny) "" else uiText("Unavailable", "No disponible")
                        val ramParts = mutableListOf<String>()
                        ramUsed?.let { ramParts.add("${numFmt.format(it)}${uiText(" GiB used", " GiB en uso")}") }
                        ramFree?.let { ramParts.add("${numFmt.format(it)}${uiText(" GiB free", " GiB libres")}") }
                        val diskDetail = diskFree?.let { "${numFmt.format(it)}${uiText(" GiB free", " GiB libres")}" }
                        bindMetric(cpuRow, cpu)
                        bindMetric(gpuRow, gpu)
                        bindMetric(ramRow, ram, ramParts.joinToString(" · "))
                        bindMetric(diskRow, disk, diskDetail)
                        schedulePoll(if (hasAny) 2_000L else 15_000L)
                    }
                }
            }
            pollTask = task
            ui.postDelayed(task, delayMs)
        }
        dialog.setOnDismissListener {
            alive.set(false)
            pollTask?.let { ui.removeCallbacks(it) }
        }
        if (node == null) {
            statusTv.text = uiText("Unavailable", "No disponible")
        } else {
            schedulePoll(0L)
        }

        val closeAction = pillButton(uiText("Close", "Cerrar"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 14, bold = true) { dialog.dismiss() }.apply {
            minHeight = dp(46)
            background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12)
        }
        body.addView(closeAction, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(4) })
    }
}
