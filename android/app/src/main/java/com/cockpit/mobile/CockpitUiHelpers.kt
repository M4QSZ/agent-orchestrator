package com.cockpit.mobile

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.app.Dialog
import android.graphics.Color
import android.graphics.RenderEffect
import android.graphics.Shader
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.os.Build
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewOutlineProvider
import android.view.Window
import android.view.WindowManager
import android.view.animation.PathInterpolator
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView

/**
 * Componentes visuales base y hojas inferiores (`BottomSheet`) de grafito oscuro
 * construidos programáticamente para Cockpit Android.
 */

internal fun android.app.Activity.restoreUiLanguage(store: PrivateStore) {
    val locales = resources.configuration.locales
    MobileLanguage.restore(store.get(MobileLanguage.KEY), List(locales.size()) { locales[it].language })
}

internal fun CockpitActivity.dp(value: Int) = (value * resources.displayMetrics.density).toInt()
internal fun CockpitActivity.column() = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
internal fun CockpitActivity.row() = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }

internal fun CockpitActivity.iconView(icon: CockpitIcon, sizeDp: Int, color: Int) = ImageView(this).apply {
    setImageDrawable(CockpitIcons.drawable(icon, dp(sizeDp), color))
    scaleType = ImageView.ScaleType.FIT_CENTER
}

internal fun CockpitActivity.divider() = View(this).apply {
    setBackgroundColor(CockpitTheme.border)
    layoutParams = LinearLayout.LayoutParams(-1, maxOf(1, dp(1)))
}

internal fun CockpitActivity.circle(color: Int) = GradientDrawable().apply {
    shape = GradientDrawable.OVAL
    setColor(color)
}

internal fun CockpitActivity.cardDrawable(fill: Int, strokeColor: Int, radiusDp: Int) = GradientDrawable().apply {
    setColor(fill)
    cornerRadius = dp(radiusDp).toFloat()
    if (strokeColor != Color.TRANSPARENT) setStroke(maxOf(1, dp(1)), strokeColor)
}

internal fun CockpitActivity.text(label: String, size: Int, color: Int, bold: Boolean = false) = TextView(this).apply {
    text = label
    textSize = size.toFloat()
    setTextColor(color)
    if (bold) typeface = Typeface.DEFAULT_BOLD
}

internal fun CockpitActivity.pillButton(
    label: String,
    textColor: Int,
    fillColor: Int,
    strokeColor: Int,
    sizeSp: Int,
    bold: Boolean,
    action: () -> Unit,
) = TextView(this).apply {
    text = label
    textSize = sizeSp.toFloat()
    setTextColor(textColor)
    if (bold) typeface = Typeface.DEFAULT_BOLD
    gravity = Gravity.CENTER
    minHeight = dp(44)
    background = cardDrawable(fillColor, strokeColor, 12)
    setPadding(dp(14), dp(10), dp(14), dp(10))
    setOnClickListener { action() }
}

internal fun CockpitActivity.iconPillButton(
    icon: CockpitIcon,
    label: String,
    textColor: Int,
    fillColor: Int,
    strokeColor: Int,
    sizeSp: Int,
    bold: Boolean,
    action: () -> Unit,
) = row().apply {
    gravity = Gravity.CENTER
    minimumHeight = dp(44)
    background = cardDrawable(fillColor, strokeColor, 12)
    setPadding(dp(14), dp(10), dp(14), dp(10))
    setOnClickListener { action() }
    addView(iconView(icon, 15, textColor), LinearLayout.LayoutParams(dp(15), dp(15)).apply { rightMargin = dp(8) })
    addView(text(label, sizeSp, textColor).apply {
        if (bold) typeface = Typeface.DEFAULT_BOLD
        maxLines = 2
        ellipsize = TextUtils.TruncateAt.END
    })
}

