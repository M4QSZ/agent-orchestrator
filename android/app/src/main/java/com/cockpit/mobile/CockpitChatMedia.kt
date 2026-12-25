package com.cockpit.mobile

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.view.Gravity
import android.view.View
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import java.net.HttpURLConnection
import org.json.JSONArray

/**
 * Componentes auxiliares del chat: bloques de código copiables, carga de imágenes
 * adjuntas en línea, hoja de uso/recursos y hoja de archivos modificados.
 */

internal fun CockpitActivity.buildCodeBlockView(lang: String, code: String): View {
    val box = column().apply { background = cardDrawable(CockpitTheme.codeBg, CockpitTheme.border, 10) }
    val header = row().apply { gravity = Gravity.CENTER_VERTICAL; setPadding(dp(12), dp(7), dp(8), dp(5)) }
    header.addView(
        text(lang.ifBlank { uiText("code", "código") }, 11, CockpitTheme.dim).apply { typeface = Typeface.MONOSPACE },
        LinearLayout.LayoutParams(0, -2, 1f),
    )
    val copyBtn = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(48)
        minimumWidth = dp(48)
        isFocusable = true
        contentDescription = uiText("Copy code", "Copiar código")
        setPadding(dp(8), dp(4), dp(8), dp(4))
        setOnClickListener {
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(ClipData.newPlainText("code", code))
            this@buildCodeBlockView.showNotice(uiText("Copied", "Copiado"))
        }
        addView(iconView(CockpitIcon.COPY, 12, CockpitTheme.ink), LinearLayout.LayoutParams(dp(12), dp(12)).apply { rightMargin = dp(4) })
        addView(text(uiText("Copy", "Copiar"), 11, CockpitTheme.ink))
    }
    header.addView(copyBtn)
    box.addView(header, LinearLayout.LayoutParams(-1, -2))

    val cleanLang = lang.trim().lowercase()
    val wrapLines = cleanLang.isEmpty() || cleanLang in setOf("text", "txt", "prompt", "md", "markdown", "plain")
    val codeTv = text(code, (chatReading.size - 2).coerceAtLeast(12), CockpitTheme.ink).apply {
        typeface = if (wrapLines) Typeface.DEFAULT else Typeface.MONOSPACE
        setPadding(dp(12), dp(4), dp(12), dp(12))
        setLineSpacing(dp(2).toFloat(), 1.2f)
        setTextIsSelectable(true)
    }
    if (wrapLines) {
        box.addView(codeTv, LinearLayout.LayoutParams(-1, -2))
    } else {
        val hScroll = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = true
            isFillViewport = true
        }
        hScroll.addView(codeTv, LinearLayout.LayoutParams(-2, -2))
        box.addView(hScroll, LinearLayout.LayoutParams(-1, -2))
    }
    return box
}

private val imgExtRegex = Regex(".*\\.(png|jpe?g|webp|gif|bmp)$", RegexOption.IGNORE_CASE)
private val imgUrlExtRegex = Regex(".*\\.(png|jpe?g|webp|gif|bmp)(\\?.*)?$", RegexOption.IGNORE_CASE)
private val mdImgRegex = Regex("!\\[[^\\]]*\\]\\(([^)]+)\\)")

private val attachmentBitmapCache = object : android.util.LruCache<String, android.graphics.Bitmap>(12 * 1024) {
    override fun sizeOf(key: String, value: android.graphics.Bitmap): Int =
        (value.allocationByteCount / 1024).coerceAtLeast(1)
}

private fun decodeSampledBitmap(bytes: ByteArray, maxEdgePx: Int = 1600): android.graphics.Bitmap? {
    val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
    android.graphics.BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    var sample = 1
    var w = bounds.outWidth
    var h = bounds.outHeight
    while (w > maxEdgePx || h > maxEdgePx) {
        w /= 2
        h /= 2
        sample *= 2
    }
    val opts = android.graphics.BitmapFactory.Options().apply { inSampleSize = sample }
    return android.graphics.BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)
}

