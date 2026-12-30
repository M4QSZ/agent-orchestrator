package com.cockpit.mobile

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.os.SystemClock
import android.view.View
import android.view.animation.LinearInterpolator
import kotlin.math.PI
import kotlin.math.sin

/** Ecualizador de 3 barras animado de Cockpit (paridad con `sidebar_eq_bars`). */
class CockpitEqBarsView(
    context: Context,
    private var accentColor: Int = CockpitTheme.accent,
) : View(context) {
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
        if (animator != null || visibility != VISIBLE || !ValueAnimator.areAnimatorsEnabled()) return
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
        val phase = if (ValueAnimator.areAnimatorsEnabled()) {
            (SystemClock.uptimeMillis() % 1100L) / 1100f
        } else {
            0.35f
        }
        val barW = minOf(w / 5.2f, h * 0.22f)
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
