package com.cockpit.mobile

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.Shader
import android.util.Base64
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.animation.LinearInterpolator
import android.widget.FrameLayout
import android.widget.ImageView
import org.json.JSONObject

internal fun JSONObject.assistantName() =
    optString("assistant").takeIf { it.isNotBlank() && it != "null" }

/**
 * Full-screen ambient pet aura rendered behind the entire Android layout (top bar, chat,
 * composer, and drawers) with smooth linear + radial gradients and zero hard edges.
 */
internal class AssistantAuraView(context: Context) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private var active = false
    private var isEmptyChat = true
    private var accentColor = CockpitTheme.accent
    private var lastAccentHex: String? = null
    private var lastDark = CockpitTheme.isDark
    private var lastMono = CockpitTheme.monochromeAccent

    init {
        visibility = GONE
        isClickable = false
        isFocusable = false
    }

    fun bind(thread: JSONObject?) {
        val name = thread?.assistantName()
        if (name == null) {
            if (active) {
                active = false
                visibility = GONE
                (parent as? View)?.invalidate()
            }
            return
        }
        val hex = thread.optString("assistant_accent").takeIf { it.isNotBlank() && it != "null" }
        val turns = thread.optJSONArray("turns")
        val empty = turns == null || turns.length() == 0
        val parsed = runCatching { if (hex != null) Color.parseColor(hex) else CockpitTheme.accent }
            .getOrElse { CockpitTheme.accent }
        val changed = !active || isEmptyChat != empty || lastAccentHex != hex
            || accentColor != parsed || lastDark != CockpitTheme.isDark
            || lastMono != CockpitTheme.monochromeAccent
        active = true
        isEmptyChat = empty
        lastAccentHex = hex
        accentColor = parsed
        lastDark = CockpitTheme.isDark
        lastMono = CockpitTheme.monochromeAccent
        visibility = VISIBLE
        if (changed) {
            invalidate()
            (parent as? View)?.invalidate()
        }
    }

    private fun shiftHue(base: Int, deltaDeg: Float, satScale: Float, isDark: Boolean): Int {
        if (CockpitTheme.monochromeAccent) {
            val v = if (isDark) 0xB8 else 0x6B
            return Color.rgb(v, v, v)
        }
        val hsv = FloatArray(3)
        Color.colorToHSV(base, hsv)
        hsv[0] = ((hsv[0] + deltaDeg) % 360f + 360f) % 360f
        val sat = if (hsv[1] < 0.14f) 0.38f else hsv[1].coerceIn(0.45f, 0.88f)
        hsv[1] = (sat * satScale).coerceAtMost(0.86f)
        hsv[2] = if (isDark) hsv[2].coerceIn(0.62f, 0.88f) else hsv[2].coerceIn(0.56f, 0.82f)
        return Color.HSVToColor(hsv)
    }

    private fun withAlpha(color: Int, alpha: Float): Int =
        Color.argb((alpha.coerceIn(0f, 1f) * 255f).toInt(), Color.red(color), Color.green(color), Color.blue(color))

    override fun onDraw(canvas: Canvas) {
        if (!active || width <= 0 || height <= 0) return
        val w = width.toFloat()
        val h = height.toFloat()
        val isDark = CockpitTheme.isDark
        val primary = shiftHue(accentColor, 0f, 1.0f, isDark)
        val secondary = shiftHue(accentColor, 27f, 0.92f, isDark)
        val tertiary = shiftHue(accentColor, -23.4f, 0.85f, isDark)
        val washTop = if (isEmptyChat) (if (isDark) 0.18f else 0.16f) else (if (isDark) 0.11f else 0.10f)
        val glowPeak = if (isEmptyChat) (if (isDark) 0.22f else 0.19f) else (if (isDark) 0.12f else 0.11f)

        paint.shader = LinearGradient(
            0f, 0f, 0f, h * if (isEmptyChat) 0.78f else 0.48f,
            withAlpha(primary, washTop), withAlpha(secondary, 0f), Shader.TileMode.CLAMP,
        )
        canvas.drawRect(0f, 0f, w, h, paint)

        paint.shader = LinearGradient(
            0f, 0f, w * 0.72f, h * 0.64f,
            withAlpha(tertiary, washTop * 0.65f), withAlpha(primary, 0f), Shader.TileMode.CLAMP,
        )
        canvas.drawRect(0f, 0f, w, h, paint)

        paint.shader = LinearGradient(
            w, 0f, w * 0.28f, h * 0.56f,
            withAlpha(secondary, washTop * 0.48f), withAlpha(tertiary, 0f), Shader.TileMode.CLAMP,
        )
        canvas.drawRect(0f, 0f, w, h, paint)

        val maxDim = maxOf(w, h)
        paint.shader = RadialGradient(
            w * 0.50f, h * if (isEmptyChat) 0.32f else 0.08f,
            (maxDim * if (isEmptyChat) 0.62f else 0.46f).coerceAtLeast(1f),
            intArrayOf(withAlpha(primary, glowPeak), withAlpha(primary, 0f)),
            floatArrayOf(0f, 1f), Shader.TileMode.CLAMP,
        )
        canvas.drawRect(0f, 0f, w, h, paint)

        paint.shader = RadialGradient(
            w * 0.24f, h * if (isEmptyChat) 0.26f else 0.04f,
            (maxDim * 0.45f).coerceAtLeast(1f),
            intArrayOf(withAlpha(tertiary, glowPeak * 0.55f), withAlpha(tertiary, 0f)),
            floatArrayOf(0f, 1f), Shader.TileMode.CLAMP,
        )
        canvas.drawRect(0f, 0f, w, h, paint)

        paint.shader = RadialGradient(
            w * 0.76f, h * if (isEmptyChat) 0.30f else 0.06f,
            (maxDim * 0.45f).coerceAtLeast(1f),
            intArrayOf(withAlpha(secondary, glowPeak * 0.55f), withAlpha(secondary, 0f)),
            floatArrayOf(0f, 1f), Shader.TileMode.CLAMP,
        )
        canvas.drawRect(0f, 0f, w, h, paint)
        paint.shader = null
    }
}

