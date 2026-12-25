package com.cockpit.mobile

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.drawable.Drawable
import android.os.SystemClock
import android.view.View
import android.view.animation.LinearInterpolator
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import org.json.JSONArray

/**
 * Logos vectoriales oficiales de marcas IA, acentos de proveedor y micro-animaciones
 * nativas de Cockpit (arco orbital, ondas de pensamiento y ecualizador de 3 barras)
 * en paridad visual 1:1 con Cockpit Desktop y Cockpit iOS.
 */
enum class CockpitAiBrand {
    AUTO,
    CLAUDE,
    OPENAI,
    GEMINI,
    ANTIGRAVITY,
    COPILOT,
    OPENCODE,
    DEEPSEEK,
    QWEN,
    NVIDIA,
    META,
    MISTRAL,
    XAI,
    OPENROUTER,
}

object CockpitBrandIcons {
    fun resolve(providerHint: String?, modelHint: String? = null): CockpitAiBrand {
        val raw = "${providerHint.orEmpty()} ${modelHint.orEmpty()}".trim().lowercase()
        if (raw.isBlank() || raw == "auto" || raw == "automático" || raw == "automatic") {
            return CockpitAiBrand.AUTO
        }
        return when {
            "antigravity" in raw -> CockpitAiBrand.ANTIGRAVITY
            "gemini" in raw || "gemma" in raw || "google" in raw ||
                "neon" in raw || "hydrogen" in raw || "argon" in raw ||
                "carbon" in raw || "helium" in raw || "3.8 flash" in raw ||
                "3.8-flash" in raw -> CockpitAiBrand.GEMINI
            "claude" in raw || "anthropic" in raw || "opus" in raw ||
                "sonnet" in raw || "haiku" in raw || "fable" in raw -> CockpitAiBrand.CLAUDE
            "copilot" in raw || "github-copilot" in raw -> CockpitAiBrand.COPILOT
            "deepseek" in raw -> CockpitAiBrand.DEEPSEEK
            "qwen" in raw || "qwq" in raw -> CockpitAiBrand.QWEN
            "nvidia" in raw || "nemotron" in raw -> CockpitAiBrand.NVIDIA
            "meta" in raw || "llama" in raw -> CockpitAiBrand.META
            "mistral" in raw || "codestral" in raw || "devstral" in raw || "mixtral" in raw -> CockpitAiBrand.MISTRAL
            "grok" in raw || "xai" in raw || "x-ai" in raw -> CockpitAiBrand.XAI
            "openrouter" in raw -> CockpitAiBrand.OPENROUTER
            "openai" in raw || "chatgpt" in raw || "codex" in raw ||
                "gpt" in raw || "sol" in raw || "luna" in raw ||
                "astra" in raw || "terra" in raw ||
                raw.startsWith("o1") || raw.startsWith("o3") || raw.startsWith("o4") -> CockpitAiBrand.OPENAI
            "opencode" in raw || "zen" in raw || "big-pickle" in raw ||
                "beam" in raw || "tidepool" in raw -> CockpitAiBrand.OPENCODE
            else -> CockpitAiBrand.AUTO
        }
    }

    fun accentColor(brand: CockpitAiBrand): Int {
        if (CockpitTheme.monochromeAccent) return CockpitTheme.ink
        val dark = CockpitTheme.isDark
        return when (brand) {
            CockpitAiBrand.CLAUDE -> Color.parseColor(if (dark) "#D97757" else "#C6613F")
            CockpitAiBrand.OPENAI -> CockpitTheme.ink
            CockpitAiBrand.GEMINI -> Color.parseColor(if (dark) "#5B95FF" else "#1A73E8")
            CockpitAiBrand.ANTIGRAVITY -> Color.parseColor(if (dark) "#5B95FF" else "#1A73E8")
            CockpitAiBrand.COPILOT -> CockpitTheme.ink
            CockpitAiBrand.OPENCODE -> CockpitTheme.ink
            CockpitAiBrand.DEEPSEEK -> Color.parseColor(if (dark) "#4D6BFE" else "#3B5BDB")
            CockpitAiBrand.QWEN -> Color.parseColor(if (dark) "#615CED" else "#4F46E5")
            CockpitAiBrand.NVIDIA -> Color.parseColor(if (dark) "#76B900" else "#5A8F00")
            CockpitAiBrand.META -> Color.parseColor(if (dark) "#1877F2" else "#0668E1")
            CockpitAiBrand.MISTRAL -> Color.parseColor(if (dark) "#FA520F" else "#D94308")
            CockpitAiBrand.XAI -> CockpitTheme.ink
            CockpitAiBrand.OPENROUTER -> CockpitTheme.muted
            CockpitAiBrand.AUTO -> CockpitTheme.accent
        }
    }

