package com.cockpit.mobile

import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors
import org.json.JSONObject

/**
 * Auto-actualizador OTA directo contra GitHub Releases para Cockpit Android (sideload / pre-Play Store).
 * Consulta `releases/latest`, compara semver contra `versionName`, descarga `Cockpit-android.apk`
 * en streaming con progreso y abre el instalador nativo de Android en 1 toque.
 */
internal object CockpitUpdater {
    private const val RELEASES_LATEST_URL = "https://api.github.com/repos/M4QSZ/agent-orchestrator/releases/latest"
    private const val APK_ASSET_NAME = "Cockpit-android.apk"
    private const val PREF_DISMISSED_TAG = "ota_dismissed_tag"
    private const val PREF_LAST_CHECK_MS = "ota_last_check_ms"
    private const val AUTO_CHECK_INTERVAL_MS = 30L * 60L * 1000L // 30 min

    private val netExec = Executors.newSingleThreadExecutor()

    data class ReleaseInfo(
        val tag: String,
        val version: String,
        val apkUrl: String,
        val apkSizeBytes: Long,
        val htmlUrl: String,
    )

    @Volatile var availableRelease: ReleaseInfo? = null
    @Volatile var isDownloading: Boolean = false
    @Volatile var downloadPct: Int = 0
    @Volatile var pendingInstallApk: File? = null

    fun currentVersionName(context: Context): String {
        return runCatching {
            val pm = context.packageManager
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.getPackageInfo(context.packageName, android.content.pm.PackageManager.PackageInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                pm.getPackageInfo(context.packageName, 0)
            }
            info.versionName?.trim().orEmpty().ifBlank { "0.0.0" }
        }.getOrDefault("0.0.0")
    }

    fun isNewerVersion(remote: String, current: String): Boolean {
        val r = parseSemver(remote)
        val c = parseSemver(current)
        val n = maxOf(r.size, c.size)
        for (i in 0 until n) {
            val rv = r.getOrElse(i) { 0 }
            val cv = c.getOrElse(i) { 0 }
            if (rv != cv) return rv > cv
        }
        return false
    }

    private fun parseSemver(raw: String): List<Int> {
        val cleaned = raw.trim().removePrefix("v").removePrefix("V").substringBefore('-')
        return cleaned.split('.').map { it.filter(Char::isDigit).toIntOrNull() ?: 0 }
    }

    private fun showToast(context: Context, msg: String) {
        runCatching { Toast.makeText(context, msg, Toast.LENGTH_SHORT).show() }
    }

    fun checkForUpdate(activity: CockpitActivity, manual: Boolean = false) {
        val now = System.currentTimeMillis()
        if (!manual) {
            val last = activity.store.get(PREF_LAST_CHECK_MS)?.toLongOrNull() ?: 0L
            if (availableRelease == null && now - last < AUTO_CHECK_INTERVAL_MS) return
        } else {
            showToast(activity, uiText("Checking for updates…", "Buscando actualizaciones…"))
        }
        netExec.execute {
            val result = runCatching { fetchLatestRelease() }.getOrNull()
            activity.store.put(PREF_LAST_CHECK_MS, System.currentTimeMillis().toString())
            val current = currentVersionName(activity)
            if (result != null && isNewerVersion(result.version, current)) {
                val dismissed = activity.store.get(PREF_DISMISSED_TAG)
                availableRelease = result
                activity.ui.post {
                    if (manual || dismissed != result.tag) {
                        activity.renderUpdateBanner()
                    }
                    if (manual) {
                        showToast(
                            activity,
                            uiText(
                                "Update ${result.tag} available",
                                "Actualización ${result.tag} disponible",
                            ),
                        )
                    }
                }
            } else {
                availableRelease = null
                activity.ui.post {
                    activity.renderUpdateBanner()
                    if (manual) {
                        showToast(
                            activity,
                            if (result == null) {
                                uiText("Could not check updates right now", "No se pudo comprobar actualizaciones ahora")
                            } else {
                                uiText("Cockpit v$current is up to date", "Cockpit v$current está al día")
                            },
                        )
                    }
                }
            }
        }
    }