private val petBitmapCache = object : android.util.LruCache<String, Bitmap>(16) {}

// Paired devices supply thumbnails. Check the dimensions before allocating bitmaps.
internal fun JSONObject.petBitmap(key: String): Bitmap? = runCatching {
    val raw = optString(key).takeIf { it.length in 16..220_000 } ?: return null
    val cacheKey = "${raw.length}:${raw.hashCode()}:${raw.take(24)}"
    val cached = petBitmapCache.get(cacheKey)
    if (cached != null && !cached.isRecycled) return cached
    val bytes = Base64.decode(raw, Base64.DEFAULT)
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth !in 1..1024 || bounds.outHeight !in 1..512) return null
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.also { petBitmapCache.put(cacheKey, it) }
}.getOrNull()

/** A tap starts the walk. The overlay never consumes chat gestures. */
internal class ChatCompanion(private val host: CockpitActivity) : ImageView(host) {
    private var key: List<String>? = null
    private var playback: ValueAnimator? = null
    private var walker: ImageView? = null

    init { visibility = GONE }

    fun bind(thread: JSONObject?) {
        val name = thread?.assistantName()
        val identity = if (name == null) null else listOf(
            thread.optString("id"), name, thread.optString("assistant_icon"),
            thread.optString("assistant_head"), thread.optString("assistant_stride"))
        if (key == identity) return
        if (key?.firstOrNull() != identity?.firstOrNull() || key?.lastOrNull() != identity?.lastOrNull()) stop()
        key = identity
        val portrait = if (name == null) null else thread.petBitmap("assistant_icon") ?: thread.petBitmap("assistant_head")
        visibility = if (portrait == null) GONE else VISIBLE
        setImageBitmap(portrait)
        if (name == null || portrait == null) {
            setOnClickListener(null)
            return
        }
        contentDescription = (if (MobileLanguage.english) "Play with $name" else "Jugar con $name")
        setOnClickListener {
            if (!ValueAnimator.areAnimatorsEnabled()) return@setOnClickListener
            if (playback != null) { stop(); return@setOnClickListener }
            val sheet = thread.petBitmap("assistant_stride") ?: return@setOnClickListener
            val h = sheet.height
            if (sheet.width != h * 4) return@setOnClickListener
            val frames = List(4) { Bitmap.createBitmap(sheet, it * h, 0, h, h) }
            val area = host.chatScroll
            val size = host.dp(48)
            val pet = ImageView(host).apply { layout(0, 0, size, size) }
            walker = pet
            area.overlay.add(pet)
            playback = ValueAnimator.ofFloat(0f, 1f).apply {
                duration = 8_000L
                repeatCount = ValueAnimator.INFINITE
                repeatMode = ValueAnimator.REVERSE
                interpolator = LinearInterpolator()
                var previous = -1
                var lastX = 0f
                addUpdateListener { tick ->
                    val frame = (tick.currentPlayTime / 125 % 4).toInt()
                    if (previous != frame) pet.setImageBitmap(frames[frame])
                    previous = frame
                    val x = tick.animatedFraction * (area.width - size).coerceAtLeast(0)
                    pet.scaleX = if (x < lastX) -1f else 1f
                    pet.translationX = x
                    pet.translationY = (area.height - size).coerceAtLeast(0).toFloat()
                    lastX = x
                }
                start()
            }
        }
    }

    fun stop() {
        playback?.cancel()
        playback = null
        walker?.let { host.chatScroll.overlay.remove(it) }
        walker = null
    }

    override fun onDetachedFromWindow() {
        stop()
        super.onDetachedFromWindow()
    }
}

/** One replaceable, dismissible in-app notice. No extra system overlay permission. */
internal fun CockpitActivity.showNotice(message: String) {
    if (isFinishing || isDestroyed) return
    val content = findViewById<ViewGroup>(android.R.id.content) ?: return
    notice?.let { old -> (old.parent as? ViewGroup)?.removeView(old) }
    val card = text(message, 13, CockpitTheme.ink).apply {
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 12)
        setPadding(dp(14), dp(10), dp(14), dp(10))
        maxLines = 4
        maxWidth = (resources.displayMetrics.widthPixels - dp(36)).coerceAtLeast(dp(120))
        accessibilityLiveRegion = android.view.View.ACCESSIBILITY_LIVE_REGION_POLITE
    }
    notice = card
    val dismiss = Runnable {
        if (notice === card) {
            content.removeView(card)
            notice = null
        }
    }
    card.setOnClickListener { dismiss.run() }
    content.addView(card, FrameLayout.LayoutParams(-2, -2, Gravity.CENTER_HORIZONTAL or Gravity.BOTTOM)
        .apply { bottomMargin = dp(96) })
    card.postDelayed(dismiss, 20_000L)
}
