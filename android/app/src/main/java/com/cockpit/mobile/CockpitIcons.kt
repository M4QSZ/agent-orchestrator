package com.cockpit.mobile

import android.graphics.Canvas
import android.graphics.Color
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
    SQUARE_PEN,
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
    ARROW_DOWN,
    ARROW_LEFT,
    USER,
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
    PANEL_LEFT_CLOSED,
    PANEL_LEFT_OPEN,
    PANEL_RIGHT_CLOSED,
    PANEL_RIGHT_OPEN,
    PLUS,
    FILE_DIFF,
    FILE_TEXT,
    DOWNLOAD,
    SHARE,
    EXTERNAL_LINK,
    GLOBE,
    PAPERCLIP,
    SHIELD_CHECK,
    IMAGE,
    STAR,
    TODO_CHECK,
    CLOCK,
    LAYERS,
    PIN,
}

enum class CockpitIconRole {
    NEUTRAL,
    FOLDER,
    TODO,
    STAR,
    INBOX,
    TRASH,
}

/**
 * Unified "Cockpit Soft Duotone" 24x24 vector drawables rendered natively on Android Canvas:
 * squircle silhouettes, rounded 1.95 stroke, 15% duotone tint wash in default state,
 * and solid negative-space cutout silhouettes when `filled = true`.
 * Colors resolve dynamically from `CockpitTheme` (all 18 presets + Monochrome).
 */
object CockpitIcons {
    fun themeColor(role: CockpitIconRole, active: Boolean): Int {
        if (!active) return CockpitTheme.muted
        if (CockpitTheme.monochromeAccent) return CockpitTheme.ink
        return when (role) {
            CockpitIconRole.NEUTRAL -> CockpitTheme.ink
            CockpitIconRole.FOLDER -> CockpitTheme.primaryBg
            CockpitIconRole.TODO -> CockpitTheme.connectedGreen
            CockpitIconRole.STAR -> CockpitTheme.workingAmber
            CockpitIconRole.INBOX -> CockpitTheme.accent
            CockpitIconRole.TRASH -> CockpitTheme.dangerRed
        }
    }

    private fun duotoneColor(color: Int, ratio: Float = 0.15f): Int {
        val a = (Color.alpha(color) * ratio).toInt().coerceIn(0, 255)
        return Color.argb(a, Color.red(color), Color.green(color), Color.blue(color))
    }

