package com.cockpit.mobile

// cockpit-size: Live Android chat renderer coordinates transcript diffing, running strip, turn cards, and streaming pills.

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Typeface
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import org.json.JSONArray
import org.json.JSONObject

/**
 * Renderizado de la conversación en vivo: burbujas del usuario, prosa del asistente,
 * bloques de código copiables, miniaturas de imágenes, subagentes y hojas de uso/archivos.
 */

internal fun CockpitActivity.renderState() {
    updateLayoutForConnection()
    if (localAiMode) {
        renderLocalAiMessages()
        return
    }
    val list = threads()
    val savedThreadId = node?.let { store.get("last_thread:${it.url}") }
    val isPendingNewThread = selected != null && list.none { it.optString("id") == selected }
    val thread = if (isPendingNewThread) {
        null
    } else {
        list.find { it.optString("id") == selected }
            ?: list.find { it.optString("id") == savedThreadId }
            ?: list.find { it.optString("id") == snapshot.optString("active") }
            ?: list.firstOrNull()
    }
    if (!isPendingNewThread) {
        selected = thread?.optString("id")
    }
    chatDrafts.bind()
    if (selected != null && node != null && savedThreadId != selected) {
        store.put("last_thread:${node!!.url}", selected!!)
    }

    val turns = thread?.optJSONArray("turns") ?: JSONArray()
    val titleText = if (isPendingNewThread) {
        uiText("New chat", "Nuevo chat")
    } else {
        cleanMobileThreadTitle(thread?.optString("title"), turns).ifBlank { "Cockpit" }
    }
    val projectTag = thread?.optString("project").orEmpty()
    companion.bind(thread)
    assistantAuraView?.bind(if (localAiMode) null else thread)
    hostTitle.text = thread?.assistantName() ?: titleText

    val queued = thread?.optInt("queued") ?: 0
    isRunning = thread?.optBoolean("running") == true

    updateTransportIndicator()
    updateSendStopUi()

    val activeBrand = CockpitBrandIcons.resolve(thread?.optString("provider"), thread?.optString("model"))
    val subParts = listOfNotNull(
        if (proMode && projectTag.isNotBlank()) projectTag else null,
        if (isRunning) uiText("Working…", "Trabajando…") else null,
        if (queued > 0) (if (MobileLanguage.english) "$queued queued" else "$queued en fila") else null,
        if (proMode) snapshot.optString("resources").takeIf { it.isNotBlank() } else null,
    )
    if (subParts.isEmpty() && !isRunning) {
        headerWorkingRipple.visibility = View.GONE
        statusLine.visibility = View.GONE
        headerStatusRow.visibility = View.GONE
    } else {
        headerWorkingRipple.setAccentColor(CockpitBrandIcons.accentColor(activeBrand))
        headerWorkingRipple.visibility = if (isRunning) View.VISIBLE else View.GONE
        statusLine.text = subParts.joinToString(" · ").ifBlank { uiText("Working…", "Trabajando…") }
        statusLine.setTextColor(if (isRunning) CockpitTheme.ink else CockpitTheme.muted)
        statusLine.visibility = View.VISIBLE
        headerStatusRow.visibility = View.VISIBLE
    }

    var hasAnyDiffs = false
    for (i in 0 until turns.length()) {
        val mf = turns.optJSONObject(i)?.optJSONArray("modified_files")
        if (mf != null && mf.length() > 0) { hasAnyDiffs = true; break }
    }
    hasActiveDiffs = hasAnyDiffs
    updateTransportIndicator()

    if (isRunningStripReady()) {
        val runningAll = list.filter { it.optBoolean("running") || it.optInt("queued", 0) > 0 }
        val showStrip = runningAll.isNotEmpty() && (isPendingNewThread || runningAll.any { it.optString("id") != selected } || runningAll.size > 1)
        runningStripRow.removeAllViews()
        if (showStrip) {
            for (rt in runningAll.take(8)) {
                val rtId = rt.optString("id")
                val rtCur = !isPendingNewThread && rtId == selected
                val rtBrand = CockpitBrandIcons.resolve(rt.optString("provider"), rt.optString("model"))
                val rtTitle = rt.assistantName() ?: cleanMobileThreadTitle(rt.optString("title"), rt.optJSONArray("turns"))
                val rtQueued = rt.optInt("queued", 0)
                val pill = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    background = liquidGlassSurface(
                        if (rtCur) CockpitTheme.elevated else CockpitTheme.card,
                        radiusDp = 16,
                        borderColor = if (rtCur) CockpitTheme.primaryBg else CockpitTheme.glassComposerBorder,
                        isFloatingPanel = true,
                    )
                    setPadding(dp(10), dp(5), dp(9), dp(5))
                    addView(
                        text(rtTitle, 12, CockpitTheme.ink, bold = true).apply {
                            maxLines = 1
                            ellipsize = TextUtils.TruncateAt.END
                            maxWidth = dp(160)
                        },
                    )
                    if (!rt.optBoolean("running") && rtQueued > 0) {
                        addView(
                            text(if (MobileLanguage.english) " · ${rtQueued}q" else " · $rtQueued fila", 11, CockpitTheme.workingAmber),
                        )
                    }
                    addView(
                        CockpitThinkingRippleView(this@renderState, CockpitBrandIcons.accentColor(rtBrand)),
                        LinearLayout.LayoutParams(dp(13), dp(13)).apply { leftMargin = dp(6) },
                    )
                    setOnClickListener {
                        selected = rtId
                        selectedProjectFilter = null
                        localAiMode = false
                        visibleTranscript = ""
                        updateNavBarsHidden(false)
                        renderState()
                    }
                }
                val glassPill = LiquidGlassBlurContainer(this, { glassBackdropHost }, initialRadiusDp = 16).apply {
                    elevation = dp(4).toFloat()
                    setGlassActive(CockpitTheme.glassEnabled)
                    addView(pill, android.widget.FrameLayout.LayoutParams(-2, dp(32)))
                }
                runningStripRow.addView(glassPill, LinearLayout.LayoutParams(-2, dp(32)).apply { rightMargin = dp(6) })
            }
            runningStripScroll.visibility = View.VISIBLE
        } else {
            runningStripScroll.visibility = View.GONE
        }
    }

    val switched = visibleThread != selected
    if (switched) updateNavBarsHidden(false)
    syncSelectedConfigFromThread(thread, force = switched)
    updateAiPillUi()

    val lastTurn = if (turns.length() > 0) turns.optJSONObject(turns.length() - 1) else null
    val lastTurnId = lastTurn?.optString("id").orEmpty()
    val lastTurnStatus = lastTurn?.optString("status").orEmpty()
    val lastTurnTextLen = lastTurn?.optString("text")?.length ?: 0
    val lastTurnThinkLen = lastTurn?.optString("thinking")?.length ?: 0
    val lastTurnPlan = lastTurn?.optJSONObject("task_plan")
    val lastTurnPlanKey = if (lastTurnPlan != null) "${lastTurnPlan.optInt("done")}/${lastTurnPlan.optInt("total")}" else ""
    val lastTurnToolsLen = (lastTurn?.optJSONArray("modified_files")?.length() ?: 0) +
        (lastTurn?.optJSONArray("subagents")?.length() ?: 0) +
        (lastTurn?.optJSONArray("attachments")?.length() ?: 0) +
        (lastTurn?.optJSONArray("analyzed_files")?.length() ?: 0) +
        (lastTurn?.optJSONArray("activity")?.length() ?: 0)
    val prefix = "$selected|$proMode|${CockpitTheme.currentId}|${CockpitTheme.monochromeAccent}|${turns.length()}|$lastTurnId"
    val content = "$prefix|$isRunning:$lastTurnStatus:$lastTurnTextLen:$lastTurnThinkLen:$lastTurnToolsLen:$lastTurnPlanKey"
    visibleThread = selected
    if (!switched && content == visibleTranscript) return
    val canUpdateLastInPlace = !switched &&
        turns.length() > 0 &&
        messages.childCount == turns.length() &&
        visibleTranscript.substringBeforeLast('|') == prefix
    visibleTranscript = content
    if (switched) expandedSubagentTurns.clear()
    val visibleSubagentTurns = mutableSetOf<String>()

    val maxScrollNow = (messages.height + chatScroll.paddingTop + chatScroll.paddingBottom - chatScroll.height).coerceAtLeast(0)
    val nearBottom = maxScrollNow - chatScroll.scrollY <= dp(120)
    val startIndex = if (canUpdateLastInPlace) {
        messages.removeViewAt(messages.childCount - 1)
        turns.length() - 1
    } else {
        messages.removeAllViews()
        if (turns.length() == 0) {
            val empty = column().apply {
                gravity = Gravity.CENTER
                setPadding(dp(24), dp(64), dp(24), dp(24))
            }
            val asstName = thread?.assistantName()
            val asstBmp = if (asstName != null) thread.petBitmap("assistant_icon") ?: thread.petBitmap("assistant_head") else null
            if (asstBmp != null && asstName != null) {
                empty.addView(
                    android.widget.ImageView(this).apply {
                        setImageBitmap(asstBmp)
                        scaleType = android.widget.ImageView.ScaleType.FIT_CENTER
                        setOnClickListener { companion.performClick() }
                    },
                    LinearLayout.LayoutParams(dp(58), dp(58)).apply { bottomMargin = dp(12) },
                )
                empty.addView(text(asstName, 18, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD })
                empty.addView(text(uiText("Tap your mascot to play or type below.", "Toca a tu mascota para jugar o escribe abajo."), 13, CockpitTheme.muted).apply {
                    gravity = Gravity.CENTER
                    setPadding(0, dp(6), 0, 0)
                })
            } else {
                empty.addView(
                    iconView(CockpitIcon.COCKPIT_LOGO, 34, CockpitTheme.ink),
                    LinearLayout.LayoutParams(dp(34), dp(34)).apply { bottomMargin = dp(14) },
                )
                empty.addView(text(if (isPendingNewThread) uiText("How can I help?", "¿En qué te ayudo?") else uiText("Ready to start", "Listo para empezar"), 18, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD })
                empty.addView(text(uiText("Type below or open the sidebar to see your chats.", "Escribe abajo o abre el panel para ver tus chats."), 13, CockpitTheme.muted).apply {
                    gravity = Gravity.CENTER
                    setPadding(0, dp(6), 0, 0)
                })
            }
            messages.addView(empty)
        }
        0
    }

    for (i in startIndex until turns.length()) {
        val turn = turns.getJSONObject(i)
        val mine = turn.optBoolean("user")
        val rawText = turn.optString("text").orEmpty()
        val statusText = turn.optString("status").takeUnless { it.isBlank() || it == "null" }
        val errorText = turn.optString("error").takeUnless { it.isBlank() || it == "null" }
        val thinkingText = turn.optString("thinking").takeUnless { it.isBlank() || it == "null" }
        val modelLabel = turn.optString("model").takeUnless { it.isBlank() || it == "null" }
        val providerHint = turn.optString("provider").takeUnless { it.isBlank() || it == "null" }
        val stepsCount = turn.optInt("steps", 0)
        val tokensCount = turn.optLong("tokens", 0L)
        val modFiles = turn.optJSONArray("modified_files")
        val analyzedFiles = turn.optJSONArray("analyzed_files")
        val activityArr = turn.optJSONArray("activity")
        val attachmentFiles = turn.optJSONArray("attachment_files")
        val taskPlan = turn.optJSONObject("task_plan")
        val subagents = turn.optJSONArray("subagents")
        val turnId = turn.optString("id").takeIf { it.isNotBlank() && it != "null" }
        if (!mine && turnId != null && subagents != null && subagents.length() > 0) {
            visibleSubagentTurns.add(turnId)
        }

        if (mine) {
            addUserBubble(stripRemotePrefix(rawText), turn.optJSONArray("attachments"), attachmentFiles)
        } else {
            addAssistantCard(
                rawText = rawText,
                thinkingOrStatus = thinkingText ?: statusText,
                errorText = errorText,
                attachments = turn.optJSONArray("attachments"),
                modelLabel = modelLabel,
                providerHint = providerHint,
                statusText = statusText,
                stepsCount = stepsCount,
                tokensCount = tokensCount,
                modifiedFiles = modFiles,
                subagents = subagents,
                turnId = turnId,
                streaming = isRunning && i == turns.length() - 1,
                thinkingText = thinkingText,
                activity = activityArr,
                analyzedFiles = analyzedFiles,
                taskPlan = taskPlan,
            )
        }
    }
    if (!canUpdateLastInPlace) expandedSubagentTurns.retainAll(visibleSubagentTurns)
    cachedSuggestKey = ""
    updateComposerSuggestions()
    if (switched || nearBottom) {
        ignoreChatScrollUntilMs = android.os.SystemClock.uptimeMillis() + 260L
        chatScroll.post {
            chatScroll.scrollTo(0, messages.height + chatScroll.paddingTop + chatScroll.paddingBottom)
            lastChatScrollY = chatScroll.scrollY
            invalidateGlassBackdrops()
        }
    } else {
        ui.post { invalidateGlassBackdrops() }
    }
}

