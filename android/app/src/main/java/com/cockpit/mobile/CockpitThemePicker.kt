package com.cockpit.mobile

import android.graphics.Color
import android.graphics.Typeface
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout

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
                    if (rid != null) {
                        applyThemeAndRebuild(rid, rmono, persistManual = false)
                    }
                }
            }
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