/** Fila minimalista para listas agrupadas sin bordes redundantes ni saturación visual. */
internal fun CockpitActivity.minimalListRow(
    icon: CockpitIcon,
    title: String,
    trailing: String? = null,
    onClick: () -> Unit,
): LinearLayout = row().apply {
    gravity = Gravity.CENTER_VERTICAL
    minimumHeight = dp(50)
    setPadding(dp(14), dp(12), dp(14), dp(12))
    setOnClickListener { onClick() }
    addView(iconView(icon, 16, CockpitTheme.muted), LinearLayout.LayoutParams(dp(16), dp(16)).apply { rightMargin = dp(12) })
    val hasTrailing = !trailing.isNullOrBlank()
    addView(
        text(title, 14, CockpitTheme.ink).apply {
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        },
        if (hasTrailing) {
            LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(10) }
        } else {
            LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) }
        },
    )
    if (hasTrailing) {
        addView(text(trailing!!, 12, CockpitTheme.muted).apply {
            gravity = Gravity.END
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        }, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })
    }
    addView(iconView(CockpitIcon.CHEVRON_RIGHT, 14, CockpitTheme.dim), LinearLayout.LayoutParams(dp(14), dp(14)))
}

internal fun CockpitActivity.iconChipViewWithIcon(
    icon: CockpitIcon,
    label: String,
    color: Int,
    action: () -> Unit,
): Triple<LinearLayout, ImageView, TextView> {
    val ico = iconView(icon, 13, color)
    val lbl = text(label, 12, color)
    val chip = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(34)
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 16)
        setPadding(dp(10), dp(6), dp(12), dp(6))
        setOnClickListener { action() }
        addView(ico, LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(6) })
        addView(lbl)
    }
    return Triple(chip, ico, lbl)
}

internal fun CockpitActivity.iconCircleButton(
    icon: CockpitIcon,
    fg: Int,
    fill: Int,
    stroke: Int,
    action: () -> Unit,
) = android.widget.ImageButton(this).apply {
    setPadding(0, 0, 0, 0)
    isFocusable = true
    setImageDrawable(CockpitIcons.drawable(icon, dp(18), fg))
    scaleType = ImageView.ScaleType.CENTER
    background = GradientDrawable().apply {
        shape = GradientDrawable.OVAL
        setColor(fill)
        if (stroke != Color.TRANSPARENT) setStroke(maxOf(1, dp(1)), stroke)
    }
    setOnClickListener { action() }
}

internal fun CockpitActivity.searchField(placeholder: String, onQuery: (String) -> Unit): View {
    val wrap = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = cardDrawable(CockpitTheme.inputBg, CockpitTheme.border, 10)
        setPadding(dp(11), dp(2), dp(10), dp(2))
    }
    wrap.addView(iconView(CockpitIcon.SEARCH, 15, CockpitTheme.dim), LinearLayout.LayoutParams(dp(15), dp(15)).apply { rightMargin = dp(8) })
    val edit = EditText(this).apply {
        hint = placeholder
        setTextColor(CockpitTheme.ink)
        setHintTextColor(CockpitTheme.fieldHint)
        textSize = 14f
        background = null
        maxLines = 1
        inputType = InputType.TYPE_CLASS_TEXT
        setPadding(0, dp(8), 0, dp(8))
        addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {
                onQuery(s?.toString().orEmpty())
            }
            override fun afterTextChanged(s: Editable?) {}
        })
    }
    wrap.addView(edit, LinearLayout.LayoutParams(0, -2, 1f))
    return wrap
}

internal fun CockpitActivity.field(label: String, type: Int) = EditText(this).apply {
    hint = label
    setTextColor(CockpitTheme.ink)
    setHintTextColor(CockpitTheme.dim)
    inputType = type
    background = cardDrawable(CockpitTheme.inputBg, CockpitTheme.border, 10)
    setPadding(dp(12), dp(10), dp(12), dp(10))
}

internal val COCKPIT_PANEL_OPEN_INTERP = PathInterpolator(0.16f, 1f, 0.30f, 1f)
internal val COCKPIT_PANEL_CLOSE_INTERP = PathInterpolator(0.40f, 0f, 0.20f, 1f)

