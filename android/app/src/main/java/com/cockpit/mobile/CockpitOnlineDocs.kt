package com.cockpit.mobile

import android.annotation.SuppressLint
import android.app.Dialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.net.Uri
import android.os.Bundle
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.ProgressBar
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.net.URLEncoder

/**
 * Online document cards (Google Docs/Sheets/Slides/Drive, Figma, Notion, Canva,
 * OneDrive/Office, GitHub, PDFs), in-app Chrome Custom Tabs / WebView preview,
 * and authenticated PC local file viewer (`/v1/file?path=...`).
 */
internal data class OnlineDocLink(
    val url: String,
    val label: String,
    val service: String,
    val badge: String,
    val badgeColor: Int,
    val host: String,
    val embedUrl: String?,
)

private val mdLinkScanRegex = Regex("(!?)\\[([^\\]]{1,160})\\]\\((https?://[^)\\s]+)\\)")
private val bareUrlScanRegex = Regex("https?://[^\\s<>()\"'`]+")
private val imgUrlSkipRegex = Regex(".*\\.(png|jpe?g|webp|gif|bmp|avif|heic)(\\?.*)?$", RegexOption.IGNORE_CASE)

internal fun classifyOnlineDocUrl(rawUrl: String, explicitLabel: String? = null): OnlineDocLink? {
    val cleanUrl = rawUrl.trim().trimEnd('.', ',', ';', ':', '!', '?', ')', ']')
    if (!cleanUrl.startsWith("https://") && !cleanUrl.startsWith("http://")) return null
    if (cleanUrl.matches(imgUrlSkipRegex)) return null
    val uri = runCatching { URI(cleanUrl) }.getOrNull() ?: return null
    val host = (uri.host ?: return null).lowercase().removePrefix("www.")
    val path = (uri.path ?: "").lowercase()
    val origPath = uri.path ?: ""

    fun googleId(prefix: String): String? {
        val re = Regex("/$prefix/d/([A-Za-z0-9_-]{8,})")
        return re.find(origPath)?.groupValues?.getOrNull(1)
    }

    val (service, badge, color, embed) = when {
        host == "docs.google.com" && path.contains("/document/") -> {
            val id = googleId("document")
            Quad("Google Docs", "DOC", 0xFF4285F4.toInt(), id?.let { "https://docs.google.com/document/d/$it/preview" })
        }
        host == "docs.google.com" && path.contains("/spreadsheets/") -> {
            val id = googleId("spreadsheets")
            Quad("Google Sheets", "XLS", 0xFF0F9D58.toInt(), id?.let { "https://docs.google.com/spreadsheets/d/$it/preview" })
        }
        host == "docs.google.com" && path.contains("/presentation/") -> {
            val id = googleId("presentation")
            Quad("Google Slides", "PPT", 0xFFF4B400.toInt(), id?.let { "https://docs.google.com/presentation/d/$it/preview" })
        }
        host == "docs.google.com" && path.contains("/forms/") ->
            Quad("Google Forms", "FRM", 0xFF7248B9.toInt(), null)
        host == "drive.google.com" -> {
            val id = Regex("/file/d/([A-Za-z0-9_-]{8,})").find(origPath)?.groupValues?.getOrNull(1)
            Quad("Google Drive", "DRV", 0xFF1FA463.toInt(), id?.let { "https://drive.google.com/file/d/$it/preview" })
        }
        host == "figma.com" || host.endsWith(".figma.com") ->
            Quad("Figma", "FIG", 0xFFA259FF.toInt(), "https://www.figma.com/embed?embed_host=cockpit&url=${URLEncoder.encode(cleanUrl, "UTF-8")}")
        host == "notion.so" || host.endsWith(".notion.site") ->
            Quad("Notion", "NOT", CockpitTheme.ink, null)
        host == "canva.com" || host.endsWith(".canva.com") ->
            Quad("Canva", "CNV", 0xFF00C4CC.toInt(), null)
        host == "onedrive.live.com" || host == "1drv.ms" || host.endsWith(".sharepoint.com") || host.endsWith(".office.com") || host.endsWith(".live.com") ->
            Quad("Microsoft 365", "DOC", 0xFF0078D4.toInt(), null)
        host == "dropbox.com" || host.endsWith(".dropbox.com") ->
            Quad("Dropbox", "DBX", 0xFF0061FF.toInt(), null)
        host == "github.com" || host == "gitlab.com" ->
            Quad(if (host.startsWith("github")) "GitHub" else "GitLab", "GIT", CockpitTheme.ink, null)
        path.endsWith(".pdf") ->
            Quad("PDF", "PDF", 0xFFE5484D.toInt(), null)
        else ->
            Quad(uiText("Web link", "Enlace web"), "WEB", CockpitTheme.accent, null)
    }

    val fallbackTitle = origPath
        .trimEnd('/')
        .substringAfterLast('/')
        .takeIf { it.isNotBlank() && it.length > 2 && !it.equals("edit", true) && !it.equals("view", true) }
        ?.let { runCatching { java.net.URLDecoder.decode(it, "UTF-8") }.getOrDefault(it) }
        ?: host

    val cleanLabel = explicitLabel
        ?.trim()
        ?.takeIf { it.isNotBlank() && !it.equals(cleanUrl, ignoreCase = true) }
        ?: if (service != uiText("Web link", "Enlace web") && fallbackTitle == host) service else fallbackTitle

    return OnlineDocLink(
        url = cleanUrl,
        label = cleanLabel.take(72),
        service = service,
        badge = badge,
        badgeColor = color,
        host = host,
        embedUrl = embed,
    )
}

