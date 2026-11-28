package com.cockpit.mobile

import android.graphics.Color
import android.graphics.Typeface
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import org.json.JSONArray

/**
 * Controles de selección de modelo IA, deslizador táctil de ritmo/esfuerzo,
 * cuotas en tiempo real y perfiles de permisos del agente.
 */

internal fun CockpitActivity.connectedModelsFromSnapshot(): List<ConnectedModelOpt> {
    val arr = snapshot.optJSONArray("models") ?: JSONArray()
    val out = mutableListOf<ConnectedModelOpt>()
    for (i in 0 until arr.length()) {
        val m = arr.optJSONObject(i) ?: continue
        val id = m.optString("id").trim()
        if (id.isBlank() || id.startsWith("opencode-go/") || id.equals("groq/qwen/qwen3.8-27b", ignoreCase = true)) continue
        val lbl = m.optString("label").ifBlank { id }
        val prov = m.optString("provider").ifBlank { m.optString("kind").ifBlank { "IA" } }
        val rem = if (m.has("remaining_pct") && !m.isNull("remaining_pct")) m.optInt("remaining_pct") else null
        out.add(ConnectedModelOpt(id, lbl, prov, m.optBoolean("free"), rem))
    }
    return out
}

/** Deslizador táctil con relleno progresivo para ritmo (Modo Sencillo) o esfuerzo (Modo Pro). */
internal fun CockpitActivity.buildLiquidSlider(
    stops: List<Pair<String, String>>,
    initialIndex: Int,
    onSelected: (Int) -> Unit,
): View {
    var curIx = initialIndex.coerceIn(0, (stops.size - 1).coerceAtLeast(0))
    val wrap = column()

    val header = row().apply { gravity = Gravity.CENTER_VERTICAL }
    header.addView(text(if (proMode) "ESFUERZO" else "RITMO", 11, CockpitTheme.muted).apply {
        typeface = Typeface.DEFAULT_BOLD
        letterSpacing = 0.06f
    }, LinearLayout.LayoutParams(0, -2, 1f))
    val activeName = text(stops[curIx].first, 12, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD }
    header.addView(activeName)
    wrap.addView(header, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })

    val frame = android.widget.FrameLayout(this).apply {
        background = cardDrawable(CockpitTheme.inputBg, CockpitTheme.border, 15)
    }
    val fillView = View(this).apply {
        background = cardDrawable(CockpitTheme.activeBg, CockpitTheme.hairlineStrong, 14)
    }
    val fillParams = android.widget.FrameLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT)
    frame.addView(fillView, fillParams)

    val stopsRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
    val stopContainers = mutableListOf<LinearLayout>()
    val descTv = text(stops[curIx].second, 12, CockpitTheme.dim)

    fun applyVisual(idx: Int) {
        curIx = idx.coerceIn(0, stops.size - 1)
        activeName.text = stops[curIx].first
        descTv.text = stops[curIx].second
        val w = frame.width
        if (w > 0) {
            fillParams.width = ((w * (curIx + 1)) / stops.size).coerceAtLeast(dp(36))
            fillView.layoutParams = fillParams
        }
        for ((sIx, cell) in stopContainers.withIndex()) {
            cell.removeAllViews()
            if (sIx == curIx) {
                cell.addView(text(stops[sIx].first, 12, CockpitTheme.ink).apply {
                    typeface = Typeface.DEFAULT_BOLD
                    maxLines = 1
                })
            } else {
                val dotCol = if (sIx < curIx) CockpitTheme.muted else CockpitTheme.dim
                cell.addView(View(this).apply { background = circle(dotCol) }, LinearLayout.LayoutParams(dp(5), dp(5)))
            }
        }
    }

    for (i in stops.indices) {
        val cell = row().apply { gravity = Gravity.CENTER }
        stopContainers.add(cell)
        stopsRow.addView(cell, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f))
    }
    frame.addView(stopsRow, android.widget.FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
    frame.post { applyVisual(curIx) }

    frame.setOnTouchListener { v, ev ->
        when (ev.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN, android.view.MotionEvent.ACTION_MOVE -> {
                v.parent?.requestDisallowInterceptTouchEvent(true)
                val frac = (ev.x / v.width.coerceAtLeast(1)).coerceIn(0f, 0.999f)
                val next = (frac * stops.size).toInt().coerceIn(0, stops.size - 1)
                if (next != curIx) {
                    applyVisual(next)
                    onSelected(next)
                }
                true
            }
            else -> false
        }
    }

    wrap.addView(frame, LinearLayout.LayoutParams(-1, dp(46)))
    wrap.addView(descTv, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6) })
    return wrap
}

