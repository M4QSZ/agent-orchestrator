package com.cockpit.mobile

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Outline
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import android.view.View
import android.view.ViewOutlineProvider
import android.view.ViewTreeObserver
import android.widget.FrameLayout
import java.util.Collections
import java.util.WeakHashMap

/**
 * Pure Android SDK live backdrop blur container (zero androidx/third-party deps)
 * for Liquid Glass pills & bars (top bar, composer, running strip, suggestions,
 * jump-to-latest pill, update banner, live voice HUD, dictation strip).
 *
 * Captures `backdropSource` via a downscaled software Canvas (avoiding Android 12+
 * HWUI RecordingCanvas re-entrancy no-ops when drawing sibling ViewGroups) and:
 * - API 31+ (Android 12+): blurs the captured backdrop on GPU via `RenderEffect.createBlurEffect`.
 * - API 26-30: applies a fast 2-pass separable box blur on a 1/8-downscaled bitmap (<0.2ms).
 */
internal class LiquidGlassBlurContainer(
    context: Context,
    private val backdropSourceProvider: () -> View?,
    initialRadiusDp: Int = 26,
) : FrameLayout(context) {

    companion object {
        private val activeContainers: MutableSet<LiquidGlassBlurContainer> =
            Collections.newSetFromMap(WeakHashMap())
        private var capturingBackdrop = false

        fun invalidateAll() {
            if (activeContainers.isEmpty()) return
            val snapshot = activeContainers.toList()
            for (c in snapshot) {
                c.invalidateBackdrop()
            }
        }
    }

    private var cornerRadiusPx: Float = initialRadiusDp * context.resources.displayMetrics.density
    private val blurLayer: BackdropBlurLayer = BackdropBlurLayer(context, backdropSourceProvider)
    private var preDrawListener: ViewTreeObserver.OnPreDrawListener? = null
    private val locTmp = IntArray(2)
    private var lastWinX = Int.MIN_VALUE
    private var lastWinY = Int.MIN_VALUE
    private var lastW = -1
    private var lastH = -1

    init {
        clipChildren = true
        clipToOutline = true
        outlineProvider = object : ViewOutlineProvider() {
            override fun getOutline(view: View, outline: Outline) {
                outline.setRoundRect(0, 0, view.width, view.height, cornerRadiusPx)
            }
        }
        addView(blurLayer, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
    }

    fun setCornerRadiusDp(radiusDp: Int) {
        val next = radiusDp * context.resources.displayMetrics.density
        if (kotlin.math.abs(next - cornerRadiusPx) > 0.5f) {
            cornerRadiusPx = next
            invalidateOutline()
        }
    }

    fun setGlassActive(enabled: Boolean) {
        blurLayer.visibility = if (enabled) View.VISIBLE else View.GONE
        if (enabled) {
            blurLayer.applyBlurEffect()
            blurLayer.invalidate()
        }
    }

    fun invalidateBackdrop() {
        if (blurLayer.visibility == View.VISIBLE && visibility == View.VISIBLE && isAttachedToWindow) {
            blurLayer.postInvalidateOnAnimation()
        }
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        activeContainers.add(this)
        blurLayer.applyBlurEffect()
        if (preDrawListener == null) {
            val listener = ViewTreeObserver.OnPreDrawListener {
                if (CockpitTheme.glassEnabled && isShown && width > 0 && height > 0) {
                    getLocationInWindow(locTmp)
                    if (locTmp[0] != lastWinX || locTmp[1] != lastWinY || width != lastW || height != lastH) {
                        lastWinX = locTmp[0]
                        lastWinY = locTmp[1]
                        lastW = width
                        lastH = height
                        blurLayer.invalidate()
                    }
                }
                true
            }
            preDrawListener = listener
            viewTreeObserver.addOnPreDrawListener(listener)
        }
        post { invalidateBackdrop() }
        postDelayed({ invalidateBackdrop() }, 90L)
    }

    override fun onDetachedFromWindow() {
        activeContainers.remove(this)
        preDrawListener?.let { listener ->
            if (viewTreeObserver.isAlive) {
                viewTreeObserver.removeOnPreDrawListener(listener)
            }
        }
        preDrawListener = null
        lastWinX = Int.MIN_VALUE
        lastWinY = Int.MIN_VALUE
        super.onDetachedFromWindow()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w > 0 && h > 0) invalidateBackdrop()
    }

    override fun onVisibilityChanged(changedView: View, visibility: Int) {
        super.onVisibilityChanged(changedView, visibility)
        if (visibility == View.VISIBLE) {
            post { invalidateBackdrop() }
        }
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        // BackdropBlurLayer reports 0 for non-EXACTLY specs so it never inflates
        // WRAP_CONTENT parents (e.g. topBar / composer dock) to full screen height.
        super.onMeasure(widthMeasureSpec, heightMeasureSpec)
        if (blurLayer.visibility != View.GONE) {
            val w = (measuredWidth - paddingLeft - paddingRight).coerceAtLeast(0)
            val h = (measuredHeight - paddingTop - paddingBottom).coerceAtLeast(0)
            blurLayer.measure(
                MeasureSpec.makeMeasureSpec(w, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(h, MeasureSpec.EXACTLY),
            )
        }
    }

    private class BackdropBlurLayer(
        context: Context,
        private val backdropSourceProvider: () -> View?,
    ) : View(context) {
        private val myLoc = IntArray(2)
        private val srcLoc = IntArray(2)

        private var smallBitmap: Bitmap? = null
        private var smallCanvas: Canvas? = null
        private var pixelBuf: IntArray? = null
        private var tmpBuf: IntArray? = null
        private val bitmapPaint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.DITHER_FLAG)
        private val dstRect = Rect()

        init {
            setWillNotDraw(false)
            applyBlurEffect()
        }

        override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
            val w = if (MeasureSpec.getMode(widthMeasureSpec) == MeasureSpec.EXACTLY) {
                MeasureSpec.getSize(widthMeasureSpec)
            } else {
                0
            }
            val h = if (MeasureSpec.getMode(heightMeasureSpec) == MeasureSpec.EXACTLY) {
                MeasureSpec.getSize(heightMeasureSpec)
            } else {
                0
            }
            setMeasuredDimension(w, h)
        }

        fun applyBlurEffect() {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                if (CockpitTheme.glassEnabled) {
                    val radiusPx = (18f * resources.displayMetrics.density).coerceAtLeast(8f)
                    setRenderEffect(RenderEffect.createBlurEffect(radiusPx, radiusPx, Shader.TileMode.CLAMP))
                } else {
                    setRenderEffect(null)
                }
            }
        }

        override fun onDetachedFromWindow() {
            smallBitmap?.recycle()
            smallBitmap = null
            smallCanvas = null
            pixelBuf = null
            tmpBuf = null
            super.onDetachedFromWindow()
        }

        override fun onDraw(canvas: Canvas) {
            if (!CockpitTheme.glassEnabled || capturingBackdrop || width <= 0 || height <= 0) return
            val src = backdropSourceProvider() ?: return
            if (src.width <= 0 || src.height <= 0 || src.visibility != View.VISIBLE) return

            getLocationInWindow(myLoc)
            src.getLocationInWindow(srcLoc)
            val dx = (myLoc[0] - srcLoc[0]).toFloat()
            val dy = (myLoc[1] - srcLoc[1]).toFloat()

            capturingBackdrop = true
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    drawDownscaledForGpuBlur(canvas, src, dx, dy)
                } else {
                    drawDownscaledCpuBlurred(canvas, src, dx, dy)
                }
            } catch (_: Throwable) {
                // Never crash UI on transient layout/window state
            } finally {
                capturingBackdrop = false
            }
        }

        private fun drawDownscaledForGpuBlur(canvas: Canvas, src: View, dx: Float, dy: Float) {
            val scale = 4
            val sw = (width / scale).coerceIn(12, 320)
            val sh = (height / scale).coerceIn(8, 240)
            var bmp = smallBitmap
            if (bmp == null || bmp.width != sw || bmp.height != sh) {
                bmp?.recycle()
                bmp = Bitmap.createBitmap(sw, sh, Bitmap.Config.ARGB_8888)
                smallBitmap = bmp
                smallCanvas = Canvas(bmp)
            }
            val sc = smallCanvas ?: return
            sc.drawColor(CockpitTheme.bg)
            val sx = sw.toFloat() / width.toFloat()
            val sy = sh.toFloat() / height.toFloat()
            val save = sc.save()
            sc.scale(sx, sy)
            sc.translate(-dx, -dy)
            src.draw(sc)
            sc.restoreToCount(save)

            dstRect.set(0, 0, width, height)
            canvas.drawBitmap(bmp, null, dstRect, bitmapPaint)
        }

        private fun drawDownscaledCpuBlurred(canvas: Canvas, src: View, dx: Float, dy: Float) {
            val scale = 8
            val sw = (width / scale).coerceIn(8, 160)
            val sh = (height / scale).coerceIn(6, 120)
            var bmp = smallBitmap
            if (bmp == null || bmp.width != sw || bmp.height != sh) {
                bmp?.recycle()
                bmp = Bitmap.createBitmap(sw, sh, Bitmap.Config.ARGB_8888)
                smallBitmap = bmp
                smallCanvas = Canvas(bmp)
                pixelBuf = IntArray(sw * sh)
                tmpBuf = IntArray(sw * sh)
            }
            val sc = smallCanvas ?: return
            sc.drawColor(CockpitTheme.bg)
            val sx = sw.toFloat() / width.toFloat()
            val sy = sh.toFloat() / height.toFloat()
            val save = sc.save()
            sc.scale(sx, sy)
            sc.translate(-dx, -dy)
            src.draw(sc)
            sc.restoreToCount(save)

            val pixels = pixelBuf ?: return
            val tmp = tmpBuf ?: return
            bmp.getPixels(pixels, 0, sw, 0, 0, sw, sh)
            boxBlurPass(pixels, tmp, sw, sh, radius = 3)
            boxBlurPass(pixels, tmp, sw, sh, radius = 3)
            bmp.setPixels(pixels, 0, sw, 0, 0, sw, sh)

            dstRect.set(0, 0, width, height)
            canvas.drawBitmap(bmp, null, dstRect, bitmapPaint)
        }

        private fun boxBlurPass(pixels: IntArray, tmp: IntArray, w: Int, h: Int, radius: Int) {
            val div = radius * 2 + 1
            for (y in 0 until h) {
                val row = y * w
                for (x in 0 until w) {
                    var r = 0
                    var g = 0
                    var b = 0
                    for (k in -radius..radius) {
                        val c = pixels[row + (x + k).coerceIn(0, w - 1)]
                        r += (c shr 16) and 0xFF
                        g += (c shr 8) and 0xFF
                        b += c and 0xFF
                    }
                    tmp[row + x] = (0xFF shl 24) or ((r / div) shl 16) or ((g / div) shl 8) or (b / div)
                }
            }
            for (x in 0 until w) {
                for (y in 0 until h) {
                    var r = 0
                    var g = 0
                    var b = 0
                    for (k in -radius..radius) {
                        val c = tmp[(y + k).coerceIn(0, h - 1) * w + x]
                        r += (c shr 16) and 0xFF
                        g += (c shr 8) and 0xFF
                        b += c and 0xFF
                    }
                    pixels[y * w + x] = (0xFF shl 24) or ((r / div) shl 16) or ((g / div) shl 8) or (b / div)
                }
            }
        }
    }
}
