package com.cockpit.mobile

// cockpit-size: Top bar, welcome pairing card, and floating composer dock share CockpitActivity view references and insets.

import android.graphics.Color
import android.graphics.Typeface
import android.text.InputType
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView

/**
 * Construcción de las tres secciones fijas de la pantalla principal de Android:
 * barra superior, tarjeta de bienvenida/emparejamiento y compositor flotante inferior.
 */

internal fun CockpitActivity.buildTopBar(): LinearLayout {
    topBar = column().apply {
        setBackgroundColor(Color.TRANSPARENT)
        clipToPadding = false
        clipChildren = false
        setPadding(0, dp(8), 0, dp(6))
    }
    val topRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = liquidGlassSurface(
            CockpitTheme.card,
            radiusDp = 26,
            borderColor = CockpitTheme.glassComposerBorder,
            isFloatingPanel = true,
        )
        setPadding(dp(6), dp(4), dp(6), dp(4))
    }

    menuBtnIcon = iconView(CockpitIcon.PANEL_LEFT_CLOSED, 20, CockpitTheme.ink)
    menuBtn = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(Color.TRANSPARENT, Color.TRANSPARENT, 20)
        addView(menuBtnIcon, LinearLayout.LayoutParams(dp(20), dp(20)))
        setOnClickListener { openChatsDrawer() }
    }
    topRow.addView(menuBtn, LinearLayout.LayoutParams(dp(44), dp(44)))

    val titleCol = column().apply {
        gravity = Gravity.CENTER_HORIZONTAL
        setOnClickListener {
            if (proMode && node != null) showUsageDialog() else openChatsDrawer()
        }
    }
    hostTitle = text("Cockpit", 16, CockpitTheme.ink).apply {
        typeface = Typeface.DEFAULT_BOLD
        gravity = Gravity.CENTER
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    }
    headerWorkingRipple = CockpitThinkingRippleView(this, CockpitTheme.accent).apply {
        visibility = View.GONE
    }
    statusLine = text("", 11, CockpitTheme.muted).apply {
        gravity = Gravity.CENTER
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
        visibility = View.GONE
    }
    headerStatusRow = row().apply {
        gravity = Gravity.CENTER
        visibility = View.GONE
        addView(statusLine, LinearLayout.LayoutParams(-2, -2))
        addView(headerWorkingRipple, LinearLayout.LayoutParams(dp(13), dp(13)).apply { leftMargin = dp(5) })
    }
    companion = ChatCompanion(this)
    val titleStack = column().apply {
        gravity = Gravity.CENTER_HORIZONTAL
        addView(hostTitle, LinearLayout.LayoutParams(-2, -2))
        addView(headerStatusRow, LinearLayout.LayoutParams(-2, -2))
    }
    val titleRow = row().apply {
        gravity = Gravity.CENTER
        addView(companion, LinearLayout.LayoutParams(dp(26), dp(26)).apply { rightMargin = dp(7) })
        addView(titleStack, LinearLayout.LayoutParams(-2, -2))
    }
    titleCol.addView(titleRow, LinearLayout.LayoutParams(-1, -2))
    topRow.addView(titleCol, LinearLayout.LayoutParams(0, -2, 1f).apply { leftMargin = dp(6); rightMargin = dp(6) })

    rightPanelIcon = iconView(CockpitIcon.PANEL_RIGHT_CLOSED, 19, CockpitTheme.ink)
    rightPanelDot = View(this).apply {
        background = circle(CockpitTheme.connectedGreen)
        visibility = View.GONE
    }
    val rightPanelWrap = android.widget.FrameLayout(this).apply {
        val iconLp = android.widget.FrameLayout.LayoutParams(dp(20), dp(20), Gravity.CENTER)
        addView(rightPanelIcon, iconLp)
        val dotLp = android.widget.FrameLayout.LayoutParams(dp(7), dp(7), Gravity.TOP or Gravity.END).apply {
            topMargin = dp(9)
            rightMargin = dp(8)
        }
        addView(rightPanelDot, dotLp)
    }
    rightPanelBtn = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(Color.TRANSPARENT, Color.TRANSPARENT, 20)
        isFocusable = true
        addView(rightPanelWrap, LinearLayout.LayoutParams(dp(44), dp(44)))
        setOnClickListener { openRightDrawer() }
    }
    topRow.addView(rightPanelBtn, LinearLayout.LayoutParams(dp(44), dp(44)))
    menuBtn.contentDescription = uiText("Open menu", "Abrir menú")
    rightPanelBtn.contentDescription = uiText("Open right panel", "Abrir panel derecho")
    val topGlass = LiquidGlassBlurContainer(this, { glassBackdropHost }, initialRadiusDp = 26).apply {
        elevation = dp(8).toFloat()
        setGlassActive(CockpitTheme.glassEnabled)
        addView(topRow, android.widget.FrameLayout.LayoutParams(-1, -2))
    }
    topBarGlassContainer = topGlass
    topBar.addView(
        topGlass,
        LinearLayout.LayoutParams(-1, -2).apply { leftMargin = dp(12); rightMargin = dp(12) },
    )
    topBar.addView(
        buildUpdateBanner(),
        LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6); leftMargin = dp(12); rightMargin = dp(12) },
    )

    runningStripRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(12), dp(4), dp(12), dp(2))
    }
    runningStripScroll = HorizontalScrollView(this).apply {
        isHorizontalScrollBarEnabled = false
        clipToPadding = false
        clipChildren = false
        visibility = View.GONE
        addView(runningStripRow, LinearLayout.LayoutParams(-2, -2))
    }
    topBar.addView(runningStripScroll, LinearLayout.LayoutParams(-1, -2))
    return topBar
}

