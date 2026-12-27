package com.cockpit.mobile

// cockpit-size: Voice controls and their audio callbacks share the same recording session and UI teardown sequence.

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.speech.RecognizerIntent
import android.text.InputType
import android.text.TextUtils
import android.transition.AutoTransition
import android.transition.TransitionManager
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.View
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

internal const val REQUEST_AUDIO_FOR_DICTATION = 7042
internal const val REQUEST_AUDIO_FOR_LIVE_VOICE = 7043

internal fun CockpitActivity.ensureVoiceControllers() {
    if (liveVoiceManager == null) {
        liveVoiceManager = CockpitLiveVoiceManager(
            context = applicationContext,
            store = store,
            onStateChanged = { snap ->
                if (!isDestroyed) {
                    renderLiveVoiceHud(snap)
                    updateSendStopUi()
                }
            },
            onDispatchPrompt = { prompt, model, newChat ->
                dispatchPromptFromLiveVoice(prompt, model, newChat)
            },
            onStatusQuery = {
                liveVoiceStatusSnapshot()
            },
        )
    }
    if (inlineDictation == null) {
        inlineDictation = CockpitInlineDictation(
            context = this,
            onStateChanged = { recording, level ->
                if (!isDestroyed) {
                    dictationRecording = recording
                    dictationLevel = level
                    renderDictationStrip()
                    updateSendStopUi()
                }
            },
            onTranscript = { spoken ->
                if (!isDestroyed && isInputReady()) {
                    val merged = if (dictationBaseDraft.isBlank()) spoken else "$dictationBaseDraft $spoken"
                    input.setText(merged)
                    input.setSelection(merged.length)
                }
            },
            onError = { err ->
                if (!isDestroyed) {
                    if (err == "fallback_intent") {
                        launchLegacyVoiceIntent()
                    } else {
                        showNotice(err)
                    }
                }
            },
        )
    }
}

internal fun CockpitActivity.hasRecordAudioPermission(): Boolean =
    checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

internal fun CockpitActivity.startVoice() {
    ensureVoiceControllers()
    val dict = inlineDictation ?: return
    if (dict.isRecording) {
        dict.stop()
        voiceBtn.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
        return
    }
    if (liveVoiceManager?.snapshot?.isActive == true) {
        liveVoiceManager?.stop()
    }
    if (!hasRecordAudioPermission()) {
        requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQUEST_AUDIO_FOR_DICTATION)
        return
    }
    dictationBaseDraft = if (isInputReady()) input.text?.toString()?.trim().orEmpty() else ""
    voiceBtn.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
    if (dict.isAvailable()) {
        dict.start()
    } else {
        launchLegacyVoiceIntent()
    }
}

internal fun CockpitActivity.launchLegacyVoiceIntent() {
    val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
        putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        putExtra(RecognizerIntent.EXTRA_PROMPT, uiText("Speak your instructions for Cockpit", "Habla tu instrucción para Cockpit"))
    }
    runCatching { startActivityForResult(intent, REQUEST_DICTATION) }
        .onFailure {
            showNotice(uiText("Dictation is not available on this device", "Dictado de voz no disponible en este equipo"))
        }
}

internal fun CockpitActivity.toggleLiveVoiceFromAdaptiveButton() {
    ensureVoiceControllers()
    val mgr = liveVoiceManager ?: return
    sendBtn.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
    if (mgr.snapshot.isActive) {
        mgr.stop(clearBanner = true)
        return
    }
    if (inlineDictation?.isRecording == true) {
        inlineDictation?.stop()
    }
    if (!mgr.hasApiKey()) {
        openLiveVoiceSettingsSheet(autoStartAfterSave = true)
        return
    }
    if (!hasRecordAudioPermission()) {
        requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQUEST_AUDIO_FOR_LIVE_VOICE)
        return
    }
    mgr.start()
}