    fun drawable(brand: CockpitAiBrand, sizePx: Int, tintOverride: Int? = null): Drawable =
        object : Drawable() {
            private val mono = CockpitTheme.monochromeAccent || tintOverride != null
            private val mainColor = tintOverride ?: accentColor(brand)
            private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = mainColor
                style = Paint.Style.FILL
            }
            private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = mainColor
                style = Paint.Style.STROKE
                strokeCap = Paint.Cap.ROUND
                strokeJoin = Paint.Join.ROUND
                strokeWidth = 2.0f
            }

            override fun getIntrinsicWidth(): Int = sizePx
            override fun getIntrinsicHeight(): Int = sizePx

            override fun draw(canvas: Canvas) {
                val b = bounds
                val w = if (b.width() > 0) b.width().toFloat() else sizePx.toFloat()
                val h = if (b.height() > 0) b.height().toFloat() else sizePx.toFloat()
                val s = minOf(w, h) / 24f
                val dx = b.left + (w - 24f * s) / 2f
                val dy = b.top + (h - 24f * s) / 2f
                canvas.save()
                canvas.translate(dx, dy)
                canvas.scale(s, s)

                when (brand) {
                    CockpitAiBrand.CLAUDE -> drawClaude(canvas)
                    CockpitAiBrand.OPENAI -> drawOpenAi(canvas)
                    CockpitAiBrand.GEMINI -> drawGemini(canvas, mono)
                    CockpitAiBrand.ANTIGRAVITY -> drawAntigravity(canvas, mono)
                    CockpitAiBrand.COPILOT -> drawCopilot(canvas)
                    CockpitAiBrand.OPENCODE -> drawOpenCode(canvas)
                    CockpitAiBrand.DEEPSEEK -> drawDeepSeek(canvas)
                    CockpitAiBrand.QWEN -> drawQwen(canvas)
                    CockpitAiBrand.NVIDIA -> drawNvidia(canvas)
                    CockpitAiBrand.META -> drawMeta(canvas)
                    CockpitAiBrand.MISTRAL -> drawMistral(canvas)
                    CockpitAiBrand.XAI -> drawXai(canvas)
                    CockpitAiBrand.OPENROUTER -> drawOpenRouter(canvas)
                    CockpitAiBrand.AUTO -> drawAuto(canvas)
                }
                canvas.restore()
            }

            private fun drawClaude(canvas: Canvas) {
                // Iconic Claude/Anthropic 12-ray starburst (asymmetric organic lengths)
                stroke.strokeWidth = 1.95f
                val rays = 12
                for (i in 0 until rays) {
                    val deg = i * (360.0 / rays) - 12.0
                    val rad = deg * PI / 180.0
                    val inner = if (i % 2 == 0) 2.2f else 2.8f
                    val outer = if (i % 3 == 0) 9.8f else if (i % 2 == 0) 8.4f else 7.4f
                    val x1 = 12f + (cos(rad) * inner).toFloat()
                    val y1 = 12f + (sin(rad) * inner).toFloat()
                    val x2 = 12f + (cos(rad) * outer).toFloat()
                    val y2 = 12f + (sin(rad) * outer).toFloat()
                    canvas.drawLine(x1, y1, x2, y2, stroke)
                }
                canvas.drawCircle(12f, 12f, 2.3f, fill)
            }

            private fun drawOpenAi(canvas: Canvas) {
                // Crisp 6-petal OpenAI geometric blossom knot
                stroke.strokeWidth = 1.65f
                for (i in 0 until 6) {
                    canvas.save()
                    canvas.rotate(i * 60f, 12f, 12f)
                    val p = Path().apply {
                        moveTo(12f, 8.2f)
                        lineTo(15.4f, 6.2f)
                        cubicTo(17.9f, 4.8f, 20.4f, 7.6f, 18.6f, 10.3f)
                        lineTo(15.3f, 12.2f)
                    }
                    canvas.drawPath(p, stroke)
                    canvas.restore()
                }
            }

            private fun drawGemini(canvas: Canvas, monochrome: Boolean) {
                val star = Path().apply {
                    moveTo(12f, 1.8f)
                    cubicTo(12.6f, 8.2f, 15.8f, 11.4f, 22.2f, 12f)
                    cubicTo(15.8f, 12.6f, 12.6f, 15.8f, 12f, 22.2f)
                    cubicTo(11.4f, 15.8f, 8.2f, 12.6f, 1.8f, 12f)
                    cubicTo(8.2f, 11.4f, 11.4f, 8.2f, 12f, 1.8f)
                    close()
                }
                if (monochrome) {
                    canvas.drawPath(star, fill)
                } else {
                    val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        style = Paint.Style.FILL
                        shader = LinearGradient(
                            2f, 2f, 22f, 22f,
                            intArrayOf(
                                Color.parseColor("#EA4335"),
                                Color.parseColor("#FBBC04"),
                                Color.parseColor("#34A853"),
                                Color.parseColor("#4285F4"),
                            ),
                            floatArrayOf(0f, 0.34f, 0.66f, 1f),
                            Shader.TileMode.CLAMP,
                        )
                    }
                    canvas.drawPath(star, p)
                }
            }

            private fun drawAntigravity(canvas: Canvas, monochrome: Boolean) {
                // Smooth arched A-ribbon matching Google Antigravity's emblem
                val ribbon = Path().apply {
                    moveTo(4.2f, 19.6f)
                    cubicTo(7.4f, 11.0f, 9.6f, 4.2f, 12.0f, 4.2f)
                    cubicTo(14.4f, 4.2f, 16.6f, 11.0f, 19.8f, 19.6f)
                    cubicTo(16.6f, 17.0f, 14.3f, 15.6f, 12.0f, 15.6f)
                    cubicTo(9.7f, 15.6f, 7.4f, 17.0f, 4.2f, 19.6f)
                    close()
                }
                if (monochrome) {
                    canvas.drawPath(ribbon, fill)
                } else {
                    val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                        style = Paint.Style.FILL
                        shader = LinearGradient(
                            4f, 4f, 20f, 20f,
                            intArrayOf(
                                Color.parseColor("#4285F4"),
                                Color.parseColor("#34A853"),
                                Color.parseColor("#FBBC04"),
                                Color.parseColor("#EA4335"),
                            ),
                            floatArrayOf(0f, 0.35f, 0.7f, 1f),
                            Shader.TileMode.CLAMP,
                        )
                    }
                    canvas.drawPath(ribbon, p)
                }
            }

            private fun drawCopilot(canvas: Canvas) {
                stroke.strokeWidth = 1.85f
                canvas.drawRoundRect(RectF(3.5f, 7.2f, 20.5f, 17.8f), 4.2f, 4.2f, stroke)
                canvas.drawLine(9.2f, 11.0f, 9.2f, 14.2f, stroke)
                canvas.drawLine(14.8f, 11.0f, 14.8f, 14.2f, stroke)
                canvas.drawArc(RectF(6.5f, 3.6f, 17.5f, 10.6f), 180f, 180f, false, stroke)
            }

            private fun drawOpenCode(canvas: Canvas) {
                stroke.strokeWidth = 2.0f
                canvas.drawRoundRect(RectF(4f, 4f, 20f, 20f), 4.2f, 4.2f, stroke)
                val inner = RectF(8.5f, 8.5f, 15.5f, 15.5f)
                canvas.drawRoundRect(inner, 1.8f, 1.8f, fill)
            }

            private fun drawDeepSeek(canvas: Canvas) {
                stroke.strokeWidth = 1.9f
                val wave = Path().apply {
                    moveTo(3.5f, 13.5f)
                    cubicTo(6.5f, 6.0f, 14.5f, 5.5f, 19.5f, 11.5f)
                    cubicTo(17.5f, 17.5f, 9.0f, 19.2f, 4.8f, 15.6f)
                    close()
                }
                canvas.drawPath(wave, stroke)
                canvas.drawCircle(14.5f, 11.2f, 1.5f, fill)
            }

            private fun drawQwen(canvas: Canvas) {
                stroke.strokeWidth = 1.85f
                val hex = Path()
                for (i in 0 until 6) {
                    val a = (i * 60.0 - 30.0) * PI / 180.0
                    val x = 12f + (cos(a) * 8.5).toFloat()
                    val y = 12f + (sin(a) * 8.5).toFloat()
                    if (i == 0) hex.moveTo(x, y) else hex.lineTo(x, y)
                }
                hex.close()
                canvas.drawPath(hex, stroke)
                canvas.drawCircle(12f, 12f, 2.8f, fill)
            }

            private fun drawNvidia(canvas: Canvas) {
                stroke.strokeWidth = 1.9f
                canvas.drawArc(RectF(3.5f, 5.5f, 20.5f, 18.5f), 195f, 150f, false, stroke)
                canvas.drawArc(RectF(6.5f, 8.0f, 17.5f, 16.0f), 15f, 165f, false, stroke)
                canvas.drawCircle(12f, 12f, 2.0f, fill)
            }

            private fun drawMeta(canvas: Canvas) {
                stroke.strokeWidth = 2.0f
                val inf = Path().apply {
                    moveTo(12f, 12f)
                    cubicTo(9.0f, 7.2f, 3.8f, 7.6f, 3.8f, 12.2f)
                    cubicTo(3.8f, 16.6f, 8.8f, 16.8f, 12f, 12f)
                    cubicTo(15.2f, 7.2f, 20.2f, 7.6f, 20.2f, 12.2f)
                    cubicTo(20.2f, 16.6f, 15.0f, 16.8f, 12f, 12f)
                }
                canvas.drawPath(inf, stroke)
            }

            private fun drawMistral(canvas: Canvas) {
                // Iconic stacked block M
                canvas.drawRect(3.5f, 5f, 7.5f, 19f, fill)
                canvas.drawRect(16.5f, 5f, 20.5f, 19f, fill)
                canvas.drawRect(7.5f, 8.5f, 11.2f, 12.5f, fill)
                canvas.drawRect(12.8f, 8.5f, 16.5f, 12.5f, fill)
                canvas.drawRect(10.0f, 12.5f, 14.0f, 16.2f, fill)
            }

            private fun drawXai(canvas: Canvas) {
                stroke.strokeWidth = 2.2f
                canvas.drawLine(5.5f, 18.5f, 18.5f, 5.5f, stroke)
                canvas.drawLine(6.0f, 6.0f, 11.2f, 11.2f, stroke)
                canvas.drawLine(13.2f, 13.2f, 18.2f, 18.2f, stroke)
            }

            private fun drawOpenRouter(canvas: Canvas) {
                stroke.strokeWidth = 1.9f
                canvas.drawLine(4f, 12f, 11f, 12f, stroke)
                canvas.drawLine(11f, 12f, 18.5f, 7f, stroke)
                canvas.drawLine(11f, 12f, 18.5f, 17f, stroke)
                canvas.drawCircle(19f, 7f, 1.7f, fill)
                canvas.drawCircle(19f, 17f, 1.7f, fill)
                canvas.drawCircle(4.5f, 12f, 1.7f, fill)
            }

            private fun drawAuto(canvas: Canvas) {
                val big = Path().apply {
                    moveTo(10.2f, 3.2f)
                    quadTo(11.1f, 10.1f, 17.2f, 11.0f)
                    quadTo(11.1f, 11.9f, 10.2f, 18.8f)
                    quadTo(9.3f, 11.9f, 3.2f, 11.0f)
                    quadTo(9.3f, 10.1f, 10.2f, 3.2f)
                    close()
                }
                val small = Path().apply {
                    moveTo(18.0f, 14.2f)
                    quadTo(18.4f, 17.0f, 20.8f, 17.4f)
                    quadTo(18.4f, 17.8f, 18.0f, 20.6f)
                    quadTo(17.6f, 17.8f, 15.2f, 17.4f)
                    quadTo(17.6f, 17.0f, 18.0f, 14.2f)
                    close()
                }
                canvas.drawPath(big, fill)
                canvas.drawPath(small, fill)
            }

            override fun setAlpha(alpha: Int) {
                fill.alpha = alpha
                stroke.alpha = alpha
            }

            override fun setColorFilter(cf: ColorFilter?) {
                fill.colorFilter = cf
                stroke.colorFilter = cf
            }

            @Deprecated("Deprecated in Java")
            override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
        }
}