internal fun extractImagePaths(
    text: String,
    attachments: JSONArray?,
    modifiedFiles: JSONArray? = null,
): List<String> {
    val out = linkedSetOf<String>()
    if (attachments != null) {
        for (i in 0 until attachments.length()) {
            val p = attachments.optString(i).trim()
            if (p.matches(imgExtRegex)) out.add(p)
        }
    }
    if (modifiedFiles != null) {
        for (i in 0 until modifiedFiles.length()) {
            val p = modifiedFiles.optJSONObject(i)?.optString("path").orEmpty().trim()
            if (p.matches(imgExtRegex)) out.add(p)
        }
    }
    for (m in mdImgRegex.findAll(text)) {
        val url = m.groupValues[1].trim()
        if (url.matches(imgUrlExtRegex)) out.add(url)
    }
    return out.toList()
}

internal fun formatFileSizeBytes(bytes: Long): String = when {
    bytes <= 0L -> ""
    bytes >= 1_048_576L -> String.format("%.1f MB", bytes / 1_048_576.0)
    bytes >= 1024L -> "${maxOf(1L, bytes / 1024L)} KB"
    else -> "$bytes B"
}

internal fun CockpitActivity.appendInlineImages(container: LinearLayout, paths: List<String>) {
    val n = node ?: return
    for (rawPath in paths.take(4)) {
        val imgView = ImageView(this).apply {
            adjustViewBounds = true
            scaleType = ImageView.ScaleType.FIT_CENTER
            background = cardDrawable(CockpitTheme.codeBg, CockpitTheme.border, 10)
            setPadding(dp(2), dp(2), dp(2), dp(2))
        }
        container.addView(imgView, LinearLayout.LayoutParams(-1, dp(200)).apply { topMargin = dp(8) })
        val cacheKey = "${n.url}|$rawPath"
        val bindBitmap: (android.graphics.Bitmap?) -> Unit = { bmp ->
            if (bmp != null && !isDestroyed) {
                imgView.setImageBitmap(bmp)
                imgView.layoutParams = LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) }
                imgView.contentDescription = uiText("Open attached image", "Abrir imagen adjunta")
                imgView.isFocusable = true
                imgView.setOnClickListener {
                    val dlg = android.app.Dialog(this, android.R.style.Theme_Black_NoTitleBar_Fullscreen)
                    val full = ImageView(this).apply {
                        setBackgroundColor(Color.BLACK)
                        setImageBitmap(bmp)
                        scaleType = ImageView.ScaleType.FIT_CENTER
                        contentDescription = uiText("Close image", "Cerrar imagen")
                        isFocusable = true
                        setOnClickListener { dlg.dismiss() }
                    }
                    dlg.setContentView(full)
                    dlg.show()
                }
            } else {
                imgView.visibility = View.GONE
            }
        }
        val cached = attachmentBitmapCache.get(cacheKey)
        if (cached != null && !cached.isRecycled) {
            bindBitmap(cached)
            continue
        }
        mediaWorker.execute {
            val bmp = runCatching {
                val encoded = java.net.URLEncoder.encode(rawPath, "UTF-8")
                val attPath = "/v1/attachment?path=$encoded"
                val candidates = listOf(activeEndpoint, n.url, n.remoteUrl)
                    .map { it.trim().trimEnd('/') }
                    .filter { it.isNotBlank() }
                    .distinct()
                var bytes: ByteArray? = null
                for (base in candidates) {
                    bytes = runCatching {
                        if (n.hasMeshE2ee) {
                            val meshRes = callMeshRaw(base, n, "GET", attPath, null, connectMs = 5_000)
                            if (meshRes.status == 200 && !meshRes.bodyB64.isNullOrBlank()) {
                                MeshCrypto.decodeB64Url(meshRes.bodyB64)
                            } else null
                        } else {
                            val conn = (java.net.URL("$base$attPath").openConnection() as HttpURLConnection)
                            try {
                                conn.connectTimeout = 5_000
                                conn.readTimeout = 18_000
                                conn.instanceFollowRedirects = false
                                conn.setRequestProperty("Authorization", "Bearer ${n.token}")
                                if (conn.responseCode == 200) conn.inputStream.use { it.readBytes() } else null
                            } finally {
                                conn.disconnect()
                            }
                        }
                    }.getOrNull()
                    if (bytes != null) break
                }
                if (bytes != null) {
                    decodeSampledBitmap(bytes)?.also { decoded ->
                        attachmentBitmapCache.put(cacheKey, decoded)
                    }
                } else null
            }.getOrNull()
            ui.post { bindBitmap(bmp) }
        }
    }
}