private data class Quad<A, B, C, D>(val first: A, val second: B, val third: C, val fourth: D)

internal fun extractOnlineDocLinks(text: String): List<OnlineDocLink> {
    if (!text.contains("http://") && !text.contains("https://")) return emptyList()
    val byUrl = LinkedHashMap<String, OnlineDocLink>()

    for (m in mdLinkScanRegex.findAll(text)) {
        if (m.groupValues[1] == "!") continue // markdown image
        val label = m.groupValues[2].trim()
        val url = m.groupValues[3].trim()
        classifyOnlineDocUrl(url, label)?.let { doc ->
            byUrl.putIfAbsent(doc.url, doc)
        }
    }
    for (m in bareUrlScanRegex.findAll(text)) {
        val url = m.value.trim().trimEnd('.', ',', ';', ':', '!', '?', ')', ']')
        if (byUrl.containsKey(url)) continue
        classifyOnlineDocUrl(url, null)?.let { doc ->
            byUrl.putIfAbsent(doc.url, doc)
        }
    }
    // Prefer cloud/doc services first, cap at 5 cards per turn.
    return byUrl.values
        .sortedBy { if (it.badge == "WEB") 1 else 0 }
        .take(5)
}

internal fun CockpitActivity.handleChatLinkClick(url: String) {
    val trimmed = url.trim()
    if (trimmed.startsWith("file://", ignoreCase = true)) {
        val localPath = runCatching {
            val u = URI(trimmed)
            var p = u.path.orEmpty()
            // Windows file:///C:/... -> C:/...
            if (p.length >= 3 && p[0] == '/' && p[2] == ':') p = p.substring(1)
            p
        }.getOrDefault(trimmed.removePrefix("file:///").removePrefix("file://"))
        if (localPath.isNotBlank()) {
            openRemoteFile(localPath, localPath.substringAfterLast('/').substringAfterLast('\\'))
        }
        return
    }
    openOnlineDocumentUrl(trimmed)
}

/**
 * Opens an online document (Google Docs/Sheets/Slides/Drive, Figma, Notion, etc.)
 * via Chrome Custom Tabs (sharing Chrome's real Google account cookies) with automatic
 * fallback to native app or default browser.
 */