/** Arco orbital fino de Cockpit (paridad con `usage_ring::orbital_arc`). */
class CockpitOrbitalSpinnerView(
    context: Context,
    private var accentColor: Int = CockpitTheme.accent,
) : View(context) {
    private var phase = 0f
    private var animator: ValueAnimator? = null
    private val trackPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
    }
    private val arcPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
    }
    private val rect = RectF()

    fun setAccentColor(color: Int) {
        accentColor = color
        invalidate()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        startAnimIfNeeded()
    }

    override fun onDetachedFromWindow() {
        stopAnim()
        super.onDetachedFromWindow()
    }

    override fun onVisibilityChanged(changedView: View, visibility: Int) {
        super.onVisibilityChanged(changedView, visibility)
        if (visibility == VISIBLE && isAttachedToWindow) startAnimIfNeeded() else stopAnim()
    }

    private fun startAnimIfNeeded() {
        if (animator != null || visibility != VISIBLE) return
        animator = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 1150L
            repeatCount = ValueAnimator.INFINITE
            interpolator = LinearInterpolator()
            addUpdateListener { invalidate() }
            start()
        }
    }

    private fun stopAnim() {
        animator?.cancel()
        animator = null
    }

    override fun onDraw(canvas: Canvas) {
        val side = minOf(width, height).toFloat()
        if (side <= 2f) return
        phase = (SystemClock.uptimeMillis() % 1150L) / 1150f
        val sw = (side * 0.125f).coerceIn(1.8f, 3.2f)
        val pad = sw * 0.65f
        rect.set(
            (width - side) / 2f + pad,
            (height - side) / 2f + pad,
            (width + side) / 2f - pad,
            (height + side) / 2f - pad,
        )
        trackPaint.color = Color.argb(44, Color.red(accentColor), Color.green(accentColor), Color.blue(accentColor))
        trackPaint.strokeWidth = sw
        arcPaint.color = accentColor
        arcPaint.strokeWidth = sw

        canvas.drawOval(rect, trackPaint)
        val startAngle = phase * 360f - 90f
        val sweep = 105f + 35f * sin(phase * 2.0 * PI).toFloat()
        canvas.drawArc(rect, startAngle, sweep, false, arcPaint)
    }
}