internal fun CockpitActivity.buildPairingView(): ScrollView {
    pairingScroll = ScrollView(this).apply {
        isFillViewport = true
        visibility = View.GONE
    }
    // Entrada integrada directo al lienzo (sin tarjeta ni marcos)
    val pairingWrap = column().apply {
        setBackgroundColor(if (hasWallpaper()) Color.TRANSPARENT else CockpitTheme.bg)
        setPadding(dp(24), dp(28), dp(24), dp(24))
    }

    // Aire superior para centrar la marca de forma orgánica
    pairingWrap.addView(View(this), LinearLayout.LayoutParams(-1, 0, 1f))

    // Marca minimalista: logo Cockpit real en puro B/N, sin caja ni borde
    val brandBox = column().apply {
        gravity = Gravity.CENTER_HORIZONTAL
        setPadding(0, dp(16), 0, dp(24))
    }
    brandBox.addView(
        iconView(CockpitIcon.COCKPIT_LOGO, 48, CockpitTheme.ink),
        LinearLayout.LayoutParams(dp(48), dp(48)).apply { bottomMargin = dp(16) },
    )
    brandBox.addView(text("Cockpit", 26, CockpitTheme.ink).apply {
        typeface = Typeface.DEFAULT_BOLD
        letterSpacing = -0.025f
        gravity = Gravity.CENTER
    })
    brandBox.addView(text(uiText("Connect your PC or start here", "Conecta tu PC o empieza aquí"), 13, CockpitTheme.muted).apply {
        gravity = Gravity.CENTER
        setPadding(0, dp(5), 0, 0)
    })
    pairingWrap.addView(brandBox, LinearLayout.LayoutParams(-1, -2))

    // Resultados de descubrimiento Wi-Fi inline (integrados sin recuadro pesado)
    discoveryHint = text("", 12, CockpitTheme.muted).apply {
        gravity = Gravity.CENTER
        setPadding(dp(2), dp(6), dp(2), dp(6))
        visibility = View.GONE
    }
    pairingWrap.addView(discoveryHint, LinearLayout.LayoutParams(-1, -2))
    discoveryContainer = column()
    pairingWrap.addView(discoveryContainer, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })

    pairingWrap.addView(View(this), LinearLayout.LayoutParams(-1, 0, 1.15f))

    // Zona inferior al alcance del pulgar: acciones limpias directo sobre el fondo
    val lanBtn = iconPillButton(
        CockpitIcon.WIFI,
        uiText("Find PC on Wi-Fi", "Buscar PC en Wi-Fi"),
        CockpitTheme.primaryFg,
        CockpitTheme.primaryBg,
        CockpitTheme.primaryBg,
        15,
        bold = true,
    ) { discoverLanInline() }.apply {
        minimumHeight = dp(52)
        background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 26)
    }
    pairingWrap.addView(lanBtn, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

    val altRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
    val primaryQrBtn = iconPillButton(
        CockpitIcon.QR,
        uiText("Scan QR", "Escanear QR"),
        CockpitTheme.ink,
        CockpitTheme.elevated,
        Color.TRANSPARENT,
        13,
        bold = true,
    ) { scanPairing() }.apply {
        minimumHeight = dp(46)
        background = cardDrawable(CockpitTheme.elevated, Color.TRANSPARENT, 23)
    }
    val manualBtn = iconPillButton(
        CockpitIcon.KEYBOARD,
        uiText("Code", "Código"),
        CockpitTheme.ink,
        CockpitTheme.elevated,
        Color.TRANSPARENT,
        13,
        bold = false,
    ) { showPairing() }.apply {
        minimumHeight = dp(46)
        background = cardDrawable(CockpitTheme.elevated, Color.TRANSPARENT, 23)
    }
    altRow.addView(primaryQrBtn, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })
    altRow.addView(manualBtn, LinearLayout.LayoutParams(0, -2, 1f))
    pairingWrap.addView(altRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(18) })

    // Separador sutil y filas planas integradas directamente en la pantalla (sin tarjeta)
    pairingWrap.addView(divider(), LinearLayout.LayoutParams(-1, maxOf(1, dp(1))).apply { bottomMargin = dp(4) })
    pairingWrap.addView(minimalListRow(
        CockpitIcon.SHIELD,
        uiText("Cockpit account", "Sesión Cockpit"),
        cloudSessionEmail() ?: uiText("No QR", "Sin QR"),
    ) { showCloudAccountSheet() }.apply { setPadding(dp(4), dp(13), dp(4), dp(13)) })
    pairingWrap.addView(divider(), LinearLayout.LayoutParams(-1, maxOf(1, dp(1))).apply { leftMargin = dp(32) })
    pairingWrap.addView(minimalListRow(
        CockpitIcon.SPARKLES,
        uiText("Use without a PC", "Usar sin PC"),
        uiText("Local AI", "IA local"),
    ) { openLocalAiChat() }.apply { setPadding(dp(4), dp(13), dp(4), dp(13)) })
    pairingWrap.addView(divider(), LinearLayout.LayoutParams(-1, maxOf(1, dp(1))).apply { leftMargin = dp(32) })
    pairingWrap.addView(minimalListRow(
        CockpitIcon.LAYERS,
        uiText("Appearance", "Apariencia"),
        CockpitTheme.currentSpec.shortName,
    ) { openThemePickerSheet() }.apply { setPadding(dp(4), dp(13), dp(4), dp(13)) })

    pairingScroll.addView(pairingWrap)
    return pairingScroll
}