/** Configures a Dialog window to render full edge-to-edge under status bar, display cutout, and nav bar (zero black top strip). */
internal fun CockpitActivity.configureEdgeToEdgeDialogWindow(win: Window) {
    runCatching {
        win.setFormat(android.graphics.PixelFormat.TRANSLUCENT)
        win.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        win.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        win.addFlags(
            WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
        )
        win.statusBarColor = Color.TRANSPARENT
        win.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            win.isStatusBarContrastEnforced = false
            win.isNavigationBarContrastEnforced = false
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            win.setDecorFitsSystemWindows(false)
            win.attributes = win.attributes.apply {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
            }
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            win.attributes = win.attributes.apply {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
    }
}

/** Syncs dialog status/navigation bar icon contrast with current theme (call after dialog.show()). */
internal fun CockpitActivity.applyDialogSystemBarAppearance(win: Window) {
    runCatching {
        val decor = win.decorView
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val flags = if (CockpitTheme.isDark) 0 else {
                android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            }
            val mask = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            val ctrl = decor.windowInsetsController ?: win.insetsController
            if (ctrl != null) {
                ctrl.setSystemBarsAppearance(flags, mask)
            } else {
                decor.post {
                    runCatching {
                        (decor.windowInsetsController ?: win.insetsController)
                            ?.setSystemBarsAppearance(flags, mask)
                    }
                }
            }
        } else {
            @Suppress("DEPRECATION")
            val vis = decor.systemUiVisibility or
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE or
                View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
            @Suppress("DEPRECATION")
            val lightBits = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or
                (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR else 0)
            @Suppress("DEPRECATION")
            decor.systemUiVisibility = if (CockpitTheme.isDark) vis and lightBits.inv() else vis or lightBits
        }
    }
}

/** Drives live GPU blur (API 31+) and subtle depth recession on the chat root behind Liquid Glass overlays. */
internal fun CockpitActivity.setBackdropGlassProgress(progress: Float) {
    val root = rootContentView ?: return
    val p = progress.coerceIn(0f, 1f)
    if (p <= 0.005f) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            root.setRenderEffect(null)
        }
        root.scaleX = 1f
        root.scaleY = 1f
        return
    }
    val scale = 1f - 0.014f * p
    root.scaleX = scale
    root.scaleY = scale
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && CockpitTheme.glassEnabled) {
        val radiusPx = (dp(20) * p).coerceAtLeast(1f)
        root.setRenderEffect(RenderEffect.createBlurEffect(radiusPx, radiusPx, Shader.TileMode.CLAMP))
    }
}

internal fun CockpitActivity.liquidGlassSurface(
    baseColor: Int,
    radiusDp: Int = 0,
    cornerRadiiDp: FloatArray? = null,
    borderColor: Int = CockpitTheme.glassPanelBorder,
    isFloatingPanel: Boolean = false,
): Drawable {
    val isDark = CockpitTheme.currentSpec.isDark
    val glassOn = CockpitTheme.glassEnabled
    val glassT = ((CockpitTheme.glassOpacityPct - 20f) / 75f).coerceIn(0f, 1f)
    val hasLiveBlur = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    val alpha = if (!glassOn) {
        0xFF
    } else if (isFloatingPanel) {
        val lo = if (hasLiveBlur) (if (isDark) 0.36f else 0.46f) else (if (isDark) 0.68f else 0.74f)
        val hi = if (hasLiveBlur) (if (isDark) 0.66f else 0.74f) else (if (isDark) 0.84f else 0.90f)
        ((lo + (hi - lo) * glassT) * 255f).toInt().coerceIn(0x5C, 0xE6)
    } else {
        val lo = if (hasLiveBlur) (if (isDark) 0.64f else 0.70f) else (if (isDark) 0.84f else 0.88f)
        val hi = if (hasLiveBlur) (if (isDark) 0.86f else 0.90f) else (if (isDark) 0.95f else 0.97f)
        ((lo + (hi - lo) * glassT) * 255f).toInt().coerceIn(0x9E, 0xF8)
    }
    val tintedFill = Color.argb(alpha, Color.red(baseColor), Color.green(baseColor), Color.blue(baseColor))
    val rimColor = if (borderColor == Color.TRANSPARENT) {
        Color.TRANSPARENT
    } else if (glassOn) {
        borderColor
    } else {
        CockpitTheme.border
    }
    val sheenTop = if (!glassOn) Color.TRANSPARENT else if (isDark) 0x26FFFFFF.toInt() else 0x74FFFFFF.toInt()
    val sheenMid = if (!glassOn) Color.TRANSPARENT else if (isDark) 0x09FFFFFF.toInt() else 0x22FFFFFF.toInt()
    val sheenBot = if (!glassOn) Color.TRANSPARENT else if (isDark) 0x0BFFFFFF.toInt() else 0x16FFFFFF.toInt()

    val pxRadii = cornerRadiiDp?.let { arr -> FloatArray(arr.size) { dp(arr[it].toInt()).toFloat() } }
    val pxRadius = dp(radiusDp).toFloat()

    val base = GradientDrawable().apply {
        setColor(tintedFill)
        if (pxRadii != null) cornerRadii = pxRadii else if (radiusDp > 0) cornerRadius = pxRadius
        if (rimColor != Color.TRANSPARENT) setStroke(maxOf(1, dp(1)), rimColor)
    }
    if (!glassOn) return base
    val sheen = GradientDrawable(
        GradientDrawable.Orientation.TOP_BOTTOM,
        intArrayOf(sheenTop, sheenMid, Color.TRANSPARENT, sheenBot),
    ).apply {
        if (pxRadii != null) cornerRadii = pxRadii else if (radiusDp > 0) cornerRadius = pxRadius
    }
    return LayerDrawable(arrayOf(base, sheen))
}