internal fun CockpitActivity.openOnlineDocumentUrl(url: String) {
    val parsed = runCatching { Uri.parse(url) }.getOrNull() ?: return
    val customTabIntent = Intent(Intent.ACTION_VIEW, parsed).apply {
        val extras = Bundle()
        extras.putBinder("android.support.customtabs.extra.SESSION", null)
        putExtras(extras)
        putExtra("android.support.customtabs.extra.TOOLBAR_COLOR", CockpitTheme.bg)
        putExtra("android.support.customtabs.extra.TITLE_VISIBILITY", 1)
        putExtra("android.support.customtabs.extra.SHARE_MENU_ITEM", true)
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    runCatching { startActivity(customTabIntent) }.onFailure {
        runCatching {
            startActivity(Intent(Intent.ACTION_VIEW, parsed).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }.onFailure {
            showNotice(uiText("Could not open link", "No se pudo abrir el enlace"))
        }
    }
}

internal fun CockpitActivity.shareTextContent(text: String, subject: String? = null) {
    val send = Intent(Intent.ACTION_SEND).apply {
        type = "text/plain"
        putExtra(Intent.EXTRA_TEXT, text)
        if (!subject.isNullOrBlank()) putExtra(Intent.EXTRA_SUBJECT, subject)
    }
    runCatching {
        startActivity(Intent.createChooser(send, uiText("Share", "Compartir")))
    }.onFailure {
        showNotice(uiText("No app available to share", "No hay app disponible para compartir"))
    }
}

internal fun CockpitActivity.appendOnlineDocCards(container: LinearLayout, links: List<OnlineDocLink>) {
    if (links.isEmpty()) return
    for (doc in links) {
        val card = row().apply {
            gravity = Gravity.CENTER_VERTICAL
            background = liquidGlassSurface(
                CockpitTheme.card,
                radiusDp = 14,
                borderColor = CockpitTheme.border,
                isFloatingPanel = false,
            )
            setPadding(dp(10), dp(9), dp(6), dp(9))
            isFocusable = true
            setOnClickListener { openOnlineDocumentUrl(doc.url) }
        }
        val badgeFill = CockpitTheme.blend(CockpitTheme.card, doc.badgeColor, if (CockpitTheme.isDark) 0.22f else 0.14f)
        val badgeStroke = CockpitTheme.blend(CockpitTheme.border, doc.badgeColor, 0.45f)
        val badgeView = text(doc.badge, 10, if (CockpitTheme.monochromeAccent) CockpitTheme.ink else doc.badgeColor, bold = true).apply {
            gravity = Gravity.CENTER
            background = cardDrawable(badgeFill, badgeStroke, 9)
        }
        card.addView(badgeView, LinearLayout.LayoutParams(dp(38), dp(32)).apply { rightMargin = dp(10) })

        val info = column()
        info.addView(text(doc.label, 13, CockpitTheme.ink, bold = true).apply {
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        })
        info.addView(text("${doc.service} · ${doc.host}", 11, CockpitTheme.muted).apply {
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        })
        card.addView(info, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(4) })

        if (doc.embedUrl != null) {
            val previewBtn = android.widget.ImageButton(this).apply {
                setImageDrawable(CockpitIcons.drawable(CockpitIcon.GLOBE, dp(16), CockpitTheme.muted))
                background = null
                contentDescription = uiText("In-app preview", "Vista previa en la app")
                setOnClickListener { openOnlineDocWebPreview(doc) }
            }
            card.addView(previewBtn, LinearLayout.LayoutParams(dp(36), dp(36)))
        }

        val shareBtn = android.widget.ImageButton(this).apply {
            setImageDrawable(CockpitIcons.drawable(CockpitIcon.SHARE, dp(15), CockpitTheme.muted))
            background = null
            contentDescription = uiText("Share link", "Compartir enlace")
            setOnClickListener { shareTextContent(doc.url, doc.label) }
        }
        card.addView(shareBtn, LinearLayout.LayoutParams(dp(36), dp(36)))

        val openBtn = android.widget.ImageButton(this).apply {
            setImageDrawable(CockpitIcons.drawable(CockpitIcon.EXTERNAL_LINK, dp(15), CockpitTheme.ink))
            background = null
            contentDescription = uiText("Open document", "Abrir documento")
            setOnClickListener { openOnlineDocumentUrl(doc.url) }
        }
        card.addView(openBtn, LinearLayout.LayoutParams(dp(36), dp(36)))

        container.addView(card, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(7) })
    }
}