internal fun CockpitActivity.buildComposerDock(): LinearLayout {
    dockContainer = column().apply {
        setBackgroundColor(Color.TRANSPARENT)
        clipToPadding = false
        clipChildren = false
        setPadding(0, dp(6), 0, dp(12))
    }
    dockContainer.addView(
        buildLiveVoiceHud(),
        LinearLayout.LayoutParams(-1, -2).apply { leftMargin = dp(12); rightMargin = dp(12); bottomMargin = dp(8) },
    )
    dockContainer.addView(
        buildDictationStrip(),
        LinearLayout.LayoutParams(-1, -2).apply { leftMargin = dp(12); rightMargin = dp(12); bottomMargin = dp(8) },
    )
    suggestionRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(12), 0, dp(12), 0)
    }
    suggestionScroll = android.widget.HorizontalScrollView(this).apply {
        isHorizontalScrollBarEnabled = false
        clipToPadding = false
        clipChildren = false
        visibility = View.GONE
        addView(suggestionRow, LinearLayout.LayoutParams(-2, -2))
    }
    dockContainer.addView(
        suggestionScroll,
        LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) },
    )
    composerCardView = column().apply {
        background = liquidGlassSurface(
            CockpitTheme.card,
            radiusDp = 26,
            borderColor = CockpitTheme.glassComposerBorder,
            isFloatingPanel = true,
        )
        setPadding(dp(6), dp(4), dp(6), dp(4))
    }

    composerAttachRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(4), dp(2), dp(4), dp(4))
    }
    composerAttachScroll = HorizontalScrollView(this).apply {
        isHorizontalScrollBarEnabled = false
        visibility = View.GONE
        addView(composerAttachRow, LinearLayout.LayoutParams(-2, -2))
    }
    composerCardView.addView(composerAttachScroll, LinearLayout.LayoutParams(-1, -2))

    composerPlusCompact = iconCircleButton(CockpitIcon.PLUS, CockpitTheme.muted, Color.TRANSPARENT, Color.TRANSPARENT) {
        openAttachSheet()
    }.apply {
        contentDescription = uiText("Attach photo or file", "Adjuntar foto o archivo")
    }

    input = EditText(this).apply {
        hint = uiText("Type a message…", "Escribe un mensaje…")
        setTextColor(CockpitTheme.ink)
        setHintTextColor(CockpitTheme.fieldHint)
        textSize = 15f
        background = null
        maxLines = 5
        minHeight = dp(38)
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
        setPadding(dp(4), dp(6), dp(4), dp(6))
        setOnFocusChangeListener { _, hasFocus ->
            if (hasFocus) {
                setComposerExpanded(true, animate = true)
            } else {
                ui.postDelayed({
                    if (!input.hasFocus() && input.text.isNullOrBlank() && pendingAttachments.isEmpty() && !dictationRecording && liveVoiceManager?.snapshot?.isActive != true) {
                        setComposerExpanded(false, animate = true)
                    }
                }, 120L)
            }
        }
        setOnClickListener { setComposerExpanded(true, animate = true) }
        addTextChangedListener(object : android.text.TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {
                chatDrafts.changed(s?.toString().orEmpty())
                if (!s.isNullOrBlank() && !composerExpanded) {
                    setComposerExpanded(true, animate = true)
                }
                updateSendStopUi()
                updateComposerSuggestions()
            }
            override fun afterTextChanged(s: android.text.Editable?) {}
        })
    }

    composerTopRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        addView(composerPlusCompact, LinearLayout.LayoutParams(dp(36), dp(36)).apply { rightMargin = dp(4) })
        addView(input, LinearLayout.LayoutParams(0, -2, 1f))
    }
    composerCardView.addView(composerTopRow, LinearLayout.LayoutParams(-1, -2))

    composerExtrasRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        visibility = View.GONE
    }
    val leftControls = row().apply { gravity = Gravity.CENTER_VERTICAL }

    val expandedPlusBtn = iconCircleButton(CockpitIcon.PLUS, CockpitTheme.muted, Color.TRANSPARENT, Color.TRANSPARENT) {
        openAttachSheet()
    }.apply {
        contentDescription = uiText("Attach photo or file", "Adjuntar foto o archivo")
    }
    leftControls.addView(expandedPlusBtn, LinearLayout.LayoutParams(dp(32), dp(32)).apply { rightMargin = dp(2) })

    aiPillIcon = iconView(CockpitIcon.SPARKLES, 14, CockpitTheme.ink)
    aiPillLabel = text("Auto", 12, CockpitTheme.ink).apply {
        typeface = Typeface.DEFAULT_BOLD
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    }
    aiPillPace = text("", 11, CockpitTheme.muted).apply { maxLines = 1; visibility = View.GONE }
    aiPill = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = cardDrawable(Color.TRANSPARENT, Color.TRANSPARENT, 16)
        setPadding(dp(8), dp(6), dp(8), dp(6))
        addView(aiPillIcon, LinearLayout.LayoutParams(dp(15), dp(15)).apply { rightMargin = dp(6) })
        addView(aiPillLabel, LinearLayout.LayoutParams(-2, -2))
        addView(aiPillPace, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(4) })
        addView(iconView(CockpitIcon.CHEVRON_DOWN, 12, CockpitTheme.muted), LinearLayout.LayoutParams(dp(12), dp(12)).apply { leftMargin = dp(4) })
        setOnClickListener { openAiControlSheet() }
    }
    leftControls.addView(aiPill, LinearLayout.LayoutParams(-2, dp(32)))

    val leftScroll = HorizontalScrollView(this).apply {
        isHorizontalScrollBarEnabled = false
        addView(leftControls)
    }
    composerExtrasRow.addView(leftScroll, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })

    composerRightActions = row().apply { gravity = Gravity.CENTER_VERTICAL }

    voiceBtn = iconCircleButton(CockpitIcon.MIC, CockpitTheme.muted, Color.TRANSPARENT, Color.TRANSPARENT) { startVoice() }.apply {
        visibility = View.GONE
    }
    composerRightActions.addView(voiceBtn, LinearLayout.LayoutParams(dp(36), dp(36)).apply { rightMargin = dp(4) })

    steerChipIcon = iconView(CockpitIcon.COMPASS, 16, CockpitTheme.ink)
    steerChipLabel = text(uiText("Guide", "Guiar"), 12, CockpitTheme.ink, bold = true).apply {
        maxLines = 1
        visibility = View.GONE
    }
    steerChip = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.hairlineStrong, 18)
        visibility = View.GONE
        contentDescription = uiText("Guide", "Guiar")
        addView(steerChipIcon, LinearLayout.LayoutParams(dp(16), dp(16)))
        addView(steerChipLabel, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(6) })
        setOnClickListener { steerNow() }
    }
    composerRightActions.addView(steerChip, LinearLayout.LayoutParams(dp(36), dp(36)).apply { rightMargin = dp(6) })

    sendBtn = iconCircleButton(CockpitIcon.LIVE_VOICE_WAVE, CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg) {
        toggleLiveVoiceFromAdaptiveButton()
    }.apply {
        accessibilityDelegate = object : View.AccessibilityDelegate() {
            override fun onInitializeAccessibilityNodeInfo(host: View, info: android.view.accessibility.AccessibilityNodeInfo) {
                super.onInitializeAccessibilityNodeInfo(host, info)
                if (host.isLongClickable) {
                    info.addAction(android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction(
                        android.view.accessibility.AccessibilityNodeInfo.ACTION_LONG_CLICK,
                        uiText("Live Voice settings", "Ajustes de Voz en Vivo"),
                    ))
                }
            }
        }
        setOnLongClickListener {
            if (it.isLongClickable) {
                openLiveVoiceSettingsSheet(autoStartAfterSave = false)
                true
            } else {
                false
            }
        }
    }
    composerRightActions.addView(sendBtn, LinearLayout.LayoutParams(dp(36), dp(36)))

    // In collapsed default state, primary action sits inline at the right end of the compact capsule.
    composerTopRow.addView(composerRightActions, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(4) })

    composerCardView.addView(composerExtrasRow, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(4) })
    val composerGlass = LiquidGlassBlurContainer(this, { glassBackdropHost }, initialRadiusDp = 26).apply {
        elevation = dp(8).toFloat()
        setGlassActive(CockpitTheme.glassEnabled)
        addView(composerCardView, android.widget.FrameLayout.LayoutParams(-1, -2))
    }
    composerGlassContainer = composerGlass
    dockContainer.addView(
        composerGlass,
        LinearLayout.LayoutParams(-1, -2).apply { leftMargin = dp(12); rightMargin = dp(12) },
    )
    composerExpanded = false
    return dockContainer
}