internal fun CockpitActivity.applyLiquidGlassWindowBlur(window: Window, dimAmount: Float = 0.0f) {
    if (dimAmount > 0f) {
        window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        window.setDimAmount(dimAmount)
    } else {
        window.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && CockpitTheme.glassEnabled) {
        window.addFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND)
        window.attributes = window.attributes.apply {
            blurBehindRadius = dp(24)
        }
        window.setBackgroundBlurRadius(dp(30))
    }
}

internal fun CockpitActivity.sheetDrawable(): Drawable =
    liquidGlassSurface(
        CockpitTheme.panelTintBase,
        cornerRadiiDp = floatArrayOf(24f, 24f, 24f, 24f, 0f, 0f, 0f, 0f),
        borderColor = CockpitTheme.glassPanelBorder,
        isFloatingPanel = true,
    )

internal fun CockpitActivity.sectionHeader(
    label: String,
    badge: String? = null,
    leadingIcon: CockpitIcon? = null,
): View {
    val r = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(2), dp(6), dp(2), dp(6))
    }
    if (leadingIcon != null) {
        r.addView(iconView(leadingIcon, 13, CockpitTheme.muted), LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(6) })
    }
    r.addView(text(label.uppercase(), 11, CockpitTheme.muted).apply {
        typeface = Typeface.DEFAULT_BOLD
        letterSpacing = 0.06f
    }, LinearLayout.LayoutParams(0, -2, 1f))
    if (!badge.isNullOrBlank()) {
        r.addView(badgePill(badge, CockpitTheme.muted, CockpitTheme.elevated, CockpitTheme.border))
    }
    return r
}

internal fun CockpitActivity.badgePill(
    label: String,
    fg: Int,
    fill: Int,
    stroke: Int = Color.TRANSPARENT,
) = TextView(this).apply {
    text = label
    textSize = 11f
    setTextColor(fg)
    typeface = Typeface.DEFAULT_BOLD
    background = cardDrawable(fill, stroke, 8)
    setPadding(dp(7), dp(2), dp(7), dp(2))
}