private val remotePrefixRegex = Regex(
    """^\[(?:Android|iOS|iPhone|M[óo]vil|Mobile|Cockpit\s+remoto)(?:\s*[·•-]\s*[^\]]+)?\]\s*""",
    RegexOption.IGNORE_CASE,
)

internal fun CockpitActivity.stripRemotePrefix(raw: String): String {
    val trimmed = raw.trim()
    val match = remotePrefixRegex.find(trimmed)
    return if (match != null) trimmed.removePrefix(match.value) else trimmed
}

internal fun CockpitActivity.updateComposerSuggestions() {
    if (!isComposerSuggestionsReady()) return
    val draft = input.text?.toString().orEmpty()
    val lastAssistantText: String?
    val lastTurnHasError: Boolean
    val recentFiles: List<String>
    val recentUsers: List<String>
    val hasChoices: Boolean
    if (localAiMode) {
        lastAssistantText = localTurns.lastOrNull { !it.first }?.second
        lastTurnHasError = false
        recentFiles = emptyList()
        recentUsers = localTurns.filter { it.first }.map { it.second }
        hasChoices = !isRunning && !lastAssistantText.isNullOrBlank() &&
            ReplyChoices.parseCached(lastAssistantText) != null
    } else {
        val thread = threads().find { it.optString("id") == selected } ?: threads().firstOrNull()
        val turns = thread?.optJSONArray("turns")
        val lastTurnObj = turns?.takeIf { it.length() > 0 }?.let { it.optJSONObject(it.length() - 1) }
        val snapKey = "${thread?.optString("id")}|${turns?.length() ?: 0}|$isRunning|" +
            "${lastTurnObj?.optString("id")}|${lastTurnObj?.optString("text")?.length ?: 0}|" +
            "${lastTurnObj?.optString("error")}"
        if (snapKey != cachedSuggestKey) {
            var lastAi: String? = null
            var hasErr = false
            val files = linkedSetOf<String>()
            val users = mutableListOf<String>()
            if (turns != null) {
                for (i in 0 until turns.length()) {
                    val t = turns.optJSONObject(i) ?: continue
                    if (t.optBoolean("user")) {
                        val clean = stripRemotePrefix(t.optString("text"))
                        if (clean.isNotBlank()) users.add(clean)
                    } else {
                        lastAi = t.optString("text")
                        hasErr = t.optString("error").takeUnless { it.isBlank() || it == "null" } != null
                        val mods = t.optJSONArray("modified_files")
                        if (mods != null) {
                            for (j in 0 until mods.length()) {
                                val p = mods.optJSONObject(j)?.optString("path").orEmpty()
                                if (p.isNotBlank()) files.add(p)
                            }
                        }
                    }
                }
            }
            cachedSuggestKey = snapKey
            cachedSuggestLastAi = lastAi
            cachedSuggestHasErr = hasErr
            cachedSuggestFiles = files.toList()
            cachedSuggestUsers = users
            cachedSuggestHasChoices = !isRunning && !hasErr && !lastAi.isNullOrBlank() &&
                ReplyChoices.parseCached(lastAi) != null
        }
        lastAssistantText = cachedSuggestLastAi
        lastTurnHasError = cachedSuggestHasErr
        recentFiles = cachedSuggestFiles
        recentUsers = cachedSuggestUsers
        hasChoices = cachedSuggestHasChoices
    }
    val items = ComposerPredictor.suggest(
        draft = draft,
        lastAssistantText = lastAssistantText,
        lastTurnHasError = lastTurnHasError,
        recentFiles = recentFiles,
        recentUserPrompts = recentUsers,
        isRunning = isRunning,
        hasReplyChoices = hasChoices,
        uiEnglish = MobileLanguage.english,
    )
    val key = "${CockpitTheme.currentId}|${CockpitTheme.monochromeAccent}|${MobileLanguage.english}|" +
        items.joinToString("\u001f") { "${it.kind}:${it.label}:${it.replacement}" }
    if (key == lastSuggestionKey) return
    lastSuggestionKey = key
    suggestionRow.removeAllViews()
    if (items.isEmpty()) {
        suggestionScroll.visibility = View.GONE
        return
    }
    for (item in items) {
        val chip = text(item.label, 12, CockpitTheme.ink).apply {
            background = liquidGlassSurface(
                CockpitTheme.card,
                radiusDp = 18,
                borderColor = CockpitTheme.glassComposerBorder,
                isFloatingPanel = true,
            )
            setPadding(dp(12), dp(8), dp(12), dp(8))
            minimumHeight = dp(40)
            gravity = Gravity.CENTER_VERTICAL
            maxLines = 1
            ellipsize = android.text.TextUtils.TruncateAt.END
            isFocusable = true
            contentDescription = item.label
            setOnClickListener {
                input.setText(item.replacement)
                input.setSelection(item.replacement.length)
                input.requestFocus()
            }
        }
        val glassChip = LiquidGlassBlurContainer(this, { glassBackdropHost }, initialRadiusDp = 18).apply {
            elevation = dp(4).toFloat()
            setGlassActive(CockpitTheme.glassEnabled)
            addView(chip, android.widget.FrameLayout.LayoutParams(-2, -2))
        }
        suggestionRow.addView(glassChip, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
    }
    suggestionScroll.visibility = View.VISIBLE
    ui.post { invalidateGlassBackdrops() }
}

private fun CockpitActivity.messageLayout() = LinearLayout.LayoutParams(-1, -2).apply {
    val space = dp(chatReading.gap)
    topMargin = space / 2
    bottomMargin = space - topMargin
}

internal fun CockpitActivity.addUserBubble(
    message: String,
    attachments: JSONArray? = null,
    attachmentFiles: JSONArray? = null,
) {
    val wrap = column().apply { gravity = Gravity.END }
    val bubble = text("", chatReading.size, CockpitTheme.ink).apply {
        text = LanDiscovery.formatMarkdown(message) { handleChatLinkClick(it) }
        background = cardDrawable(CockpitTheme.userPillBg, CockpitTheme.userPillBorder, 16)
        setPadding(dp(14), dp(chatReading.bubblePadding), dp(14), dp(chatReading.bubblePadding))
        setLineSpacing(dp(2).toFloat(), 1.15f)
        setTextIsSelectable(true)
        movementMethod = android.text.method.LinkMovementMethod.getInstance()
        highlightColor = android.graphics.Color.TRANSPARENT
    }
    wrap.addView(bubble, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(48); gravity = Gravity.END })
    if (attachmentFiles != null && attachmentFiles.length() > 0) {
        val chipRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
        var added = 0
        for (i in 0 until minOf(attachmentFiles.length(), 6)) {
            val af = attachmentFiles.optJSONObject(i) ?: continue
            if (af.optBoolean("is_image", false)) continue
            val path = af.optString("path").trim()
            val name = af.optString("name").ifBlank { path.substringAfterLast('/').substringAfterLast('\\') }
            if (name.isBlank()) continue
            val sz = formatFileSizeBytes(af.optLong("size_bytes", 0L))
            val lbl = if (sz.isNotBlank()) "$name · $sz" else name
            val chip = row().apply {
                gravity = Gravity.CENTER_VERTICAL
                background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
                setPadding(dp(10), dp(6), dp(10), dp(6))
                addView(iconView(CockpitIcon.FILE_TEXT, 13, CockpitTheme.muted), LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(5) })
                addView(text(lbl, 11, CockpitTheme.ink).apply { maxLines = 1; ellipsize = TextUtils.TruncateAt.END })
                if (path.isNotBlank()) {
                    isFocusable = true
                    setOnClickListener { openRemoteFile(path, name) }
                }
            }
            chipRow.addView(chip, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
            added++
        }
        if (added > 0) {
            val scroll = android.widget.HorizontalScrollView(this).apply {
                isHorizontalScrollBarEnabled = false
                addView(chipRow, LinearLayout.LayoutParams(-2, -2))
            }
            wrap.addView(scroll, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6) })
        }
    }
    val imgs = extractImagePaths(message, attachments)
    if (imgs.isNotEmpty()) appendInlineImages(wrap, imgs)
    val userDocs = extractOnlineDocLinks(message)
    if (userDocs.isNotEmpty()) appendOnlineDocCards(wrap, userDocs)
    messages.addView(wrap, messageLayout())
}