internal fun CockpitActivity.buildDictationStrip(): View {
    val stripRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = liquidGlassSurface(
            CockpitTheme.card,
            radiusDp = 16,
            borderColor = CockpitTheme.dangerRed,
            isFloatingPanel = true,
        )
        setPadding(dp(12), dp(7), dp(10), dp(7))
    }
    dictationDot = View(this).apply { background = circle(CockpitTheme.dangerRed) }
    stripRow.addView(dictationDot, LinearLayout.LayoutParams(dp(8), dp(8)).apply { rightMargin = dp(8) })
    dictationLabel = text(uiText("Listening for dictation…", "Escuchando dictado…"), 12, CockpitTheme.ink, bold = true).apply {
        accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    }
    stripRow.addView(dictationLabel, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })

    val bars = row().apply { gravity = Gravity.CENTER_VERTICAL }
    dictationBars = List(4) { idx ->
        View(this).apply {
            background = cardDrawable(CockpitTheme.dangerRed, Color.TRANSPARENT, 2)
        }.also { v ->
            bars.addView(v, LinearLayout.LayoutParams(dp(3), dp(6 + (idx % 2) * 4)).apply { rightMargin = dp(3) })
        }
    }
    stripRow.addView(bars, LinearLayout.LayoutParams(-2, dp(16)).apply { rightMargin = dp(8) })

    val donePill = text(uiText("Ready", "Listo"), 11, CockpitTheme.dangerRed, bold = true).apply {
        background = cardDrawable(CockpitTheme.dangerTint, CockpitTheme.dangerRed, 10)
        setPadding(dp(10), dp(4), dp(10), dp(4))
        setOnClickListener { inlineDictation?.stop() }
    }
    stripRow.addView(donePill, LinearLayout.LayoutParams(-2, -2))
    dictationStrip = LiquidGlassBlurContainer(this, { glassBackdropHost }, initialRadiusDp = 16).apply {
        elevation = dp(6).toFloat()
        visibility = View.GONE
        setGlassActive(CockpitTheme.glassEnabled)
        addView(stripRow, android.widget.FrameLayout.LayoutParams(-1, -2))
    }
    return dictationStrip
}

internal fun CockpitActivity.renderDictationStrip() {
    if (!isDictationStripReady()) return
    val shouldShow = dictationRecording
    val wasVisible = dictationStrip.visibility == View.VISIBLE
    if (shouldShow != wasVisible && isDockReady()) {
        TransitionManager.beginDelayedTransition(dockContainer, AutoTransition().apply { duration = 160L })
    }
    dictationStrip.visibility = if (shouldShow) View.VISIBLE else View.GONE
    if (shouldShow) {
        val lvl = dictationLevel.coerceIn(0f, 1f)
        val multipliers = floatArrayOf(0.55f, 1.0f, 0.78f, 0.45f)
        dictationBars.forEachIndexed { idx, bar ->
            val hDp = (5 + (11f * lvl * multipliers[idx]).toInt()).coerceIn(4, 16)
            val lp = bar.layoutParams
            if (lp.height != dp(hDp)) {
                lp.height = dp(hDp)
                bar.layoutParams = lp
            }
        }
        dictationDot.alpha = 0.55f + 0.45f * lvl
    }
}