internal fun CockpitActivity.showUsageDialog() {
    val usage = snapshot.optJSONArray("usage") ?: JSONArray()
    val resLine = snapshot.optString("resources").takeIf { it.isNotBlank() }
    showSheet(uiText("Usage and resources", "Uso y recursos"), resLine) { dialog, body ->
        if (usage.length() == 0) {
            body.addView(text(uiText("No usage data available yet.", "Sin métricas de uso disponibles todavía."), 14, CockpitTheme.muted).apply {
                setPadding(dp(4), dp(8), dp(4), dp(12))
            })
        } else {
            for (i in 0 until usage.length()) {
                val line = usage.optString(i).trim()
                if (line.isBlank()) continue
                val cardBox = text(line, 13, CockpitTheme.ink).apply {
                    background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
                    setPadding(dp(12), dp(10), dp(12), dp(10))
                    setLineSpacing(dp(2).toFloat(), 1.15f)
                    setTextIsSelectable(true)
                }
                body.addView(cardBox, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
            }
        }
        val closeAction = pillButton(uiText("Close", "Cerrar"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 14, bold = true) { dialog.dismiss() }.apply {
            minHeight = dp(46)
            background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12)
        }
        body.addView(closeAction, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6) })
    }
}

internal fun CockpitActivity.showActiveModifiedFilesSheet() {
    val thread = threads().find { it.optString("id") == selected }
    val projectPath = thread?.optString("project_path").orEmpty()
    val turns = thread?.optJSONArray("turns")
    val fallbackFiles = LinkedHashMap<String, Pair<String, String?>>()
    if (turns != null) {
        for (i in 0 until turns.length()) {
            val arr = turns.optJSONObject(i)?.optJSONArray("modified_files") ?: continue
            for (j in 0 until arr.length()) {
                val f = arr.optJSONObject(j) ?: continue
                val p = f.optString("path")
                val sum = f.optString("summary").takeUnless { it.isBlank() || it == "null" }
                if (p.isNotBlank()) fallbackFiles[p] = f.optString("name").ifBlank { p } to sum
            }
        }
    }
    val targetNode = node
    showSheet(uiText("Diff and files", "Diff y archivos"), uiText("Loading live changes from your PC…", "Cargando cambios en vivo desde tu PC…")) { dialog, body ->
        val contentHost = column()
        body.addView(contentHost, LinearLayout.LayoutParams(-1, -2))
        val loadingLabel = text(uiText("Checking /v1/diff…", "Consultando /v1/diff…"), 12, CockpitTheme.muted).apply {
            setPadding(dp(4), dp(8), dp(4), dp(8))
        }
        contentHost.addView(loadingLabel)

        fun renderFallback() {
            contentHost.removeAllViews()
            if (fallbackFiles.isEmpty()) {
                contentHost.addView(text(uiText("No modified files yet.", "Sin archivos modificados todavía."), 13, CockpitTheme.muted).apply {
                    setPadding(dp(4), dp(8), dp(4), dp(12))
                })
                return
            }
            for ((path, meta) in fallbackFiles) {
                val (name, summary) = meta
                val sub = if (summary != null) "$path\n$summary" else path
                val rowCard = sheetOptionCard(title = name, subtitle = sub, leadingIcon = CockpitIcon.FILE_DIFF) {
                    val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                    cm.setPrimaryClip(ClipData.newPlainText("path", path))
                    this@showActiveModifiedFilesSheet.showNotice(uiText("Path copied", "Ruta copiada"))
                }
                contentHost.addView(rowCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
            }
        }

        if (targetNode == null) {
            renderFallback()
            return@showSheet
        }

        worker.execute {
            val encodedProj = java.net.URLEncoder.encode(projectPath, "UTF-8")
            val pathQuery = if (projectPath.isNotBlank()) "/v1/diff?project=$encodedProj" else "/v1/diff"
            val res = runCatching { callNode(targetNode, pathQuery) }
            ui.post {
                if (isDestroyed) return@post
                res.onFailure { renderFallback() }.onSuccess { diffJson ->
                    val filesArr = diffJson.optJSONArray("files") ?: JSONArray()
                    val hunksArr = diffJson.optJSONArray("hunks") ?: JSONArray()
                    if (filesArr.length() == 0 && hunksArr.length() == 0) {
                        renderFallback()
                        return@onSuccess
                    }
                    contentHost.removeAllViews()
                    val branch = diffJson.optString("branch", "HEAD")
                    val adds = diffJson.optInt("total_additions", 0)
                    val dels = diffJson.optInt("total_deletions", 0)
                    contentHost.addView(
                        text((if (MobileLanguage.english) "Branch: $branch · +$adds / -$dels · Files: ${filesArr.length()}" else "Rama: $branch · +$adds / -$dels · ${filesArr.length()} archivo(s)"), 12, CockpitTheme.muted)
                            .apply { setPadding(dp(2), dp(2), dp(2), dp(8)) },
                    )
                    for (i in 0 until minOf(filesArr.length(), 30)) {
                        val f = filesArr.optJSONObject(i) ?: continue
                        val fPath = f.optString("path")
                        val sec = f.optString("section", "unstaged")
                        val fAdds = f.optInt("additions", 0)
                        val fDels = f.optInt("deletions", 0)
                        val rowCard = sheetOptionCard(
                            title = fPath.substringAfterLast('/'),
                            subtitle = "[$sec] $fPath  (+$fAdds / -$fDels)",
                            leadingIcon = CockpitIcon.FILE_DIFF,
                        ) {
                            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                            cm.setPrimaryClip(ClipData.newPlainText("path", fPath))
                            this@showActiveModifiedFilesSheet.showNotice((if (MobileLanguage.english) "Path copied: $fPath" else "Ruta copiada: $fPath"))
                        }
                        contentHost.addView(rowCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })
                    }
                    if (hunksArr.length() > 0) {
                        contentHost.addView(
                            text(uiText("Preview changes", "Vista previa de cambios (hunks)"), 12, CockpitTheme.ink, bold = true)
                                .apply { setPadding(dp(2), dp(10), dp(2), dp(6)) },
                        )
                    }
                    for (i in 0 until minOf(hunksArr.length(), 10)) {
                        val h = hunksArr.optJSONObject(i) ?: continue
                        val hFile = h.optString("file")
                        val hHeader = h.optString("header")
                        val lines = h.optJSONArray("body_lines") ?: JSONArray()
                        val card = column().apply {
                            setPadding(dp(10), dp(8), dp(10), dp(8))
                            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 10)
                        }
                        card.addView(text("$hFile · $hHeader", 11, CockpitTheme.diffHeader, bold = true))
                        for (l in 0 until minOf(lines.length(), 22)) {
                            val ln = lines.optString(l)
                            val col = when {
                                ln.startsWith("+") -> CockpitTheme.connectedGreen
                                ln.startsWith("-") -> CockpitTheme.dangerRed
                                else -> CockpitTheme.muted
                            }
                            card.addView(
                                text(ln, 10, col).apply {
                                    typeface = Typeface.MONOSPACE
                                },
                            )
                        }
                        contentHost.addView(card, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
                    }
                    val reviewBtn = pillButton(uiText("Request review in chat", "Pedir revisión en el chat"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 13, bold = true) {
                        input.setText(uiText(
                            "Review the current diff on `$branch` (+$adds/-$dels) and flag any risks before I commit.",
                            "Revisa el diff actual en `$branch` (+$adds/-$dels) y dime si hay algún riesgo antes de hacer commit."
                        ))
                        dialog.dismiss()
                    }
                    contentHost.addView(reviewBtn, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6) })
                }
            }
        }
    }
}