/** Ondas concéntricas suaves para "Pensando…" / streaming activo (paridad con `thinking_ripple`). */
class CockpitThinkingRippleView(
    context: Context,
    private var accentColor: Int = CockpitTheme.accent,
) : View(context) {
    private var phase = 0f
    private var animator: ValueAnimator? = null
    private val ringPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val corePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }

    fun setAccentColor(color: Int) {
        accentColor = color
        invalidate()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        startAnimIfNeeded()
    }

    override fun onDetachedFromWindow() {
        stopAnim()
        super.onDetachedFromWindow()
    }

    override fun onVisibilityChanged(changedView: View, visibility: Int) {
        super.onVisibilityChanged(changedView, visibility)
        if (visibility == VISIBLE && isAttachedToWindow) startAnimIfNeeded() else stopAnim()
    }

    private fun startAnimIfNeeded() {
        if (animator != null || visibility != VISIBLE) return
        animator = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 1600L
            repeatCount = ValueAnimator.INFINITE
            interpolator = LinearInterpolator()
            addUpdateListener { invalidate() }
            start()
        }
    }

    private fun stopAnim() {
        animator?.cancel()
        animator = null
    }

    override fun onDraw(canvas: Canvas) {
        val side = minOf(width, height).toFloat()
        if (side <= 2f) return
        phase = (SystemClock.uptimeMillis() % 1600L) / 1600f
        val cx = width / 2f
        val cy = height / 2f
        val maxR = side * 0.46f
        val r = Color.red(accentColor)
        val g = Color.green(accentColor)
        val b = Color.blue(accentColor)

        ringPaint.strokeWidth = (side * 0.09f).coerceIn(1.2f, 2.2f)
        for (i in 0..1) {
            val t = (phase + i * 0.5f) % 1f
            val radius = maxR * (0.28f + 0.72f * t)
            val alpha = ((1f - t) * 180f).toInt().coerceIn(0, 255)
            ringPaint.color = Color.argb(alpha, r, g, b)
            canvas.drawCircle(cx, cy, radius, ringPaint)
        }
        val pulse = 0.78f + 0.22f * sin(phase * 2.0 * PI).toFloat()
        corePaint.color = Color.argb((215 * pulse).toInt().coerceIn(80, 255), r, g, b)
        canvas.drawCircle(cx, cy, maxR * 0.30f, corePaint)
    }
}

