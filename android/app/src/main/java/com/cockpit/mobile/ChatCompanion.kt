package com.cockpit.mobile

import android.animation.ValueAnimator
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import android.view.Gravity
import android.view.ViewGroup
import android.view.animation.LinearInterpolator
import android.widget.FrameLayout
import android.widget.ImageView
import org.json.JSONObject

internal fun JSONObject.assistantName() =
    optString("assistant").takeIf { it.isNotBlank() && it != "null" }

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