    private fun fetchLatestRelease(): ReleaseInfo? {
        val conn = (URL(RELEASES_LATEST_URL).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 8_000
            readTimeout = 10_000
            setRequestProperty("Accept", "application/vnd.github+json")
            setRequestProperty("User-Agent", "CockpitMobile-Android")
        }
        return try {
            if (conn.responseCode !in 200..299) return null
            val body = conn.inputStream.bufferedReader().use { it.readText() }
            val json = JSONObject(body)
            val tag = json.optString("tag_name").trim()
            if (tag.isEmpty()) return null
            val htmlUrl = json.optString("html_url").trim()
            val assets = json.optJSONArray("assets") ?: return null
            var apkUrl = ""
            var apkSize = 0L
            for (i in 0 until assets.length()) {
                val asset = assets.optJSONObject(i) ?: continue
                val name = asset.optString("name")
                if (name.equals(APK_ASSET_NAME, ignoreCase = true) || name.endsWith(".apk", ignoreCase = true)) {
                    apkUrl = asset.optString("browser_download_url").trim()
                    apkSize = asset.optLong("size", 0L)
                    if (name.equals(APK_ASSET_NAME, ignoreCase = true)) break
                }
            }
            if (apkUrl.isEmpty()) return null
            ReleaseInfo(
                tag = tag,
                version = tag.removePrefix("v").removePrefix("V"),
                apkUrl = apkUrl,
                apkSizeBytes = apkSize,
                htmlUrl = htmlUrl,
            )
        } finally {
            conn.disconnect()
        }
    }

    fun startDownloadAndInstall(activity: CockpitActivity, release: ReleaseInfo) {
        if (isDownloading) return
        isDownloading = true
        downloadPct = 0
        activity.ui.post { activity.renderUpdateBanner() }

        netExec.execute {
            val outFile = CockpitShareProvider.prepareApkFile(activity, "Cockpit-${release.tag}.apk")
            val ok = runCatching {
                downloadFile(release.apkUrl, outFile, release.apkSizeBytes) { pct ->
                    if (pct != downloadPct) {
                        downloadPct = pct
                        activity.ui.post { activity.renderUpdateBanner() }
                    }
                }
            }.isSuccess && outFile.isFile && outFile.length() > 100_000L

            isDownloading = false
            activity.ui.post {
                activity.renderUpdateBanner()
                if (!ok) {
                    runCatching { outFile.delete() }
                    showToast(activity, uiText("Download failed. Try again.", "Error al descargar. Intenta de nuevo."))
                } else {
                    launchApkInstaller(activity, outFile)
                }
            }
        }
    }

    private fun downloadFile(urlStr: String, dest: File, expectedSize: Long, onProgress: (Int) -> Unit) {
        var currentUrl = urlStr
        var redirects = 0
        while (redirects < 5) {
            val conn = (URL(currentUrl).openConnection() as HttpURLConnection).apply {
                instanceFollowRedirects = true
                connectTimeout = 12_000
                readTimeout = 30_000
                setRequestProperty("User-Agent", "CockpitMobile-Android")
            }
            val code = conn.responseCode
            if (code in 300..399) {
                val loc = conn.getHeaderField("Location")
                conn.disconnect()
                if (loc.isNullOrBlank()) throw IllegalStateException("Redirect without Location")
                currentUrl = loc
                redirects++
                continue
            }
            if (code !in 200..299) {
                conn.disconnect()
                throw IllegalStateException("HTTP $code")
            }
            val total = conn.contentLengthLong.takeIf { it > 0L } ?: expectedSize
            val tmp = File(dest.parentFile, "${dest.name}.part")
            try {
                conn.inputStream.use { input ->
                    FileOutputStream(tmp).use { out ->
                        val buf = ByteArray(16 * 1024)
                        var copied = 0L
                        while (true) {
                            val n = input.read(buf)
                            if (n <= 0) break
                            out.write(buf, 0, n)
                            copied += n
                            if (total > 0L) {
                                onProgress(((copied * 100L) / total).toInt().coerceIn(0, 100))
                            }
                        }
                        out.flush()
                    }
                }
                if (dest.exists()) dest.delete()
                if (!tmp.renameTo(dest)) {
                    tmp.copyTo(dest, overwrite = true)
                    tmp.delete()
                }
                onProgress(100)
                return
            } finally {
                conn.disconnect()
            }
        }
        throw IllegalStateException("Too many redirects")
    }