/** Ecualizador de 3 barras animado de Cockpit (paridad con `sidebar_eq_bars`). */
class CockpitEqBarsView(
    context: Context,
    private var accentColor: Int = CockpitTheme.accent,
) : View(context) {
    private var phase = 0f
    private var animator: ValueAnimator? = null
    private val barPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val barRect = RectF()

    fun setAccentColor(color: Int) {
        accentColor = color
        invalidate()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        startAnimIfNeeded()
    }

    override fun onDetachedFromWindow() {
        stopAnim()
        super.onDetachedFromWindow()
    }

    override fun onVisibilityChanged(changedView: View, visibility: Int) {
        super.onVisibilityChanged(changedView, visibility)
        if (visibility == VISIBLE && isAttachedToWindow) startAnimIfNeeded() else stopAnim()
    }

    private fun startAnimIfNeeded() {
        if (animator != null || visibility != VISIBLE) return
        animator = ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 1100L
            repeatCount = ValueAnimator.INFINITE
            interpolator = LinearInterpolator()
            addUpdateListener { invalidate() }
            start()
        }
    }

    private fun stopAnim() {
        animator?.cancel()
        animator = null
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 2f || h <= 2f) return
        phase = (SystemClock.uptimeMillis() % 1100L) / 1100f
        val barW = (w / 5.2f).coerceIn(2f, 4f)
        val gap = (w - barW * 3f) / 2f
        val r = Color.red(accentColor)
        val g = Color.green(accentColor)
        val b = Color.blue(accentColor)
        val cy = h / 2f
        for (i in 0 until 3) {
            val wave = (0.5 + 0.5 * sin((phase + i * 0.33) * 2.0 * PI)).toFloat()
            val barH = h * (0.30f + 0.65f * wave)
            val left = i * (barW + gap)
            barRect.set(left, cy - barH / 2f, left + barW, cy + barH / 2f)
            barPaint.color = Color.argb(((0.45f + 0.55f * wave) * 255f).toInt().coerceIn(80, 255), r, g, b)
            canvas.drawRoundRect(barRect, barW / 2f, barW / 2f, barPaint)
        }
    }
}