@SuppressLint("SetJavaScriptEnabled")
internal fun CockpitActivity.openOnlineDocWebPreview(doc: OnlineDocLink) {
    val dialog = Dialog(this, android.R.style.Theme_Material_NoActionBar)
    dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)

    val root = column().apply { setBackgroundColor(CockpitTheme.bg) }
    val bar = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        setBackgroundColor(CockpitTheme.sidebarBg)
        setPadding(dp(12), dp(10), dp(8), dp(10))
    }
    val titleCol = column()
    titleCol.addView(text(doc.label, 14, CockpitTheme.ink, bold = true).apply {
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    })
    titleCol.addView(text("${doc.service} · ${doc.host}", 11, CockpitTheme.muted).apply {
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    })
    bar.addView(titleCol, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })

    val extBtn = android.widget.ImageButton(this).apply {
        setImageDrawable(CockpitIcons.drawable(CockpitIcon.EXTERNAL_LINK, dp(17), CockpitTheme.ink))
        background = null
        contentDescription = uiText("Open in browser or app", "Abrir en navegador o app")
        setOnClickListener {
            dialog.dismiss()
            openOnlineDocumentUrl(doc.url)
        }
    }
    bar.addView(extBtn, LinearLayout.LayoutParams(dp(40), dp(40)))

    val copyBtn = android.widget.ImageButton(this).apply {
        setImageDrawable(CockpitIcons.drawable(CockpitIcon.COPY, dp(16), CockpitTheme.muted))
        background = null
        contentDescription = uiText("Copy link", "Copiar enlace")
        setOnClickListener {
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(ClipData.newPlainText("url", doc.url))
            showNotice(uiText("Link copied", "Enlace copiado"))
        }
    }
    bar.addView(copyBtn, LinearLayout.LayoutParams(dp(40), dp(40)))

    val closeBtn = android.widget.ImageButton(this).apply {
        setImageDrawable(CockpitIcons.drawable(CockpitIcon.CLOSE, dp(17), CockpitTheme.ink))
        background = null
        contentDescription = uiText("Close", "Cerrar")
        setOnClickListener { dialog.dismiss() }
    }
    bar.addView(closeBtn, LinearLayout.LayoutParams(dp(40), dp(40)))
    root.addView(bar, LinearLayout.LayoutParams(-1, -2))

    val progress = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
        max = 100
        visibility = View.VISIBLE
    }
    root.addView(progress, LinearLayout.LayoutParams(-1, dp(3)))

    val webView = WebView(this).apply {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        settings.loadWithOverviewMode = true
        settings.useWideViewPort = true
        settings.builtInZoomControls = true
        settings.displayZoomControls = false
        CookieManager.getInstance().setAcceptCookie(true)
        CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
        webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                progress.progress = newProgress
                progress.visibility = if (newProgress >= 100) View.GONE else View.VISIBLE
            }
        }
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView?, request: WebResourceRequest?): Boolean {
                val scheme = request?.url?.scheme?.lowercase()
                return scheme != "https" && scheme != "http"
            }
        }
        loadUrl(doc.embedUrl ?: doc.url)
    }
    root.addView(webView, LinearLayout.LayoutParams(-1, 0, 1f))
    dialog.setOnDismissListener {
        runCatching {
            webView.stopLoading()
            webView.destroy()
        }
    }
    dialog.setContentView(root)
    dialog.window?.apply {
        setBackgroundDrawable(ColorDrawable(CockpitTheme.bg))
        setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
    }
    dialog.show()
}

internal data class FetchedRemoteFile(val bytes: ByteArray, val contentType: String)

internal fun CockpitActivity.fetchRemoteFileBytes(target: Node, rawPath: String): FetchedRemoteFile? {
    val encoded = URLEncoder.encode(rawPath, "UTF-8")
    val endpointPath = "/v1/file?path=$encoded"
    val candidates = listOf(activeEndpoint, target.url, target.remoteUrl)
        .map { it.trim().trimEnd('/') }
        .filter { it.isNotBlank() }
        .distinct()
    for (base in candidates) {
        val hit = runCatching {
            if (target.hasMeshE2ee) {
                val res = callMeshRaw(base, target, "GET", endpointPath, null, connectMs = 6_000)
                if (res.status == 200) {
                    val data = when {
                        !res.bodyB64.isNullOrBlank() -> MeshCrypto.decodeB64Url(res.bodyB64)
                        res.body != null -> res.body.toByteArray(Charsets.UTF_8)
                        else -> null
                    }
                    data?.let { FetchedRemoteFile(it, res.contentType) }
                } else null
            } else {
                val conn = (URL("$base$endpointPath").openConnection() as HttpURLConnection)
                try {
                    conn.connectTimeout = 6_000
                    conn.readTimeout = 25_000
                    conn.instanceFollowRedirects = false
                    conn.setRequestProperty("Authorization", "Bearer ${target.token}")
                    if (conn.responseCode == 200) {
                        val ct = conn.contentType ?: "application/octet-stream"
                        FetchedRemoteFile(conn.inputStream.use { it.readBytes() }, ct)
                    } else null
                } finally {
                    conn.disconnect()
                }
            }
        }.getOrNull()
        if (hit != null) return hit
    }
    return null
}

/**
 * Fetches an allowlisted local PC document via `/v1/file?path=...`:
 * - Text / Markdown / Code / JSON / CSV -> instant Liquid Glass preview sheet with Copy + Share.
 * - PDF / DOCX / XLSX / PPTX / ZIP -> opens in native phone viewer or Android Sharesheet.
 */
