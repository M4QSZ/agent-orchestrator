package com.cockpit.mobile

import android.graphics.Color
import android.graphics.Typeface
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.SeekBar
import android.widget.Switch

// Stored locally, independently of the active desktop and its theme.
internal data class ChatReading(val size: Int = 15, val gap: Int = 12, val compact: Boolean = false) {
    val bubblePadding get() = if (compact) 5 else 10
    val answerTop get() = if (compact) 0 else 6
    val answerBottom get() = if (compact) 0 else 14

    fun save(store: PrivateStore) = store.put(KEY, "$size,$gap,$compact")

    companion object {
        private const val KEY = "mobile_chat_reading"
        val sizes = listOf(12, 14, 15, 16, 18, 20, 24)
        val gaps = listOf(0, 4, 6, 8, 12, 16, 20, 24)

        fun load(store: PrivateStore): ChatReading {
            val fields = store.get(KEY)?.split(',') ?: return ChatReading()
            return ChatReading(
                fields.getOrNull(0)?.toIntOrNull()?.takeIf { it in sizes } ?: 15,
                fields.getOrNull(1)?.toIntOrNull()?.takeIf { it in gaps } ?: 12,
                fields.getOrNull(2) == "true",
            )
        }
    }
}

private fun CockpitActivity.openChatReadingSheet() {
    var reading = chatReading
    val sheet = showSheet(uiText("Chat accessibility", "Accesibilidad del chat")) { _, body ->
        body.addView(sectionHeader(uiText("Preview", "Vista previa")))
        val preview = column().apply {
            background = cardDrawable(CockpitTheme.elevated, Color.TRANSPARENT, 12)
            setPadding(dp(14), dp(14), dp(14), dp(14))
        }
        val user = text(uiText("What’s next?", "¿Qué sigue?"), reading.size, CockpitTheme.ink).apply {
            background = cardDrawable(CockpitTheme.userPillBg, CockpitTheme.userPillBorder, 16)
            setLineSpacing(dp(2).toFloat(), 1.15f)
        }
        val answer = text(uiText("Review tomorrow’s tasks.", "Revisar las tareas de mañana."), reading.size, CockpitTheme.ink).apply {
            setLineSpacing(dp(3).toFloat(), 1.2f)
        }
        preview.addView(user, LinearLayout.LayoutParams(-2, -2).apply { gravity = Gravity.END })
        preview.addView(answer, LinearLayout.LayoutParams(-1, -2))
        body.addView(preview, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(16) })
        fun refreshPreview() {
            user.textSize = reading.size.toFloat()
            answer.textSize = reading.size.toFloat()
            user.setPadding(dp(14), dp(reading.bubblePadding), dp(14), dp(reading.bubblePadding))
            answer.setPadding(0, dp(reading.gap + reading.answerTop), 0, dp(reading.answerBottom))
        }
        refreshPreview()

        val controls = column().apply {
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
            setPadding(dp(14), dp(14), dp(14), dp(10))
        }
        fun slider(label: String, stops: List<Int>, start: Int, unit: String, change: (Int) -> Unit): SeekBar {
            val caption = text("", 14, CockpitTheme.ink, bold = true).apply {
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }
            controls.addView(caption)
            val bar = SeekBar(this@openChatReadingSheet).apply {
                max = stops.lastIndex
                progress = stops.indexOf(start).coerceAtLeast(0)
                keyProgressIncrement = 1
                progressTintList = android.content.res.ColorStateList.valueOf(CockpitTheme.accent)
                thumbTintList = progressTintList
            }
            fun describe(index: Int) {
                val amount = "${stops[index]} $unit"
                caption.text = "$label · $amount"
                if (android.os.Build.VERSION.SDK_INT >= 30) {
                    bar.contentDescription = label
                    bar.stateDescription = amount
                } else {
                    bar.contentDescription = caption.text
                }
            }
            describe(bar.progress)
            bar.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                override fun onProgressChanged(seekBar: SeekBar, progress: Int, fromUser: Boolean) {
                    describe(progress)
                    change(stops[progress])
                    refreshPreview()
                }
                override fun onStartTrackingTouch(seekBar: SeekBar) = Unit
                override fun onStopTrackingTouch(seekBar: SeekBar) = Unit
            })
            controls.addView(bar, LinearLayout.LayoutParams(-1, dp(48)))
            return bar
        }
        val sizeControl = slider(uiText("Text size", "Tamaño del texto"), ChatReading.sizes, reading.size, "sp") {
            reading = reading.copy(size = it)
        }
        val gapControl = slider(uiText("Message spacing", "Separación de mensajes"), ChatReading.gaps, reading.gap, "dp") {
            reading = reading.copy(gap = it)
        }
        @Suppress("DEPRECATION")
        val compact = Switch(this).apply {
            text = uiText("Compact messages", "Mensajes compactos")
            setTextColor(CockpitTheme.ink)
            textSize = 14f
            minimumHeight = dp(48)
            switchPadding = dp(8)
            val states = arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf())
            thumbTintList = android.content.res.ColorStateList(states, intArrayOf(CockpitTheme.accent, CockpitTheme.muted))
            trackTintList = android.content.res.ColorStateList(states, intArrayOf(CockpitTheme.accentTint, CockpitTheme.border))
            isChecked = reading.compact
            setOnCheckedChangeListener { _, on ->
                reading = reading.copy(compact = on)
                refreshPreview()
            }
        }
        controls.addView(compact, LinearLayout.LayoutParams(-1, -2))
        body.addView(controls, LinearLayout.LayoutParams(-1, -2))
        body.addView(text(uiText("On this device only. Text also follows your system settings.", "Solo en este dispositivo. El texto también respeta los ajustes del sistema."), 13, CockpitTheme.muted),
            LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(12); bottomMargin = dp(12) })
        body.addView(pillButton(uiText("Reset reading settings", "Restablecer lectura"),
            CockpitTheme.ink, CockpitTheme.card, CockpitTheme.border, 14, true) {
            val defaults = ChatReading()
            sizeControl.progress = ChatReading.sizes.indexOf(defaults.size)
            gapControl.progress = ChatReading.gaps.indexOf(defaults.gap)
            compact.isChecked = defaults.compact
        }.apply { isFocusable = true; minHeight = dp(48) }, LinearLayout.LayoutParams(-1, -2))
    }
    sheet.setOnDismissListener {
        if (reading == chatReading) return@setOnDismissListener
        chatReading = reading
        runCatching { reading.save(store) }.onFailure {
            showNotice(uiText("Reading settings apply only to this session.", "Los ajustes de lectura solo se aplican a esta sesión."))
        }
        if (!isFinishing && !isDestroyed) {
            visibleTranscript = ""
            if (localAiMode) {
                val atEnd = chatScroll.scrollY + chatScroll.height >= messages.height - dp(120)
                renderLocalAiMessages(scrollToEnd = atEnd)
            } else {
                renderState()
            }
        }
    }
}

