package com.cockpit.mobile

import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.drawable.Drawable

enum class CockpitIcon {
    COCKPIT_LOGO,
    QR,
    MONITOR,
    WIFI,
    WIFI_OFF,
    SIGNAL,
    KEYBOARD,
    SPARKLES,
    ZAP,
    LOCK,
    PENCIL,
    SHIELD,
    COMPASS,
    MIC,
    MIC_OFF,
    LIVE_VOICE_WAVE,
    SPEAKER_ON,
    SPEAKER_OFF,
    SLIDERS,
    STOP,
    ARROW_UP,
    ARROW_LEFT,
    CHEVRON_DOWN,
    CHEVRON_UP,
    CHEVRON_RIGHT,
    CLOSE,
    CHECK,
    FOLDER,
    TRASH,
    COPY,
    REFRESH,
    SEARCH,
    ALERT,
    MENU,
    PLUS,
    FILE_DIFF,
    LAYERS,
    PIN,
}

/** Crisp 24x24 Lucide-style vector drawables rendered natively on Android Canvas (zero emojis). */
object CockpitIcons {
    fun drawable(icon: CockpitIcon, sizePx: Int, color: Int, strokeWidthDp: Float = 1.9f): Drawable =
        object : Drawable() {
            private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                this.color = color
                style = Paint.Style.STROKE
                strokeCap = Paint.Cap.ROUND
                strokeJoin = Paint.Join.ROUND
            }
            private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                this.color = color
                style = Paint.Style.FILL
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
                strokePaint.strokeWidth = strokeWidthDp