internal fun CockpitActivity.sheetOptionCard(
    title: String,
    subtitle: String? = null,
    selectedItem: Boolean = false,
    badgeText: String? = null,
    badgeFg: Int = CockpitTheme.ink,
    badgeBg: Int = CockpitTheme.elevated,
    dotColor: Int? = null,
    leadingIcon: CockpitIcon? = null,
    leadingDrawable: Drawable? = null,
    onClick: () -> Unit,
): View {
    val fill = if (selectedItem) CockpitTheme.activeBg else CockpitTheme.card
    val stroke = if (selectedItem) CockpitTheme.hairlineStrong else CockpitTheme.border
    val item = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = cardDrawable(fill, stroke, 12)
        setPadding(dp(13), dp(11), dp(13), dp(11))
        minimumHeight = dp(48)
        setOnClickListener { onClick() }
    }
    if (leadingDrawable != null) {
        val icoBox = ImageView(this).apply {
            setImageDrawable(leadingDrawable)
            scaleType = ImageView.ScaleType.CENTER
            background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 9)
        }
        item.addView(icoBox, LinearLayout.LayoutParams(dp(32), dp(32)).apply { rightMargin = dp(10) })
    } else if (leadingIcon != null) {
        val icoBox = ImageView(this).apply {
            setImageDrawable(CockpitIcons.drawable(leadingIcon, dp(16), if (selectedItem) CockpitTheme.ink else CockpitTheme.muted))
            scaleType = ImageView.ScaleType.CENTER
            background = cardDrawable(CockpitTheme.elevated, Color.TRANSPARENT, 9)
        }
        item.addView(icoBox, LinearLayout.LayoutParams(dp(32), dp(32)).apply { rightMargin = dp(10) })
    } else if (dotColor != null) {
        val dot = View(this).apply { background = circle(dotColor) }
        item.addView(dot, LinearLayout.LayoutParams(dp(8), dp(8)).apply { rightMargin = dp(10) })
    }
    val textCol = column()
    textCol.addView(text(title, 14, CockpitTheme.ink).apply {
        if (selectedItem) typeface = Typeface.DEFAULT_BOLD
        maxLines = 2
        ellipsize = TextUtils.TruncateAt.END
    })
    if (!subtitle.isNullOrBlank()) {
        textCol.addView(text(subtitle, 12, CockpitTheme.muted).apply {
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.END
            setPadding(0, dp(2), 0, 0)
        })
    }
    item.addView(textCol, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })
    if (!badgeText.isNullOrBlank()) {
        item.addView(badgePill(badgeText, badgeFg, badgeBg, CockpitTheme.border).apply {
            layoutParams = LinearLayout.LayoutParams(-2, -2).apply { rightMargin = if (selectedItem) dp(8) else 0 }
        })
    }
    if (selectedItem) {
        item.addView(iconView(CockpitIcon.CHECK, 16, CockpitTheme.ink), LinearLayout.LayoutParams(dp(16), dp(16)))
    }
    return item
}