internal fun CockpitActivity.setComposerExpanded(expanded: Boolean, animate: Boolean = true) {
    if (!isComposerReady()) return
    val hasText = !input.text.isNullOrBlank()
    val forceOpen = hasText || dictationRecording || liveVoiceManager?.snapshot?.isActive == true
    val target = expanded || forceOpen
    if (composerExpanded == target) return
    composerExpanded = target
    if (target) updateNavBarsHidden(false)
    if (animate && isActivityStarted() && android.animation.ValueAnimator.areAnimatorsEnabled()) {
        runCatching {
            val tr = android.transition.AutoTransition().apply { duration = 200L }
            android.transition.TransitionManager.beginDelayedTransition(dockContainer, tr)
        }
    }
    (composerRightActions.parent as? android.view.ViewGroup)?.removeView(composerRightActions)
    if (target) {
        composerGlassContainer?.setCornerRadiusDp(22)
        composerCardView.background = liquidGlassSurface(
            CockpitTheme.card,
            radiusDp = 22,
            borderColor = CockpitTheme.hairlineStrong,
            isFloatingPanel = true,
        )
        composerCardView.setPadding(dp(12), dp(8), dp(10), dp(8))
        composerPlusCompact.visibility = View.GONE
        voiceBtn.visibility = View.VISIBLE
        composerExtrasRow.visibility = View.VISIBLE
        composerExtrasRow.addView(composerRightActions, LinearLayout.LayoutParams(-2, -2))
    } else {
        composerGlassContainer?.setCornerRadiusDp(26)
        composerCardView.background = liquidGlassSurface(
            CockpitTheme.card,
            radiusDp = 26,
            borderColor = CockpitTheme.glassComposerBorder,
            isFloatingPanel = true,
        )
        composerCardView.setPadding(dp(6), dp(4), dp(6), dp(4))
        composerPlusCompact.visibility = View.VISIBLE
        voiceBtn.visibility = View.GONE
        composerExtrasRow.visibility = View.GONE
        composerTopRow.addView(composerRightActions, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(4) })
    }
    ui.post { invalidateGlassBackdrops() }
}