    fun drawable(
        icon: CockpitIcon,
        sizePx: Int,
        color: Int,
        strokeWidthDp: Float = 1.95f,
        filled: Boolean = false,
    ): Drawable =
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
            private val duotonePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                this.color = duotoneColor(color)
                style = Paint.Style.FILL
            }

            override fun getIntrinsicWidth(): Int = sizePx
            override fun getIntrinsicHeight(): Int = sizePx

            private fun drawDuotoneRoundRect(canvas: Canvas, rect: RectF, rx: Float) {
                canvas.drawRoundRect(rect, rx, rx, if (filled) fillPaint else duotonePaint)
                canvas.drawRoundRect(rect, rx, rx, strokePaint)
            }

            private fun drawDuotonePath(canvas: Canvas, path: Path) {
                canvas.drawPath(path, if (filled) fillPaint else duotonePaint)
                canvas.drawPath(path, strokePaint)
            }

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
                        drawDuotoneRoundRect(canvas, RectF(3.5f, 3.5f, 10.3f, 10.3f), 2.4f)
                        drawDuotoneRoundRect(canvas, RectF(13.7f, 3.5f, 20.5f, 10.3f), 2.4f)
                        drawDuotoneRoundRect(canvas, RectF(3.5f, 13.7f, 10.3f, 20.5f), 2.4f)
                        canvas.drawRoundRect(RectF(13.7f, 13.7f, 16.7f, 16.7f), 1f, 1f, fillPaint)
                        canvas.drawRoundRect(RectF(17.5f, 17.5f, 20.5f, 20.5f), 1f, 1f, fillPaint)
                        canvas.drawCircle(19f, 15.2f, 1.2f, fillPaint)
                        canvas.drawCircle(15.2f, 19f, 1.2f, fillPaint)
                    }
                    CockpitIcon.MONITOR -> {
                        drawDuotoneRoundRect(canvas, RectF(3f, 4f, 21f, 16.8f), 4.4f)
                        canvas.drawLine(8.5f, 20.5f, 15.5f, 20.5f, strokePaint)
                        canvas.drawLine(12f, 16.8f, 12f, 20.5f, strokePaint)
                    }
                    CockpitIcon.WIFI -> {
                        canvas.drawArc(RectF(-1.8f, 5.4f, 25.8f, 33.0f), -132f, 84f, false, strokePaint)
                        canvas.drawArc(RectF(2.8f, 10.0f, 21.2f, 28.4f), -132f, 84f, false, strokePaint)
                        canvas.drawArc(RectF(7.4f, 14.6f, 16.6f, 23.8f), -132f, 84f, false, strokePaint)
                        canvas.drawCircle(12f, 19.2f, 1.4f, fillPaint)
                    }
                    CockpitIcon.WIFI_OFF -> {
                        canvas.drawArc(RectF(-1.8f, 5.4f, 25.8f, 33.0f), -132f, 10f, false, strokePaint)
                        canvas.drawArc(RectF(-1.8f, 5.4f, 25.8f, 33.0f), -105f, 57f, false, strokePaint)
                        canvas.drawArc(RectF(2.8f, 10.0f, 21.2f, 28.4f), -132f, 17f, false, strokePaint)
                        canvas.drawArc(RectF(2.8f, 10.0f, 21.2f, 28.4f), -93f, 45f, false, strokePaint)
                        canvas.drawArc(RectF(7.4f, 14.6f, 16.6f, 23.8f), -132f, 70f, false, strokePaint)
                        canvas.drawCircle(12f, 19.2f, 1.4f, fillPaint)
                        canvas.drawLine(3.2f, 3.8f, 20.8f, 21.4f, strokePaint)
                    }
                    CockpitIcon.SIGNAL -> {
                        canvas.drawLine(4.5f, 19f, 4.5f, 15f, strokePaint)
                        canvas.drawLine(9.5f, 19f, 9.5f, 11.5f, strokePaint)
                        canvas.drawLine(14.5f, 19f, 14.5f, 8f, strokePaint)
                        canvas.drawLine(19.5f, 19f, 19.5f, 4.5f, strokePaint)
                    }
                    CockpitIcon.KEYBOARD -> {
                        drawDuotoneRoundRect(canvas, RectF(2.8f, 5.5f, 21.2f, 18.5f), 4.2f)
                        canvas.drawCircle(7f, 10.2f, 1.05f, fillPaint)
                        canvas.drawCircle(10.3f, 10.2f, 1.05f, fillPaint)
                        canvas.drawCircle(13.7f, 10.2f, 1.05f, fillPaint)
                        canvas.drawCircle(17f, 10.2f, 1.05f, fillPaint)
                        canvas.drawLine(7.5f, 14.5f, 16.5f, 14.5f, strokePaint)
                    }
                    CockpitIcon.SPARKLES -> {
                        val p = Path().apply {
                            moveTo(12f, 3f)
                            quadTo(12.9f, 11.1f, 21f, 12f)
                            quadTo(12.9f, 12.9f, 12f, 21f)
                            quadTo(11.1f, 12.9f, 3f, 12f)
                            quadTo(11.1f, 11.1f, 12f, 3f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                        canvas.drawCircle(19f, 5.2f, 1.3f, fillPaint)
                        canvas.drawCircle(5.2f, 18.8f, 1.15f, fillPaint)
                    }
                    CockpitIcon.ZAP -> {
                        val p = Path().apply {
                            moveTo(13.4f, 3.2f)
                            lineTo(5.2f, 13.4f)
                            lineTo(11.6f, 13.4f)
                            lineTo(10.6f, 20.8f)
                            lineTo(18.8f, 10.6f)
                            lineTo(12.4f, 10.6f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                    }
                    CockpitIcon.LOCK -> {
                        drawDuotoneRoundRect(canvas, RectF(4.5f, 10.2f, 19.5f, 21f), 4.4f)
                        canvas.drawArc(RectF(8f, 3.8f, 16f, 12.2f), 180f, 180f, false, strokePaint)
                        canvas.drawLine(8f, 8f, 8f, 10.2f, strokePaint)
                        canvas.drawLine(16f, 8f, 16f, 10.2f, strokePaint)
                        canvas.drawCircle(12f, 15.5f, 1.4f, fillPaint)
                    }
                    CockpitIcon.PENCIL -> {
                        val p = Path().apply {
                            moveTo(16.2f, 3.8f)
                            lineTo(20.2f, 7.8f)
                            lineTo(8.8f, 19.2f)
                            lineTo(4f, 20f)
                            lineTo(4.8f, 15.2f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                    }
                    CockpitIcon.SQUARE_PEN -> {
                        val box = RectF(4f, 4.5f, 19.5f, 20f)
                        canvas.drawRoundRect(box, 3.6f, 3.6f, duotonePaint)
                        val frame = Path().apply {
                            moveTo(12f, 4.5f)
                            lineTo(7.6f, 4.5f)
                            quadTo(4f, 4.5f, 4f, 8.1f)
                            lineTo(4f, 16.4f)
                            quadTo(4f, 20f, 7.6f, 20f)
                            lineTo(15.9f, 20f)
                            quadTo(19.5f, 20f, 19.5f, 16.4f)
                            lineTo(19.5f, 12f)
                        }
                        canvas.drawPath(frame, strokePaint)
                        val pen = Path().apply {
                            moveTo(18.3f, 3.7f)
                            lineTo(21.3f, 6.7f)
                            lineTo(12.5f, 15.5f)
                            lineTo(8.7f, 16.5f)
                            lineTo(9.7f, 12.7f)
                            close()
                        }
                        drawDuotonePath(canvas, pen)
                    }
                    CockpitIcon.SHIELD -> {
                        val p = Path().apply {
                            moveTo(12f, 3.2f)
                            lineTo(19.6f, 6.2f)
                            lineTo(19.6f, 12.2f)
                            quadTo(19.6f, 17.8f, 12f, 21.4f)
                            quadTo(4.4f, 17.8f, 4.4f, 12.2f)
                            lineTo(4.4f, 6.2f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                    }
                    CockpitIcon.COMPASS -> {
                        canvas.drawCircle(12f, 12f, 8.75f, if (filled) fillPaint else duotonePaint)
                        canvas.drawCircle(12f, 12f, 8.75f, strokePaint)
                        val p = Path().apply {
                            moveTo(15.6f, 8.4f)
                            lineTo(13.5f, 13.5f)
                            lineTo(8.4f, 15.6f)
                            lineTo(10.5f, 10.5f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                    }
                    CockpitIcon.MIC -> {
                        drawDuotoneRoundRect(canvas, RectF(8.2f, 3f, 15.8f, 14.5f), 3.8f)
                        canvas.drawArc(RectF(5.5f, 6.5f, 18.5f, 18.3f), 0f, 180f, false, strokePaint)
                        canvas.drawLine(12f, 18.3f, 12f, 21f, strokePaint)
                        canvas.drawLine(8.8f, 21f, 15.2f, 21f, strokePaint)
                    }
                    CockpitIcon.MIC_OFF -> {
                        drawDuotoneRoundRect(canvas, RectF(8.2f, 3f, 15.8f, 14.5f), 3.8f)
                        canvas.drawArc(RectF(5.5f, 6.5f, 18.5f, 18.3f), 0f, 180f, false, strokePaint)
                        canvas.drawLine(12f, 18.3f, 12f, 21f, strokePaint)
                        canvas.drawLine(3.8f, 3.8f, 20.2f, 20.2f, strokePaint)
                    }
                    CockpitIcon.LIVE_VOICE_WAVE -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.14f
                        canvas.drawLine(4f, 9.5f, 4f, 14.5f, strokePaint)
                        canvas.drawLine(8f, 6f, 8f, 18f, strokePaint)
                        canvas.drawLine(12f, 3.5f, 12f, 20.5f, strokePaint)
                        canvas.drawLine(16f, 6.8f, 16f, 17.2f, strokePaint)
                        canvas.drawLine(20f, 9.8f, 20f, 14.2f, strokePaint)
                    }
                    CockpitIcon.SPEAKER_ON -> {
                        val p = Path().apply {
                            moveTo(11.6f, 5.4f)
                            lineTo(6.8f, 8.8f)
                            lineTo(3.6f, 8.8f)
                            lineTo(3.6f, 15.2f)
                            lineTo(6.8f, 15.2f)
                            lineTo(11.6f, 18.6f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                        canvas.drawArc(RectF(12.4f, 8.4f, 17.4f, 15.6f), -52f, 104f, false, strokePaint)
                        canvas.drawArc(RectF(14.6f, 5.5f, 21.2f, 18.5f), -55f, 110f, false, strokePaint)
                    }
                    CockpitIcon.SPEAKER_OFF -> {
                        val p = Path().apply {
                            moveTo(11.6f, 5.4f)
                            lineTo(6.8f, 8.8f)
                            lineTo(3.6f, 8.8f)
                            lineTo(3.6f, 15.2f)
                            lineTo(6.8f, 15.2f)
                            lineTo(11.6f, 18.6f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                        canvas.drawLine(15.6f, 9.2f, 21f, 14.8f, strokePaint)
                        canvas.drawLine(21f, 9.2f, 15.6f, 14.8f, strokePaint)
                    }
                    CockpitIcon.SLIDERS -> {
                        canvas.drawLine(4f, 7.5f, 9f, 7.5f, strokePaint)
                        canvas.drawLine(14.5f, 7.5f, 20f, 7.5f, strokePaint)
                        canvas.drawLine(4f, 16.5f, 13f, 16.5f, strokePaint)
                        canvas.drawLine(18.5f, 16.5f, 20f, 16.5f, strokePaint)
                        canvas.drawCircle(11.75f, 7.5f, 2.75f, duotonePaint)
                        canvas.drawCircle(11.75f, 7.5f, 2.75f, strokePaint)
                        canvas.drawCircle(15.75f, 16.5f, 2.75f, duotonePaint)
                        canvas.drawCircle(15.75f, 16.5f, 2.75f, strokePaint)
                    }
                    CockpitIcon.STOP -> {
                        canvas.drawRoundRect(RectF(5.5f, 5.5f, 18.5f, 18.5f), 4.2f, 4.2f, fillPaint)
                    }
                    CockpitIcon.ARROW_UP -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.08f
                        canvas.drawLine(12f, 19f, 12f, 5.5f, strokePaint)
                        val p = Path().apply {
                            moveTo(6.5f, 10.5f)
                            lineTo(12f, 5f)
                            lineTo(17.5f, 10.5f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.ARROW_DOWN -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.08f
                        canvas.drawLine(12f, 5f, 12f, 18.5f, strokePaint)
                        val p = Path().apply {
                            moveTo(6.5f, 13.5f)
                            lineTo(12f, 19f)
                            lineTo(17.5f, 13.5f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.ARROW_LEFT -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.08f
                        canvas.drawLine(19f, 12f, 5.5f, 12f, strokePaint)
                        val p = Path().apply {
                            moveTo(10.5f, 6.5f)
                            lineTo(5f, 12f)
                            lineTo(10.5f, 17.5f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.USER -> {
                        canvas.drawCircle(12f, 8.2f, 3.6f, duotonePaint)
                        canvas.drawCircle(12f, 8.2f, 3.6f, strokePaint)
                        val body = Path().apply {
                            moveTo(4.8f, 19.6f)
                            quadTo(4.8f, 14.5f, 12f, 14.5f)
                            quadTo(19.2f, 14.5f, 19.2f, 19.6f)
                        }
                        canvas.drawPath(body, duotonePaint)
                        canvas.drawPath(body, strokePaint)
                    }
                    CockpitIcon.CHEVRON_DOWN -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.1f
                        val p = Path().apply {
                            moveTo(6.5f, 9.2f)
                            lineTo(12f, 14.8f)
                            lineTo(17.5f, 9.2f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.CHEVRON_UP -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.1f
                        val p = Path().apply {
                            moveTo(6.5f, 14.8f)
                            lineTo(12f, 9.2f)
                            lineTo(17.5f, 14.8f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.CHEVRON_RIGHT -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.1f
                        val p = Path().apply {
                            moveTo(9.2f, 6.5f)
                            lineTo(14.8f, 12f)
                            lineTo(9.2f, 17.5f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.CLOSE -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.1f
                        canvas.drawLine(6.5f, 6.5f, 17.5f, 17.5f, strokePaint)
                        canvas.drawLine(17.5f, 6.5f, 6.5f, 17.5f, strokePaint)
                    }
                    CockpitIcon.CHECK -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.12f
                        val p = Path().apply {
                            moveTo(5f, 12.6f)
                            lineTo(9.7f, 17.3f)
                            lineTo(19f, 7.5f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.FOLDER -> {
                        // True squircle folder silhouette with raised left tab (matches Desktop 1:1).
                        val folder = Path().apply {
                            moveTo(3f, 7.5f)
                            quadTo(3f, 4f, 6.5f, 4f)
                            lineTo(9.4f, 4f)
                            quadTo(11f, 4f, 11.7f, 5.3f)
                            lineTo(12.3f, 6.2f)
                            quadTo(12.8f, 6.95f, 13.6f, 6.95f)
                            lineTo(17.5f, 6.95f)
                            quadTo(21f, 6.95f, 21f, 10.45f)
                            lineTo(21f, 16.5f)
                            quadTo(21f, 20f, 17.5f, 20f)
                            lineTo(6.5f, 20f)
                            quadTo(3f, 20f, 3f, 16.5f)
                            close()
                        }
                        drawDuotonePath(canvas, folder)
                    }
                    CockpitIcon.TRASH -> {
                        // Rounded lid + handle + tapered squircle body with clean twin grooves (matches Desktop 1:1).
                        canvas.drawLine(4.2f, 6.8f, 19.8f, 6.8f, strokePaint)
                        val handle = Path().apply {
                            moveTo(9.2f, 6.8f)
                            lineTo(9.2f, 5.1f)
                            quadTo(9.2f, 3.2f, 11.1f, 3.2f)
                            lineTo(12.9f, 3.2f)
                            quadTo(14.8f, 3.2f, 14.8f, 5.1f)
                            lineTo(14.8f, 6.8f)
                        }
                        canvas.drawPath(handle, strokePaint)
                        val body = Path().apply {
                            moveTo(5.7f, 6.8f)
                            lineTo(6.8f, 17.7f)
                            quadTo(7.1f, 20.55f, 10f, 20.55f)
                            lineTo(14f, 20.55f)
                            quadTo(16.9f, 20.55f, 17.2f, 17.7f)
                            lineTo(18.3f, 6.8f)
                            close()
                        }
                        drawDuotonePath(canvas, body)
                        if (!filled) {
                            canvas.drawLine(10.1f, 11.1f, 10.1f, 16.2f, strokePaint)
                            canvas.drawLine(13.9f, 11.1f, 13.9f, 16.2f, strokePaint)
                        }
                    }
                    CockpitIcon.COPY -> {
                        drawDuotoneRoundRect(canvas, RectF(8.2f, 8.2f, 20.5f, 20.5f), 3.8f)
                        val p = Path().apply {
                            moveTo(5.4f, 15.6f)
                            quadTo(2.5f, 15.6f, 2.5f, 12.7f)
                            lineTo(2.5f, 6.2f)
                            quadTo(2.5f, 2.5f, 6.2f, 2.5f)
                            lineTo(12.7f, 2.5f)
                            quadTo(15.6f, 2.5f, 15.6f, 5.4f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.REFRESH -> {
                        canvas.drawArc(RectF(4f, 4f, 20f, 20f), -50f, 290f, false, strokePaint)
                        val p = Path().apply {
                            moveTo(15.5f, 8.7f)
                            lineTo(20f, 8.7f)
                            lineTo(20f, 4.2f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.SEARCH -> {
                        canvas.drawCircle(10.8f, 10.8f, 7f, if (filled) fillPaint else duotonePaint)
                        canvas.drawCircle(10.8f, 10.8f, 7f, strokePaint)
                        canvas.drawLine(16.1f, 16.1f, 20.3f, 20.3f, strokePaint)
                    }
                    CockpitIcon.ALERT -> {
                        val p = Path().apply {
                            moveTo(12f, 3.8f)
                            lineTo(20.6f, 19.5f)
                            lineTo(3.4f, 19.5f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                        canvas.drawLine(12f, 9.4f, 12f, 13.4f, strokePaint)
                        canvas.drawCircle(12f, 16.4f, 1.15f, fillPaint)
                    }
                    CockpitIcon.MENU -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.08f
                        canvas.drawLine(4.5f, 7f, 19.5f, 7f, strokePaint)
                        canvas.drawLine(4.5f, 12f, 19.5f, 12f, strokePaint)
                        canvas.drawLine(4.5f, 17f, 15f, 17f, strokePaint)
                    }
                    CockpitIcon.PANEL_LEFT_CLOSED -> {
                        // Exact Desktop `PANEL_LEFT_CLOSED_DUOTONE_SVG`
                        val wash = Paint(duotonePaint).apply { alpha = (Color.alpha(color) * 0.13f).toInt().coerceIn(0, 255) }
                        val rect = RectF(3.5f, 3.5f, 20.5f, 20.5f)
                        canvas.drawRoundRect(rect, 4.8f, 4.8f, wash)
                        canvas.drawRoundRect(rect, 4.8f, 4.8f, strokePaint)
                        canvas.drawLine(9.3f, 3.8f, 9.3f, 20.2f, strokePaint)
                    }
                    CockpitIcon.PANEL_LEFT_OPEN -> {
                        // Exact Desktop `PANEL_LEFT_OPEN_DUOTONE_SVG`
                        val railFill = Paint(fillPaint).apply { alpha = (Color.alpha(color) * 0.34f).toInt().coerceIn(0, 255) }
                        val rail = Path().apply {
                            moveTo(8.1f, 3.5f)
                            lineTo(9.3f, 3.5f)
                            lineTo(9.3f, 20.5f)
                            lineTo(8.1f, 20.5f)
                            quadTo(3.5f, 20.5f, 3.5f, 15.9f)
                            lineTo(3.5f, 8.1f)
                            quadTo(3.5f, 3.5f, 8.1f, 3.5f)
                            close()
                        }
                        canvas.drawPath(rail, railFill)
                        canvas.drawRoundRect(RectF(3.5f, 3.5f, 20.5f, 20.5f), 4.8f, 4.8f, strokePaint)
                        canvas.drawLine(9.3f, 3.8f, 9.3f, 20.2f, strokePaint)
                    }
                    CockpitIcon.PANEL_RIGHT_CLOSED -> {
                        val wash = Paint(duotonePaint).apply { alpha = (Color.alpha(color) * 0.13f).toInt().coerceIn(0, 255) }
                        val rect = RectF(3.5f, 3.5f, 20.5f, 20.5f)
                        canvas.drawRoundRect(rect, 4.8f, 4.8f, wash)
                        canvas.drawRoundRect(rect, 4.8f, 4.8f, strokePaint)
                        canvas.drawLine(14.7f, 3.8f, 14.7f, 20.2f, strokePaint)
                    }
                    CockpitIcon.PANEL_RIGHT_OPEN -> {
                        val railFill = Paint(fillPaint).apply { alpha = (Color.alpha(color) * 0.34f).toInt().coerceIn(0, 255) }
                        val rail = Path().apply {
                            moveTo(14.7f, 3.5f)
                            lineTo(15.9f, 3.5f)
                            quadTo(20.5f, 3.5f, 20.5f, 8.1f)
                            lineTo(20.5f, 15.9f)
                            quadTo(20.5f, 20.5f, 15.9f, 20.5f)
                            lineTo(14.7f, 20.5f)
                            close()
                        }
                        canvas.drawPath(rail, railFill)
                        canvas.drawRoundRect(RectF(3.5f, 3.5f, 20.5f, 20.5f), 4.8f, 4.8f, strokePaint)
                        canvas.drawLine(14.7f, 3.8f, 14.7f, 20.2f, strokePaint)
                    }
                    CockpitIcon.PLUS -> {
                        strokePaint.strokeWidth = strokeWidthDp * 1.12f
                        canvas.drawLine(12f, 5.5f, 12f, 18.5f, strokePaint)
                        canvas.drawLine(5.5f, 12f, 18.5f, 12f, strokePaint)
                    }
                    CockpitIcon.FILE_DIFF -> {
                        drawDuotoneRoundRect(canvas, RectF(4.5f, 3f, 19.5f, 21f), 4.6f)
                        canvas.drawLine(9.5f, 11.5f, 14.5f, 11.5f, strokePaint)
                        canvas.drawLine(12f, 9f, 12f, 14f, strokePaint)
                        canvas.drawLine(9.5f, 16.8f, 14.5f, 16.8f, strokePaint)
                    }
                    CockpitIcon.FILE_TEXT -> {
                        // Exact Desktop `ICON_FILE_TEXT`
                        drawDuotoneRoundRect(canvas, RectF(4.5f, 3f, 19.5f, 21f), 4.4f)
                        canvas.drawLine(8.5f, 9f, 15.5f, 9f, strokePaint)
                        canvas.drawLine(8.5f, 13f, 15.5f, 13f, strokePaint)
                        canvas.drawLine(8.5f, 16.8f, 12.7f, 16.8f, strokePaint)
                    }
                    CockpitIcon.DOWNLOAD -> {
                        // Exact Desktop `ICON_DOWNLOAD`
                        val tray = Path().apply {
                            moveTo(4f, 15.2f)
                            lineTo(4f, 16.8f)
                            quadTo(4f, 20.5f, 7.7f, 20.5f)
                            lineTo(16.3f, 20.5f)
                            quadTo(20f, 20.5f, 20f, 16.8f)
                            lineTo(20f, 15.2f)
                        }
                        canvas.drawPath(tray, duotonePaint)
                        canvas.drawPath(tray, strokePaint)
                        canvas.drawLine(12f, 4f, 12f, 15.2f, strokePaint)
                        val arr = Path().apply {
                            moveTo(7.8f, 11.4f)
                            lineTo(12f, 15.6f)
                            lineTo(16.2f, 11.4f)
                        }
                        canvas.drawPath(arr, strokePaint)
                    }
                    CockpitIcon.SHARE -> {
                        val tray = Path().apply {
                            moveTo(4f, 14.8f)
                            lineTo(4f, 16.8f)
                            quadTo(4f, 20.5f, 7.7f, 20.5f)
                            lineTo(16.3f, 20.5f)
                            quadTo(20f, 20.5f, 20f, 16.8f)
                            lineTo(20f, 14.8f)
                        }
                        canvas.drawPath(tray, duotonePaint)
                        canvas.drawPath(tray, strokePaint)
                        canvas.drawLine(12f, 15f, 12f, 4.2f, strokePaint)
                        val arr = Path().apply {
                            moveTo(8f, 8.2f)
                            lineTo(12f, 4.2f)
                            lineTo(16f, 8.2f)
                        }
                        canvas.drawPath(arr, strokePaint)
                    }
                    CockpitIcon.EXTERNAL_LINK -> {
                        val box = Path().apply {
                            moveTo(18.5f, 13.5f)
                            lineTo(18.5f, 16.2f)
                            quadTo(18.5f, 20.5f, 14.2f, 20.5f)
                            lineTo(8.3f, 20.5f)
                            quadTo(4f, 20.5f, 4f, 16.2f)
                            lineTo(4f, 10.3f)
                            quadTo(4f, 6f, 8.3f, 6f)
                            lineTo(11f, 6f)
                        }
                        canvas.drawPath(box, duotonePaint)
                        canvas.drawPath(box, strokePaint)
                        val arr = Path().apply {
                            moveTo(14.5f, 4f)
                            lineTo(19.5f, 4f)
                            lineTo(19.5f, 9f)
                        }
                        canvas.drawPath(arr, strokePaint)
                        canvas.drawLine(11f, 13f, 19.3f, 4.7f, strokePaint)
                    }
                    CockpitIcon.GLOBE -> {
                        canvas.drawCircle(12f, 12f, 8.75f, duotonePaint)
                        canvas.drawCircle(12f, 12f, 8.75f, strokePaint)
                        canvas.drawOval(RectF(8f, 3.25f, 16f, 20.75f), strokePaint)
                        canvas.drawLine(3.6f, 12f, 20.4f, 12f, strokePaint)
                    }
                    CockpitIcon.PAPERCLIP -> {
                        val p = Path().apply {
                            moveTo(19.2f, 11.4f)
                            lineTo(11.6f, 19.0f)
                            quadTo(8.0f, 22.4f, 4.4f, 18.8f)
                            quadTo(1.2f, 15.2f, 4.4f, 11.8f)
                            lineTo(12.6f, 3.6f)
                            quadTo(15.2f, 1.2f, 17.6f, 3.6f)
                            quadTo(20.0f, 6.0f, 17.6f, 8.4f)
                            lineTo(9.7f, 16.3f)
                            quadTo(8.3f, 17.5f, 7.2f, 16.3f)
                            quadTo(6.1f, 15.1f, 7.3f, 13.9f)
                            lineTo(14.3f, 6.9f)
                        }
                        canvas.drawPath(p, strokePaint)
                    }
                    CockpitIcon.SHIELD_CHECK -> {
                        val p = Path().apply {
                            moveTo(12f, 3.2f)
                            lineTo(19.6f, 6.2f)
                            lineTo(19.6f, 12.2f)
                            quadTo(19.6f, 17.8f, 12f, 21.4f)
                            quadTo(4.4f, 17.8f, 4.4f, 12.2f)
                            lineTo(4.4f, 6.2f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                        val chk = Path().apply {
                            moveTo(8.8f, 12.3f)
                            lineTo(11f, 14.5f)
                            lineTo(15.3f, 10.1f)
                        }
                        canvas.drawPath(chk, strokePaint)
                    }
                    CockpitIcon.IMAGE -> {
                        drawDuotoneRoundRect(canvas, RectF(3.5f, 3.5f, 20.5f, 20.5f), 4.8f)
                        canvas.drawCircle(9.2f, 9.2f, 1.6f, fillPaint)
                        val hills = Path().apply {
                            moveTo(4.8f, 18.2f)
                            lineTo(10.8f, 12.2f)
                            lineTo(14.0f, 15.4f)
                            lineTo(16.6f, 12.8f)
                            lineTo(20.2f, 16.4f)
                        }
                        canvas.drawPath(hills, strokePaint)
                    }
                    CockpitIcon.STAR -> {
                        val p = Path().apply {
                            moveTo(12f, 3.2f)
                            lineTo(14.7f, 8.5f)
                            lineTo(20.5f, 9.4f)
                            lineTo(16.3f, 13.5f)
                            lineTo(17.3f, 19.3f)
                            lineTo(12f, 16.6f)
                            lineTo(6.7f, 19.3f)
                            lineTo(7.7f, 13.5f)
                            lineTo(3.5f, 9.4f)
                            lineTo(9.3f, 8.5f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                    }
                    CockpitIcon.TODO_CHECK -> {
                        drawDuotoneRoundRect(canvas, RectF(3.5f, 4.75f, 20.5f, 20.75f), 4.8f)
                        canvas.drawLine(8.5f, 2.8f, 8.5f, 5.0f, strokePaint)
                        canvas.drawLine(15.5f, 2.8f, 15.5f, 5.0f, strokePaint)
                        val chk = Path().apply {
                            moveTo(8.6f, 13.1f)
                            lineTo(10.95f, 15.45f)
                            lineTo(15.65f, 10.45f)
                        }
                        canvas.drawPath(chk, strokePaint)
                    }
                    CockpitIcon.CLOCK -> {
                        canvas.drawCircle(12f, 12f, 8.75f, duotonePaint)
                        canvas.drawCircle(12f, 12f, 8.75f, strokePaint)
                        val hands = Path().apply {
                            moveTo(12f, 7.5f)
                            lineTo(12f, 12.2f)
                            lineTo(15.2f, 14.2f)
                        }
                        canvas.drawPath(hands, strokePaint)
                    }
                    CockpitIcon.LAYERS -> {
                        val top = Path().apply {
                            moveTo(12f, 3.5f)
                            lineTo(20.5f, 8f)
                            lineTo(12f, 12.5f)
                            lineTo(3.5f, 8f)
                            close()
                        }
                        drawDuotonePath(canvas, top)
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
                        val p = Path().apply {
                            moveTo(14.2f, 4.3f)
                            lineTo(19.7f, 9.8f)
                            lineTo(16.7f, 13.4f)
                            lineTo(14.9f, 16.6f)
                            lineTo(7.4f, 9.1f)
                            lineTo(10.6f, 7.3f)
                            close()
                        }
                        drawDuotonePath(canvas, p)
                        canvas.drawLine(9.6f, 14.4f, 4.2f, 19.8f, strokePaint)
                    }
                }
                canvas.restore()
            }

            override fun setAlpha(alpha: Int) {
                strokePaint.alpha = alpha
                fillPaint.alpha = alpha
                duotonePaint.alpha = (alpha * 0.17f).toInt()
            }

            override fun setColorFilter(colorFilter: ColorFilter?) {
                strokePaint.colorFilter = colorFilter
                fillPaint.colorFilter = colorFilter
                duotonePaint.colorFilter = colorFilter
            }

            @Deprecated("Deprecated in Java")
            override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
        }
}