internal fun CockpitActivity.openRemoteFile(rawPath: String, displayName: String? = null) {
    val target = node
    if (target == null) {
        showNotice(uiText("Connect to your PC to open this file", "Conecta tu PC para abrir este archivo"))
        return
    }
    val fileName = displayName?.takeIf { it.isNotBlank() }
        ?: rawPath.substringAfterLast('/').substringAfterLast('\\').ifBlank { "document" }
    showNotice(uiText("Opening $fileName…", "Abriendo $fileName…"))

    mediaWorker.execute {
        val fetched = runCatching { fetchRemoteFileBytes(target, rawPath) }.getOrNull()
        ui.post {
            if (isDestroyed) return@post
            if (fetched == null) {
                showNotice(uiText("File unavailable or outside allowed workspace", "Archivo no disponible o fuera del workspace"))
                return@post
            }
            val ext = fileName.substringAfterLast('.', "").lowercase()
            val ct = fetched.contentType.lowercase()
            val isTextDoc = (ct.startsWith("text/") || ct.contains("json") || ct.contains("xml") ||
                ext in setOf("md", "markdown", "txt", "json", "csv", "yaml", "yml", "toml", "rs", "kt", "swift", "ts", "tsx", "js", "jsx", "py", "go", "c", "cpp", "h", "sh", "ps1", "sql", "css", "html", "htm", "log")) &&
                fetched.bytes.size <= 512 * 1024

            if (isTextDoc) {
                val textBody = String(fetched.bytes, Charsets.UTF_8)
                val isMarkdown = ext == "md" || ext == "markdown"
                showSheet(fileName, "$rawPath · ${formatFileSizeBytes(fetched.bytes.size.toLong())}") { dialog, body ->
                    val actionRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
                    actionRow.addView(
                        iconPillButton(CockpitIcon.COPY, uiText("Copy", "Copiar"), CockpitTheme.ink, CockpitTheme.elevated, CockpitTheme.border, 13, bold = true) {
                            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                            cm.setPrimaryClip(ClipData.newPlainText(fileName, textBody))
                            showNotice(uiText("Copied", "Copiado"))
                        },
                        LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) },
                    )
                    actionRow.addView(
                        iconPillButton(CockpitIcon.SHARE, uiText("Share", "Compartir"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 13, bold = true) {
                            val (_, uri) = CockpitShareProvider.stageSharedFile(this@openRemoteFile, fileName, fetched.bytes)
                            val mime = CockpitShareProvider.mimeForExtension(ext)
                            val send = Intent(Intent.ACTION_SEND).apply {
                                type = mime
                                putExtra(Intent.EXTRA_STREAM, uri)
                                putExtra(Intent.EXTRA_SUBJECT, fileName)
                                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                            }
                            runCatching { startActivity(Intent.createChooser(send, uiText("Share file", "Compartir archivo"))) }
                        },
                        LinearLayout.LayoutParams(0, -2, 1f),
                    )
                    body.addView(actionRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

                    val contentCard = text("", 12, CockpitTheme.ink).apply {
                        text = if (isMarkdown) LanDiscovery.formatMarkdown(textBody) { handleChatLinkClick(it) } else textBody
                        if (!isMarkdown) typeface = Typeface.MONOSPACE
                        background = cardDrawable(CockpitTheme.codeBg, CockpitTheme.border, 12)
                        setPadding(dp(12), dp(10), dp(12), dp(10))
                        setLineSpacing(dp(2).toFloat(), 1.22f)
                        setTextIsSelectable(true)
                        if (isMarkdown) {
                            movementMethod = android.text.method.LinkMovementMethod.getInstance()
                            highlightColor = Color.TRANSPARENT
                        }
                    }
                    body.addView(contentCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
                }
            } else {
                val (_, uri) = CockpitShareProvider.stageSharedFile(this, fileName, fetched.bytes)
                val mime = CockpitShareProvider.mimeForExtension(ext)
                val viewIntent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(uri, mime)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                runCatching {
                    startActivity(Intent.createChooser(viewIntent, uiText("Open $fileName", "Abrir $fileName")))
                }.onFailure {
                    val shareIntent = Intent(Intent.ACTION_SEND).apply {
                        type = mime
                        putExtra(Intent.EXTRA_STREAM, uri)
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                    runCatching { startActivity(Intent.createChooser(shareIntent, uiText("Share $fileName", "Compartir $fileName"))) }
                        .onFailure { showNotice(uiText("No app installed to open $fileName", "No hay app instalada para abrir $fileName")) }
                }
            }
        }
    }
}