internal fun CockpitActivity.openAiControlSheet() {
    if (localAiMode) {
        openLocalAiControlSheet()
        return
    }
    val connected = connectedModelsFromSnapshot()
    if (!proMode) {
        openSimpleAiSheet(connected)
        return
    }
    openProAiSheet(connected)
}

private fun profileDisplay(profile: String): Pair<String, CockpitIcon> = when (profile) {
    "AcceptEdits" -> "Editar archivos" to CockpitIcon.PENCIL
    "FullAutoBypass" -> "Full Auto" to CockpitIcon.SHIELD
    else -> "Solo lectura" to CockpitIcon.LOCK
}

private fun CockpitActivity.openSimpleAiSheet(connected: List<ConnectedModelOpt>) {
    val paceStops = listOf(
        "Rápido" to "Respuestas directas y veloces para preguntas simples",
        "Equilibrado" to "El mejor balance entre velocidad y calidad",
        "Profundo" to "Piensa a fondo y coordina subagentes para tareas difíciles",
    )
    showSheet("Tu IA y ritmo", "Solo tus cuentas conectadas", hasInput = connected.size > 8) { dialog, body ->
        body.addView(buildLiquidSlider(paceStops, simplePaceIndex()) { nextPace ->
            selectedEffort = when (nextPace) {
                0 -> "low"
                2 -> "high"
                else -> "auto"
            }
            updateAiPillUi()
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

        if (!localAiMode) {
            val (permLbl, permIcon) = profileDisplay(selectedProfile)
            body.addView(sheetOptionCard(
                title = "Permisos",
                subtitle = permLbl,
                leadingIcon = permIcon,
                badgeText = "Cambiar ›",
                badgeFg = CockpitTheme.muted,
                badgeBg = CockpitTheme.elevated,
            ) {
                dialog.dismiss()
                pickProfile()
            }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })
        }

        body.addView(sectionHeader("Tus IAs disponibles", "${connected.size} activas"), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })

        val isAuto = selectedModelId.isNullOrBlank()
        val autoRow = sheetOptionCard(
            title = "Automático",
            subtitle = "Elige tu mejor IA y subagentes según la tarea",
            selectedItem = isAuto,
            leadingIcon = CockpitIcon.SPARKLES,
        ) {
            selectedModelId = null
            selectedModelLabel = null
            updateAiPillUi()
            dialog.dismiss()
        }
        body.addView(autoRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

        val listBox = column()
        fun populate(query: String) {
            listBox.removeAllViews()
            val q = query.trim().lowercase()
            val grouped = LinkedHashMap<String, MutableList<ConnectedModelOpt>>()
            for (m in connected) {
                if (q.isNotEmpty() && !m.label.lowercase().contains(q) && !m.provider.lowercase().contains(q)) continue
                grouped.getOrPut(m.provider) { mutableListOf() }.add(m)
            }
            for ((prov, items) in grouped) {
                listBox.addView(text(prov.uppercase(), 10, CockpitTheme.dim).apply {
                    typeface = Typeface.DEFAULT_BOLD
                    letterSpacing = 0.06f
                    setPadding(dp(4), dp(6), dp(4), dp(4))
                })
                for (m in items) {
                    val isCur = selectedModelId == m.id
                    val badge = when {
                        m.free -> "Gratis"
                        m.remainingPct != null && m.remainingPct < 35 -> "${m.remainingPct}%"
                        else -> null
                    }
                    val card = sheetOptionCard(
                        title = m.label,
                        selectedItem = isCur,
                        badgeText = badge,
                        badgeFg = if (m.free) CockpitTheme.connectedGreen else CockpitTheme.workingAmber,
                        badgeBg = if (m.free) CockpitTheme.greenTint else CockpitTheme.amberTint,
                    ) {
                        selectedModelId = m.id
                        selectedModelLabel = m.label
                        updateAiPillUi()
                        dialog.dismiss()
                    }
                    listBox.addView(card, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
                }
            }
            if (grouped.isEmpty()) {
                listBox.addView(text("Conecta tus cuentas en Cockpit Desktop o usa Automático.", 12, CockpitTheme.muted).apply {
                    setPadding(dp(6), dp(10), dp(6), dp(8))
                })
            }
        }
        if (connected.size > 8) {
            body.addView(searchField("Buscar modelo…") { populate(it) }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        }
        populate("")
        body.addView(listBox)
    }
}

private fun CockpitActivity.openProAiSheet(connected: List<ConnectedModelOpt>) {
    val curModel = connected.find { it.id == selectedModelId }
    val heroTitle = curModel?.label ?: "Automático"
    val heroSub = if (curModel != null) {
        val remStr = curModel.remainingPct?.let { " · $it% disponible" }.orEmpty()
        "${curModel.provider}$remStr"
    } else {
        "Router inteligente + subagentes automáticos"
    }
    val proEffortStops = listOf(
        "Auto" to "Nivel recomendado según el prompt",
        "Bajo" to "Respuestas rápidas y ligeras",
        "Med" to "Equilibrio velocidad y profundidad",
        "Alto" to "Análisis profundo y depuración",
        "Máx" to "Máximo esfuerzo de razonamiento",
    )
    val proEffortKeys = listOf("auto", "low", "medium", "high", "max")
    val initIx = proEffortKeys.indexOf(selectedEffort).coerceAtLeast(0)

    showSheet("Modelo y control Pro") { dialog, body ->
        val heroRow = sheetOptionCard(
            title = heroTitle,
            subtitle = heroSub,
            selectedItem = false,
            leadingIcon = CockpitIcon.SPARKLES,
            badgeText = "Cambiar ›",
            badgeFg = CockpitTheme.muted,
            badgeBg = CockpitTheme.elevated,
        ) {
            dialog.dismiss()
            pickModel()
        }
        body.addView(heroRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

        body.addView(buildLiquidSlider(proEffortStops, initIx) { idx ->
            selectedEffort = proEffortKeys[idx]
            updateAiPillUi()
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(16) })

        body.addView(sectionHeader("Control rápido"), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
        if (!localAiMode) {
            val (permLbl, permIcon) = profileDisplay(selectedProfile)
            body.addView(sheetOptionCard(title = "Permisos", subtitle = permLbl, leadingIcon = permIcon) {
                dialog.dismiss()
                pickProfile()
            }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
        }

        val curHost = if (localAiMode) "Solo teléfono" else "${if (activeEndpoint.startsWith("https://")) "Datos" else "Wi-Fi"} · ${node?.host?.removePrefix("Cockpit · ").orEmpty().ifBlank { "Mi PC" }}"
        body.addView(sheetOptionCard(title = "Ejecutar en", subtitle = curHost, leadingIcon = CockpitIcon.MONITOR) {
            dialog.dismiss()
            showNodes()
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

        val quotas = snapshot.optJSONArray("quotas") ?: JSONArray()
        if (quotas.length() > 0) {
            body.addView(sectionHeader("Cuotas en vivo"), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
            val grid = column()
            var i = 0
            while (i < quotas.length()) {
                val pairRow = row()
                for (col in 0..1) {
                    val q = quotas.optJSONObject(i + col) ?: continue
                    val qName = q.optString("name")
                    val pct = if (q.has("remaining_pct") && !q.isNull("remaining_pct")) q.optInt("remaining_pct") else -1
                    val box = column().apply {
                        background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 11)
                        setPadding(dp(11), dp(8), dp(11), dp(8))
                    }
                    val h = row().apply { gravity = Gravity.CENTER_VERTICAL }
                    h.addView(text(qName, 12, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD }, LinearLayout.LayoutParams(0, -2, 1f))
                    h.addView(text(if (pct >= 0) "$pct%" else "OK", 11, if (pct in 0..20) CockpitTheme.dangerRed else CockpitTheme.muted))
                    box.addView(h, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(5) })
                    val barBg = android.widget.FrameLayout(this).apply {
                        background = cardDrawable(CockpitTheme.elevated, Color.TRANSPARENT, 3)
                    }
                    val fillFrac = if (pct >= 0) pct.coerceIn(0, 100) / 100f else 1f
                    barBg.addView(View(this).apply {
                        background = cardDrawable(if (pct in 0..20) CockpitTheme.dangerRed else CockpitTheme.ink, Color.TRANSPARENT, 3)
                    }, android.widget.FrameLayout.LayoutParams(dp((110 * fillFrac).toInt().coerceAtLeast(6)), dp(3)))
                    box.addView(barBg, LinearLayout.LayoutParams(-1, dp(3)))
                    pairRow.addView(box, LinearLayout.LayoutParams(0, -2, 1f).apply { if (col == 0) rightMargin = dp(8) })
                }
                grid.addView(pairRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
                i += 2
            }
            body.addView(grid)
        }
    }
}

internal fun CockpitActivity.pickModel() {
    val connected = connectedModelsFromSnapshot()
    showSheet("Tus IAs disponibles", "${connected.size} conectadas", hasInput = connected.size > 6) { dialog, body ->
        val listBox = column()
        fun populate(query: String) {
            listBox.removeAllViews()
            val q = query.trim().lowercase()
            if (q.isEmpty() || "automático".contains(q) || "auto".contains(q)) {
                listBox.addView(sheetOptionCard(
                    title = "Automático",
                    subtitle = "Cockpit elige el mejor modelo conectado según cuota y tarea",
                    selectedItem = selectedModelId == null,
                    leadingIcon = CockpitIcon.SPARKLES,
                ) {
                    selectedModelId = null
                    selectedModelLabel = null
                    updateAiPillUi()
                    dialog.dismiss()
                }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
            }
            for (m in connected) {
                if (q.isNotEmpty() && !m.label.lowercase().contains(q) && !m.provider.lowercase().contains(q) && !(m.id?.lowercase()?.contains(q) == true)) continue
                val isCur = selectedModelId == m.id
                val remStr = m.remainingPct?.let { " · $it%" }.orEmpty()
                val card = sheetOptionCard(
                    title = m.label,
                    subtitle = "${m.provider}$remStr",
                    selectedItem = isCur,
                    badgeText = if (m.free) "Gratis" else null,
                    badgeFg = CockpitTheme.connectedGreen,
                    badgeBg = CockpitTheme.greenTint,
                ) {
                    selectedModelId = m.id
                    selectedModelLabel = m.label
                    updateAiPillUi()
                    dialog.dismiss()
                }
                listBox.addView(card, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
            }
        }
        if (connected.size > 6) {
            val searchRow = searchField("Filtrar modelo…") { populate(it) }
            body.addView(searchRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })
        }
        populate("")
        body.addView(listBox)
    }
}

internal fun CockpitActivity.pickProfile() {
    data class ProfileOpt(val value: String, val label: String, val shortLabel: String, val desc: String, val icon: CockpitIcon)
    val opts = listOf(
        ProfileOpt("SafeReadOnly", "Solo lectura", "Lectura", "Consulta y análisis sin modificar archivos", CockpitIcon.LOCK),
        ProfileOpt("AcceptEdits", "Editar archivos", "Editar", "Permite cambios en el repositorio", CockpitIcon.PENCIL),
        ProfileOpt("FullAutoBypass", "Full Auto", "Full Auto", "Acceso completo (requiere equipo de confianza)", CockpitIcon.SHIELD),
    )
    val trustNote = when (isTrustedDevice) {
        true -> "Dispositivo de confianza: Editar y Full Auto activos"
        false -> "Solo lectura activo · Pulsa 'Confiar' en Cockpit Desktop › Equipos para Editar/Full Auto"
        null -> "Requiere 'Confiar' en Cockpit Desktop › Equipos para Editar/Full Auto"
    }
    showSheet("Permisos", trustNote) { dialog, body ->
        for (opt in opts) {
            val card = sheetOptionCard(
                title = opt.label,
                subtitle = opt.desc,
                selectedItem = selectedProfile == opt.value,
                leadingIcon = opt.icon,
            ) {
                selectedProfile = opt.value
                updateAiPillUi()
                dialog.dismiss()
            }
            body.addView(card, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        }
    }
}