/**
 * Selector nativo de las 23 apariencias de Cockpit (5 categorías),
 * toggle de Acento Monocromo y sincronización automática con Cockpit Desktop.
 */
internal fun CockpitActivity.openThemePickerSheet() {
    val activeSpec = CockpitTheme.currentSpec
    showSheet(
        uiText("Appearance", "Apariencia"),
        "${activeSpec.name} · ${if (themeSyncWithDesktop) uiText("Synced with PC", "Sincronizado con PC") else "Manual"}",
    ) { dialog, body ->
        val languageLabel = uiText("Language", "Idioma")
        body.addView(sectionHeader(languageLabel))
        val languages = row()
        for ((code, name) in listOf("es" to "Español", "en" to "English")) {
            val selected = (code == "en") == MobileLanguage.english
            val option = pillButton(
                name, CockpitTheme.ink,
                if (selected) CockpitTheme.activeBg else CockpitTheme.card,
                if (selected) CockpitTheme.accent else CockpitTheme.border,
                14, bold = selected,
            ) {
                if (!selected) {
                    dialog.dismiss()
                    changeUiLanguage(code)
                    openThemePickerSheet()
                }
            }.apply {
                isSelected = selected
                isFocusable = true
                contentDescription = "$languageLabel, $name"
            }
            languages.addView(option, LinearLayout.LayoutParams(0, -2, 1f).apply {
                if (code == "es") rightMargin = dp(8)
            })
        }
        body.addView(languages, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })

        val readingLabel = uiText("Chat accessibility", "Accesibilidad del chat")
        body.addView(sheetOptionCard(title = readingLabel) {
            openChatReadingSheet()
        }.apply {
            contentDescription = readingLabel
            isFocusable = true
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })

        // 1. Toggle: Igualar tema de Cockpit Desktop automáticamente
        val syncRow = sheetOptionCard(
            title = uiText("Match Cockpit Desktop", "Igualar con Cockpit Desktop"),
            subtitle = if (themeSyncWithDesktop) {
                uiText("On. Android follows theme changes on your PC", "Activo: al cambiar el tema en tu PC, Android se actualiza solo")
            } else {
                uiText("Off. Choose a separate theme for your phone", "Desactivado: usa tu propio tema independiente en el teléfono")
            },
            selectedItem = themeSyncWithDesktop,
            badgeText = if (themeSyncWithDesktop) "AUTO" else "MANUAL",
            badgeFg = if (themeSyncWithDesktop) CockpitTheme.accent else CockpitTheme.muted,
            badgeBg = if (themeSyncWithDesktop) CockpitTheme.accentTint else CockpitTheme.elevated,
            leadingIcon = CockpitIcon.MONITOR,
        ) {
            themeSyncWithDesktop = !themeSyncWithDesktop
            store.put("mobile_theme_sync", if (themeSyncWithDesktop) "1" else "0")
            if (themeSyncWithDesktop) {
                val remoteTheme = snapshot.optJSONObject("theme")
                if (remoteTheme != null) {
                    val rid = remoteTheme.optString("id").takeIf { it.isNotBlank() }
                    val rmono = remoteTheme.optBoolean("monochrome_accent", false)
                    val rglass = remoteTheme.optBoolean("glass", true)
                    val rpct = remoteTheme.optInt("glass_opacity_pct", 55)
                    val rwpRev = remoteTheme.optLong("wallpaper_rev", 0L)
                    if (rid != null) {
                        applyThemeAndRebuild(rid, rmono, persistManual = false, glass = rglass, glassOpacityPct = rpct)
                    }
                    val target = node
                    if (target != null && remoteTheme.has("wallpaper_rev")) {
                        syncDesktopWallpaperIfNeeded(target, rwpRev)
                    }
                }
            }
            applyWallpaperToRoot()
            dialog.dismiss()
            this.showNotice(if (themeSyncWithDesktop) uiText("Syncing theme with your PC", "Sincronizando tema con tu PC") else uiText("Using a separate theme on this phone", "Tema independiente en el teléfono"))
        }
        body.addView(syncRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })

        // 2. Toggle: Acento monocromo (idéntico al modal de Desktop)
        val monoNow = CockpitTheme.monochromeAccent
        val monoRow = sheetOptionCard(
            title = uiText("Monochrome accent", "Acento monocromo"),
            subtitle = uiText("Use neutral Nadir-style buttons on any palette", "Botones y CTA neutros estilo Nadir sobre cualquier paleta"),
            selectedItem = monoNow,
            badgeText = if (monoNow) uiText("ON", "SÍ") else uiText("OFF", "NO"),
            badgeFg = if (monoNow) CockpitTheme.accent else CockpitTheme.muted,
            badgeBg = if (monoNow) CockpitTheme.accentTint else CockpitTheme.elevated,
            leadingIcon = CockpitIcon.SPARKLES,
        ) {
            themeSyncWithDesktop = false
            store.put("mobile_theme_sync", "0")
            applyThemeAndRebuild(CockpitTheme.currentId, !monoNow, persistManual = true)
            dialog.dismiss()
        }
        body.addView(monoRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })

        // 2b. Foto de fondo (Wallpaper) estilo Escritorio
        val wpSet = hasWallpaper()
        val wpCustom = hasCustomWallpaper()
        val wpCard = column().apply {
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
            setPadding(dp(12), dp(10), dp(12), dp(10))
        }
        val wpTop = row().apply { gravity = Gravity.CENTER_VERTICAL }
        val wpThumb = android.widget.ImageView(this).apply {
            scaleType = android.widget.ImageView.ScaleType.CENTER_CROP
            background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 8)
            clipToOutline = true
            val bmp = loadWallpaperBitmap(maxDim = 256)
            if (bmp != null) {
                setImageBitmap(bmp)
            } else {
                scaleType = android.widget.ImageView.ScaleType.CENTER
                setImageDrawable(CockpitIcons.drawable(CockpitIcon.IMAGE, dp(16), CockpitTheme.muted))
            }
        }
        wpTop.addView(wpThumb, LinearLayout.LayoutParams(dp(44), dp(28)).apply { rightMargin = dp(10) })
        val wpInfo = column()
        wpInfo.addView(text(uiText("Background media", "Fondo (foto, GIF o video)"), 14, CockpitTheme.ink, bold = true))
        wpInfo.addView(text(
            when {
                wpCustom -> uiText("Custom wallpaper active", "Fondo personalizado activo")
                wpSet -> uiText("Synced from Cockpit Desktop", "Sincronizado desde Cockpit Desktop")
                else -> uiText("Photo, GIF, or looping video behind Cockpit", "Foto, GIF animado o video en bucle detrás de Cockpit")
            },
            11,
            CockpitTheme.muted,
        ))
        wpTop.addView(wpInfo, LinearLayout.LayoutParams(0, -2, 1f))
        wpCard.addView(wpTop, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        val wpActions = row().apply { gravity = Gravity.CENTER_VERTICAL }
        wpActions.addView(
            pillButton(
                if (wpCustom) uiText("Change", "Cambiar") else uiText("Choose", "Elegir"),
                CockpitTheme.ink,
                CockpitTheme.elevated,
                CockpitTheme.border,
                13,
                bold = true,
            ) {
                dialog.dismiss()
                openWallpaperPicker()
            },
            LinearLayout.LayoutParams(0, -2, 1f).apply { if (wpCustom) rightMargin = dp(8) },
        )
        if (wpCustom) {
            wpActions.addView(
                pillButton(
                    uiText("Remove", "Quitar"),
                    CockpitTheme.dangerRed,
                    CockpitTheme.dangerTint,
                    CockpitTheme.dangerRed,
                    13,
                    bold = true,
                ) {
                    clearCustomWallpaper()
                    dialog.dismiss()
                    openThemePickerSheet()
                },
                LinearLayout.LayoutParams(-2, -2),
            )
        }
        wpCard.addView(wpActions, LinearLayout.LayoutParams(-1, -2))
        body.addView(wpCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })

        // 3. Las 23 paletas agrupadas en las 5 categorías exactas de Desktop
        val tabs = row()
        val collections = column()
        body.addView(android.widget.HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
            isFillViewport = true
            addView(tabs)
        }, LinearLayout.LayoutParams(-1, -2))
        body.addView(collections, LinearLayout.LayoutParams(-1, -2))
        fun browse(cat: ThemeCategory) {
            collections.removeAllViews()
            for ((index, option) in ThemeCategory.entries.withIndex()) {
                val tab = tabs.getChildAt(index)
                tab.isSelected = option == cat
                tab.background = if (tab.isSelected)
                    cardDrawable(CockpitTheme.activeBg, CockpitTheme.accentBorder, 18) else null
            }
            val items = CockpitTheme.presets.filter { it.category == cat }
            collections.addView(
                sectionHeader(cat.title, "${items.size}"),
                LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(4); bottomMargin = dp(2) },
            )
            collections.addView(
                text(cat.subtitle, 11, CockpitTheme.muted).apply {
                    setPadding(dp(2), 0, dp(2), dp(6))
                },
            )
            for (spec in items) {
                val isCur = spec.id == CockpitTheme.currentId
                val cardRow = row().apply {
                    isSelected = isCur
                    isFocusable = true
                    gravity = Gravity.CENTER_VERTICAL
                    background = cardDrawable(
                        if (isCur) CockpitTheme.activeBg else CockpitTheme.card,
                        if (isCur) CockpitTheme.accent else CockpitTheme.border,
                        12,
                    )
                    setPadding(dp(12), dp(10), dp(12), dp(10))
                    setOnClickListener {
                        themeSyncWithDesktop = false
                        store.put("mobile_theme_sync", "0")
                        applyThemeAndRebuild(spec.id, CockpitTheme.monochromeAccent, persistManual = true)
                        dialog.dismiss()
                    }
                }

                // Mini preview de 3 capas (sidebar + bg + primary)
                val preview = row().apply {
                    background = cardDrawable(spec.bg, spec.border, 8)
                    setPadding(dp(3), dp(3), dp(3), dp(3))
                    gravity = Gravity.CENTER_VERTICAL
                }
                preview.addView(
                    View(this).apply { background = cardDrawable(spec.sidebar, Color.TRANSPARENT, 4) },
                    LinearLayout.LayoutParams(dp(10), dp(26)).apply { rightMargin = dp(3) },
                )
                val miniRight = column().apply { gravity = Gravity.CENTER_VERTICAL }
                miniRight.addView(
                    View(this).apply { background = cardDrawable(spec.card, spec.border, 3) },
                    LinearLayout.LayoutParams(dp(22), dp(10)).apply { bottomMargin = dp(3) },
                )
                miniRight.addView(
                    View(this).apply { background = cardDrawable(if (monoNow) spec.fg else spec.primary, Color.TRANSPARENT, 3) },
                    LinearLayout.LayoutParams(dp(16), dp(6)),
                )
                preview.addView(miniRight)
                cardRow.addView(preview, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(11) })

                val info = column()
                info.addView(text(spec.name, 14, CockpitTheme.ink).apply {
                    if (isCur) typeface = Typeface.DEFAULT_BOLD
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                })
                val swatchRow = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(0, dp(4), 0, 0)
                }
                val effPrim = if (monoNow) spec.fg else spec.primary
                for (col in listOf(spec.sidebar, spec.bg, spec.card, effPrim, spec.ok, spec.err)) {
                    swatchRow.addView(
                        View(this).apply { background = cardDrawable(col, spec.border, 3) },
                        LinearLayout.LayoutParams(dp(11), dp(11)).apply { rightMargin = dp(4) },
                    )
                }
                info.addView(swatchRow)
                cardRow.addView(info, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })

                cardRow.addView(
                    badgePill(
                        if (isCur) uiText("Active", "Activo") else spec.displayTag,
                        if (isCur) CockpitTheme.accent else CockpitTheme.muted,
                        if (isCur) CockpitTheme.accentTint else CockpitTheme.elevated,
                        if (isCur) CockpitTheme.accentBorder else CockpitTheme.border,
                    ),
                )
                collections.addView(cardRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
            }
        }
        for (category in ThemeCategory.entries) {
            tabs.addView(text(category.title, 12, CockpitTheme.ink).apply {
                gravity = Gravity.CENTER
                setSingleLine()
                setPadding(dp(12), 0, dp(12), 0)
                setOnClickListener { browse(category) }
            }, LinearLayout.LayoutParams(-2, dp(44), 1f))
        }
        browse(activeSpec.category)
    }
}