internal fun formatCompactTokens(total: Long): String = when {
    total >= 1_000_000L -> String.format("%.1fM tok", total / 1_000_000.0)
    total >= 1_000L -> String.format("%.1fk tok", total / 1_000.0)
    else -> "$total tok"
}

internal fun CockpitActivity.addAssistantCard(
    rawText: String,
    thinkingOrStatus: String?,
    errorText: String?,
    attachments: JSONArray? = null,
    modelLabel: String? = null,
    providerHint: String? = null,
    statusText: String? = null,
    stepsCount: Int = 0,
    tokensCount: Long = 0L,
    modifiedFiles: JSONArray? = null,
    subagents: JSONArray? = null,
    streaming: Boolean = false,
    turnId: String? = null,
    thinkingText: String? = null,
    activity: JSONArray? = null,
    analyzedFiles: JSONArray? = null,
    taskPlan: JSONObject? = null,
) {
    val cardView = column().apply { setPadding(0, dp(chatReading.answerTop), 0, dp(chatReading.answerBottom)) }
    val brand = CockpitBrandIcons.resolve(providerHint, modelLabel)
    val brandAccent = CockpitBrandIcons.accentColor(brand)

    if (!modelLabel.isNullOrBlank()) {
        val meta = row().apply { gravity = Gravity.CENTER_VERTICAL }
        meta.addView(
            android.widget.ImageView(this).apply {
                setImageDrawable(CockpitBrandIcons.drawable(brand, dp(15)))
                scaleType = android.widget.ImageView.ScaleType.FIT_CENTER
            },
            LinearLayout.LayoutParams(dp(15), dp(15)).apply { rightMargin = dp(7) },
        )
        meta.addView(text(shortModelDisplayName(modelLabel), 12, CockpitTheme.ink).apply {
            typeface = Typeface.DEFAULT_BOLD
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        })
        if (streaming) {
            meta.addView(
                CockpitOrbitalSpinnerView(this, brandAccent),
                LinearLayout.LayoutParams(dp(13), dp(13)).apply { leftMargin = dp(7) },
            )
        }
        cardView.addView(meta, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(7) })
    }

    val imgs = extractImagePaths(rawText, attachments, modifiedFiles)
    if (imgs.isNotEmpty()) appendInlineImages(cardView, imgs)

    if (taskPlan != null) {
        appendTaskPlanBox(cardView, taskPlan)
    }

    val actLen = activity?.length() ?: 0
    val anaLen = analyzedFiles?.length() ?: 0
    val hasDetails = !thinkingText.isNullOrBlank() || actLen > 0 || anaLen > 0
    val isBodyEmpty = rawText.isBlank() && errorText.isNullOrBlank()
    if (isBodyEmpty && (streaming || !thinkingOrStatus.isNullOrBlank())) {
        val liveLabel = thinkingOrStatus?.takeIf { it.isNotBlank() }
            ?: statusText?.takeIf { it.isNotBlank() }
            ?: uiText("Thinking…", "Pensando…")
        val pill = row().apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(12), dp(8), dp(12), dp(8))
            background = cardDrawable(CockpitTheme.card, CockpitTheme.hairlineStrong, 14)
            addView(
                CockpitThinkingRippleView(this@addAssistantCard, brandAccent),
                LinearLayout.LayoutParams(dp(15), dp(15)).apply { rightMargin = dp(8) },
            )
            addView(text(liveLabel, 13, CockpitTheme.ink).apply {
                maxLines = 3
                ellipsize = TextUtils.TruncateAt.END
            })
        }
        cardView.addView(pill, LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = dp(6) })
    } else if (hasDetails) {
        var expanded = false
        val chevron = iconView(CockpitIcon.CHEVRON_RIGHT, 12, CockpitTheme.muted)
        val effSteps = if (stepsCount > 0) stepsCount else actLen
        val summaryParts = listOfNotNull(
            if (effSteps > 0) (if (MobileLanguage.english) "$effSteps steps" else "$effSteps pasos") else null,
            if (anaLen > 0) (if (MobileLanguage.english) "$anaLen files" else "$anaLen arch.") else null,
            if (tokensCount > 0L) formatCompactTokens(tokensCount) else null,
        ).joinToString(" · ").ifBlank { uiText("Thinking & details", "Razonamiento y detalles") }
        val toggle = row().apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(10), dp(5), dp(10), dp(5))
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
            addView(chevron, LinearLayout.LayoutParams(dp(12), dp(12)).apply { rightMargin = dp(6) })
            addView(text(summaryParts, 12, CockpitTheme.muted))
        }
        val detailsBox = column().apply {
            background = cardDrawable(CockpitTheme.codeBg, CockpitTheme.border, 12)
            setPadding(dp(10), dp(8), dp(10), dp(8))
            visibility = View.GONE
        }
        if (!thinkingText.isNullOrBlank()) {
            detailsBox.addView(text(thinkingText, 12, CockpitTheme.muted).apply {
                setLineSpacing(dp(2).toFloat(), 1.15f)
                setTextIsSelectable(true)
            }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = if (actLen > 0 || anaLen > 0) dp(8) else 0 })
        }
        if (activity != null && actLen > 0) {
            detailsBox.addView(text(uiText("Activity", "Actividad"), 11, CockpitTheme.dim).apply {
                typeface = Typeface.DEFAULT_BOLD
            }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) })
            for (aIx in 0 until minOf(actLen, 12)) {
                val step = activity.optString(aIx).trim()
                if (step.isBlank()) continue
                detailsBox.addView(text("• $step", 11, CockpitTheme.muted).apply {
                    typeface = Typeface.MONOSPACE
                }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(2) })
            }
        }
        if (analyzedFiles != null && anaLen > 0) {
            detailsBox.addView(text(
                if (MobileLanguage.english) "Files inspected · $anaLen" else "Archivos analizados · $anaLen",
                11,
                CockpitTheme.dim,
            ).apply { typeface = Typeface.DEFAULT_BOLD }, LinearLayout.LayoutParams(-1, -2).apply {
                topMargin = if (actLen > 0) dp(6) else 0
                bottomMargin = dp(4)
            })
            for (fIx in 0 until minOf(anaLen, 10)) {
                val af = analyzedFiles.optJSONObject(fIx) ?: continue
                val fName = af.optString("name").ifBlank { af.optString("path") }
                val fPath = af.optString("path")
                val fRow = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    if (fPath.isNotBlank()) {
                        isFocusable = true
                        setOnClickListener { openRemoteFile(fPath, fName) }
                    }
                }
                fRow.addView(iconView(CockpitIcon.FILE_TEXT, 11, CockpitTheme.muted), LinearLayout.LayoutParams(dp(11), dp(11)).apply { rightMargin = dp(5) })
                fRow.addView(text(fName, 11, CockpitTheme.ink).apply {
                    typeface = Typeface.MONOSPACE
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
                fRow.addView(text(fPath, 10, CockpitTheme.dim).apply {
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.START
                }, LinearLayout.LayoutParams(0, -2, 1f))
                detailsBox.addView(fRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(3) })
            }
        }
        toggle.setOnClickListener {
            expanded = !expanded
            chevron.setImageDrawable(CockpitIcons.drawable(if (expanded) CockpitIcon.CHEVRON_DOWN else CockpitIcon.CHEVRON_RIGHT, dp(12), CockpitTheme.muted))
            detailsBox.visibility = if (expanded) View.VISIBLE else View.GONE
        }
        cardView.addView(toggle, LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = dp(8) })
        cardView.addView(detailsBox, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
    } else if (!streaming && (stepsCount > 0 || tokensCount > 0L)) {
        val summaryParts = listOfNotNull(
            if (stepsCount > 0) (if (MobileLanguage.english) "$stepsCount steps" else "$stepsCount pasos") else null,
            if (tokensCount > 0L) formatCompactTokens(tokensCount) else null,
        ).joinToString(" · ")
        if (summaryParts.isNotBlank()) {
            cardView.addView(
                text(summaryParts, 11, CockpitTheme.muted),
                LinearLayout.LayoutParams(-2, -2).apply { bottomMargin = dp(6) },
            )
        }
    }

    if (rawText.isNotBlank()) {
        val choices = if (streaming || !errorText.isNullOrBlank()) null else ReplyChoices.parseCached(rawText)
        val blocks = LanDiscovery.parseMessageBlocks(choices?.before ?: rawText)
        for ((ix, block) in blocks.withIndex()) {
            when (block) {
                is MessageBlock.TextBlock -> {
                    val tv = text("", chatReading.size, CockpitTheme.ink).apply {
                        text = LanDiscovery.formatMarkdown(block.text) { handleChatLinkClick(it) }
                        setLineSpacing(dp(3).toFloat(), 1.2f)
                        setTextIsSelectable(true)
                        movementMethod = android.text.method.LinkMovementMethod.getInstance()
                        highlightColor = android.graphics.Color.TRANSPARENT
                    }
                    cardView.addView(tv, LinearLayout.LayoutParams(-1, -2).apply { if (ix > 0) topMargin = dp(8) })
                }
                is MessageBlock.CodeBlock -> {
                    cardView.addView(buildCodeBlockView(block.lang, block.code), LinearLayout.LayoutParams(-1, -2).apply {
                        topMargin = dp(8); bottomMargin = dp(4)
                    })
                }
            }
        }
        val onlineDocs = extractOnlineDocLinks(rawText)
        if (onlineDocs.isNotEmpty()) {
            appendOnlineDocCards(cardView, onlineDocs)
        }
        if (choices != null) {
            choices.labels.forEachIndexed { index, label ->
                val button = android.widget.Button(this).apply {
                    text = label
                    isAllCaps = false
                    textSize = 14f
                    setTextColor(CockpitTheme.ink)
                    background = cardDrawable(CockpitTheme.accentTint, CockpitTheme.accentBorder, 12)
                    setPadding(dp(14), dp(8), dp(14), dp(8))
                    setOnClickListener {
                        val draft = choices.draft(input.text.toString(), index)
                        input.setText(draft)
                        input.setSelection(draft.length)
                        input.requestFocus()
                    }
                }
                cardView.addView(button, LinearLayout.LayoutParams(-2, -2).apply { topMargin = dp(6) })
            }
            if (choices.after.isNotEmpty()) {
                cardView.addView(text("", chatReading.size, CockpitTheme.ink).apply {
                    text = LanDiscovery.formatMarkdown(choices.after) { handleChatLinkClick(it) }
                    setLineSpacing(dp(3).toFloat(), 1.2f)
                    setTextIsSelectable(true)
                    movementMethod = android.text.method.LinkMovementMethod.getInstance()
                    highlightColor = android.graphics.Color.TRANSPARENT
                }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })
            }
        }
    } else if (thinkingOrStatus.isNullOrBlank() && errorText.isNullOrBlank() && !streaming) {
        val pill = row().apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(11), dp(7), dp(11), dp(7))
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 14)
            addView(CockpitThinkingRippleView(this@addAssistantCard, brandAccent), LinearLayout.LayoutParams(dp(14), dp(14)).apply { rightMargin = dp(8) })
            addView(text(uiText("Thinking…", "Pensando…"), 13, CockpitTheme.muted))
        }
        cardView.addView(pill, LinearLayout.LayoutParams(-2, -2))
    }

    if (streaming && !isBodyEmpty) {
        val latestStep = activity?.takeIf { it.length() > 0 }?.optString(activity.length() - 1)?.trim()?.takeIf { it.isNotBlank() }
        val liveFooter = statusText?.takeIf { it.isNotBlank() }
            ?: latestStep
            ?: uiText("Working…", "Trabajando…")
        val livePill = row().apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(11), dp(6), dp(11), dp(6))
            background = cardDrawable(CockpitTheme.card, CockpitTheme.hairlineStrong, 14)
            addView(CockpitThinkingRippleView(this@addAssistantCard, brandAccent), LinearLayout.LayoutParams(dp(14), dp(14)).apply { rightMargin = dp(7) })
            addView(text(liveFooter, 12, CockpitTheme.muted).apply {
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            })
        }
        cardView.addView(livePill, LinearLayout.LayoutParams(-2, -2).apply { topMargin = dp(8) })
    }

    if (!streaming && rawText.isNotBlank()) {
        val actionsRow = row().apply {
            gravity = Gravity.CENTER_VERTICAL
        }
        val copyTurnBtn = row().apply {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(32)
            isFocusable = true
            contentDescription = uiText("Copy reply", "Copiar respuesta")
            setPadding(dp(2), dp(4), dp(12), dp(4))
            setOnClickListener {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cm.setPrimaryClip(ClipData.newPlainText("reply", rawText))
                this@addAssistantCard.showNotice(uiText("Copied", "Copiado"))
            }
            addView(iconView(CockpitIcon.COPY, 12, CockpitTheme.muted), LinearLayout.LayoutParams(dp(12), dp(12)).apply { rightMargin = dp(5) })
            addView(text(uiText("Copy", "Copiar"), 11, CockpitTheme.muted))
        }
        val shareTurnBtn = row().apply {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = dp(32)
            isFocusable = true
            contentDescription = uiText("Share reply", "Compartir respuesta")
            setPadding(dp(2), dp(4), dp(10), dp(4))
            setOnClickListener { shareTextContent(rawText) }
            addView(iconView(CockpitIcon.SHARE, 12, CockpitTheme.muted), LinearLayout.LayoutParams(dp(12), dp(12)).apply { rightMargin = dp(5) })
            addView(text(uiText("Share", "Compartir"), 11, CockpitTheme.muted))
        }
        actionsRow.addView(copyTurnBtn, LinearLayout.LayoutParams(-2, -2))
        actionsRow.addView(shareTurnBtn, LinearLayout.LayoutParams(-2, -2))
        cardView.addView(actionsRow, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6) })
    }

    if (subagents != null && subagents.length() > 0) {
        appendSubagentsBar(cardView, subagents, turnId)
    }
    if (modifiedFiles != null && modifiedFiles.length() > 0) {
        appendModifiedFilesBox(cardView, modifiedFiles)
    }
    if (!errorText.isNullOrBlank()) {
        val err = text(errorText, 13, CockpitTheme.dangerRed).apply {
            background = cardDrawable(CockpitTheme.dangerTint, CockpitTheme.dangerRed, 10)
            setPadding(dp(10), dp(8), dp(10), dp(8))
            setTextIsSelectable(true)
        }
        cardView.addView(err, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })
    }

    messages.addView(cardView, messageLayout())
}