/** Hoja modal inferior Liquid Glass con transición suave de entrada/salida, desenfoque vivo y arrastre para cerrar. */
internal fun CockpitActivity.showSheet(
    title: String,
    subtitle: String? = null,
    hasInput: Boolean = false,
    buildBody: (Dialog, LinearLayout) -> Unit,
): Dialog {
    var dismissSheetAnimated: (() -> Unit)? = null
    val dialog = object : Dialog(this, android.R.style.Theme_Material_NoActionBar) {
        override fun onBackPressed() {
            dismissSheetAnimated?.invoke() ?: super.onBackPressed()
        }
    }
    dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
    dialog.setCanceledOnTouchOutside(true)

    val scrimView = View(this).apply {
        setBackgroundColor(Color.BLACK)
        alpha = 0f
    }
    val outer = android.widget.FrameLayout(this).apply {
        setBackgroundColor(Color.TRANSPARENT)
    }
    outer.addView(scrimView, android.widget.FrameLayout.LayoutParams(-1, -1))

    val sheet = column().apply {
        background = sheetDrawable()
        elevation = dp(24).toFloat()
        outlineProvider = ViewOutlineProvider.BACKGROUND
        clipToOutline = true
        setPadding(dp(20), dp(10), dp(20), dp(22))
        isClickable = true
    }

    var closing = false
    fun applyProgress(p: Float) {
        val k = p.coerceIn(0f, 1f)
        scrimView.alpha = 0.42f * k
        setBackdropGlassProgress(k)
    }
    fun animateDismiss() {
        if (closing) return
        closing = true
        val startY = sheet.translationY
        val targetY = maxOf(sheet.height.toFloat(), dp(260).toFloat())
        val startP = (1f - (startY / targetY.coerceAtLeast(1f))).coerceIn(0f, 1f)
        ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 210L
            interpolator = COCKPIT_PANEL_CLOSE_INTERP
            addUpdateListener { anim ->
                val f = anim.animatedValue as Float
                sheet.translationY = startY + (targetY - startY) * f
                sheet.alpha = (1f - 0.12f * f).coerceIn(0f, 1f)
                applyProgress(startP * (1f - f))
            }
            addListener(object : AnimatorListenerAdapter() {
                override fun onAnimationEnd(animation: Animator) {
                    setBackdropGlassProgress(0f)
                    runCatching { dialog.dismiss() }
                }
            })
            start()
        }
    }
    dismissSheetAnimated = { animateDismiss() }
    scrimView.setOnClickListener { animateDismiss() }

    val handleZone = column().apply {
        gravity = Gravity.CENTER_HORIZONTAL
        var startRawY = 0f
        setOnTouchListener { _, ev ->
            when (ev.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    startRawY = ev.rawY
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    val dy = (ev.rawY - startRawY).coerceAtLeast(0f)
                    sheet.translationY = dy
                    val h = maxOf(sheet.height.toFloat(), dp(260).toFloat())
                    applyProgress(1f - dy / h)
                    true
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    val h = maxOf(sheet.height.toFloat(), dp(260).toFloat())
                    if (sheet.translationY > h * 0.24f) {
                        animateDismiss()
                    } else {
                        val fromY = sheet.translationY
                        ValueAnimator.ofFloat(0f, 1f).apply {
                            duration = 220L
                            interpolator = COCKPIT_PANEL_OPEN_INTERP
                            addUpdateListener { anim ->
                                val f = anim.animatedValue as Float
                                sheet.translationY = fromY * (1f - f)
                                applyProgress((1f - sheet.translationY / h).coerceIn(0f, 1f))
                            }
                            start()
                        }
                    }
                    true
                }
                else -> false
            }
        }
    }
    val handle = View(this).apply {
        background = cardDrawable(CockpitTheme.hairlineStrong, Color.TRANSPARENT, 4)
    }
    handleZone.addView(handle, LinearLayout.LayoutParams(dp(36), dp(4)).apply {
        gravity = Gravity.CENTER_HORIZONTAL
        topMargin = dp(2)
        bottomMargin = dp(12)
    })
    sheet.addView(handleZone, LinearLayout.LayoutParams(-1, -2))

    val header = row().apply { gravity = Gravity.CENTER_VERTICAL }
    val titleBlock = column()
    titleBlock.addView(text(title, 17, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD })
    if (!subtitle.isNullOrBlank()) {
        titleBlock.addView(text(subtitle, 12, CockpitTheme.muted).apply { setPadding(0, dp(2), 0, 0) })
    }
    header.addView(titleBlock, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(10) })

    val closeBtn = ImageView(this).apply {
        contentDescription = uiText("Close", "Cerrar")
        isFocusable = true
        setImageDrawable(CockpitIcons.drawable(CockpitIcon.CLOSE, dp(14), CockpitTheme.muted))
        scaleType = ImageView.ScaleType.CENTER
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 18)
        setOnClickListener { animateDismiss() }
    }
    header.addView(closeBtn, LinearLayout.LayoutParams(dp(36), dp(36)))
    sheet.addView(header, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })
    sheet.addView(divider(), LinearLayout.LayoutParams(-1, maxOf(1, dp(1))).apply { bottomMargin = dp(14) })

    val maxBodyHeight = (resources.displayMetrics.heightPixels * 0.78f).toInt()
    val bodyContainer = column().apply { setPadding(0, 0, 0, dp(4)) }
    buildBody(dialog, bodyContainer)

    val scroll = object : ScrollView(this) {
        override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
            val hMode = MeasureSpec.getMode(heightMeasureSpec)
            val hSize = MeasureSpec.getSize(heightMeasureSpec)
            val limit = if (hMode != MeasureSpec.UNSPECIFIED && hSize > 0) {
                minOf(maxBodyHeight, hSize)
            } else {
                maxBodyHeight
            }
            val capped = MeasureSpec.makeMeasureSpec(limit, MeasureSpec.AT_MOST)
            super.onMeasure(widthMeasureSpec, capped)
        }
    }.apply {
        isVerticalScrollBarEnabled = true
        overScrollMode = View.OVER_SCROLL_IF_CONTENT_SCROLLS
        addView(bodyContainer, LinearLayout.LayoutParams(-1, -2))
    }
    sheet.addView(scroll, LinearLayout.LayoutParams(-1, -2))

    outer.addView(sheet, android.widget.FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))
    outer.setOnApplyWindowInsetsListener { _, insets ->
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
            val bottom = insets.getInsets(
                android.view.WindowInsets.Type.navigationBars() or android.view.WindowInsets.Type.ime(),
            ).bottom
            sheet.setPadding(dp(20), dp(10), dp(20), dp(22) + bottom)
        }
        insets
    }

    dialog.setOnDismissListener { setBackdropGlassProgress(0f) }
    dialog.setContentView(outer)
    dialog.window?.apply {
        configureEdgeToEdgeDialogWindow(this)
        setWindowAnimations(0)
        decorView.setPadding(0, 0, 0, 0)
        setGravity(Gravity.BOTTOM)
        setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        applyLiquidGlassWindowBlur(this, 0f)
        setSoftInputMode(
            if (hasInput) WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
            else WindowManager.LayoutParams.SOFT_INPUT_STATE_UNCHANGED,
        )
    }
    sheet.alpha = 0f
    dialog.show()
    dialog.window?.let { applyDialogSystemBarAppearance(it) }
    outer.requestApplyInsets()
    sheet.post {
        val h = maxOf(sheet.height.toFloat(), dp(260).toFloat())
        sheet.translationY = h
        sheet.alpha = 1f
        ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 290L
            interpolator = COCKPIT_PANEL_OPEN_INTERP
            addUpdateListener { anim ->
                val f = anim.animatedValue as Float
                sheet.translationY = h * (1f - f)
                applyProgress(f)
            }
            start()
        }
    }
    return dialog
}