                when (icon) {
                    CockpitIcon.COCKPIT_LOGO -> {
                        val sc = 24f / 64f
                        val p1 = Path().apply {
                            moveTo(8f * sc, 8f * sc)
                            lineTo(44f * sc, 8f * sc)
                            lineTo(56f * sc, 20f * sc)
                            lineTo(20f * sc, 20f * sc)
                            lineTo(20f * sc, 36f * sc)
                            lineTo(8f * sc, 24f * sc)
                            close()
                        }
                        val p2 = Path().apply {
                            moveTo(56f * sc, 56f * sc)
                            lineTo(20f * sc, 56f * sc)
                            lineTo(8f * sc, 44f * sc)
                            lineTo(44f * sc, 44f * sc)
                            lineTo(44f * sc, 28f * sc)
                            lineTo(56f * sc, 40f * sc)
                            close()
                        }
                        canvas.drawPath(p1, fillPaint)
                        canvas.drawPath(p2, fillPaint)
                    }
                    CockpitIcon.QR -> {
                        canvas.drawRoundRect(RectF(3f, 3f, 9f, 9f), 1f, 1f, strokePaint)
                        canvas.drawRoundRect(RectF(15f, 3f, 21f, 9f), 1f, 1f, strokePaint)
                        canvas.drawRoundRect(RectF(3f, 15f, 9f, 21f), 1f, 1f, strokePaint)
                        canvas.drawRect(14f, 14f, 16f, 16f, fillPaint)
                        canvas.drawRect(19f, 14f, 21f, 16f, fillPaint)
                        canvas.drawRect(14f, 19f, 16f, 21f, fillPaint)
                        canvas.drawRect(17f, 17f, 21f, 21f, fillPaint)
                    }
                    CockpitIcon.MONITOR -> {
                        canvas.drawRoundRect(RectF(2.5f, 3.5f, 21.5f, 16.5f), 2f, 2f, strokePaint)
                        canvas.drawLine(8f, 20.5f, 16f, 20.5f, strokePaint)
                        canvas.drawLine(12f, 16.5f, 12f, 20.5f, strokePaint)
                    }
                    CockpitIcon.WIFI -> {
                        canvas.drawArc(RectF(-1.8f, 5.4f, 25.8f, 33.0f), -132f, 84f, false, strokePaint)
                        canvas.drawArc(RectF(2.8f, 10.0f, 21.2f, 28.4f), -132f, 84f, false, strokePaint)
                        canvas.drawArc(RectF(7.4f, 14.6f, 16.6f, 23.8f), -132f, 84f, false, strokePaint)
                        canvas.drawCircle(12f, 19.2f, 1.25f, fillPaint)
                    }
                    CockpitIcon.WIFI_OFF -> {
                        canvas.drawArc(RectF(-1.8f, 5.4f, 25.8f, 33.0f), -132f, 10f, false, strokePaint)
                        canvas.drawArc(RectF(-1.8f, 5.4f, 25.8f, 33.0f), -105f, 57f, false, strokePaint)
                        canvas.drawArc(RectF(2.8f, 10.0f, 21.2f, 28.4f), -132f, 17f, false, strokePaint)
                        canvas.drawArc(RectF(2.8f, 10.0f, 21.2f, 28.4f), -93f, 45f, false, strokePaint)
                        canvas.drawArc(RectF(7.4f, 14.6f, 16.6f, 23.8f), -132f, 70f, false, strokePaint)
                        canvas.drawCircle(12f, 19.2f, 1.25f, fillPaint)
                        canvas.drawLine(3.2f, 3.8f, 20.8f, 21.4f, strokePaint)
                    }
                    CockpitIcon.SIGNAL -> {
                        canvas.drawLine(4.5f, 19f, 4.5f, 15f, strokePaint)
                        canvas.drawLine(9.5f, 19f, 9.5f, 11.5f, strokePaint)
                        canvas.drawLine(14.5f, 19f, 14.5f, 8f, strokePaint)
                        canvas.drawLine(19.5f, 19f, 19.5f, 4.5f, strokePaint)
                    }
                    CockpitIcon.KEYBOARD -> {
                        canvas.drawRoundRect(RectF(2.5f, 5.5f, 21.5f, 18.5f), 2f, 2f, strokePaint)
                        canvas.drawCircle(6.5f, 10f, 0.9f, fillPaint)
                        canvas.drawCircle(10f, 10f, 0.9f, fillPaint)
                        canvas.drawCircle(14f, 10f, 0.9f, fillPaint)
                        canvas.drawCircle(17.5f, 10f, 0.9f, fillPaint)
                        canvas.drawLine(7f, 14.5f, 17f, 14.5f, strokePaint)
                    }
                    CockpitIcon.SPARKLES -> {
                        val p = Path().apply {
                            moveTo(12f, 2.5f)
                            quadTo(12.8f, 11.2f, 21.5f, 12f)
                            quadTo(12.8f, 12.8f, 12f, 21.5f)
                            quadTo(11.2f, 12.8f, 2.5f, 12f)
                            quadTo(11.2f, 11.2f, 12f, 2.5f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.ZAP -> {
                        val p = Path().apply {
                            moveTo(13.5f, 2.5f)
                            lineTo(4.5f, 13.5f)
                            lineTo(12f, 13.5f)
                            lineTo(10.5f, 21.5f)
                            lineTo(19.5f, 10.5f)
                            lineTo(12f, 10.5f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.LOCK -> {
                        canvas.drawRoundRect(RectF(4.5f, 10.5f, 19.5f, 20.5f), 2f, 2f, strokePaint)
                        canvas.drawArc(RectF(7.5f, 3.5f, 16.5f, 14f), 180f, 180f, false, strokePaint)
                        canvas.drawLine(7.5f, 8.75f, 7.5f, 10.5f, strokePaint)
                        canvas.drawLine(16.5f, 8.75f, 16.5f, 10.5f, strokePaint)
                    }
                    CockpitIcon.PENCIL -> {
                        val p = Path().apply {
                            moveTo(16.5f, 3.5f)
                            lineTo(20.5f, 7.5f)
                            lineTo(8.5f, 19.5f)
                            lineTo(3.5f, 20.5f)
                            lineTo(4.5f, 15.5f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.SHIELD -> {
                        val p = Path().apply {
                            moveTo(12f, 2.5f)
                            lineTo(19.5f, 5.5f)
                            lineTo(19.5f, 11.5f)
                            quadTo(19.5f, 17.5f, 12f, 21.5f)
                            quadTo(4.5f, 17.5f, 4.5f, 11.5f)
                            lineTo(4.5f, 5.5f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.COMPASS -> {
                        canvas.drawCircle(12f, 12f, 9f, strokePaint)
                        val p = Path().apply {
                            moveTo(15.8f, 8.2f)
                            lineTo(13.6f, 13.6f)
                            lineTo(8.2f, 15.8f)
                            lineTo(10.4f, 10.4f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.MIC -> {
                        canvas.drawRoundRect(RectF(9f, 2.5f, 15f, 13.5f), 3f, 3f, strokePaint)
                        canvas.drawArc(RectF(5.5f, 8f, 18.5f, 17.5f), 0f, 180f, false, strokePaint)
                        canvas.drawLine(12f, 17.5f, 12f, 21f, strokePaint)
                        canvas.drawLine(8.5f, 21f, 15.5f, 21f, strokePaint)
                    }
                    CockpitIcon.MIC_OFF -> {
                        canvas.drawRoundRect(RectF(9f, 2.5f, 15f, 13.5f), 3f, 3f, strokePaint)
                        canvas.drawArc(RectF(5.5f, 8f, 18.5f, 17.5f), 0f, 180f, false, strokePaint)
                        canvas.drawLine(12f, 17.5f, 12f, 21f, strokePaint)
                        canvas.drawLine(8.5f, 21f, 15.5f, 21f, strokePaint)
                        canvas.drawLine(3.2f, 3.2f, 20.8f, 20.8f, strokePaint)
                    }
                    CockpitIcon.LIVE_VOICE_WAVE -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.12f
                        canvas.drawLine(3.8f, 9.75f, 3.8f, 14.25f, strokePaint)
                        canvas.drawLine(7.9f, 6.3f, 7.9f, 17.7f, strokePaint)
                        canvas.drawLine(12f, 3.75f, 12f, 20.25f, strokePaint)
                        canvas.drawLine(16.1f, 7.2f, 16.1f, 16.8f, strokePaint)
                        canvas.drawLine(20.2f, 10.2f, 20.2f, 13.8f, strokePaint)
                    }
                    CockpitIcon.SPEAKER_ON -> {
                        val p = Path().apply {
                            moveTo(11f, 5.2f)
                            lineTo(6.8f, 8.8f)
                            lineTo(3.5f, 8.8f)
                            lineTo(3.5f, 15.2f)
                            lineTo(6.8f, 15.2f)
                            lineTo(11f, 18.8f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                        canvas.drawArc(RectF(12.2f, 8.4f, 17.2f, 15.6f), -52f, 104f, false, strokePaint)
                        canvas.drawArc(RectF(14.5f, 5.5f, 21.2f, 18.5f), -55f, 110f, false, strokePaint)
                    }
                    CockpitIcon.SPEAKER_OFF -> {
                        val p = Path().apply {
                            moveTo(11f, 5.2f)
                            lineTo(6.8f, 8.8f)
                            lineTo(3.5f, 8.8f)
                            lineTo(3.5f, 15.2f)
                            lineTo(6.8f, 15.2f)
                            lineTo(11f, 18.8f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                        canvas.drawLine(15.2f, 9.2f, 20.8f, 14.8f, strokePaint)
                        canvas.drawLine(20.8f, 9.2f, 15.2f, 14.8f, strokePaint)
                    }
                    CockpitIcon.SLIDERS -> {
                        canvas.drawLine(4f, 7f, 20f, 7f, strokePaint)
                        canvas.drawLine(4f, 12f, 20f, 12f, strokePaint)
                        canvas.drawLine(4f, 17f, 20f, 17f, strokePaint)
                        canvas.drawCircle(9f, 7f, 2f, fillPaint)
                        canvas.drawCircle(15.5f, 12f, 2f, fillPaint)
                        canvas.drawCircle(10.5f, 17f, 2f, fillPaint)
                    }
                    CockpitIcon.STOP -> {
                        canvas.drawRoundRect(RectF(6f, 6f, 18f, 18f), 2.5f, 2.5f, fillPaint)
                    }
                    CockpitIcon.ARROW_UP -> {
                        canvas.drawLine(12f, 19f, 12f, 5f, strokePaint)
                        val p = Path().apply {
                            moveTo(6.5f, 10.5f)
                            lineTo(12f, 5f)
                            lineTo(17.5f, 10.5f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.ARROW_LEFT -> {
                        canvas.drawLine(19f, 12f, 5f, 12f, strokePaint)
                        val p = Path().apply {
                            moveTo(11f, 6f)
                            lineTo(5f, 12f)
                            lineTo(11f, 18f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.CHEVRON_DOWN -> {
                        val p = Path().apply {
                            moveTo(6f, 9f)
                            lineTo(12f, 15f)
                            lineTo(18f, 9f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.CHEVRON_UP -> {
                        val p = Path().apply {
                            moveTo(6f, 15f)
                            lineTo(12f, 9f)
                            lineTo(18f, 15f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.CHEVRON_RIGHT -> {
                        val p = Path().apply {
                            moveTo(9f, 6f)
                            lineTo(15f, 12f)
                            lineTo(9f, 18f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.CLOSE -> {
                        canvas.drawLine(6f, 6f, 18f, 18f, strokePaint)
                        canvas.drawLine(18f, 6f, 6f, 18f, strokePaint)
                    }
                    CockpitIcon.CHECK -> {
                        val p = Path().apply {
                            moveTo(5f, 12.5f)
                            lineTo(10f, 17.5f)
                            lineTo(19f, 7f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.FOLDER -> {
                        val p = Path().apply {
                            moveTo(3f, 6.5f)
                            lineTo(9.5f, 6.5f)
                            lineTo(11.5f, 9f)
                            lineTo(21f, 9f)
                            lineTo(21f, 18.5f)
                            lineTo(3f, 18.5f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.TRASH -> {
                        canvas.drawLine(4f, 6.5f, 20f, 6.5f, strokePaint)
                        canvas.drawLine(9f, 6.5f, 9.8f, 4f, strokePaint)
                        canvas.drawLine(9.8f, 4f, 14.2f, 4f, strokePaint)
                        canvas.drawLine(14.2f, 4f, 15f, 6.5f, strokePaint)
                        canvas.drawRoundRect(RectF(6.5f, 6.5f, 17.5f, 20f), 1.5f, 1.5f, strokePaint)
                    }
                    CockpitIcon.COPY -> {
                        canvas.drawRoundRect(RectF(9f, 9f, 20f, 20f), 2f, 2f, strokePaint)
                        val p = Path().apply {
                            moveTo(6f, 15f)
                            lineTo(5f, 15f)
                            quadTo(4f, 15f, 4f, 14f)
                            lineTo(4f, 5f)
                            quadTo(4f, 4f, 5f, 4f)
                            lineTo(14f, 4f)
                            quadTo(15f, 4f, 15f, 5f)
                            lineTo(15f, 6f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.REFRESH -> {
                        canvas.drawArc(RectF(4f, 4f, 20f, 20f), -60f, 285f, false, strokePaint)
                        val p = Path().apply {
                            moveTo(15.5f, 3.5f)
                            lineTo(19.5f, 5.5f)
                            lineTo(17.5f, 9.5f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.SEARCH -> {
                        canvas.drawCircle(10.5f, 10.5f, 6.5f, strokePaint)
                        canvas.drawLine(15.5f, 15.5f, 20.5f, 20.5f, strokePaint)
                    }
                    CockpitIcon.ALERT -> {
                        val p = Path().apply {
                            moveTo(12f, 3.5f)
                            lineTo(21f, 19.5f)
                            lineTo(3f, 19.5f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                        canvas.drawLine(12f, 9.5f, 12f, 14f, strokePaint)
                        canvas.drawCircle(12f, 16.8f, 0.9f, fillPaint)
                    }
                    CockpitIcon.MENU -> {
                        canvas.drawLine(4f, 7f, 20f, 7f, strokePaint)
                        canvas.drawLine(4f, 12f, 20f, 12f, strokePaint)
                        canvas.drawLine(4f, 17f, 15f, 17f, strokePaint)
                    }
                    CockpitIcon.PLUS -> {
                        canvas.drawLine(12f, 5f, 12f, 19f, strokePaint)
                        canvas.drawLine(5f, 12f, 19f, 12f, strokePaint)
                    }
                    CockpitIcon.FILE_DIFF -> {
                        val p = Path().apply {
                            moveTo(6f, 3f)
                            lineTo(14.5f, 3f)
                            lineTo(19f, 7.5f)
                            lineTo(19f, 21f)
                            lineTo(6f, 21f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                        canvas.drawLine(10f, 12f, 15f, 12f, strokePaint)
                        canvas.drawLine(12.5f, 9.5f, 12.5f, 14.5f, strokePaint)
                        canvas.drawLine(10f, 17f, 15f, 17f, strokePaint)
                    }
                    CockpitIcon.LAYERS -> {
                        val top = Path().apply {
                            moveTo(12f, 3.5f)
                            lineTo(20.5f, 8f)
                            lineTo(12f, 12.5f)
                            lineTo(3.5f, 8f)
                            close()
                        }
                        canvas.drawPath(top, strokePaint)
                        val mid = Path().apply {
                            moveTo(3.5f, 12.5f)
                            lineTo(12f, 17f)
                            lineTo(20.5f, 12.5f)
                        }
                        canvas.drawPath(mid, strokePaint)
                        val bot = Path().apply {
                            moveTo(3.5f, 16.5f)
                            lineTo(12f, 21f)
                            lineTo(20.5f, 16.5f)
                        }
                        canvas.drawPath(bot, strokePaint)
                    }
                    CockpitIcon.PIN -> {
                        canvas.drawLine(12f, 17f, 12f, 21.5f, strokePaint)
                        val p = Path().apply {
                            moveTo(8f, 4f)
                            lineTo(16f, 4f)
                            lineTo(15f, 11f)
                            lineTo(18f, 14.5f)
                            lineTo(18f, 17f)
                            lineTo(6f, 17f)
                            lineTo(6f, 14.5f)
                            lineTo(9f, 11f)
                            close()
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                }
                canvas.restore()
            }

            override fun setAlpha(alpha: Int) {
                strokePaint.alpha = alpha
                fillPaint.alpha = alpha
            }

            override fun setColorFilter(colorFilter: ColorFilter?) {
                strokePaint.colorFilter = colorFilter
                fillPaint.colorFilter = colorFilter
            }

            @Deprecated("Deprecated in Java")
            override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
        }
}