private val REMOTE_HEADER_TAG_REGEX = Regex(
    """^\[(?:Android|iOS|iPhone|M[óo]vil|Mobile|Cockpit\s+remoto)(?:\s*[·•-]\s*[^\]]+)?\]\s*""",
    RegexOption.IGNORE_CASE,
)

/** Limpia prefijos técnicos legacy (`[Android · 2aba2b83-...]`) para mostrar títulos convencionales. */
internal fun cleanMobileThreadTitle(rawTitle: String?, turns: JSONArray? = null): String {
    val cleaned = rawTitle.orEmpty().trim().replace(REMOTE_HEADER_TAG_REGEX, "").trim()
    if (cleaned.isNotBlank()) return cleaned
    if (turns != null) {
        for (i in 0 until turns.length()) {
            val t = turns.optJSONObject(i) ?: continue
            if (!t.optBoolean("user")) continue
            val candidate = t.optString("text").trim()
                .replace(REMOTE_HEADER_TAG_REGEX, "")
                .lineSequence()
                .map { it.trim() }
                .firstOrNull { it.isNotEmpty() }
                .orEmpty()
            if (candidate.isNotBlank()) {
                return if (candidate.length > 48) candidate.take(48) + "…" else candidate
            }
        }
    }
    return uiText("New chat", "Nuevo chat")
}

/** Acorta nombres de host/dispositivo largos o con UUID a un nombre convencional legible. */
internal fun cleanMobileDeviceName(raw: String?): String {
    val base = raw.orEmpty()
        .removePrefix("Cockpit · ")
        .removePrefix("cockpit · ")
        .trim()
    if (base.isBlank()) return uiText("My PC", "Mi PC")
    val withoutUuid = base.replace(
        Regex("""\s*[·•(-]?\s*[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\)?"""),
        "",
    ).trim()
    val clean = withoutUuid.ifBlank { uiText("My PC", "Mi PC") }
    return if (clean.length > 22) clean.take(21) + "…" else clean
}