internal fun CockpitActivity.buildLiveVoiceHud(): View {
    val hudCol = column().apply {
        background = liquidGlassSurface(
            CockpitTheme.card,
            radiusDp = 18,
            borderColor = CockpitTheme.glassComposerBorder,
            isFloatingPanel = true,
        )
    }

    val header = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(12), dp(8), dp(10), dp(8))
    }

    val dotRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
    lvDots = List(3) {
        View(this).apply { background = circle(CockpitTheme.primaryBg) }.also { d ->
            dotRow.addView(d, LinearLayout.LayoutParams(dp(4), dp(4)).apply { rightMargin = dp(3) })
        }
    }
    header.addView(dotRow, LinearLayout.LayoutParams(-2, dp(16)).apply { rightMargin = dp(6) })

    val titleBlock = row().apply { gravity = Gravity.CENTER_VERTICAL }
    lvHeaderTitle = text("Cockpit", 13, CockpitTheme.ink, bold = true).apply {
        maxLines = 1
        accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    lvHeaderTimer = text("", 11, CockpitTheme.muted).apply {
        typeface = Typeface.MONOSPACE
        maxLines = 1
        visibility = View.GONE
    }
    lvHeaderStatus = text("", 11, CockpitTheme.muted).apply {
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
        visibility = View.GONE
    }
    titleBlock.addView(lvHeaderTitle, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
    titleBlock.addView(lvHeaderTimer, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
    titleBlock.addView(lvHeaderStatus, LinearLayout.LayoutParams(0, -2, 1f))
    header.addView(titleBlock, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })

    val controls = row().apply { gravity = Gravity.CENTER_VERTICAL }
    lvMicBtn = iconCircleButton(CockpitIcon.MIC, CockpitTheme.ink, CockpitTheme.elevated, Color.TRANSPARENT) {
        liveVoiceManager?.toggleMic()
    }
    controls.addView(lvMicBtn, LinearLayout.LayoutParams(dp(30), dp(30)).apply { rightMargin = dp(5) })

    lvSpeakerBtn = iconCircleButton(CockpitIcon.SPEAKER_ON, CockpitTheme.ink, CockpitTheme.elevated, Color.TRANSPARENT) {
        liveVoiceManager?.toggleSpeakerMuted()
    }
    controls.addView(lvSpeakerBtn, LinearLayout.LayoutParams(dp(30), dp(30)).apply { rightMargin = dp(5) })

    lvSettingsBtn = iconCircleButton(CockpitIcon.SLIDERS, CockpitTheme.muted, CockpitTheme.elevated, Color.TRANSPARENT) {
        openLiveVoiceSettingsSheet(autoStartAfterSave = false)
    }
    controls.addView(lvSettingsBtn, LinearLayout.LayoutParams(dp(30), dp(30)).apply { rightMargin = dp(5) })

    lvCollapseBtn = iconCircleButton(CockpitIcon.CHEVRON_DOWN, CockpitTheme.muted, Color.TRANSPARENT, Color.TRANSPARENT) {
        liveVoiceManager?.toggleCollapsed()
    }
    controls.addView(lvCollapseBtn, LinearLayout.LayoutParams(dp(26), dp(26)).apply { rightMargin = dp(5) })

    lvEndBtn = row().apply {
        gravity = Gravity.CENTER
        setPadding(dp(10), 0, dp(11), 0)
        setOnClickListener {
            val mgr = liveVoiceManager
            if (mgr?.snapshot?.isActive == true) {
                mgr.stop(clearBanner = true)
            } else {
                mgr?.dismissNoticeOrError()
            }
        }
    }
    lvEndIcon = iconView(CockpitIcon.CLOSE, 12, Color.WHITE)
    lvEndLabel = text(uiText("End", "Fin"), 11, Color.WHITE, bold = true)
    lvEndBtn.addView(lvEndIcon, LinearLayout.LayoutParams(dp(12), dp(12)).apply { rightMargin = dp(4) })
    lvEndBtn.addView(lvEndLabel, LinearLayout.LayoutParams(-2, -2))
    controls.addView(lvEndBtn, LinearLayout.LayoutParams(-2, dp(28)))

    header.addView(controls, LinearLayout.LayoutParams(-2, -2))
    hudCol.addView(header, LinearLayout.LayoutParams(-1, -2))

    lvDivider = divider()
    hudCol.addView(lvDivider)

    lvBodyWrap = column().apply { setPadding(dp(13), dp(9), dp(13), dp(10)) }
    lvTranscriptScroll = object : ScrollView(this) {
        override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
            val capped = MeasureSpec.makeMeasureSpec(dp(146), MeasureSpec.AT_MOST)
            super.onMeasure(widthMeasureSpec, capped)
        }
    }.apply {
        isVerticalScrollBarEnabled = false
    }
    lvTranscriptCol = column()
    lvTranscriptScroll.addView(lvTranscriptCol, LinearLayout.LayoutParams(-1, -2))
    lvBodyWrap.addView(lvTranscriptScroll, LinearLayout.LayoutParams(-1, -2))

    lvPttChip = row().apply {
        gravity = Gravity.CENTER
        setPadding(dp(12), dp(7), dp(12), dp(7))
        visibility = View.GONE
        setOnClickListener { liveVoiceManager?.toggleMic() }
    }
    lvPttIcon = iconView(CockpitIcon.MIC, 14, CockpitTheme.ink)
    lvPttLabel = text(uiText("Tap to speak", "Toca para hablar"), 12, CockpitTheme.ink, bold = true)
    lvPttChip.addView(lvPttIcon, LinearLayout.LayoutParams(dp(14), dp(14)).apply { rightMargin = dp(6) })
    lvPttChip.addView(lvPttLabel, LinearLayout.LayoutParams(-2, -2))
    lvBodyWrap.addView(lvPttChip, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })

    hudCol.addView(lvBodyWrap, LinearLayout.LayoutParams(-1, -2))
    liveVoiceHud = LiquidGlassBlurContainer(this, { glassBackdropHost }, initialRadiusDp = 18).apply {
        elevation = dp(6).toFloat()
        visibility = View.GONE
        setGlassActive(CockpitTheme.glassEnabled)
        addView(hudCol, android.widget.FrameLayout.LayoutParams(-1, -2))
    }
    return liveVoiceHud
}