/** Permanent actions always require an explicit choice. */
internal fun CockpitActivity.confirmRemoval(
    title: String, message: String, action: String, onConfirm: () -> Unit,
) {
    val style = if (CockpitTheme.isDark) android.app.AlertDialog.THEME_DEVICE_DEFAULT_DARK
        else android.app.AlertDialog.THEME_DEVICE_DEFAULT_LIGHT
    android.app.AlertDialog.Builder(this, style)
        .setTitle(title)
        .setMessage(message)
        .setNegativeButton(uiText("Cancel", "Cancelar"), null)
        .setPositiveButton(action) { _, _ -> onConfirm() }
        .show()
}

internal fun CockpitActivity.showErrorDialog(
    title: String, message: String, code: IncidentReports.Code = IncidentReports.Code.ui,
) {
    IncidentReports.record(code)
    showSheet(title) { dialog, body ->
        val msgBox = row().apply {
            gravity = Gravity.CENTER_VERTICAL
            background = cardDrawable(CockpitTheme.dangerTint, CockpitTheme.dangerRed, 12)
            setPadding(dp(14), dp(12), dp(14), dp(12))
            addView(iconView(CockpitIcon.ALERT, 18, CockpitTheme.dangerRed), LinearLayout.LayoutParams(dp(18), dp(18)).apply { rightMargin = dp(10) })
            addView(text(message, 13, CockpitTheme.ink).apply { setLineSpacing(dp(2).toFloat(), 1.15f) }, LinearLayout.LayoutParams(0, -2, 1f))
        }
        body.addView(msgBox, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })
        val okBtn = pillButton(uiText("Got it", "Entendido"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 14, bold = true) { dialog.dismiss() }.apply {
            minHeight = dp(46)
            background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12)
        }
        body.addView(okBtn, LinearLayout.LayoutParams(-1, -2))
    }
}
