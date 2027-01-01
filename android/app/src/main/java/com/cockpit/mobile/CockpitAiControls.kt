// cockpit-size: Android AI controls unify simple/pro sheets, provider filter strip, slider, and profile picker in one activity extension file.
package com.cockpit.mobile

import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import android.view.Gravity
import android.view.KeyEvent
import android.view.accessibility.AccessibilityNodeInfo
import kotlin.math.roundToInt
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
        val prov = m.optString("provider").ifBlank { m.optString("kind").ifBlank { uiText("AI", "IA") } }
        val rem = if (m.has("remaining_pct") && !m.isNull("remaining_pct")) m.optInt("remaining_pct") else null
        out.add(ConnectedModelOpt(id, lbl, prov, m.optBoolean("free"), rem))
    }
    return out
}

/** Deslizador táctil con relleno progresivo para ritmo (Modo Sencillo) o esfuerzo (Modo Pro). */
internal fun CockpitActivity.buildPillSlider(
    stops: List<Pair<String, String>>,
    initialIndex: Int,
    onSelected: (Int) -> Unit,
): View {
    require(stops.isNotEmpty())
    var curIx = initialIndex.coerceIn(stops.indices)
    val wrap = column()

    val header = row().apply { gravity = Gravity.CENTER_VERTICAL }
    val name = if (proMode) uiText("EFFORT", "ESFUERZO") else uiText("PACE", "RITMO")
    header.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    header.addView(text(name, 11, CockpitTheme.muted).apply {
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

    val stopsRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
    }
    val stopContainers = mutableListOf<LinearLayout>()
    val descTv = text(stops[curIx].second, 12, CockpitTheme.dim)

    fun applyVisual(idx: Int) {
        curIx = idx.coerceIn(0, stops.size - 1)
        frame.contentDescription = "$name, ${stops[curIx].first}"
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

    // Keep touch, keyboard and TalkBack on the same discrete model values.
    fun selectStop(index: Int): Boolean {
        if (index !in stops.indices || index == curIx) return false
        applyVisual(index)
        onSelected(index)
        return true
    }

    frame.isFocusable = true
    frame.setOnFocusChangeListener { view, focused ->
        view.background = cardDrawable(CockpitTheme.inputBg, if (focused) CockpitTheme.accent else CockpitTheme.border, 15)
    }
    frame.setOnKeyListener { _, key, event ->
        if (event.action != KeyEvent.ACTION_DOWN) return@setOnKeyListener false
        when (key) {
            KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_MINUS -> selectStop(curIx - 1)
            KeyEvent.KEYCODE_DPAD_RIGHT, KeyEvent.KEYCODE_PLUS -> selectStop(curIx + 1)
            KeyEvent.KEYCODE_MOVE_HOME -> selectStop(0)
            KeyEvent.KEYCODE_MOVE_END -> selectStop(stops.lastIndex)
            else -> false
        }
    }
    frame.accessibilityDelegate = object : View.AccessibilityDelegate() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            info.className = android.widget.SeekBar::class.java.name
            info.isScrollable = stops.size > 1
            info.rangeInfo = AccessibilityNodeInfo.RangeInfo.obtain(
                AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_INT, 0f, stops.lastIndex.toFloat(), curIx.toFloat()
            )
            if (curIx > 0) info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_BACKWARD)
            if (curIx < stops.lastIndex) info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_FORWARD)
            info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_PROGRESS)
        }

        override fun performAccessibilityAction(host: View, action: Int, args: Bundle?): Boolean {
            return when (action) {
                AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD -> selectStop(curIx - 1)
                AccessibilityNodeInfo.ACTION_SCROLL_FORWARD -> selectStop(curIx + 1)
                AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_PROGRESS.id -> {
                    val value = args?.getFloat(AccessibilityNodeInfo.ACTION_ARGUMENT_PROGRESS_VALUE, Float.NaN)
                    value != null && value.isFinite() && selectStop(value.roundToInt())
                }
                else -> super.performAccessibilityAction(host, action, args)
            }
        }
    }

    frame.setOnTouchListener { v, ev ->
        when (ev.actionMasked) {
            android.view.MotionEvent.ACTION_DOWN, android.view.MotionEvent.ACTION_MOVE -> {
                v.parent?.requestDisallowInterceptTouchEvent(true)
                val frac = (ev.x / v.width.coerceAtLeast(1)).coerceIn(0f, 0.999f)
                val next = (frac * stops.size).toInt().coerceIn(0, stops.size - 1)
                selectStop(next)
                true
            }
            android.view.MotionEvent.ACTION_UP, android.view.MotionEvent.ACTION_CANCEL -> {
                v.parent?.requestDisallowInterceptTouchEvent(false)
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
    "AcceptEdits" -> uiText("Edit files", "Editar archivos") to CockpitIcon.PENCIL
    "FullAutoBypass" -> "Full Auto" to CockpitIcon.SHIELD
    else -> uiText("Read only", "Solo lectura") to CockpitIcon.LOCK
}

private fun CockpitActivity.openSimpleAiSheet(connected: List<ConnectedModelOpt>) {
    val paceStops = listOf(
        uiText("Fast", "Rápido") to uiText("Fast, direct answers to simple questions", "Respuestas directas y veloces para preguntas simples"),
        uiText("Balanced", "Equilibrado") to uiText("A balance of speed and quality", "El mejor balance entre velocidad y calidad"),
        uiText("Deep", "Profundo") to uiText("Thinks deeply and coordinates subagents for complex tasks", "Piensa a fondo y coordina subagentes para tareas difíciles"),
    )
    showSheet(uiText("Your AI and pace", "Tu IA y ritmo"), uiText("Only your connected accounts", "Solo tus cuentas conectadas"), hasInput = connected.size > 8) { dialog, body ->
        body.addView(buildPillSlider(paceStops, simplePaceIndex()) { nextPace ->
            selectedEffort = when (nextPace) {
                0 -> "low"
                2 -> "high"
                else -> "auto"
            }
            updateAiPillUi()
            pushThreadConfigToDesktop()
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

        if (!localAiMode) {
            val (permLbl, permIcon) = profileDisplay(selectedProfile)
            body.addView(sheetOptionCard(
                title = uiText("Permissions", "Permisos"),
                subtitle = permLbl,
                leadingIcon = permIcon,
                badgeText = uiText("Change ›", "Cambiar ›"),
                badgeFg = CockpitTheme.muted,
                badgeBg = CockpitTheme.elevated,
            ) {
                dialog.dismiss()
                pickProfile()
            }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })
        }

        body.addView(sectionHeader(uiText("Available AI models", "Tus IAs disponibles"), (if (MobileLanguage.english) "${connected.size} active" else "${connected.size} activas")), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })

        val isAuto = selectedModelId.isNullOrBlank()
        val autoRow = sheetOptionCard(
            title = uiText("Automatic", "Automático"),
            subtitle = uiText("Choose the best AI and subagents for your task", "Elige tu mejor IA y subagentes según la tarea"),
            selectedItem = isAuto,
            leadingIcon = CockpitIcon.SPARKLES,
        ) {
            selectedModelId = null
            selectedModelLabel = null
            updateAiPillUi()
            pushThreadConfigToDesktop()
            dialog.dismiss()
        }
        body.addView(autoRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

        val listBox = column()
        var activeProvTab: String? = null
        var lastQuery = ""
        val provStrip = android.widget.HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false }
        val provRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
        provStrip.addView(provRow)
        val provTabs: List<Triple<String?, String, CockpitAiBrand?>> = listOf(
            Triple(null, uiText("All", "Todos"), null),
            Triple("claude", "Claude", CockpitAiBrand.CLAUDE),
            Triple("codex", "Codex", CockpitAiBrand.OPENAI),
            Triple("gemini", "Gemini", CockpitAiBrand.GEMINI),
            Triple("grok", "Grok", CockpitAiBrand.XAI),
            Triple("free", "$0", CockpitAiBrand.OPENCODE),
        )
        fun matchesProvTab(m: ConnectedModelOpt, tab: String?): Boolean {
            if (tab == null) return true
            val b = CockpitBrandIcons.resolve(m.provider, m.label)
            return when (tab) {
                "claude" -> b == CockpitAiBrand.CLAUDE
                "codex" -> b == CockpitAiBrand.OPENAI
                "gemini" -> b == CockpitAiBrand.GEMINI || b == CockpitAiBrand.ANTIGRAVITY
                "grok" -> b == CockpitAiBrand.XAI
                "free" -> m.free || b == CockpitAiBrand.OPENCODE || b == CockpitAiBrand.OPENROUTER
                else -> true
            }
        }
        lateinit var renderProvTabs: () -> Unit
        fun populate(query: String) {
            lastQuery = query
            listBox.removeAllViews()
            val q = query.trim().lowercase()
            val grouped = LinkedHashMap<String, MutableList<ConnectedModelOpt>>()
            for (m in connected) {
                if (!matchesProvTab(m, activeProvTab)) continue
                if (q.isNotEmpty() && !m.label.lowercase().contains(q) && !m.provider.lowercase().contains(q)) continue
                grouped.getOrPut(m.provider) { mutableListOf() }.add(m)
            }
            if (activeProvTab == "grok" && grouped.isEmpty()) {
                listBox.addView(sheetOptionCard(
                    title = "Grok · xAI",
                    subtitle = uiText("Connect Grok CLI / XAI_API_KEY on Desktop or paste xai-... in Local AI.", "Conecta Grok CLI / XAI_API_KEY en Desktop o pega xai-... en IA local."),
                    selectedItem = false,
                    leadingDrawable = CockpitBrandIcons.drawable(CockpitAiBrand.XAI, dp(16)),
                ) { dialog.dismiss() }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(4) })
                return
            }
            for ((prov, items) in grouped) {
                val provBrand = CockpitBrandIcons.resolve(prov, items.firstOrNull()?.label)
                val provHdr = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(dp(4), dp(8), dp(4), dp(5))
                    addView(
                        android.widget.ImageView(this@openSimpleAiSheet).apply {
                            setImageDrawable(CockpitBrandIcons.drawable(provBrand, dp(13)))
                            scaleType = android.widget.ImageView.ScaleType.FIT_CENTER
                        },
                        LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(6) },
                    )
                    addView(text(prov.uppercase(), 10, CockpitTheme.dim).apply {
                        typeface = Typeface.DEFAULT_BOLD
                        letterSpacing = 0.06f
                    })
                }
                listBox.addView(provHdr)
                for (m in items) {
                    val isCur = selectedModelId == m.id
                    val mBrand = CockpitBrandIcons.resolve(m.provider, m.label)
                    val badge = when {
                        m.free -> uiText("Free", "Gratis")
                        m.remainingPct != null && m.remainingPct < 35 -> "${m.remainingPct}%"
                        else -> null
                    }
                    val card = sheetOptionCard(
                        title = m.label,
                        selectedItem = isCur,
                        badgeText = badge,
                        badgeFg = if (m.free) CockpitTheme.connectedGreen else CockpitTheme.workingAmber,
                        badgeBg = if (m.free) CockpitTheme.greenTint else CockpitTheme.amberTint,
                        leadingDrawable = CockpitBrandIcons.drawable(mBrand, dp(16)),
                    ) {
                        selectedModelId = m.id
                        selectedModelLabel = m.label
                        updateAiPillUi()
                        pushThreadConfigToDesktop()
                        dialog.dismiss()
                    }
                    listBox.addView(card, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
                }
            }
            if (grouped.isEmpty()) {
                listBox.addView(text(uiText("Connect your accounts in Cockpit Desktop or use Automatic.", "Conecta tus cuentas en Cockpit Desktop o usa Automático."), 12, CockpitTheme.muted).apply {
                    setPadding(dp(6), dp(10), dp(6), dp(8))
                })
            }
        }
        renderProvTabs = {
            provRow.removeAllViews()
            for ((key, lbl, brand) in provTabs) {
                val isOn = activeProvTab == key
                val showText = isOn || key == null || key == "free"
                val chip = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    background = cardDrawable(
                        if (isOn) CockpitTheme.activeBg else CockpitTheme.card,
                        if (isOn) CockpitTheme.accent else CockpitTheme.border,
                        99,
                    )
                    setPadding(dp(if (showText) 10 else 8), dp(6), dp(if (showText) 10 else 8), dp(6))
                    contentDescription = lbl
                    setOnClickListener {
                        activeProvTab = key
                        renderProvTabs()
                        populate(lastQuery)
                    }
                }
                if (brand != null) {
                    chip.addView(
                        android.widget.ImageView(this@openSimpleAiSheet).apply {
                            setImageDrawable(CockpitBrandIcons.drawable(brand, dp(13)))
                            scaleType = android.widget.ImageView.ScaleType.FIT_CENTER
                        },
                        LinearLayout.LayoutParams(dp(13), dp(13)).apply { if (showText) rightMargin = dp(5) },
                    )
                }
                if (showText) {
                    chip.addView(text(lbl, 11, if (isOn) CockpitTheme.ink else CockpitTheme.muted).apply {
                        if (isOn) typeface = Typeface.DEFAULT_BOLD
                    })
                }
                provRow.addView(chip, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
            }
        }
        renderProvTabs()
        body.addView(provStrip, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        if (connected.size > 8) {
            body.addView(searchField(uiText("Search models…", "Buscar modelo…")) { populate(it) }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        }
        populate("")
        body.addView(listBox)
    }
}

private fun CockpitActivity.openProAiSheet(connected: List<ConnectedModelOpt>) {
    val curModel = connected.find { it.id == selectedModelId }
    val heroTitle = curModel?.label ?: uiText("Automatic", "Automático")
    val heroSub = if (curModel != null) {
        val remStr = curModel.remainingPct?.let { (if (MobileLanguage.english) " · $it% available" else " · $it% disponible") }.orEmpty()
        "${curModel.provider}$remStr"
    } else {
        uiText("Smart routing and automatic subagents", "Router inteligente + subagentes automáticos")
    }
    val proEffortStops = listOf(
        "Auto" to uiText("Recommended effort for your prompt", "Nivel recomendado según el prompt"),
        uiText("Low", "Bajo") to uiText("Quick, lightweight answers", "Respuestas rápidas y ligeras"),
        "Med" to uiText("A balance of speed and depth", "Equilibrio velocidad y profundidad"),
        uiText("High", "Alto") to uiText("In-depth analysis and debugging", "Análisis profundo y depuración"),
        "XHigh" to uiText("Extra-high reasoning effort", "Esfuerzo de razonamiento extra alto"),
        uiText("Max", "Máx") to uiText("Maximum reasoning effort", "Máximo esfuerzo de razonamiento"),
    )
    val proEffortKeys = listOf("auto", "low", "medium", "high", "xhigh", "max")
    val initIx = proEffortKeys.indexOf(selectedEffort).coerceAtLeast(0)

    showSheet(uiText("Model and pro controls", "Modelo y control Pro")) { dialog, body ->
        val heroBrand = if (curModel != null) {
            CockpitBrandIcons.resolve(curModel.provider, curModel.label)
        } else {
            CockpitAiBrand.AUTO
        }
        val heroRow = sheetOptionCard(
            title = heroTitle,
            subtitle = heroSub,
            selectedItem = false,
            leadingDrawable = CockpitBrandIcons.drawable(heroBrand, dp(16)),
            badgeText = uiText("Change ›", "Cambiar ›"),
            badgeFg = CockpitTheme.muted,
            badgeBg = CockpitTheme.elevated,
        ) {
            dialog.dismiss()
            pickModel()
        }
        body.addView(heroRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

        body.addView(buildPillSlider(proEffortStops, initIx) { idx ->
            selectedEffort = proEffortKeys[idx]
            updateAiPillUi()
            pushThreadConfigToDesktop()
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(16) })

        body.addView(sectionHeader(uiText("Quick controls", "Control rápido")), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
        if (!localAiMode) {
            val (permLbl, permIcon) = profileDisplay(selectedProfile)
            body.addView(sheetOptionCard(title = uiText("Permissions", "Permisos"), subtitle = permLbl, leadingIcon = permIcon) {
                dialog.dismiss()
                pickProfile()
            }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
        }

        val curHost = if (localAiMode) uiText("Phone only", "Solo teléfono") else "${if (activeEndpoint.startsWith("https://")) uiText("Cellular", "Datos") else "Wi-Fi"} · ${cleanMobileDeviceName(node?.host)}"
        body.addView(sheetOptionCard(title = uiText("Run on", "Ejecutar en"), subtitle = curHost, leadingIcon = CockpitIcon.MONITOR) {
            dialog.dismiss()
            showNodes()
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

        val quotas = snapshot.optJSONArray("quotas") ?: JSONArray()
        if (quotas.length() > 0) {
            body.addView(sectionHeader(uiText("Live quotas", "Cuotas en vivo")), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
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
                    val qBrand = CockpitBrandIcons.resolve(qName, qName)
                    val h = row().apply { gravity = Gravity.CENTER_VERTICAL }
                    h.addView(
                        android.widget.ImageView(this).apply {
                            setImageDrawable(CockpitBrandIcons.drawable(qBrand, dp(13)))
                            scaleType = android.widget.ImageView.ScaleType.FIT_CENTER
                        },
                        LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(6) },
                    )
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
    showSheet(uiText("Available AI models", "Tus IAs disponibles"), (if (MobileLanguage.english) "${connected.size} connected" else "${connected.size} conectadas"), hasInput = connected.size > 6) { dialog, body ->
        val listBox = column()
        var activeProvTab: String? = null
        var lastQuery = ""
        val provStrip = android.widget.HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false }
        val provRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
        provStrip.addView(provRow)
        val provTabs: List<Triple<String?, String, CockpitAiBrand?>> = listOf(
            Triple(null, uiText("All", "Todos"), null),
            Triple("claude", "Claude", CockpitAiBrand.CLAUDE),
            Triple("codex", "Codex", CockpitAiBrand.OPENAI),
            Triple("gemini", "Gemini", CockpitAiBrand.GEMINI),
            Triple("grok", "Grok", CockpitAiBrand.XAI),
            Triple("free", "$0", CockpitAiBrand.OPENCODE),
        )
        fun matchesProvTab(m: ConnectedModelOpt, tab: String?): Boolean {
            if (tab == null) return true
            val b = CockpitBrandIcons.resolve(m.provider, m.label)
            return when (tab) {
                "claude" -> b == CockpitAiBrand.CLAUDE
                "codex" -> b == CockpitAiBrand.OPENAI
                "gemini" -> b == CockpitAiBrand.GEMINI || b == CockpitAiBrand.ANTIGRAVITY
                "grok" -> b == CockpitAiBrand.XAI
                "free" -> m.free || b == CockpitAiBrand.OPENCODE || b == CockpitAiBrand.OPENROUTER
                else -> true
            }
        }
        lateinit var renderProvTabs: () -> Unit
        fun populate(query: String) {
            lastQuery = query
            listBox.removeAllViews()
            val q = query.trim().lowercase()
            if (activeProvTab == null && (q.isEmpty() || uiText("automatic", "automático").contains(q) || "auto".contains(q))) {
                listBox.addView(sheetOptionCard(
                    title = uiText("Automatic", "Automático"),
                    subtitle = uiText("Cockpit chooses the best connected model for your quota and task", "Cockpit elige el mejor modelo conectado según cuota y tarea"),
                    selectedItem = selectedModelId == null,
                    leadingIcon = CockpitIcon.SPARKLES,
                ) {
                    selectedModelId = null
                    selectedModelLabel = null
                    updateAiPillUi()
                    pushThreadConfigToDesktop()
                    dialog.dismiss()
                }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
            }
            var shown = 0
            for (m in connected) {
                if (!matchesProvTab(m, activeProvTab)) continue
                if (q.isNotEmpty() && !m.label.lowercase().contains(q) && !m.provider.lowercase().contains(q) && !(m.id?.lowercase()?.contains(q) == true)) continue
                shown += 1
                val isCur = selectedModelId == m.id
                val mBrand = CockpitBrandIcons.resolve(m.provider, m.label)
                val remStr = m.remainingPct?.let { " · $it%" }.orEmpty()
                val card = sheetOptionCard(
                    title = m.label,
                    subtitle = "${m.provider}$remStr",
                    selectedItem = isCur,
                    badgeText = if (m.free) uiText("Free", "Gratis") else null,
                    badgeFg = CockpitTheme.connectedGreen,
                    badgeBg = CockpitTheme.greenTint,
                    leadingDrawable = CockpitBrandIcons.drawable(mBrand, dp(16)),
                ) {
                    selectedModelId = m.id
                    selectedModelLabel = m.label
                    updateAiPillUi()
                    pushThreadConfigToDesktop()
                    dialog.dismiss()
                }
                listBox.addView(card, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
            }
            if (activeProvTab == "grok" && shown == 0) {
                listBox.addView(sheetOptionCard(
                    title = "Grok · xAI",
                    subtitle = uiText("Connect Grok CLI / XAI_API_KEY on Desktop or paste xai-... in Local AI.", "Conecta Grok CLI / XAI_API_KEY en Desktop o pega xai-... en IA local."),
                    selectedItem = false,
                    leadingDrawable = CockpitBrandIcons.drawable(CockpitAiBrand.XAI, dp(16)),
                ) { dialog.dismiss() }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(4) })
            }
        }
        renderProvTabs = {
            provRow.removeAllViews()
            for ((key, lbl, brand) in provTabs) {
                val isOn = activeProvTab == key
                val showText = isOn || key == null || key == "free"
                val chip = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    background = cardDrawable(
                        if (isOn) CockpitTheme.activeBg else CockpitTheme.card,
                        if (isOn) CockpitTheme.accent else CockpitTheme.border,
                        99,
                    )
                    setPadding(dp(if (showText) 10 else 8), dp(6), dp(if (showText) 10 else 8), dp(6))
                    contentDescription = lbl
                    setOnClickListener {
                        activeProvTab = key
                        renderProvTabs()
                        populate(lastQuery)
                    }
                }
                if (brand != null) {
                    chip.addView(
                        android.widget.ImageView(this@pickModel).apply {
                            setImageDrawable(CockpitBrandIcons.drawable(brand, dp(13)))
                            scaleType = android.widget.ImageView.ScaleType.FIT_CENTER
                        },
                        LinearLayout.LayoutParams(dp(13), dp(13)).apply { if (showText) rightMargin = dp(5) },
                    )
                }
                if (showText) {
                    chip.addView(text(lbl, 11, if (isOn) CockpitTheme.ink else CockpitTheme.muted).apply {
                        if (isOn) typeface = Typeface.DEFAULT_BOLD
                    })
                }
                provRow.addView(chip, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
            }
        }
        renderProvTabs()
        body.addView(provStrip, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        if (connected.size > 6) {
            val searchRow = searchField(uiText("Filter models…", "Filtrar modelo…")) { populate(it) }
            body.addView(searchRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })
        }
        populate("")
        body.addView(listBox)
    }
}

internal fun CockpitActivity.pickProfile() {
    data class ProfileOpt(val value: String, val label: String, val shortLabel: String, val desc: String, val icon: CockpitIcon)
    val opts = listOf(
        ProfileOpt("SafeReadOnly", uiText("Read only", "Solo lectura"), uiText("Read", "Lectura"), uiText("Inspect and analyze files without changing them", "Consulta y análisis sin modificar archivos"), CockpitIcon.LOCK),
        ProfileOpt("AcceptEdits", uiText("Edit files", "Editar archivos"), uiText("Edit", "Editar"), uiText("Allow changes in the repository", "Permite cambios en el repositorio"), CockpitIcon.PENCIL),
        ProfileOpt("FullAutoBypass", "Full Auto", "Full Auto", uiText("Full access (requires a trusted device)", "Acceso completo (requiere equipo de confianza)"), CockpitIcon.SHIELD),
    )
    val trustNote = when (isTrustedDevice) {
        true -> uiText("Trusted device. Edit and Full Auto are available", "Dispositivo de confianza: Editar y Full Auto activos")
        false -> uiText("Read only. Select Trust in Cockpit Desktop under Devices to enable Edit and Full Auto", "Solo lectura activo · Pulsa 'Confiar' en Cockpit Desktop › Equipos para Editar/Full Auto")
        null -> uiText("Select Trust in Cockpit Desktop under Devices to enable Edit and Full Auto", "Requiere 'Confiar' en Cockpit Desktop › Equipos para Editar/Full Auto")
    }
    showSheet(uiText("Permissions", "Permisos"), trustNote) { dialog, body ->
        for (opt in opts) {
            val card = sheetOptionCard(
                title = opt.label,
                subtitle = opt.desc,
                selectedItem = selectedProfile == opt.value,
                leadingIcon = opt.icon,
            ) {
                selectedProfile = opt.value
                updateAiPillUi()
                pushThreadConfigToDesktop()
                dialog.dismiss()
            }
            body.addView(card, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        }
    }
}