internal fun CockpitActivity.renderLiveVoiceHud(snap: LiveVoiceSnapshot) {
    if (!isLiveVoiceHudReady()) return
    val show = snap.hasHud
    val wasVisible = liveVoiceHud.visibility == View.VISIBLE
    if (show != wasVisible && isDockReady()) {
        TransitionManager.beginDelayedTransition(dockContainer, AutoTransition().apply { duration = 180L })
    }
    liveVoiceHud.visibility = if (show) View.VISIBLE else View.GONE
    if (!show) return

    val active = snap.isActive
    val status = uiText("Live Voice", "Voz en Vivo") + ", " + snap.spokenStatus()
    if (lvHeaderTitle.contentDescription != status) lvHeaderTitle.contentDescription = status
    lvHeaderStatus.importantForAccessibility = if (snap.collapsed) View.IMPORTANT_FOR_ACCESSIBILITY_AUTO else View.IMPORTANT_FOR_ACCESSIBILITY_NO
    lvMicBtn.contentDescription = if (snap.micActive) uiText("Mute microphone", "Silenciar micrófono") else uiText("Unmute microphone", "Activar micrófono")
    lvSpeakerBtn.contentDescription = if (snap.speakerMuted) uiText("Unmute speaker", "Activar altavoz") else uiText("Mute speaker", "Silenciar altavoz")
    lvCollapseBtn.contentDescription = if (snap.collapsed) uiText("Expand transcript", "Mostrar transcripción") else uiText("Collapse transcript", "Ocultar transcripción")
    lvSettingsBtn.contentDescription = uiText("Live Voice settings", "Ajustes de Voz en Vivo")
    val dotColor = when (snap.state) {
        LiveVoiceState.CONNECTING -> CockpitTheme.workingAmber
        LiveVoiceState.LISTENING -> if (snap.micActive) CockpitTheme.connectedGreen else CockpitTheme.muted
        LiveVoiceState.SPEAKING, LiveVoiceState.EXECUTING_TOOL -> CockpitTheme.primaryBg
        LiveVoiceState.ERROR -> CockpitTheme.dangerRed
        LiveVoiceState.DISCONNECTED -> CockpitTheme.muted
    }
    val pulseLevel = snap.audioLevel.coerceIn(0f, 1f)
    val scales = floatArrayOf(0.55f + 0.45f * pulseLevel, 0.78f + 0.22f * pulseLevel, 0.50f + 0.50f * pulseLevel)
    lvDots.forEachIndexed { i, d ->
        d.background = circle(dotColor)
        d.alpha = if (active) scales[i] else 0.55f
        val sizeDp = if (active && pulseLevel > 0.12f) (4 + (3f * pulseLevel * scales[i]).toInt()) else 4
        val lp = d.layoutParams
        if (lp.height != dp(sizeDp)) {
            lp.height = dp(sizeDp)
            d.layoutParams = lp
        }
    }

    val elapsed = snap.elapsedLabel()
    lvHeaderTimer.text = elapsed.orEmpty()
    lvHeaderTimer.visibility = if (elapsed != null) View.VISIBLE else View.GONE

    val suffix = when {
        snap.collapsed && !snap.error.isNullOrBlank() -> snap.error!!
        snap.collapsed && snap.outputTranscript.isNotBlank() -> snap.outputTranscript.trim()
        snap.collapsed && snap.inputTranscript.isNotBlank() -> (if (MobileLanguage.english) "You: ${snap.inputTranscript.trim()}" else "Tú: ${snap.inputTranscript.trim()}")
        snap.state == LiveVoiceState.CONNECTING -> uiText("· Connecting…", "· Conectando…")
        snap.state == LiveVoiceState.LISTENING && !snap.micActive -> uiText("· Muted", "· Silenciado")
        snap.state == LiveVoiceState.SPEAKING -> uiText("· Speaking…", "· Hablando…")
        snap.state == LiveVoiceState.EXECUTING_TOOL -> uiText("· Sending…", "· Enviando…")
        snap.state == LiveVoiceState.ERROR -> "· Error"
        else -> ""
    }
    lvHeaderStatus.text = suffix
    lvHeaderStatus.setTextColor(if (snap.state == LiveVoiceState.ERROR) CockpitTheme.dangerRed else CockpitTheme.muted)
    lvHeaderStatus.visibility = if (suffix.isNotEmpty()) View.VISIBLE else View.GONE

    lvMicBtn.visibility = if (active) View.VISIBLE else View.GONE
    lvSpeakerBtn.visibility = if (active) View.VISIBLE else View.GONE
    if (active) {
        if (snap.micActive) {
            lvMicBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.MIC, dp(15), CockpitTheme.ink))
            lvMicBtn.background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(CockpitTheme.elevated)
            }
        } else {
            lvMicBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.MIC_OFF, dp(15), CockpitTheme.dangerRed))
            lvMicBtn.background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(CockpitTheme.dangerTint)
                setStroke(maxOf(1, dp(1)), CockpitTheme.dangerRed)
            }
        }
        if (!snap.speakerMuted) {
            lvSpeakerBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.SPEAKER_ON, dp(15), CockpitTheme.ink))
            lvSpeakerBtn.background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(CockpitTheme.elevated)
            }
        } else {
            lvSpeakerBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.SPEAKER_OFF, dp(15), CockpitTheme.dangerRed))
            lvSpeakerBtn.background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(CockpitTheme.dangerTint)
                setStroke(maxOf(1, dp(1)), CockpitTheme.dangerRed)
            }
        }
    }

    lvCollapseBtn.setImageDrawable(
        CockpitIcons.drawable(
            if (snap.collapsed) CockpitIcon.CHEVRON_UP else CockpitIcon.CHEVRON_DOWN,
            dp(14),
            CockpitTheme.muted,
        ),
    )

    val endBg = if (CockpitTheme.monochromeAccent) CockpitTheme.primaryBg else Color.parseColor("#D44C47")
    val endFg = if (CockpitTheme.monochromeAccent) CockpitTheme.primaryFg else Color.WHITE
    lvEndBtn.background = cardDrawable(endBg, Color.TRANSPARENT, 14)
    lvEndIcon.setImageDrawable(CockpitIcons.drawable(CockpitIcon.CLOSE, dp(12), endFg))
    lvEndLabel.setTextColor(endFg)
    lvEndLabel.text = if (active) uiText("End", "Fin") else uiText("Close", "Cerrar")

    val showBody = !snap.collapsed
    lvDivider.visibility = if (showBody) View.VISIBLE else View.GONE
    lvBodyWrap.visibility = if (showBody) View.VISIBLE else View.GONE
    if (!showBody) return

    lvTranscriptCol.removeAllViews()
    val err = snap.error?.takeIf { it.isNotBlank() }
    val outTxt = snap.outputTranscript.trim()
    val inTxt = snap.inputTranscript.trim()
    val notice = snap.notice?.takeIf { it.isNotBlank() }

    if (err != null) {
        lvTranscriptCol.addView(text(err, 13, CockpitTheme.dangerRed).apply {
            setLineSpacing(dp(2).toFloat(), 1.15f)
        })
    } else {
        if (outTxt.isNotEmpty()) {
            val (lead, body) = splitLiveGreeting(outTxt)
            if (!lead.isNullOrEmpty()) {
                lvTranscriptCol.addView(
                    text(lead, 14, CockpitTheme.ink, bold = true).apply {
                        setLineSpacing(dp(2).toFloat(), 1.12f)
                    },
                    LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(3) },
                )
            }
            if (body.isNotEmpty()) {
                lvTranscriptCol.addView(
                    text(body, 13, CockpitTheme.ink).apply {
                        alpha = 0.88f
                        setLineSpacing(dp(2).toFloat(), 1.16f)
                    },
                    LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) },
                )
            }
        }
        if (inTxt.isNotEmpty()) {
            lvTranscriptCol.addView(
                text((if (MobileLanguage.english) "You: $inTxt" else "Tú: $inTxt"), if (outTxt.isEmpty()) 13 else 11, CockpitTheme.muted).apply {
                    setLineSpacing(dp(1).toFloat(), 1.14f)
                },
                LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) },
            )
        }
        if (notice != null) {
            lvTranscriptCol.addView(text(notice, 12, CockpitTheme.accent, bold = true))
        }
        if (outTxt.isEmpty() && inTxt.isEmpty() && notice == null) {
            val placeholder = when {
                snap.state == LiveVoiceState.CONNECTING -> uiText("Connecting to Gemini Live…", "Conectando con Gemini Live…")
                snap.mode == LiveVoiceMode.PUSH_TO_TALK && !snap.micActive -> uiText("Tap the microphone to speak…", "Toca el botón de micrófono para hablar…")
                else -> uiText("Listening… speak naturally", "Escuchando… habla con naturalidad")
            }
            lvTranscriptCol.addView(text(placeholder, 13, CockpitTheme.muted))
        }
    }

    val showPtt = active && snap.mode == LiveVoiceMode.PUSH_TO_TALK
    lvPttChip.visibility = if (showPtt) View.VISIBLE else View.GONE
    if (showPtt) {
        if (snap.micActive) {
            lvPttChip.background = cardDrawable(CockpitTheme.greenTint, CockpitTheme.connectedGreen, 14)
            lvPttIcon.setImageDrawable(CockpitIcons.drawable(CockpitIcon.MIC, dp(14), CockpitTheme.connectedGreen))
            lvPttLabel.setTextColor(CockpitTheme.connectedGreen)
            lvPttLabel.text = uiText("Speaking… tap to pause", "Hablando… toca para pausar")
        } else {
            lvPttChip.background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 14)
            lvPttIcon.setImageDrawable(CockpitIcons.drawable(CockpitIcon.MIC, dp(14), CockpitTheme.ink))
            lvPttLabel.setTextColor(CockpitTheme.ink)
            lvPttLabel.text = uiText("Tap to speak (push to talk)", "Toca para hablar (Push-to-Talk)")
        }
    }

    lvTranscriptScroll.post { lvTranscriptScroll.fullScroll(View.FOCUS_DOWN) }
}