private fun subagentStatus(status: String) = when (status) {
    "Trabajando", "Working" -> uiText("Working", "Trabajando")
    "Listo", "Ready" -> uiText("Ready", "Listo")
    "Interrumpido", "Interrupted" -> uiText("Interrupted", "Interrumpido")
    "", "null" -> uiText("Unknown", "Sin estado")
    else -> status
}

private fun CockpitActivity.appendSubagentsBar(cardView: LinearLayout, subagents: JSONArray, turnId: String?) {
    val count = subagents.length()
    var subExpanded = turnId != null && turnId in expandedSubagentTurns
    val chev = iconView(if (subExpanded) CockpitIcon.CHEVRON_DOWN else CockpitIcon.CHEVRON_RIGHT, 12, CockpitTheme.muted)
    val subLabel = if (count == 1) {
        val s = subagents.optJSONObject(0)
        val name = s?.optString("model").orEmpty().ifBlank { uiText("1 subagent", "1 subagente") }
        "$name · ${subagentStatus(s?.optString("status").orEmpty())}"
    } else {
        val ready = (0 until count).count {
            val status = subagents.optJSONObject(it)?.optString("status")
            status == "Listo" || status == "Ready"
        }
        uiText("Subagents ready · $ready/$count", "Subagentes listos · $ready/$count")
    }
    fun description() = subLabel + ", " + if (subExpanded) uiText("Expanded", "Desplegado") else uiText("Collapsed", "Contraído")
    val subBar = row().apply {
        isFocusable = true
        minimumHeight = dp(48)
        contentDescription = description()
        gravity = Gravity.CENTER_VERTICAL
        background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
        setPadding(dp(10), dp(6), dp(10), dp(6))
        addView(iconView(CockpitIcon.LAYERS, 13, CockpitTheme.muted), LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(7) })
        addView(text(subLabel, 12, CockpitTheme.muted), LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
        addView(chev, LinearLayout.LayoutParams(dp(12), dp(12)))
    }
    val subList = column().apply {
        background = cardDrawable(CockpitTheme.codeBg, CockpitTheme.border, 12)
        setPadding(dp(10), dp(8), dp(10), dp(8))
        visibility = if (subExpanded) View.VISIBLE else View.GONE
    }
    for (sIx in 0 until count) {
        val s = subagents.optJSONObject(sIx) ?: continue
        val sRow = column().apply { setPadding(0, dp(3), 0, dp(3)) }
        val sTxt = listOfNotNull(
            s.optString("model").takeIf { it.isNotBlank() },
            s.optString("title").takeIf { it.isNotBlank() },
        ).joinToString(" · ")
        sRow.addView(text(sTxt.ifBlank { uiText("Subagent", "Subagente") }, 12, CockpitTheme.ink))
        sRow.addView(text(subagentStatus(s.optString("status")), 11, CockpitTheme.muted))
        subList.addView(sRow, LinearLayout.LayoutParams(-1, -2))
    }
    subBar.setOnClickListener {
        subExpanded = !subExpanded
        if (turnId != null) {
            if (subExpanded) expandedSubagentTurns.add(turnId) else expandedSubagentTurns.remove(turnId)
        }
        subBar.contentDescription = description()
        chev.setImageDrawable(CockpitIcons.drawable(if (subExpanded) CockpitIcon.CHEVRON_DOWN else CockpitIcon.CHEVRON_RIGHT, dp(12), CockpitTheme.muted))
        subList.visibility = if (subExpanded) View.VISIBLE else View.GONE
    }
    cardView.addView(subBar, LinearLayout.LayoutParams(-2, -2).apply { topMargin = dp(10) })
    cardView.addView(subList, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6) })
}