internal fun CockpitActivity.buildScrollTopButton(): View {
    val pill = row().apply {
        gravity = Gravity.CENTER
        background = liquidGlassSurface(
            CockpitTheme.card,
            radiusDp = 22,
            borderColor = CockpitTheme.glassComposerBorder,
            isFloatingPanel = true,
        )
        setPadding(dp(12), dp(8), dp(14), dp(8))
        contentDescription = uiText("Jump to latest messages", "Ir a lo más nuevo")
        addView(iconView(CockpitIcon.ARROW_DOWN, 15, CockpitTheme.ink), LinearLayout.LayoutParams(dp(15), dp(15)).apply { rightMargin = dp(5) })
        addView(text(uiText("Latest", "Lo más nuevo"), 12, CockpitTheme.ink, bold = true))
        setOnClickListener {
            ignoreChatScrollUntilMs = android.os.SystemClock.uptimeMillis() + 650L
            updateNavBarsHidden(false)
            val targetY = (messages.height + chatScroll.paddingTop + chatScroll.paddingBottom - chatScroll.height).coerceAtLeast(0)
            chatScroll.smoothScrollTo(0, targetY)
        }
    }
    scrollTopBtn = LiquidGlassBlurContainer(this, { glassBackdropHost }, initialRadiusDp = 22).apply {
        elevation = dp(8).toFloat()
        alpha = 0f
        translationY = dp(14).toFloat()
        visibility = View.GONE
        setGlassActive(CockpitTheme.glassEnabled)
        addView(pill, android.widget.FrameLayout.LayoutParams(-2, -2))
    }
    return scrollTopBtn
}