private fun splitLiveGreeting(raw: String): Pair<String?, String> {
    val trimmed = raw.trim()
    val nl = trimmed.indexOf('\n')
    if (nl in 1..42) {
        val head = trimmed.substring(0, nl).trim()
        val tail = trimmed.substring(nl + 1).trim()
        if (head.isNotEmpty() && tail.isNotEmpty()) return head to tail
    }
    for (i in trimmed.indices) {
        val ch = trimmed[i]
        if (ch == '!' || ch == '?' || ch == '.') {
            val head = trimmed.substring(0, i + 1).trim()
            val tail = trimmed.substring(i + 1).trim()
            if (tail.isNotEmpty() && head.length <= 32) return head to tail
            break
        }
    }
    return null to trimmed
}

internal fun CockpitActivity.openLiveVoiceSettingsSheet(autoStartAfterSave: Boolean) {
    ensureVoiceControllers()
    val mgr = liveVoiceManager ?: return
    val currentSnap = mgr.snapshot
    val existingDedicated = store.get(LiveVoiceDefaults.KEY_API).orEmpty()
    val resolvedKey = LiveVoiceDefaults.resolveApiKey(store)

    var chosenVoice = currentSnap.voiceName
    var chosenMode = currentSnap.mode
    var chosenEcho = currentSnap.echoGuard

    showSheet(
        uiText("Live Voice · Gemini Live", "Voz en Vivo · Gemini Live"),
        (if (MobileLanguage.english) "Two-way audio in real time (BYOK · ${LiveVoiceDefaults.MODEL})" else "Audio bidireccional en tiempo real (BYOK · ${LiveVoiceDefaults.MODEL})"),
        hasInput = true,
    ) { dialog, body ->
        val keyHeader = column()
        fun displayKeyStatus(key: String) {
            keyHeader.removeAllViews()
            keyHeader.addView(sectionHeader("GEMINI_API_KEY (BYOK)", if (key.isNotBlank()) LiveVoiceDefaults.maskKey(key) else uiText("Required", "Requerida")))
        }
        displayKeyStatus(resolvedKey)
        body.addView(keyHeader)
        val keyField = EditText(this).apply {
            hint = if (resolvedKey.isNotBlank() && existingDedicated.isBlank()) {
                (if (MobileLanguage.english) "Using the local AI Gemini key (${LiveVoiceDefaults.maskKey(resolvedKey)})" else "Usando clave Gemini de IA local (${LiveVoiceDefaults.maskKey(resolvedKey)})")
            } else {
                uiText("Paste your GEMINI_API_KEY (AIza…)", "Pega tu GEMINI_API_KEY (AIza…)")
            }
            if (existingDedicated.isNotBlank()) setText(existingDedicated)
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            setTextColor(CockpitTheme.ink)
            setHintTextColor(CockpitTheme.dim)
            background = cardDrawable(CockpitTheme.inputBg, CockpitTheme.border, 10)
            setPadding(dp(12), dp(10), dp(12), dp(10))
        }
        body.addView(keyField, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })

        val keyLinks = row().apply { gravity = Gravity.CENTER_VERTICAL }
        keyLinks.addView(
            pillButton(uiText("Get a key in AI Studio", "Obtener clave en AI Studio"), CockpitTheme.ink, CockpitTheme.elevated, CockpitTheme.border, 12, bold = false) {
                runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://aistudio.google.com/apikey"))) }
            },
            LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = if (existingDedicated.isNotBlank()) dp(8) else 0 },
        )
        if (existingDedicated.isNotBlank()) {
            val removeKey = pillButton(
                uiText("Delete", "Borrar"), CockpitTheme.dangerRed, CockpitTheme.dangerTint,
                CockpitTheme.dangerRed, 12, bold = true,
            ) {}
            removeKey.setOnClickListener {
                confirmRemoval(
                    uiText("Delete Live Voice key?", "¿Borrar la clave de Voz en Vivo?"),
                    uiText("Only the dedicated voice key on this phone will be removed.",
                        "Solo se borrará la clave de voz guardada en este teléfono."),
                    uiText("Delete", "Borrar"),
                ) {
                    store.remove(LiveVoiceDefaults.KEY_API)
                    keyField.setText("")
                    val fallbackKey = LiveVoiceDefaults.resolveApiKey(store)
                    displayKeyStatus(fallbackKey)
                    if (fallbackKey.isNotBlank()) keyField.hint = uiText("Using the local AI Gemini key", "Usando la clave Gemini de IA local")
                    keyLinks.removeView(removeKey)
                }
            }
            keyLinks.addView(removeKey, LinearLayout.LayoutParams(-2, -2))
        }
        body.addView(keyLinks, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

        body.addView(sectionHeader(uiText("Microphone mode", "Modo de micrófono")))
        val modeContainer = row().apply { gravity = Gravity.CENTER_VERTICAL }
        val modeButtons = mutableMapOf<LiveVoiceMode, TextView>()
        fun refreshModeStyles() {
            for ((m, tv) in modeButtons) {
                val sel = m == chosenMode
                tv.setTextColor(if (sel) CockpitTheme.primaryFg else CockpitTheme.ink)
                tv.background = cardDrawable(
                    if (sel) CockpitTheme.primaryBg else CockpitTheme.elevated,
                    if (sel) CockpitTheme.primaryBg else CockpitTheme.border,
                    12,
                )
            }
        }
        LiveVoiceMode.values().forEachIndexed { idx, m ->
            val btn = pillButton(m.label, CockpitTheme.ink, CockpitTheme.elevated, CockpitTheme.border, 13, bold = true) {
                chosenMode = m
                refreshModeStyles()
            }
            modeButtons[m] = btn
            modeContainer.addView(btn, LinearLayout.LayoutParams(0, -2, 1f).apply {
                if (idx == 0) rightMargin = dp(8)
            })
        }
        refreshModeStyles()
        body.addView(modeContainer, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

        body.addView(sectionHeader(uiText("Assistant voice", "Voz del asistente")))
        val voiceScroll = HorizontalScrollView(this).apply { isHorizontalScrollBarEnabled = false }
        val voiceRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
        val voiceChips = mutableMapOf<String, TextView>()
        fun refreshVoiceStyles() {
            for ((v, tv) in voiceChips) {
                val sel = v == chosenVoice
                tv.setTextColor(if (sel) CockpitTheme.primaryFg else CockpitTheme.ink)
                tv.background = cardDrawable(
                    if (sel) CockpitTheme.primaryBg else CockpitTheme.elevated,
                    if (sel) CockpitTheme.primaryBg else CockpitTheme.border,
                    14,
                )
            }
        }
        for (v in LiveVoiceDefaults.VOICES) {
            val chip = pillButton(v, CockpitTheme.ink, CockpitTheme.elevated, CockpitTheme.border, 12, bold = true) {
                chosenVoice = v
                refreshVoiceStyles()
            }.apply { minHeight = dp(36); setPadding(dp(12), dp(6), dp(12), dp(6)) }
            voiceChips[v] = chip
            voiceRow.addView(chip, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
        }
        refreshVoiceStyles()
        voiceScroll.addView(voiceRow)
        body.addView(voiceScroll, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

        val echoRowContainer = column()
        fun renderEchoRow() {
            echoRowContainer.removeAllViews()
            echoRowContainer.addView(
                sheetOptionCard(
                    title = uiText("Echo protection", "Protección contra eco"),
                    subtitle = if (chosenEcho) uiText("On · pause microphone input while the AI speaks", "Activa · pausa envío de mic mientras habla la IA") else uiText("Off · allow interruptions at any time", "Desactivada · permite interrupción constante"),
                    selectedItem = chosenEcho,
                    leadingIcon = CockpitIcon.SPEAKER_ON,
                ) {
                    chosenEcho = !chosenEcho
                    renderEchoRow()
                },
            )
        }
        renderEchoRow()
        body.addView(echoRowContainer, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(16) })

        val saveLabel = if (autoStartAfterSave || !currentSnap.isActive) uiText("Save and start Live Voice", "Guardar e iniciar Voz en Vivo") else uiText("Save settings", "Guardar ajustes")
        body.addView(
            iconPillButton(
                CockpitIcon.LIVE_VOICE_WAVE,
                saveLabel,
                CockpitTheme.primaryFg,
                CockpitTheme.primaryBg,
                CockpitTheme.primaryBg,
                14,
                bold = true,
            ) {
                val entered = keyField.text.toString().trim()
                val keyToSave = if (entered.isNotEmpty()) entered else null
                mgr.saveSettings(keyToSave, chosenVoice, chosenMode, chosenEcho)
                dialog.dismiss()
                if (autoStartAfterSave || !currentSnap.isActive) {
                    if (mgr.hasApiKey()) {
                        if (!hasRecordAudioPermission()) {
                            requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), REQUEST_AUDIO_FOR_LIVE_VOICE)
                        } else {
                            mgr.start()
                        }
                    } else {
                        this@openLiveVoiceSettingsSheet.showNotice(uiText("Enter your GEMINI_API_KEY first", "Ingresa tu GEMINI_API_KEY primero"))
                    }
                } else {
                    this@openLiveVoiceSettingsSheet.showNotice(uiText("Live Voice settings saved", "Ajustes de Voz en Vivo guardados"))
                }
            },
            LinearLayout.LayoutParams(-1, -2),
        )
    }
}

