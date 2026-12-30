package com.cockpit.mobile

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.app.Dialog
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.Window
import android.widget.LinearLayout
import android.widget.ScrollView
import kotlin.math.abs

/**
 * Panel lateral derecho unificado (Liquid Glass) que consolida las opciones
 * de conexión/equipos, cambios Git/archivos modificados, uso/recursos y acciones rápidas.
 */
internal fun CockpitActivity.openRightDrawer() {
    var closeAnimated: ((() -> Unit)?) -> Unit = {}
    val dialog = object : Dialog(this, android.R.style.Theme_Translucent_NoTitleBar) {
        override fun onBackPressed() {
            closeAnimated(null)
        }
    }
    dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
    dialog.setCanceledOnTouchOutside(true)

    val screenW = resources.displayMetrics.widthPixels
    val panelW = ViewGroup.LayoutParams.MATCH_PARENT
    val slideSpan = screenW.toFloat().coerceAtLeast(dp(320).toFloat())

    val scrim = View(this).apply {
        setBackgroundColor(Color.BLACK)
        alpha = 0f
    }

    var closing = false
    lateinit var panel: LinearLayout
    fun applyProgress(progress: Float) {
        val k = progress.coerceIn(0f, 1f)
        scrim.alpha = 0.24f * k
        setBackdropGlassProgress(k)
    }

    closeAnimated = { after ->
        if (!closing) {
            closing = true
            val startX = panel.translationX
            val startP = (1f - startX / slideSpan).coerceIn(0f, 1f)
            ValueAnimator.ofFloat(0f, 1f).apply {
                duration = 230L
                interpolator = COCKPIT_PANEL_CLOSE_INTERP
                addUpdateListener { anim ->
                    val f = anim.animatedValue as Float
                    panel.translationX = startX + (slideSpan - startX) * f
                    panel.alpha = (1f - 0.08f * f).coerceIn(0f, 1f)
                    applyProgress(startP * (1f - f))
                }
                addListener(object : AnimatorListenerAdapter() {
                    override fun onAnimationEnd(animation: Animator) {
                        setBackdropGlassProgress(0f)
                        runCatching { dialog.dismiss() }
                        after?.invoke()
                    }
                })
                start()
            }
        }
    }

    val touchSlop = ViewConfiguration.get(this).scaledTouchSlop
    val outer = object : android.widget.FrameLayout(this) {
        private var downX = 0f
        private var downY = 0f
        private var dragging = false
        private var tracker: VelocityTracker? = null

        override fun onInterceptTouchEvent(ev: MotionEvent): Boolean {
            when (ev.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    downX = ev.rawX
                    downY = ev.rawY
                    dragging = false
                    tracker?.recycle()
                    tracker = VelocityTracker.obtain().apply { addMovement(ev) }
                }
                MotionEvent.ACTION_MOVE -> {
                    tracker?.addMovement(ev)
                    val dx = ev.rawX - downX
                    val dy = ev.rawY - downY
                    if (!dragging && dx > touchSlop && abs(dx) > abs(dy) * 1.25f) {
                        dragging = true
                        return true
                    }
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    dragging = false
                    tracker?.recycle()
                    tracker = null
                }
            }
            return super.onInterceptTouchEvent(ev)
        }

        override fun onTouchEvent(ev: MotionEvent): Boolean {
            if (!dragging) return super.onTouchEvent(ev)
            tracker?.addMovement(ev)
            when (ev.actionMasked) {
                MotionEvent.ACTION_MOVE -> {
                    val dx = (ev.rawX - downX).coerceIn(0f, slideSpan)
                    panel.translationX = dx
                    applyProgress(1f - dx / slideSpan)
                    return true
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    tracker?.computeCurrentVelocity(1000)
                    val vx = tracker?.xVelocity ?: 0f
                    tracker?.recycle()
                    tracker = null
                    dragging = false
                    val shouldClose = panel.translationX > slideSpan * 0.28f || vx > dp(420)
                    if (shouldClose) {
                        closeAnimated(null)
                    } else {
                        val fromX = panel.translationX
                        val fromP = (1f - fromX / slideSpan).coerceIn(0f, 1f)
                        ValueAnimator.ofFloat(0f, 1f).apply {
                            duration = 220L
                            interpolator = COCKPIT_PANEL_OPEN_INTERP
                            addUpdateListener { anim ->
                                val f = anim.animatedValue as Float
                                panel.translationX = fromX * (1f - f)
                                applyProgress(fromP + (1f - fromP) * f)
                            }
                            start()
                        }
                    }
                    return true
                }
            }
            return super.onTouchEvent(ev)
        }
    }.apply {
        setBackgroundColor(Color.TRANSPARENT)
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        isFocusable = false
    }
    outer.addView(scrim, android.widget.FrameLayout.LayoutParams(-1, -1))
    scrim.setOnClickListener { closeAnimated(null) }

    panel = column().apply {
        background = liquidGlassSurface(
            CockpitTheme.panelTintBase,
            radiusDp = 0,
            borderColor = CockpitTheme.glassPanelBorder,
            isFloatingPanel = true,
        )
        elevation = dp(20).toFloat()
        setPadding(dp(16), dp(14), dp(16), dp(14))
        isClickable = true
    }

    val header = row().apply { gravity = Gravity.CENTER_VERTICAL }
    header.addView(
        iconView(CockpitIcon.PANEL_RIGHT_OPEN, 18, CockpitTheme.muted),
        LinearLayout.LayoutParams(dp(18), dp(18)).apply { rightMargin = dp(8) },
    )
    header.addView(
        text(uiText("Chat & device", "Chat y equipo"), 16, CockpitTheme.ink, bold = true),
        LinearLayout.LayoutParams(0, -2, 1f),
    )
    val closeBtn = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(Color.TRANSPARENT, Color.TRANSPARENT, 18)
        contentDescription = uiText("Close right panel", "Cerrar panel derecho")
        isFocusable = true
        addView(iconView(CockpitIcon.CLOSE, 18, CockpitTheme.muted), LinearLayout.LayoutParams(dp(18), dp(18)))
        setOnClickListener { closeAnimated(null) }
    }
    header.addView(closeBtn, LinearLayout.LayoutParams(dp(40), dp(40)))
    panel.addView(header, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

    val body = column()
    val hostName = cleanMobileDeviceName(snapshot.optString("host").takeIf { it.isNotBlank() } ?: node?.host)
    val isData = activeEndpoint.startsWith("https://")
    val connTitle = when {
        localAiMode -> uiText("Local AI (on phone)", "IA local (en teléfono)")
        node == null -> uiText("No PC connected", "Sin PC conectada")
        !isConnected -> uiText("Offline · $hostName", "Sin conexión · $hostName")
        isData -> uiText("Cellular · $hostName", "Datos · $hostName")
        else -> "Wi-Fi · $hostName"
    }
    val connSub = when {
        localAiMode -> uiText("Tap to return to your PC or exit", "Toca para volver a tu PC o salir")
        !isConnected -> uiText("Manage devices or reconnect", "Administrar equipos o reconectar")
        else -> activeTransportTag.ifBlank { uiText("Connected · tap to switch PC", "Conectado · toca para cambiar PC") }
    }
    val connIcon = when {
        localAiMode -> CockpitIcon.SPARKLES
        node == null -> CockpitIcon.MONITOR
        !isConnected -> CockpitIcon.WIFI_OFF
        isData -> CockpitIcon.SIGNAL
        else -> CockpitIcon.WIFI
    }

    body.addView(sectionHeader(uiText("Connection", "Conexión")), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) })
    body.addView(
        sheetOptionCard(
            title = connTitle,
            subtitle = connSub,
            selectedItem = isConnected || localAiMode,
            badgeText = if (localAiMode) uiText("Exit", "Salir") else if (isConnected) uiText("Online", "En línea") else uiText("Offline", "Off"),
            badgeFg = if (isConnected) CockpitTheme.connectedGreen else CockpitTheme.muted,
            badgeBg = if (isConnected) CockpitTheme.greenTint else CockpitTheme.elevated,
            leadingIcon = connIcon,
        ) {
            closeAnimated {
                if (localAiMode) exitLocalAiMode() else showNodes()
            }
        },
        LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) },
    )

    body.addView(sectionHeader(uiText("Panels & tools", "Paneles y herramientas")), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) })

    if (!localAiMode) {
        val diffSubtitle = if (hasActiveDiffs) {
            uiText("Inspect modified files and Git diff", "Ver archivos modificados y diff Git")
        } else {
            uiText("Check live Git diff on your PC", "Consultar diff Git en vivo en tu PC")
        }
        body.addView(
            sheetOptionCard(
                title = uiText("Diff & modified files", "Diff y archivos modificados"),
                subtitle = diffSubtitle,
                selectedItem = hasActiveDiffs,
                badgeText = if (hasActiveDiffs) uiText("Changes", "Cambios") else null,
                badgeFg = CockpitTheme.accent,
                badgeBg = CockpitTheme.accentTint,
                leadingIcon = CockpitIcon.FILE_DIFF,
            ) {
                closeAnimated { showActiveModifiedFilesSheet() }
            },
            LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) },
        )

        val resLabel = snapshot.optString("resources").takeIf { it.isNotBlank() }
            ?: uiText("Quotas, sessions & PC telemetry", "Cuotas, sesiones y recursos de tu PC")
        body.addView(
            sheetOptionCard(
                title = uiText("Session & usage", "Sesión y usos"),
                subtitle = resLabel,
                leadingIcon = CockpitIcon.SLIDERS,
            ) {
                closeAnimated { showUsageDialog() }
            },
            LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) },
        )

        body.addView(
            sheetOptionCard(
                title = uiText("Session & performance", "Sesión y rendimiento"),
                subtitle = uiText("Chat tokens, CPU, GPU, RAM & disk", "Tokens del chat, CPU, GPU, RAM y disco"),
                leadingIcon = CockpitIcon.ZAP,
            ) {
                closeAnimated { showPerformanceSheet() }
            },
            LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) },
        )
    }

    body.addView(
        sheetOptionCard(
            title = uiText("New chat", "Nuevo chat"),
            subtitle = uiText("Start a fresh conversation", "Comenzar una conversación nueva"),
            leadingIcon = CockpitIcon.PLUS,
        ) {
            closeAnimated {
                if (localAiMode) startNewLocalChat() else startNewChat(selectedProjectFilter)
            }
        },
        LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) },
    )

    body.addView(
        sheetOptionCard(
            title = uiText("Appearance & wallpaper", "Apariencia y fondo"),
            subtitle = CockpitTheme.currentSpec.shortName,
            leadingIcon = CockpitIcon.LAYERS,
        ) {
            closeAnimated { openThemePickerSheet() }
        },
        LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) },
    )

    body.addView(
        sheetOptionCard(
            title = cloudSessionEmail() ?: uiText("Sign in · Cockpit account", "Iniciar sesión · Cockpit"),
            subtitle = if (cloudSessionEmail() != null) uiText("Active session", "Sesión activa") else uiText("Sync PCs and profile", "Sincroniza PCs y perfil"),
            leadingIcon = CockpitIcon.USER,
        ) {
            closeAnimated { showCloudAccountSheet() }
        },
        LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) },
    )

    val scroll = ScrollView(this).apply { addView(body, LinearLayout.LayoutParams(-1, -2)) }
    panel.addView(scroll, LinearLayout.LayoutParams(-1, 0, 1f))

    val panelLp = android.widget.FrameLayout.LayoutParams(panelW, -1, Gravity.END)
    outer.addView(panel, panelLp)
    outer.setOnApplyWindowInsetsListener { _, insets ->
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
            val bars = insets.getInsets(
                android.view.WindowInsets.Type.systemBars() or android.view.WindowInsets.Type.displayCutout(),
            )
            panel.setPadding(dp(16) + bars.left, dp(14) + bars.top, dp(16) + bars.right, dp(14) + bars.bottom)
        } else {
            @Suppress("DEPRECATION")
            panel.setPadding(
                dp(16) + insets.systemWindowInsetLeft,
                dp(14) + insets.systemWindowInsetTop,
                dp(16) + insets.systemWindowInsetRight,
                dp(14) + insets.systemWindowInsetBottom,
            )
        }
        insets
    }

    dialog.setOnDismissListener { setBackdropGlassProgress(0f) }
    dialog.setContentView(outer)
    dialog.window?.apply {
        configureEdgeToEdgeDialogWindow(this)
        setWindowAnimations(0)
        decorView.setPadding(0, 0, 0, 0)
        setGravity(Gravity.END)
        setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        applyLiquidGlassWindowBlur(this, 0f)
    }
    panel.translationX = slideSpan
    panel.alpha = 0.92f
    dialog.show()
    dialog.window?.let { applyDialogSystemBarAppearance(it) }
    closeBtn.requestFocus()
    outer.requestApplyInsets()
    panel.post {
        ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 280L
            interpolator = COCKPIT_PANEL_OPEN_INTERP
            addUpdateListener { anim ->
                val f = anim.animatedValue as Float
                panel.translationX = slideSpan * (1f - f)
                panel.alpha = 0.92f + 0.08f * f
                applyProgress(f)
            }
            start()
        }
    }
}