private fun CockpitActivity.appendTaskPlanBox(cardView: LinearLayout, plan: JSONObject) {
    val steps = plan.optJSONArray("steps") ?: return
    if (steps.length() == 0) return
    val done = plan.optInt("done", 0)
    val total = maxOf(plan.optInt("total", steps.length()), steps.length())
    val title = plan.optString("title").takeUnless { it.isBlank() || it == "null" } ?: uiText("Tasks", "Tareas")
    val box = column().apply {
        background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
        setPadding(dp(12), dp(9), dp(12), dp(9))
    }
    val hdr = row().apply { gravity = Gravity.CENTER_VERTICAL }
    hdr.addView(text(title, 12, CockpitTheme.ink).apply {
        typeface = Typeface.DEFAULT_BOLD
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    }, LinearLayout.LayoutParams(0, -2, 1f))
    hdr.addView(text("$done/$total", 11, CockpitTheme.muted).apply { typeface = Typeface.DEFAULT_BOLD })
    box.addView(hdr, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
    val shown = minOf(steps.length(), 8)
    for (i in 0 until shown) {
        val s = steps.optJSONObject(i) ?: continue
        val stTitle = s.optString("title").trim()
        if (stTitle.isBlank()) continue
        val stStatus = s.optString("status")
        val line = row().apply { gravity = Gravity.CENTER_VERTICAL; setPadding(0, dp(3), 0, dp(3)) }
        if (stStatus == "in_progress") {
            line.addView(
                CockpitOrbitalSpinnerView(this, CockpitTheme.accent),
                LinearLayout.LayoutParams(dp(12), dp(12)).apply { rightMargin = dp(6) },
            )
        } else {
            val (glyph, glyphColor) = when (stStatus) {
                "completed" -> "✓" to CockpitTheme.connectedGreen
                "blocked" -> "!" to CockpitTheme.dangerRed
                else -> "○" to CockpitTheme.dim
            }
            line.addView(text(glyph, 12, glyphColor).apply { typeface = Typeface.DEFAULT_BOLD }, LinearLayout.LayoutParams(dp(18), -2))
        }
        line.addView(text(stTitle, 12, if (stStatus == "completed") CockpitTheme.muted else CockpitTheme.ink).apply {
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.END
        }, LinearLayout.LayoutParams(0, -2, 1f))
        box.addView(line, LinearLayout.LayoutParams(-1, -2))
    }
    cardView.addView(box, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
}

private fun CockpitActivity.appendModifiedFilesBox(cardView: LinearLayout, modifiedFiles: JSONArray) {
    val modBox = column().apply {
        background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
        setPadding(dp(12), dp(9), dp(12), dp(9))
    }
    var totalAdded = 0
    var totalRemoved = 0
    for (i in 0 until modifiedFiles.length()) {
        val mf = modifiedFiles.optJSONObject(i) ?: continue
        totalAdded += mf.optInt("added", 0)
        totalRemoved += mf.optInt("removed", 0)
    }
    val modHdr = row().apply { gravity = Gravity.CENTER_VERTICAL }
    modHdr.addView(iconView(CockpitIcon.FILE_DIFF, 13, CockpitTheme.muted), LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(6) })
    modHdr.addView(text((if (MobileLanguage.english) "Files changed · ${modifiedFiles.length()}" else "Archivos modificados · ${modifiedFiles.length()}"), 12, CockpitTheme.ink).apply {
        typeface = Typeface.DEFAULT_BOLD
    }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
    if (totalAdded > 0) {
        modHdr.addView(text("+$totalAdded", 11, CockpitTheme.connectedGreen).apply {
            typeface = Typeface.MONOSPACE
        }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(4) })
    }
    if (totalRemoved > 0) {
        modHdr.addView(text("-$totalRemoved", 11, CockpitTheme.dangerRed).apply {
            typeface = Typeface.MONOSPACE
        }, LinearLayout.LayoutParams(-2, -2))
    }
    modHdr.addView(View(this), LinearLayout.LayoutParams(0, 1, 1f))
    if (!localAiMode) {
        val diffLink = text(uiText("View diff ›", "Ver diff ›"), 11, CockpitTheme.accent).apply {
            typeface = Typeface.DEFAULT_BOLD
            setPadding(dp(6), dp(2), 0, dp(2))
            setOnClickListener { showActiveModifiedFilesSheet() }
        }
        modHdr.addView(diffLink, LinearLayout.LayoutParams(-2, -2))
    }
    modBox.addView(modHdr, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
    val shown = minOf(modifiedFiles.length(), 8)
    for (mIx in 0 until shown) {
        val mf = modifiedFiles.optJSONObject(mIx) ?: continue
        val fName = mf.optString("name").ifBlank { mf.optString("path") }
        val fDir = mf.optString("dir").takeIf { it.isNotBlank() && it != "null" } ?: mf.optString("path")
        val fSummary = mf.optString("summary").takeUnless { it.isBlank() || it == "null" }
        val added = mf.optInt("added", 0)
        val removed = mf.optInt("removed", 0)
        val diffLines = mf.optJSONArray("diff_lines")
        val hasInlineDiff = diffLines != null && diffLines.length() > 0
        val fCol = column().apply { setPadding(0, dp(3), 0, dp(3)) }
        val fRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
        fRow.addView(text(fName, 12, CockpitTheme.ink).apply {
            typeface = Typeface.MONOSPACE
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
        fRow.addView(text(fDir, 11, CockpitTheme.dim).apply {
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.START
        }, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })
        if (added > 0) {
            fRow.addView(text("+$added", 11, CockpitTheme.connectedGreen).apply {
                typeface = Typeface.MONOSPACE
            }, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = if (removed > 0) dp(4) else 0 })
        }
        if (removed > 0) {
            fRow.addView(text("-$removed", 11, CockpitTheme.dangerRed).apply {
                typeface = Typeface.MONOSPACE
            }, LinearLayout.LayoutParams(-2, -2))
        }
        fCol.addView(fRow, LinearLayout.LayoutParams(-1, -2))
        if (hasInlineDiff) {
            val previewBox = column().apply {
                background = cardDrawable(CockpitTheme.codeBg, CockpitTheme.border, 8)
                setPadding(dp(8), dp(5), dp(8), dp(5))
                visibility = View.GONE
            }
            val linesCount = minOf(diffLines!!.length(), 6)
            for (dIx in 0 until linesCount) {
                val lineText = diffLines.optString(dIx)
                if (lineText.isBlank()) continue
                val isAdd = lineText.startsWith("+")
                val isDel = lineText.startsWith("-")
                val lineRow = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    if (isAdd) setBackgroundColor(CockpitTheme.greenTint)
                    else if (isDel) setBackgroundColor(CockpitTheme.dangerTint)
                }
                val bar = View(this).apply {
                    setBackgroundColor(when {
                        isAdd -> CockpitTheme.connectedGreen
                        isDel -> CockpitTheme.dangerRed
                        else -> android.graphics.Color.TRANSPARENT
                    })
                }
                lineRow.addView(bar, LinearLayout.LayoutParams(dp(2), -1).apply { rightMargin = dp(5) })
                val lineTv = text(lineText, 11, when {
                    isAdd -> CockpitTheme.connectedGreen
                    isDel -> CockpitTheme.dangerRed
                    else -> CockpitTheme.muted
                }).apply {
                    typeface = Typeface.MONOSPACE
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                    setPadding(dp(2), dp(2), dp(4), dp(2))
                }
                lineRow.addView(lineTv, LinearLayout.LayoutParams(0, -2, 1f))
                previewBox.addView(lineRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(1) })
            }
            var diffOpen = false
            fRow.isFocusable = true
            fRow.setOnClickListener {
                diffOpen = !diffOpen
                previewBox.visibility = if (diffOpen) View.VISIBLE else View.GONE
            }
            fCol.addView(previewBox, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(4) })
        } else if (fSummary != null) {
            fCol.addView(text(fSummary, 11, CockpitTheme.muted).apply {
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
                setPadding(0, dp(2), 0, 0)
            }, LinearLayout.LayoutParams(-1, -2))
        }
        modBox.addView(fCol, LinearLayout.LayoutParams(-1, -2))
    }
    if (modifiedFiles.length() > shown) {
        val more = modifiedFiles.length() - shown
        modBox.addView(
            text(if (MobileLanguage.english) "+$more more files…" else "+$more archivos más…", 11, CockpitTheme.dim),
            LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(4) },
        )
    }
    cardView.addView(modBox, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(10) })
}