internal fun CockpitActivity.dispatchPromptFromLiveVoice(
    prompt: String,
    modelOverride: String?,
    newChat: Boolean,
): JSONObject {
    val clean = prompt.trim()
    if (clean.isEmpty()) return JSONObject().put("ok", false).put("error", "Empty prompt")
    if (localAiMode) {
        ui.post {
            if (newChat) startNewLocalChat()
            sendLocalAi(clean)
        }
        return JSONObject().put("ok", true).put("target", "local_ai")
    }
    val target = node ?: return JSONObject().put("ok", false).put("error", "No hay PC conectada ni modo IA local activo.")
    val thread = if (newChat) {
        UUID.randomUUID().toString().also { newTid -> ui.post { selected = newTid } }
    } else {
        selected ?: UUID.randomUUID().toString().also { newTid -> ui.post { selected = newTid } }
    }
    val payload = JSONObject()
        .put("id", UUID.randomUUID().toString())
        .put("thread", thread)
        .put("text", clean)
    selectedProjectFilter?.let { payload.put("project", it) }
    val effectiveModel = modelOverride ?: selectedModelId
    effectiveModel?.let { payload.put("model", it) }
    if (selectedEffort != "auto") payload.put("effort", selectedEffort)
    if (selectedProfile != "SafeReadOnly") payload.put("profile", selectedProfile)

    val name = "outbox:${target.url}"
    val pending = JSONArray(store.get(name) ?: "[]").put(payload)
    store.put(name, pending.toString())
    ui.post {
        statusLine.text = uiText("Sending from Live Voice…", "Enviando desde Voz en Vivo…")
        statusLine.visibility = View.VISIBLE
        refresh()
    }
    return JSONObject()
        .put("ok", true)
        .put("thread_id", thread)
        .put("model", effectiveModel ?: "selected")
}

internal fun CockpitActivity.liveVoiceStatusSnapshot(): JSONObject {
    val active = threads().find { it.optString("id") == selected }
    return JSONObject()
        .put("ok", true)
        .put("connected_pc", node != null && isConnected)
        .put("local_ai_mode", localAiMode)
        .put("host", node?.host.orEmpty())
        .put("active_thread_title", active?.optString("title").orEmpty())
        .put("is_running", isRunning)
        .put("selected_model", selectedModelLabel ?: selectedModelId ?: "auto")
}
