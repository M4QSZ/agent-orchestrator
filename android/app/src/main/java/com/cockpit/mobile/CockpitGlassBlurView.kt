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
import android.widget.FrameLayout

/**
 * Pure Android SDK live backdrop blur container (zero androidx/third-party deps)
 * for Liquid Glass pills (composer bubble, top bar).
 *
 * - API 31+ (Android 12+): GPU-accelerated `RenderEffect.createBlurEffect` over a
 *   clipped projection of `backdropSource` (wallpaper + chat scroll, never overlapping
 *   this container so there is zero recursion).
 * - API 26-30: Fast 1/8-downscaled offscreen bitmap + 2-pass separable box blur (<0.2ms).
 */
internal class LiquidGlassBlurContainer(
    context: Context,
    private val backdropSourceProvider: () -> View?,
    initialRadiusDp: Int = 26,
) : FrameLayout(context) {

    private var cornerRadiusPx: Float = initialRadiusDp * context.resources.displayMetrics.density
    private val blurLayer: BackdropBlurLayer = BackdropBlurLayer(context, backdropSourceProvider)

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
        if (blurLayer.visibility == View.VISIBLE && visibility == View.VISIBLE) {
            blurLayer.postInvalidateOnAnimation()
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
        private var drawingBackdrop = false

        // API 26-30 fallback buffers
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
                    val radiusPx = (20f * resources.displayMetrics.density).coerceAtLeast(8f)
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
            if (!CockpitTheme.glassEnabled || drawingBackdrop || width <= 0 || height <= 0) return
            val src = backdropSourceProvider() ?: return
            if (src.width <= 0 || src.height <= 0 || src.visibility != View.VISIBLE) return

            getLocationInWindow(myLoc)
            src.getLocationInWindow(srcLoc)
            val dx = (myLoc[0] - srcLoc[0]).toFloat()
            val dy = (myLoc[1] - srcLoc[1]).toFloat()

            drawingBackdrop = true
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    val save = canvas.save()
                    canvas.translate(-dx, -dy)
                    src.draw(canvas)
                    canvas.restoreToCount(save)
                } else {
                    drawDownscaledBlurred(canvas, src, dx, dy)
                }
            } catch (_: Throwable) {
                // Never crash UI on transient layout/window state
            } finally {
                drawingBackdrop = false
            }
        }

        private fun drawDownscaledBlurred(canvas: Canvas, src: View, dx: Float, dy: Float) {
            val scale = 8
            val sw = (width / scale).coerceIn(8, 128)
            val sh = (height / scale).coerceIn(6, 96)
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
            // Horizontal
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
            // Vertical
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