    fun launchApkInstaller(activity: CockpitActivity, apkFile: File) {
        if (!apkFile.isFile) return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !activity.packageManager.canRequestPackageInstalls()) {
            pendingInstallApk = apkFile
            showToast(
                activity,
                uiText(
                    "Allow installing apps from Cockpit, then come back",
                    "Permite instalar apps desde Cockpit y vuelve atrás",
                ),
            )
            runCatching {
                val permIntent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${activity.packageName}"),
                )
                activity.startActivity(permIntent)
            }
            return
        }
        pendingInstallApk = null
        val uri = CockpitShareProvider.contentUriForFile(activity, apkFile)
        val installIntent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching {
            activity.startActivity(installIntent)
        }.onFailure {
            showToast(activity, uiText("Could not open APK installer", "No se pudo abrir el instalador APK"))
        }
    }

    fun resumePendingInstallIfReady(activity: CockpitActivity) {
        val pending = pendingInstallApk ?: return
        if (!pending.isFile) {
            pendingInstallApk = null
            return
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O || activity.packageManager.canRequestPackageInstalls()) {
            launchApkInstaller(activity, pending)
        }
    }

    fun dismissBanner(activity: CockpitActivity) {
        availableRelease?.let { activity.store.put(PREF_DISMISSED_TAG, it.tag) }
        availableRelease = null
        activity.renderUpdateBanner()
    }
}

internal fun CockpitActivity.buildUpdateBanner(): View {
    val bannerRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = liquidGlassSurface(
            CockpitTheme.card,
            radiusDp = 20,
            borderColor = CockpitTheme.accentBorder,
            isFloatingPanel = true,
        )
        setPadding(dp(12), dp(8), dp(8), dp(8))
    }
    updateBannerLabel = text("", 12, CockpitTheme.ink, bold = true).apply {
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    }
    updateBannerBtn = text(uiText("Update", "Actualizar"), 12, CockpitTheme.primaryFg, bold = true).apply {
        background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 14)
        setPadding(dp(12), dp(6), dp(12), dp(6))
        setOnClickListener {
            val rel = CockpitUpdater.availableRelease ?: return@setOnClickListener
            CockpitUpdater.startDownloadAndInstall(this@buildUpdateBanner, rel)
        }
    }
    val closeBtn = iconCircleButton(CockpitIcon.CLOSE, CockpitTheme.muted, Color.TRANSPARENT, Color.TRANSPARENT) {
        CockpitUpdater.dismissBanner(this@buildUpdateBanner)
    }.apply {
        contentDescription = uiText("Dismiss update", "Ocultar actualización")
    }
    bannerRow.addView(iconView(CockpitIcon.DOWNLOAD, 14, CockpitTheme.primaryBg), LinearLayout.LayoutParams(dp(14), dp(14)).apply { rightMargin = dp(8) })
    bannerRow.addView(updateBannerLabel, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })
    bannerRow.addView(updateBannerBtn, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(4) })
    bannerRow.addView(closeBtn, LinearLayout.LayoutParams(dp(28), dp(28)))
    updateBanner = LiquidGlassBlurContainer(this, { glassBackdropHost }, initialRadiusDp = 20).apply {
        elevation = dp(6).toFloat()
        visibility = View.GONE
        setGlassActive(CockpitTheme.glassEnabled)
        addView(bannerRow, android.widget.FrameLayout.LayoutParams(-1, -2))
    }
    return updateBanner
}

internal fun CockpitActivity.renderUpdateBanner() {
    if (!isUpdateBannerReady()) return
    val rel = CockpitUpdater.availableRelease
    if (rel == null) {
        updateBanner.visibility = View.GONE
        return
    }
    updateBanner.visibility = View.VISIBLE
    if (CockpitUpdater.isDownloading) {
        updateBannerLabel.text = uiText(
            "Downloading ${rel.tag}… ${CockpitUpdater.downloadPct}%",
            "Descargando ${rel.tag}… ${CockpitUpdater.downloadPct}%",
        )
        updateBannerBtn.text = "${CockpitUpdater.downloadPct}%"
        updateBannerBtn.isEnabled = false
        updateBannerBtn.alpha = 0.7f
    } else {
        updateBannerLabel.text = uiText(
            "Cockpit ${rel.tag} available",
            "Cockpit ${rel.tag} disponible",
        )
        updateBannerBtn.text = uiText("Update", "Actualizar")
        updateBannerBtn.isEnabled = true
        updateBannerBtn.alpha = 1f
    }
}
