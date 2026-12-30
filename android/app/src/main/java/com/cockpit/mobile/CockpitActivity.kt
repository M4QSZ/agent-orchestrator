package com.cockpit.mobile

// cockpit-size: Activity lifecycle callbacks share initialized views and session state across Android result delivery.

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Typeface
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.RecognizerIntent
import android.text.InputType
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.net.URI
import java.util.UUID
import java.util.concurrent.Executors
import org.json.JSONArray
import org.json.JSONObject

// Each foreground interval owns its requests. A rapid stop/start must not
// let an old response redraw the new screen or trigger a stale device prompt.
internal class RefreshSession {
    @Volatile var current: Any? = null
        private set

    fun start() { current = Any() }
    fun stop() { current = null }
    fun accepts(ticket: Any): Boolean = current === ticket
    fun checkActive(ticket: Any) {
        if (!accepts(ticket)) throw java.util.concurrent.CancellationException()
    }
}

/**
 * Actividad principal de Cockpit Mobile para Android.
 *
 * Coordina el ciclo de vida, la vista principal (cabecera, pantalla de bienvenida,
 * conversación y barra compositora) y delega los flujos modulares en los archivos
 * hermanos del paquete `com.cockpit.mobile`.
 */
class CockpitActivity : Activity() {
    internal val ui = Handler(Looper.getMainLooper())
    internal val worker = Executors.newSingleThreadExecutor()
    internal val pollWorker = Executors.newSingleThreadExecutor()
    internal val mediaWorker = Executors.newFixedThreadPool(2)
    internal lateinit var store: PrivateStore

    // Contenedor raíz para desenfoque GPU y profundidad en vivo al abrir paneles Liquid Glass
    internal var rootContentView: View? = null
    internal var glassBackdropHost: View? = null
    internal var composerGlassContainer: LiquidGlassBlurContainer? = null
    internal var topBarGlassContainer: LiquidGlassBlurContainer? = null
    internal lateinit var updateBanner: View
    internal lateinit var updateBannerLabel: TextView
    internal lateinit var updateBannerBtn: TextView

    internal fun invalidateGlassBackdrops() {
        LiquidGlassBlurContainer.invalidateAll()
    }

    // Barra superior
    internal lateinit var topBar: LinearLayout
    internal lateinit var menuBtn: LinearLayout
    internal lateinit var menuBtnIcon: ImageView
    internal lateinit var hostTitle: TextView
    internal lateinit var companion: ChatCompanion
    internal var notice: TextView? = null
    internal lateinit var headerStatusRow: LinearLayout
    internal lateinit var headerWorkingRipple: CockpitThinkingRippleView
    internal lateinit var statusLine: TextView
    internal lateinit var rightPanelBtn: LinearLayout
    internal lateinit var rightPanelIcon: ImageView
    internal lateinit var rightPanelDot: View
    internal var hasActiveDiffs = false
    internal lateinit var runningStripScroll: HorizontalScrollView
    internal lateinit var runningStripRow: LinearLayout

    // Fondo de pantalla (wallpaper) + capa de tinte Liquid Glass
    internal var wallpaperBgView: ImageView? = null
    internal var wallpaperScrimView: View? = null
    internal var assistantAuraView: AssistantAuraView? = null
    internal var activeSpaceKey: String = "chat"
    internal var activeSpaceId: Long? = null

    // Áreas principales de contenido (emparejamiento vs chat)
    internal lateinit var pairingScroll: ScrollView
    internal lateinit var discoveryContainer: LinearLayout
    internal lateinit var discoveryHint: TextView
    internal lateinit var chatScroll: ScrollView
    internal lateinit var messages: LinearLayout
    internal lateinit var scrollTopBtn: View
    internal var navBarsHidden = false
    internal var scrollTopBtnVisible = false
    internal var lastChatScrollY = 0
    internal var chatScrollAccum = 0
    internal var ignoreChatScrollUntilMs = 0L
    internal var showingInbox = false
    internal var localAiMode = false
    internal var proMode = false
    internal var themeSyncWithDesktop = true
    internal var chatReading = ChatReading()
    internal var selectedProjectFilter: String? = null
    internal var activeLocalChatId: String? = null
    internal val localTurns = mutableListOf<Pair<Boolean, String>>()

    // Compositor flotante inferior
    internal lateinit var dockContainer: LinearLayout
    internal lateinit var composerCardView: LinearLayout
    internal lateinit var composerTopRow: LinearLayout
    internal lateinit var composerExtrasRow: LinearLayout
    internal lateinit var composerPlusCompact: ImageView
    internal lateinit var composerRightActions: LinearLayout
    internal var composerExpanded = false
    internal lateinit var suggestionScroll: android.widget.HorizontalScrollView
    internal lateinit var suggestionRow: LinearLayout
    internal lateinit var composerAttachScroll: android.widget.HorizontalScrollView
    internal lateinit var composerAttachRow: LinearLayout
    internal data class PendingAttachment(val name: String, val bytes: ByteArray)
    internal val pendingAttachments = mutableListOf<PendingAttachment>()
    internal var lastSuggestionKey: String = ""
    internal var cachedSuggestKey: String = ""
    internal var cachedSuggestLastAi: String? = null
    internal var cachedSuggestHasErr: Boolean = false
    internal var cachedSuggestFiles: List<String> = emptyList()
    internal var cachedSuggestUsers: List<String> = emptyList()
    internal var cachedSuggestHasChoices: Boolean = false
    internal fun isComposerSuggestionsReady(): Boolean =
        ::suggestionScroll.isInitialized && ::suggestionRow.isInitialized && ::input.isInitialized
    internal lateinit var aiPill: LinearLayout
    internal lateinit var aiPillIcon: ImageView
    internal lateinit var aiPillLabel: TextView
    internal lateinit var aiPillPace: TextView
    internal lateinit var steerChip: LinearLayout
    internal lateinit var steerChipIcon: ImageView
    internal lateinit var steerChipLabel: TextView
    internal lateinit var input: EditText
    internal lateinit var voiceBtn: ImageView
    internal lateinit var sendBtn: ImageView

    // Voz en Vivo + dictado inline + botón adaptativo
    internal var liveVoiceManager: CockpitLiveVoiceManager? = null
    internal var inlineDictation: CockpitInlineDictation? = null
    internal var dictationRecording = false
    internal var dictationLevel = 0f
    internal var dictationBaseDraft = ""
    private var adaptiveActionMode = ""
    private var lastSendUiKey = ""
    private var consecutivePollFailures = 0
    private var consecutiveNotModified = 0
    private var lastKnownPendingCount: Int? = null

    internal lateinit var dictationStrip: View
    internal lateinit var dictationDot: View
    internal lateinit var dictationLabel: TextView
    internal lateinit var dictationBars: List<View>

    internal lateinit var liveVoiceHud: View
    internal lateinit var lvDots: List<View>
    internal lateinit var lvHeaderTitle: TextView
    internal lateinit var lvHeaderTimer: TextView
    internal lateinit var lvHeaderStatus: TextView
    internal lateinit var lvMicBtn: ImageView
    internal lateinit var lvSpeakerBtn: ImageView
    internal lateinit var lvSettingsBtn: ImageView
    internal lateinit var lvCollapseBtn: ImageView
    internal lateinit var lvEndBtn: LinearLayout
    internal lateinit var lvEndIcon: ImageView
    internal lateinit var lvEndLabel: TextView
    internal lateinit var lvDivider: View
    internal lateinit var lvBodyWrap: LinearLayout
    internal lateinit var lvTranscriptScroll: ScrollView
    internal lateinit var lvTranscriptCol: LinearLayout
    internal lateinit var lvPttChip: LinearLayout
    internal lateinit var lvPttIcon: ImageView
    internal lateinit var lvPttLabel: TextView

    internal var selectedModelId: String? = null
    internal var selectedModelLabel: String? = null
    internal var selectedEffort = "auto"
    internal var selectedProfile = "SafeReadOnly"
    internal var lastSyncedThreadConfigKey: String = ""
    internal var suppressRemoteConfigUntilMs: Long = 0L
    internal var isTrustedDevice: Boolean? = null

    internal var node: Node? = null
        set(value) {
            if (field != value) previousProgress = null
            field = value
        }
    @Volatile internal var activeEndpoint: String = ""
    @Volatile internal var activeTransportTag: String = ""
    @Volatile internal var lastLanProbeMs: Long = 0L
    internal var shownDeviceReqId: String? = null
    internal var selected: String? = null
    internal val chatDrafts by lazy { ChatDrafts(this) }
    internal var snapshot = JSONObject()
    internal var visibleTranscript = ""
    internal var visibleThread: String? = null
    internal val expandedSubagentTurns = mutableSetOf<String>()
    @Volatile internal var isConnected = false
    @Volatile internal var isRunning = false
    private var previousProgress: ChatProgress? = null
    private var prevRunningByThread: Map<String, Boolean> = emptyMap()
    private var prevAttnByThread: Map<String, String> = emptyMap()
    private var prevProgressNodeUrl: String? = null
    private var pushRegisteredFor: String? = null
    private val refreshSession = RefreshSession()
    private val started get() = refreshSession.current != null
    @Volatile private var loading = false
    @Volatile private var lastSentAtMs: Long = 0L
    @Volatile private var stateEtag: String? = null
    private var helloDoneForNodeUrl: String? = null
    private var lastPendingCheckMs: Long = 0L
    private val refreshTick = Runnable { refresh() }

    internal fun ensureNotificationPermissionIfNeeded() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val perm = android.Manifest.permission.POST_NOTIFICATIONS
            if (checkSelfPermission(perm) != android.content.pm.PackageManager.PERMISSION_GRANTED
                && store.get("mobile_notif_perm_asked") != "1"
            ) {
                store.put("mobile_notif_perm_asked", "1")
                requestPermissions(arrayOf(perm), REQUEST_POST_NOTIFICATIONS)
            }
        }
    }

    internal fun postLocalAlert(title: String, body: String, notifId: Int, threadId: String? = null) {
        runCatching {
            val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
            val channelId = "cockpit_alerts"
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val ch = NotificationChannel(channelId, uiText("Cockpit alerts", "Alertas de Cockpit"), NotificationManager.IMPORTANCE_HIGH).apply {
                    enableVibration(true)
                }
                nm.createNotificationChannel(ch)
            }
            val openIntent = Intent(this, CockpitActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
                if (!threadId.isNullOrBlank()) putExtra(EXTRA_OPEN_THREAD_ID, threadId)
            }
            val pi = android.app.PendingIntent.getActivity(
                this,
                notifId,
                openIntent,
                android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_IMMUTABLE,
            )
            val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                Notification.Builder(this, channelId)
            } else {
                @Suppress("DEPRECATION")
                Notification.Builder(this)
            }
            val notif = builder
                .setSmallIcon(R.mipmap.ic_launcher)
                .setContentTitle(title)
                .setContentText(body.take(180))
                .setStyle(Notification.BigTextStyle().bigText(body.take(280)))
                .setContentIntent(pi)
                .setAutoCancel(true)
                .build()
            nm.notify(notifId, notif)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        IncidentReports.start(this)
        store = PrivateStore(this)
        restoreUiLanguage(store)
        proMode = store.get("mobile_pro_mode") == "1"
        activeSpaceKey = store.get("mobile_space_mode") ?: if (proMode) "code" else "chat"
        themeSyncWithDesktop = store.get("mobile_theme_sync") != "0"
        chatReading = ChatReading.load(store)
        val savedThemeId = store.get("mobile_theme_id") ?: "suite-cockpit"
        val savedThemeMono = store.get("mobile_theme_mono") == "1"
        val savedGlass = store.get("mobile_theme_glass") != "0"
        val savedGlassPct = store.get("mobile_theme_glass_pct")?.toIntOrNull() ?: 55
        CockpitTheme.apply(savedThemeId, savedThemeMono, savedGlass, savedGlassPct)

        node = runCatching { nodes().lastOrNull() }.getOrNull()
        ensureVoiceControllers()
        buildMainContent()
        node?.let { target ->
            val previous = store.get("last_thread:" + target.url)
            if (previous != null && chatDrafts.hasDraft(target.url, previous)) selected = previous
        }
        chatDrafts.bind()
        applySystemBarAppearance()
        updateAiPillUi()
        updateLayoutForConnection()
        liveVoiceManager?.snapshot?.let { renderLiveVoiceHud(it) }
        handleCloudAuthIntent(intent)
        handleOpenThreadIntent(intent)
        ui.postDelayed({ CockpitUpdater.checkForUpdate(this, manual = false) }, 1800L)
    }

    override fun onNewIntent(intent: Intent?) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleCloudAuthIntent(intent)
        handleOpenThreadIntent(intent)
    }

    private fun handleOpenThreadIntent(intent: Intent?) {
        val targetThread = intent?.getStringExtra(EXTRA_OPEN_THREAD_ID)?.takeIf { it.isNotBlank() } ?: return
        intent.removeExtra(EXTRA_OPEN_THREAD_ID)
        selected = targetThread
        localAiMode = false
        visibleTranscript = ""
        CockpitBgWatcherService.cancelThreadNotification(this, targetThread)
        updateLayoutForConnection()
        renderState()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        applyOrientationLayout()
    }

    internal fun isLandscape(): Boolean =
        resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE

    internal fun isInputReady(): Boolean = ::input.isInitialized
    internal fun isDockReady(): Boolean = ::dockContainer.isInitialized
    internal fun isRunningStripReady(): Boolean = ::runningStripScroll.isInitialized && ::runningStripRow.isInitialized
    internal fun isComposerReady(): Boolean = ::composerCardView.isInitialized && ::input.isInitialized
    internal fun isActivityStarted(): Boolean = started
    internal fun isLiveVoiceHudReady(): Boolean = ::liveVoiceHud.isInitialized
    internal fun isDictationStripReady(): Boolean = ::dictationStrip.isInitialized && ::dictationBars.isInitialized
    internal fun isUpdateBannerReady(): Boolean = ::updateBanner.isInitialized

    internal fun applyOrientationLayout() {
        updateTransportIndicator()
        updateSendStopUi()
        updateAiPillUi()
    }

    internal fun applySystemBarAppearance() {
        runCatching {
            val decor = window.decorView
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                window.setDecorFitsSystemWindows(false)
                window.attributes = window.attributes.apply {
                    layoutInDisplayCutoutMode = android.view.WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                }
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                window.attributes = window.attributes.apply {
                    layoutInDisplayCutoutMode = android.view.WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
                }
            }
            window.statusBarColor = Color.TRANSPARENT
            window.navigationBarColor = Color.TRANSPARENT
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                window.isStatusBarContrastEnforced = false
                window.isNavigationBarContrastEnforced = false
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val flags = if (CockpitTheme.isDark) 0 else {
                    android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                        android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
                }
                val mask = android.view.WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    android.view.WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
                val ctrl = decor.windowInsetsController ?: window.insetsController
                if (ctrl != null) {
                    ctrl.setSystemBarsAppearance(flags, mask)
                } else {
                    decor.post {
                        runCatching {
                            (decor.windowInsetsController ?: window.insetsController)
                                ?.setSystemBarsAppearance(flags, mask)
                        }
                    }
                }
            } else {
                @Suppress("DEPRECATION")
                val vis = decor.systemUiVisibility or
                    View.SYSTEM_UI_FLAG_LAYOUT_STABLE or
                    View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                    View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                @Suppress("DEPRECATION")
                val lightBits = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or
                    (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR else 0)
                @Suppress("DEPRECATION")
                decor.systemUiVisibility = if (CockpitTheme.isDark) vis and lightBits.inv() else vis or lightBits
            }
        }
    }

    internal fun wallpaperFile(): java.io.File = java.io.File(filesDir, "mobile_wallpaper.jpg")

    internal fun desktopWallpaperFile(): java.io.File = java.io.File(filesDir, "desktop_wallpaper.jpg")

    internal fun hasCustomWallpaper(): Boolean = wallpaperFile().let { it.isFile && it.length() > 0L }

    internal fun hasWallpaper(): Boolean =
        hasCustomWallpaper() || (themeSyncWithDesktop && desktopWallpaperFile().let { it.isFile && it.length() > 0L })

    private fun activeWallpaperFile(): java.io.File? = when {
        hasCustomWallpaper() -> wallpaperFile()
        themeSyncWithDesktop && desktopWallpaperFile().let { it.isFile && it.length() > 0L } -> desktopWallpaperFile()
        else -> null
    }

    internal fun loadWallpaperBitmap(maxDim: Int = 1600): android.graphics.Bitmap? {
        val f = activeWallpaperFile() ?: return null
        return runCatching {
            val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
            android.graphics.BitmapFactory.decodeFile(f.absolutePath, bounds)
            val w = bounds.outWidth.coerceAtLeast(1)
            val h = bounds.outHeight.coerceAtLeast(1)
            var sample = 1
            while ((w / sample) > maxDim || (h / sample) > maxDim) sample *= 2
            val opts = android.graphics.BitmapFactory.Options().apply { inSampleSize = sample }
            android.graphics.BitmapFactory.decodeFile(f.absolutePath, opts)
        }.getOrNull()
    }

    internal fun applyWallpaperToRoot(preloaded: android.graphics.Bitmap? = null) {
        val imgView = wallpaperBgView ?: return
        val scrim = wallpaperScrimView ?: return
        val bmp = preloaded ?: loadWallpaperBitmap()
        if (bmp != null) {
            imgView.setImageBitmap(bmp)
            imgView.visibility = View.VISIBLE
            val base = CockpitTheme.bg
            val alpha = if (CockpitTheme.glassEnabled) {
                val t = ((CockpitTheme.glassOpacityPct - 20f) / 75f).coerceIn(0f, 1f)
                ((0.22f + t * 0.26f) * 255f).toInt().coerceIn(56, 130)
            } else {
                120
            }
            scrim.setBackgroundColor(Color.argb(alpha, Color.red(base), Color.green(base), Color.blue(base)))
            scrim.visibility = View.VISIBLE
            if (::pairingScroll.isInitialized && pairingScroll.childCount > 0) {
                pairingScroll.getChildAt(0)?.setBackgroundColor(Color.TRANSPARENT)
            }
            if (::chatScroll.isInitialized) chatScroll.setBackgroundColor(Color.TRANSPARENT)
            if (::messages.isInitialized) messages.setBackgroundColor(Color.TRANSPARENT)
        } else {
            imgView.setImageDrawable(null)
            imgView.visibility = View.GONE
            scrim.visibility = View.GONE
            if (::pairingScroll.isInitialized && pairingScroll.childCount > 0) {
                pairingScroll.getChildAt(0)?.setBackgroundColor(CockpitTheme.bg)
            }
        }
        imgView.requestLayout()
        scrim.requestLayout()
        imgView.invalidate()
        scrim.invalidate()
        glassBackdropHost?.invalidate()
        ui.post { invalidateGlassBackdrops() }
    }

    internal fun openWallpaperPicker() {
        val candidates = mutableListOf(
            Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                type = "image/*"
            },
            Intent(Intent.ACTION_GET_CONTENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                type = "image/*"
            },
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            candidates.add(
                Intent(android.provider.MediaStore.ACTION_PICK_IMAGES).apply {
                    type = "image/*"
                },
            )
        }
        for (intent in candidates) {
            val launched = runCatching {
                @Suppress("DEPRECATION")
                startActivityForResult(intent, REQUEST_WALLPAPER_PICK)
                true
            }.getOrDefault(false)
            if (launched) return
        }
        showNotice(uiText("Couldn’t open photo picker", "No se pudo abrir el selector de fotos"))
    }

    private fun decodeBitmapWithFactory(rawBytes: ByteArray, maxDim: Int): android.graphics.Bitmap? {
        val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
        android.graphics.BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, bounds)
        val w = bounds.outWidth.coerceAtLeast(1)
        val h = bounds.outHeight.coerceAtLeast(1)
        var sample = 1
        while ((w / sample) > maxDim || (h / sample) > maxDim) sample *= 2
        val opts = android.graphics.BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = android.graphics.Bitmap.Config.ARGB_8888
        }
        return android.graphics.BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, opts)
    }

    private fun saveNormalizedWallpaperFromUri(uri: android.net.Uri): Pair<android.graphics.Bitmap?, String?> {
        val maxDim = 1920
        val rawBytes = runCatching {
            contentResolver.openInputStream(uri)?.use { it.readBytes() }
        }.getOrNull()?.takeIf { it.isNotEmpty() }
            ?: runCatching {
                contentResolver.openFileDescriptor(uri, "r")?.use { pfd ->
                    java.io.FileInputStream(pfd.fileDescriptor).use { it.readBytes() }
                }
            }.getOrNull()?.takeIf { it.isNotEmpty() }

        var decoded: android.graphics.Bitmap? = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val onHeader = android.graphics.ImageDecoder.OnHeaderDecodedListener { decoder, info, _ ->
                decoder.allocator = android.graphics.ImageDecoder.ALLOCATOR_SOFTWARE
                val w = info.size.width.coerceAtLeast(1)
                val h = info.size.height.coerceAtLeast(1)
                if (w > maxDim || h > maxDim) {
                    val scale = maxDim.toFloat() / maxOf(w, h).toFloat()
                    decoder.setTargetSize(
                        (w * scale).toInt().coerceAtLeast(1),
                        (h * scale).toInt().coerceAtLeast(1),
                    )
                }
            }
            if (rawBytes != null) {
                decoded = runCatching {
                    val src = android.graphics.ImageDecoder.createSource(java.nio.ByteBuffer.wrap(rawBytes))
                    android.graphics.ImageDecoder.decodeBitmap(src, onHeader)
                }.getOrNull()
            }
            if (decoded == null) {
                decoded = runCatching {
                    val src = android.graphics.ImageDecoder.createSource(contentResolver, uri)
                    android.graphics.ImageDecoder.decodeBitmap(src, onHeader)
                }.getOrNull()
            }
        }
        if (decoded == null && rawBytes != null) {
            decoded = runCatching { decodeBitmapWithFactory(rawBytes, maxDim) }.getOrNull()
        }
        if (decoded == null) {
            decoded = runCatching {
                contentResolver.openInputStream(uri)?.use { android.graphics.BitmapFactory.decodeStream(it) }
            }.getOrNull()
        }
        val rawBmp = decoded ?: return Pair(null, if (rawBytes == null) "read" else "decode")
        val bmp = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            (rawBmp.config == android.graphics.Bitmap.Config.HARDWARE || rawBmp.config == null)
        ) {
            val copy = rawBmp.copy(android.graphics.Bitmap.Config.ARGB_8888, false)
            if (copy != null && copy !== rawBmp) rawBmp.recycle()
            copy ?: rawBmp
        } else {
            rawBmp
        }

        val tmp = java.io.File(filesDir, "mobile_wallpaper.tmp")
        return try {
            var compressed = tmp.outputStream().use { out ->
                bmp.compress(android.graphics.Bitmap.CompressFormat.JPEG, 90, out)
            }
            if (!compressed || tmp.length() <= 0L) {
                compressed = tmp.outputStream().use { out ->
                    bmp.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, out)
                }
            }
            if (!compressed || !tmp.isFile || tmp.length() <= 0L) {
                bmp.recycle()
                return Pair(null, "compress")
            }
            val dest = wallpaperFile()
            if (dest.exists()) dest.delete()
            val moved = tmp.renameTo(dest) || runCatching {
                tmp.copyTo(dest, overwrite = true)
                true
            }.getOrDefault(false)
            if (moved && hasCustomWallpaper()) {
                Pair(bmp, null)
            } else {
                bmp.recycle()
                Pair(null, "save")
            }
        } catch (_: Throwable) {
            bmp.recycle()
            Pair(null, "io")
        } finally {
            if (tmp.exists()) runCatching { tmp.delete() }
        }
    }

    @Volatile private var fetchingDesktopWpKey: String? = null

    internal fun syncDesktopWallpaperIfNeeded(target: Node, rev: Long) {
        if (!themeSyncWithDesktop) return
        if (rev <= 0L) {
            if (desktopWallpaperFile().exists()) {
                runCatching { desktopWallpaperFile().delete() }
                store.remove("desktop_wp_rev")
                applyWallpaperToRoot()
            }
            return
        }
        val key = "${target.url}:$rev"
        val cachedKey = store.get("desktop_wp_rev")
        if (cachedKey == key && desktopWallpaperFile().let { it.isFile && it.length() > 0L }) {
            return
        }
        if (fetchingDesktopWpKey == key) return
        fetchingDesktopWpKey = key
        mediaWorker.execute {
            try {
                val candidates = listOf(activeEndpoint, target.url, target.remoteUrl)
                    .map { it.trim().trimEnd('/') }
                    .filter { it.isNotBlank() }
                    .distinct()
                var bytes: ByteArray? = null
                for (base in candidates) {
                    bytes = runCatching {
                        if (target.hasMeshE2ee) {
                            val meshRes = callMeshRaw(base, target, "GET", "/v1/wallpaper", null, connectMs = 5_000)
                            if (meshRes.status == 200 && !meshRes.bodyB64.isNullOrBlank()) {
                                MeshCrypto.decodeB64Url(meshRes.bodyB64)
                            } else null
                        } else {
                            val conn = (java.net.URL("$base/v1/wallpaper").openConnection() as java.net.HttpURLConnection)
                            try {
                                conn.connectTimeout = 5_000
                                conn.readTimeout = 15_000
                                conn.instanceFollowRedirects = false
                                conn.setRequestProperty("Authorization", "Bearer ${target.token}")
                                if (conn.responseCode == 200) conn.inputStream.use { it.readBytes() } else null
                            } finally {
                                conn.disconnect()
                            }
                        }
                    }.getOrNull()
                    if (bytes != null && bytes.isNotEmpty()) break
                }
                if (bytes != null && bytes.isNotEmpty()) {
                    val tmp = java.io.File(filesDir, "desktop_wallpaper.tmp")
                    tmp.writeBytes(bytes)
                    val dest = desktopWallpaperFile()
                    if (dest.exists()) dest.delete()
                    if (tmp.renameTo(dest)) {
                        store.put("desktop_wp_rev", key)
                        ui.post {
                            if (!isFinishing && !isDestroyed) applyWallpaperToRoot()
                        }
                    } else {
                        runCatching { tmp.delete() }
                    }
                }
            } finally {
                if (fetchingDesktopWpKey == key) fetchingDesktopWpKey = null
            }
        }
    }

    internal fun clearCustomWallpaper() {
        runCatching { wallpaperFile().delete() }
        applyWallpaperToRoot()
        showNotice(uiText("Background photo removed", "Foto de fondo eliminada"))
    }

    internal fun openAttachPicker(mimeType: String) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = mimeType
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        runCatching {
            @Suppress("DEPRECATION")
            startActivityForResult(intent, REQUEST_ATTACH_PICK)
        }.onFailure {
            showNotice(uiText("Couldn’t open file picker", "No se pudo abrir el selector de archivos"))
        }
    }

    internal fun openAttachSheet() {
        showSheet(
            uiText("Attach to chat", "Adjuntar al chat"),
            uiText("Photos, screenshots, or documents (up to 8 MB each)", "Fotos, capturas o documentos (hasta 8 MB c/u)"),
        ) { dialog, body ->
            body.addView(
                sheetOptionCard(
                    title = uiText("Photos & images", "Fotos e imágenes"),
                    subtitle = uiText("Pick one or more images from your gallery", "Elige una o varias imágenes de tu galería"),
                    leadingIcon = CockpitIcon.IMAGE,
                ) {
                    dialog.dismiss()
                    openAttachPicker("image/*")
                },
                LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) },
            )
            body.addView(
                sheetOptionCard(
                    title = uiText("Files & documents", "Archivos y documentos"),
                    subtitle = uiText("PDF, code, text, audio, or any file", "PDF, código, texto, audio o cualquier archivo"),
                    leadingIcon = CockpitIcon.PAPERCLIP,
                ) {
                    dialog.dismiss()
                    openAttachPicker("*/*")
                },
                LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) },
            )
            body.addView(
                sheetOptionCard(
                    title = uiText("AI model & pace", "Modelo y ritmo de IA"),
                    subtitle = uiText("Change active model, effort, or permissions", "Cambiar modelo activo, esfuerzo o permisos"),
                    leadingIcon = CockpitIcon.SPARKLES,
                ) {
                    dialog.dismiss()
                    openAiControlSheet()
                },
                LinearLayout.LayoutParams(-1, -2),
            )
        }
    }

    internal fun renderPendingAttachments() {
        if (!::composerAttachScroll.isInitialized || !::composerAttachRow.isInitialized) return
        composerAttachRow.removeAllViews()
        if (pendingAttachments.isEmpty()) {
            composerAttachScroll.visibility = View.GONE
            return
        }
        pendingAttachments.forEachIndexed { idx, att ->
            val chip = row().apply {
                gravity = Gravity.CENTER_VERTICAL
                background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 14)
                setPadding(dp(10), dp(4), dp(6), dp(4))
                addView(
                    text(att.name, 12, CockpitTheme.ink).apply {
                        maxLines = 1
                        ellipsize = android.text.TextUtils.TruncateAt.MIDDLE
                        maxWidth = dp(160)
                    },
                    LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) },
                )
                addView(
                    iconView(CockpitIcon.CLOSE, 13, CockpitTheme.muted).apply {
                        contentDescription = uiText("Remove attachment", "Quitar adjunto")
                        setOnClickListener {
                            if (idx in pendingAttachments.indices) {
                                pendingAttachments.removeAt(idx)
                                renderPendingAttachments()
                                updateSendStopUi()
                            }
                        }
                    },
                    LinearLayout.LayoutParams(dp(20), dp(20)),
                )
            }
            composerAttachRow.addView(chip, LinearLayout.LayoutParams(-2, dp(30)).apply { rightMargin = dp(6) })
        }
        composerAttachScroll.visibility = View.VISIBLE
    }

    private fun resolveUriDisplayName(uri: android.net.Uri): String {
        runCatching {
            contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    val name = c.getString(0)?.trim()
                    if (!name.isNullOrEmpty()) return name
                }
            }
        }
        return uri.lastPathSegment?.substringAfterLast('/')?.ifBlank { "archivo.bin" } ?: "archivo.bin"
    }

    internal data class MobileSpaceItem(val id: Long?, val name: String, val modeKey: String)

    internal fun availableSpaces(): List<MobileSpaceItem> {
        val arr = snapshot.optJSONArray("spaces")
        if (arr != null && arr.length() > 0) {
            val out = mutableListOf<MobileSpaceItem>()
            for (i in 0 until arr.length()) {
                val obj = arr.optJSONObject(i) ?: continue
                val id = if (obj.has("id")) obj.optLong("id") else null
                val name = obj.optString("name").trim()
                val mode = obj.optString("mode").trim().lowercase().ifBlank { "chat" }
                if (name.isNotEmpty()) out.add(MobileSpaceItem(id, name, mode))
            }
            if (out.isNotEmpty()) return out
        }
        return listOf(
            MobileSpaceItem(null, "Chat", "chat"),
            MobileSpaceItem(null, uiText("Work", "Trabajo"), "work"),
            MobileSpaceItem(null, uiText("Code", "Código"), "code"),
            MobileSpaceItem(null, uiText("Study", "Estudio"), "study"),
        )
    }

    internal fun switchSpace(item: MobileSpaceItem) {
        activeSpaceId = item.id
        activeSpaceKey = item.modeKey
        proMode = item.modeKey == "code"
        store.put("mobile_space_mode", activeSpaceKey)
        store.put("mobile_pro_mode", if (proMode) "1" else "0")
        visibleTranscript = ""
        updateLayoutForConnection()
        renderState()
        val target = node
        if (!localAiMode && target != null) {
            worker.execute {
                val body = JSONObject().apply {
                    if (item.id != null) put("space_id", item.id)
                    put("mode", item.modeKey)
                }
                runCatching { callNode(target, "/v1/space", body) }
                ui.post { refresh() }
            }
        }
        showNotice(item.name)
    }

    private fun canChildScrollHorizontally(view: View, dir: Int, rawX: Float, rawY: Float): Boolean {
        if (view is ViewGroup) {
            val loc = IntArray(2)
            for (i in view.childCount - 1 downTo 0) {
                val child = view.getChildAt(i)
                if (child.visibility != View.VISIBLE) continue
                child.getLocationOnScreen(loc)
                if (rawX >= loc[0] && rawX <= loc[0] + child.width && rawY >= loc[1] && rawY <= loc[1] + child.height) {
                    if (canChildScrollHorizontally(child, dir, rawX, rawY)) return true
                }
            }
        }
        return view.canScrollHorizontally(dir)
    }

    private fun buildMainContent(savedDraft: String = "") {
        val swipeSlop = android.view.ViewConfiguration.get(this).scaledTouchSlop
        val root = object : android.widget.FrameLayout(this) {
            private var downX = 0f
            private var downY = 0f
            private var tracking = false
            private var triggered = false
            private var tracker: android.view.VelocityTracker? = null

            override fun onInterceptTouchEvent(ev: android.view.MotionEvent): Boolean {
                if (::chatScroll.isInitialized && chatScroll.visibility == View.VISIBLE) {
                    when (ev.actionMasked) {
                        android.view.MotionEvent.ACTION_DOWN -> {
                            downX = ev.rawX
                            downY = ev.rawY
                            tracking = true
                            triggered = false
                            tracker?.recycle()
                            tracker = android.view.VelocityTracker.obtain().apply { addMovement(ev) }
                        }
                        android.view.MotionEvent.ACTION_MOVE -> if (tracking && !triggered) {
                            tracker?.addMovement(ev)
                            val dx = ev.rawX - downX
                            val dy = ev.rawY - downY
                            if (kotlin.math.abs(dy) > swipeSlop * 2f && kotlin.math.abs(dy) > kotlin.math.abs(dx)) {
                                tracking = false
                            } else if (kotlin.math.abs(dx) > swipeSlop * 2f && kotlin.math.abs(dx) > kotlin.math.abs(dy) * 1.45f) {
                                val scrollDir = if (dx > 0) -1 else 1
                                if (canChildScrollHorizontally(this, scrollDir, downX, downY)) {
                                    tracking = false
                                } else {
                                    tracker?.computeCurrentVelocity(1000)
                                    val vx = tracker?.xVelocity ?: 0f
                                    if (kotlin.math.abs(dx) >= dp(48) || kotlin.math.abs(vx) >= dp(520)) {
                                        triggered = true
                                        tracking = false
                                        tracker?.recycle()
                                        tracker = null
                                        if (dx > 0) openChatsDrawer() else openRightDrawer()
                                        return true
                                    }
                                }
                            }
                        }
                        android.view.MotionEvent.ACTION_UP, android.view.MotionEvent.ACTION_CANCEL -> {
                            tracking = false
                            triggered = false
                            tracker?.recycle()
                            tracker = null
                        }
                    }
                }
                return super.onInterceptTouchEvent(ev)
            }
        }.apply { setBackgroundColor(CockpitTheme.bg) }
        if (::companion.isInitialized) companion.stop()

        val backdropHost = android.widget.FrameLayout(this).apply {
            setBackgroundColor(CockpitTheme.bg)
        }
        glassBackdropHost = backdropHost
        val wpImg = ImageView(this).apply {
            scaleType = ImageView.ScaleType.CENTER_CROP
            visibility = View.GONE
        }
        val wpScrim = View(this).apply { visibility = View.GONE }
        val auraView = AssistantAuraView(this)
        wallpaperBgView = wpImg
        wallpaperScrimView = wpScrim
        assistantAuraView = auraView
        backdropHost.addView(wpImg, android.widget.FrameLayout.LayoutParams(-1, -1))
        backdropHost.addView(wpScrim, android.widget.FrameLayout.LayoutParams(-1, -1))
        backdropHost.addView(auraView, android.widget.FrameLayout.LayoutParams(-1, -1))
        applyWallpaperToRoot()

        backdropHost.addView(buildPairingView(), android.widget.FrameLayout.LayoutParams(-1, -1))

        messages = column().apply {
            setPadding(dp(12), dp(6), dp(12), dp(18))
            setOnClickListener {
                if (navBarsHidden) updateNavBarsHidden(false)
                if (composerExpanded && input.text.isNullOrBlank()) {
                    input.clearFocus()
                    val imm = getSystemService(android.content.Context.INPUT_METHOD_SERVICE) as? android.view.inputmethod.InputMethodManager
                    imm?.hideSoftInputFromWindow(input.windowToken, 0)
                    setComposerExpanded(false, animate = true)
                }
            }
        }
        val tapSlop = android.view.ViewConfiguration.get(this).scaledTouchSlop
        chatScroll = object : ScrollView(this) {
            private var downX = 0f
            private var downY = 0f
            private var downTime = 0L
            private var moved = false
            override fun onInterceptTouchEvent(ev: android.view.MotionEvent): Boolean {
                when (ev.actionMasked) {
                    android.view.MotionEvent.ACTION_DOWN -> {
                        downX = ev.rawX
                        downY = ev.rawY
                        downTime = ev.eventTime
                        moved = false
                    }
                    android.view.MotionEvent.ACTION_MOVE -> {
                        if (kotlin.math.abs(ev.rawX - downX) > tapSlop || kotlin.math.abs(ev.rawY - downY) > tapSlop) {
                            moved = true
                        }
                    }
                    android.view.MotionEvent.ACTION_UP -> {
                        if (!moved && ev.eventTime - downTime < 240L && navBarsHidden) {
                            updateNavBarsHidden(false)
                        }
                    }
                }
                return super.onInterceptTouchEvent(ev)
            }
        }.apply {
            isFillViewport = true
            clipToPadding = false
            setBackgroundColor(Color.TRANSPARENT)
            setPadding(0, dp(64), 0, dp(128))
            addView(messages)
        }
        backdropHost.addView(chatScroll, android.widget.FrameLayout.LayoutParams(-1, -1))
        root.addView(backdropHost, android.widget.FrameLayout.LayoutParams(-1, -1))

        val topOverlay = buildTopBar()
        root.addView(topOverlay, android.widget.FrameLayout.LayoutParams(-1, -2, Gravity.TOP))

        val dockOverlay = buildComposerDock()
        root.addView(dockOverlay, android.widget.FrameLayout.LayoutParams(-1, -2, Gravity.BOTTOM))

        val topBtn = buildScrollTopButton()
        root.addView(
            topBtn,
            android.widget.FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply {
                bottomMargin = dp(84)
            },
        )

        var insetTop = 0
        var insetBottom = 0
        var insetLeft = 0
        var insetRight = 0

        fun syncOverlayInsets() {
            val topH = if (topBar.visibility == View.VISIBLE) topBar.height.coerceAtLeast(dp(68) + insetTop) else insetTop
            val dockH = if (dockContainer.visibility == View.VISIBLE) dockContainer.height.coerceAtLeast(dp(64) + insetBottom) else insetBottom
            val padBottom = dockH + dp(56)
            if (chatScroll.paddingTop != topH || chatScroll.paddingBottom != padBottom || chatScroll.paddingLeft != insetLeft || chatScroll.paddingRight != insetRight) {
                chatScroll.setPadding(insetLeft, topH, insetRight, padBottom)
            }
            val lp = scrollTopBtn.layoutParams as? android.widget.FrameLayout.LayoutParams
            val targetBottom = if (navBarsHidden) insetBottom + dp(18) else dockH + dp(12)
            if (lp != null && lp.bottomMargin != targetBottom) {
                lp.bottomMargin = targetBottom
                scrollTopBtn.layoutParams = lp
            }
        }
        topBar.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
            syncOverlayInsets()
            invalidateGlassBackdrops()
        }
        dockContainer.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
            syncOverlayInsets()
            invalidateGlassBackdrops()
        }
        messages.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ ->
            invalidateGlassBackdrops()
        }

        val restoreBarsOnScrollIdle = Runnable {
            if (started && !isFinishing && !isDestroyed && navBarsHidden) {
                updateNavBarsHidden(false)
            }
        }

        chatScroll.viewTreeObserver.addOnScrollChangedListener {
            invalidateGlassBackdrops()
            if (chatScroll.visibility != View.VISIBLE) return@addOnScrollChangedListener
            val childH = messages.height
            val maxScroll = (childH + chatScroll.paddingTop + chatScroll.paddingBottom - chatScroll.height).coerceAtLeast(0)
            val y = chatScroll.scrollY.coerceIn(0, maxScroll)
            setScrollTopButtonVisible(maxScroll - y > dp(140))
            val now = android.os.SystemClock.uptimeMillis()
            if (now < ignoreChatScrollUntilMs) {
                lastChatScrollY = y
                chatScrollAccum = 0
                return@addOnScrollChangedListener
            }
            val dy = y - lastChatScrollY
            lastChatScrollY = y
            if (maxScroll < dp(72) || y <= dp(12) || maxScroll - y <= dp(24)) {
                ui.removeCallbacks(restoreBarsOnScrollIdle)
                chatScrollAccum = 0
                updateNavBarsHidden(false)
                return@addOnScrollChangedListener
            }
            chatScrollAccum += kotlin.math.abs(dy)
            if (chatScrollAccum >= dp(22)) {
                chatScrollAccum = 0
                updateNavBarsHidden(true)
            }
            if (navBarsHidden || kotlin.math.abs(dy) > 0) {
                ui.removeCallbacks(restoreBarsOnScrollIdle)
                ui.postDelayed(restoreBarsOnScrollIdle, 550L)
            }
        }

        navBarsHidden = false
        scrollTopBtnVisible = false
        if (savedDraft.isNotEmpty()) {
            input.setText(savedDraft)
            input.setSelection(savedDraft.length)
            setComposerExpanded(true, animate = false)
        }
        root.setOnApplyWindowInsetsListener { _, insets ->
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val sys = insets.getInsets(
                    android.view.WindowInsets.Type.systemBars() or
                        android.view.WindowInsets.Type.displayCutout() or
                        android.view.WindowInsets.Type.ime(),
                )
                insetLeft = sys.left
                insetTop = sys.top
                insetRight = sys.right
                insetBottom = sys.bottom
            } else {
                @Suppress("DEPRECATION")
                insetLeft = insets.systemWindowInsetLeft
                @Suppress("DEPRECATION")
                insetTop = insets.systemWindowInsetTop
                @Suppress("DEPRECATION")
                insetRight = insets.systemWindowInsetRight
                @Suppress("DEPRECATION")
                insetBottom = insets.systemWindowInsetBottom
            }
            topBar.setPadding(insetLeft, dp(8) + insetTop, insetRight, dp(6))
            dockContainer.setPadding(insetLeft, dp(6), insetRight, dp(12) + insetBottom)
            pairingScroll.setPadding(insetLeft, insetTop, insetRight, insetBottom)
            syncOverlayInsets()
            insets
        }
        setContentView(root)
        rootContentView = root
        root.requestApplyInsets()
    }

    internal fun updateNavBarsHidden(hide: Boolean) {
        if (!::topBar.isInitialized || !::dockContainer.isInitialized) return
        val blocked = composerExpanded || dictationRecording || liveVoiceManager?.snapshot?.isActive == true
        val next = hide && !blocked
        if (navBarsHidden == next) return
        navBarsHidden = next
        val topShift = if (next) -(topBar.height.coerceAtLeast(dp(64)) + dp(8)).toFloat() else 0f
        val dockShift = if (next) (dockContainer.height.coerceAtLeast(dp(72)) + dp(12)).toFloat() else 0f
        topBar.animate().cancel()
        dockContainer.animate().cancel()
        topBar.animate().translationY(topShift).alpha(if (next) 0f else 1f).setDuration(220L).start()
        dockContainer.animate().translationY(dockShift).alpha(if (next) 0f else 1f).setDuration(220L).start()
        topBar.isEnabled = !next
        dockContainer.isEnabled = !next
        if (::scrollTopBtn.isInitialized) {
            val lp = scrollTopBtn.layoutParams as? android.widget.FrameLayout.LayoutParams
            val dockH = dockContainer.height.coerceAtLeast(dp(64))
            val targetBottom = if (next) dp(18) else dockH + dp(12)
            if (lp != null && lp.bottomMargin != targetBottom) {
                lp.bottomMargin = targetBottom
                scrollTopBtn.layoutParams = lp
            }
        }
    }

    internal fun setScrollTopButtonVisible(show: Boolean) {
        if (!::scrollTopBtn.isInitialized) return
        val visible = show && chatScroll.visibility == View.VISIBLE
        if (scrollTopBtnVisible == visible) return
        scrollTopBtnVisible = visible
        scrollTopBtn.animate().cancel()
        if (visible) {
            scrollTopBtn.visibility = View.VISIBLE
            scrollTopBtn.animate().alpha(1f).translationY(0f).setDuration(200L).start()
        } else {
            scrollTopBtn.animate().alpha(0f).translationY(dp(14).toFloat()).setDuration(180L)
                .withEndAction {
                    if (!scrollTopBtnVisible) scrollTopBtn.visibility = View.GONE
                }.start()
        }
    }

    internal fun applyThemeAndRebuild(
        presetId: String,
        mono: Boolean,
        persistManual: Boolean,
        glass: Boolean = CockpitTheme.glassEnabled,
        glassOpacityPct: Int = CockpitTheme.glassOpacityPct,
    ) {
        val targetSpec = CockpitTheme.findById(presetId)
        val clampedPct = if (glassOpacityPct <= 0) 55 else glassOpacityPct.coerceIn(20, 95)
        val changed = targetSpec.id != CockpitTheme.currentId ||
            mono != CockpitTheme.monochromeAccent ||
            glass != CockpitTheme.glassEnabled ||
            clampedPct != CockpitTheme.glassOpacityPct
        store.put("mobile_theme_id", targetSpec.id)
        store.put("mobile_theme_mono", if (mono) "1" else "0")
        store.put("mobile_theme_glass", if (glass) "1" else "0")
        store.put("mobile_theme_glass_pct", clampedPct.toString())
        if (persistManual) {
            themeSyncWithDesktop = false
            store.put("mobile_theme_sync", "0")
        }
        if (!changed) return
        CockpitTheme.apply(targetSpec.id, mono, glass, clampedPct)
        rebuildAppearance()
    }

    internal fun changeUiLanguage(code: String) {
        if ((code == "en") == MobileLanguage.english) return
        store.put(MobileLanguage.KEY, code)
        restoreUiLanguage(store)
        rebuildAppearance()
    }

    private fun rebuildAppearance() {
        val draft = if (::input.isInitialized) input.text?.toString().orEmpty() else ""
        applySystemBarAppearance()
        buildMainContent(draft)
        adaptiveActionMode = ""
        visibleTranscript = ""
        updateAiPillUi()
        updateLayoutForConnection()
        liveVoiceManager?.snapshot?.let { renderLiveVoiceHud(it) }
        renderDictationStrip()
        renderState()
    }

    override fun onStart() {
        super.onStart()
        CockpitBgWatcherService.stop(this)
        CockpitBgWatcherService.cancelThreadNotification(this, selected)
        CockpitUpdater.resumePendingInstallIfReady(this)
        renderUpdateBanner()
        refreshSession.start()
        refresh()
    }

    override fun onStop() {
        chatDrafts.flush()
        val target = node
        if (!localAiMode && target != null) {
            val runningIds = threads()
                .filter { it.optBoolean("running", false) }
                .mapNotNull { it.optString("id").takeIf { id -> id.isNotBlank() } }
            if (runningIds.isNotEmpty()) {
                CockpitBgWatcherService.start(this, target, activeEndpoint, runningIds)
            }
        }
        refreshSession.stop()
        ui.removeCallbacks(refreshTick)
        companion.stop()
        super.onStop()
    }

    override fun onDestroy() {
        inlineDictation?.stop()
        liveVoiceManager?.stop(clearBanner = true)
        worker.shutdownNow()
        pollWorker.shutdownNow()
        mediaWorker.shutdownNow()
        super.onDestroy()
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        val granted = grantResults.isNotEmpty() && grantResults[0] == android.content.pm.PackageManager.PERMISSION_GRANTED
        if (requestCode == REQUEST_AUDIO_FOR_DICTATION) {
            if (granted) {
                startVoice()
            } else if (!isFinishing && !isDestroyed) {
                android.app.AlertDialog.Builder(this)
                    .setTitle(uiText("Microphone access denied", "Acceso al micrófono denegado"))
                    .setMessage(uiText("Allow access in Settings to dictate in Cockpit, or use your device’s speech recognition.", "Permite el acceso en Ajustes para dictar en Cockpit o usa el reconocimiento de voz del dispositivo."))
                    .setNegativeButton(uiText("Cancel", "Cancelar"), null)
                    .setPositiveButton(uiText("Use device", "Usar dispositivo")) { _, _ -> launchLegacyVoiceIntent() }
                    .show()
            }
        } else if (requestCode == REQUEST_AUDIO_FOR_LIVE_VOICE) {
            if (granted) {
                ensureVoiceControllers()
                liveVoiceManager?.start()
            } else {
                this.showNotice(uiText("Allow microphone access to use Live Voice", "Activa el permiso de Micrófono para Voz en Vivo"))
            }
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        if (input.hasFocus()) {
            imm?.hideSoftInputFromWindow(input.windowToken, 0)
            input.clearFocus()
            return
        }
        if (localAiMode) {
            exitLocalAiMode()
            return
        }
        super.onBackPressed()
    }

    @Deprecated("Activity result")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQUEST_DICTATION && resultCode == RESULT_OK) {
            val spoken = data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull().orEmpty()
            if (spoken.isNotBlank()) {
                val cur = input.text.toString()
                input.setText(if (cur.isBlank()) spoken else "$cur $spoken")
                input.setSelection(input.text.length)
            }
        } else if (requestCode == REQUEST_QR_SCAN && resultCode == RESULT_OK) {
            val raw = data?.getStringExtra(QrScannerActivity.EXTRA_QR_TEXT).orEmpty()
            if (raw.isNotBlank()) {
                handleQrScanResult(raw)
            }
        } else if (requestCode == REQUEST_WALLPAPER_PICK && resultCode == RESULT_OK) {
            val uri = data?.data ?: data?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri
            if (uri != null) {
                runCatching {
                    contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                worker.execute {
                    val (bmp, err) = runCatching { saveNormalizedWallpaperFromUri(uri) }
                        .getOrElse { Pair(null, "err") }
                    ui.post {
                        if (bmp != null && !isFinishing && !isDestroyed) {
                            applyWallpaperToRoot(bmp)
                            showNotice(uiText("Background photo updated", "Foto de fondo actualizada"))
                        } else {
                            bmp?.recycle()
                            if (!isFinishing && !isDestroyed) {
                                val suffix = if (err != null) " ($err)" else ""
                                showNotice(uiText("Couldn’t load image$suffix", "No se pudo cargar la imagen$suffix"))
                            }
                        }
                    }
                }
            } else {
                showNotice(uiText("Couldn’t load image (empty)", "No se pudo cargar la imagen (vacío)"))
            }
        } else if (requestCode == REQUEST_ATTACH_PICK && resultCode == RESULT_OK && data != null) {
            val uris = mutableListOf<android.net.Uri>()
            val clip = data.clipData
            if (clip != null && clip.itemCount > 0) {
                for (i in 0 until clip.itemCount) {
                    clip.getItemAt(i)?.uri?.let { uris.add(it) }
                }
            } else {
                data.data?.let { uris.add(it) }
            }
            if (uris.isNotEmpty()) {
                worker.execute {
                    val added = mutableListOf<PendingAttachment>()
                    var tooBig = false
                    for (uri in uris.take(6)) {
                        val bytes = runCatching {
                            contentResolver.openInputStream(uri)?.use { it.readBytes() }
                        }.getOrNull() ?: continue
                        if (bytes.isEmpty()) continue
                        if (bytes.size > 8 * 1024 * 1024) {
                            tooBig = true
                            continue
                        }
                        added.add(PendingAttachment(resolveUriDisplayName(uri), bytes))
                    }
                    ui.post {
                        for (item in added) {
                            if (pendingAttachments.size < 6) pendingAttachments.add(item)
                        }
                        if (added.isNotEmpty()) {
                            setComposerExpanded(true, animate = true)
                            renderPendingAttachments()
                            updateSendStopUi()
                        }
                        if (tooBig) {
                            showNotice(uiText("Max 8 MB per file", "Máximo 8 MB por archivo"))
                        }
                    }
                }
            }
        }
    }

    internal fun simplePaceIndex(): Int = when (selectedEffort) {
        "low" -> 0
        "high", "xhigh", "max" -> 2
        else -> 1
    }

    internal fun shortModelDisplayName(raw: String): String {
        var s = raw.trim()
        if (s.isEmpty()) return ""
        if (s.contains('/')) s = s.substringAfterLast('/')
        s = s.replace(Regex(":free$", RegexOption.IGNORE_CASE), "")
        s = s.replace(Regex("\\s*\\((?:low|medium|high|xhigh|max|free)\\)$", RegexOption.IGNORE_CASE), "")
        s = s.replace(Regex("-(?:xhigh|high|medium|low|free)$", RegexOption.IGNORE_CASE), "")
        s = s.replace(Regex("^(?:gemini[\\s-]*(?:\\d+(?:\\.\\d+)?)?[\\s-]*)", RegexOption.IGNORE_CASE), "")
        s = s.replace(Regex("^(?:claude[\\s-]*)", RegexOption.IGNORE_CASE), "")
        s = s.replace(Regex("^(?:gpt[\\s-]*(?:\\d+(?:\\.\\d+)?)?[\\s-]*)", RegexOption.IGNORE_CASE), "")
        s = s.replace(Regex("^(?:deepseek[\\s-]*)", RegexOption.IGNORE_CASE), "")
        s = s.replace(Regex("^(?:nvidia[\\s-]*|qwen[\\s-]*|openai[\\s-]*|anthropic[\\s-]*|google[\\s-]*)", RegexOption.IGNORE_CASE), "")
        s = s.trim('-', '_', ' ')
        if (s.isEmpty()) return raw.substringAfterLast('/').take(12)
        // Formateo limpio: "sonnet-5-5" -> "Sonnet 5.5", "neon" -> "Neon"
        s = s.replace(Regex("(\\d)-(\\d)"), "$1.$2").replace('-', ' ')
        val words = s.split(Regex("\\s+")).filter { it.isNotBlank() }.map { w ->
            if (w.first().isDigit()) w else w.replaceFirstChar { it.uppercaseChar() }
        }
        return words.joinToString(" ").take(13)
    }

    internal fun updateTransportIndicator() {
        if (!::rightPanelBtn.isInitialized) return
        val iconColor = if (isConnected || localAiMode) CockpitTheme.ink else CockpitTheme.muted
        rightPanelIcon.setImageDrawable(CockpitIcons.drawable(CockpitIcon.PANEL_RIGHT_CLOSED, dp(19), iconColor))
        if (::rightPanelDot.isInitialized) {
            when {
                hasActiveDiffs && !localAiMode -> {
                    rightPanelDot.background = circle(CockpitTheme.accent)
                    rightPanelDot.visibility = View.VISIBLE
                }
                !localAiMode && node != null && !isConnected -> {
                    rightPanelDot.background = circle(CockpitTheme.workingAmber)
                    rightPanelDot.visibility = View.VISIBLE
                }
                else -> {
                    rightPanelDot.visibility = View.GONE
                }
            }
        }
        val hostName = cleanMobileDeviceName(
            snapshot.optString("host").takeIf { it.isNotBlank() } ?: node?.host,
        )
        rightPanelBtn.contentDescription = uiText("Right panel", "Panel derecho") + ", " +
            if (localAiMode) uiText("Local AI", "IA local") else hostName
    }

    internal fun updateSendStopUi() {
        if (!::sendBtn.isInitialized) return
        val landscape = isLandscape()
        val hasText = (::input.isInitialized && !input.text.isNullOrBlank()) || pendingAttachments.isNotEmpty()
        val lvSnap = liveVoiceManager?.snapshot
        val lvActive = lvSnap?.isActive == true
        val showStop = isRunning && !hasText && !localAiMode && !lvActive
        val showSteer = isRunning && hasText && !localAiMode
        val uiKey = "$landscape|$hasText|$showStop|$showSteer|$dictationRecording|$lvActive|${lvSnap?.state}|${CockpitTheme.currentId}|${CockpitTheme.monochromeAccent}|$localAiMode|${node != null}|${MobileLanguage.english}"
        if (uiKey == lastSendUiKey) {
            if (dictationRecording && ::voiceBtn.isInitialized) {
                val pulseScale = 1f + 0.08f * dictationLevel.coerceIn(0f, 1f)
                voiceBtn.scaleX = pulseScale
                voiceBtn.scaleY = pulseScale
            }
            return
        }
        lastSendUiKey = uiKey

        if (::voiceBtn.isInitialized) {
            voiceBtn.contentDescription = if (dictationRecording) uiText("Stop dictation", "Detener dictado") else uiText("Dictate", "Dictar por voz")
            if (dictationRecording) {
                voiceBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.MIC, dp(18), CockpitTheme.dangerRed))
                voiceBtn.background = android.graphics.drawable.GradientDrawable().apply {
                    shape = android.graphics.drawable.GradientDrawable.OVAL
                    setColor(CockpitTheme.dangerTint)
                    setStroke(maxOf(1, dp(1)), CockpitTheme.dangerRed)
                }
                val pulseScale = 1f + 0.08f * dictationLevel.coerceIn(0f, 1f)
                voiceBtn.scaleX = pulseScale
                voiceBtn.scaleY = pulseScale
            } else {
                voiceBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.MIC, dp(18), CockpitTheme.muted))
                voiceBtn.background = android.graphics.drawable.GradientDrawable().apply {
                    shape = android.graphics.drawable.GradientDrawable.OVAL
                    setColor(Color.TRANSPARENT)
                }
                voiceBtn.scaleX = 1f
                voiceBtn.scaleY = 1f
            }
        }

        if (::steerChip.isInitialized) {
            steerChip.visibility = if (showSteer) View.VISIBLE else View.GONE
            steerChipIcon.setImageDrawable(CockpitIcons.drawable(CockpitIcon.COMPASS, dp(16), CockpitTheme.ink))
            steerChipLabel.visibility = if (landscape) View.VISIBLE else View.GONE
            if (landscape) {
                steerChip.setPadding(dp(11), 0, dp(12), 0)
                steerChip.layoutParams = LinearLayout.LayoutParams(-2, dp(36)).apply { rightMargin = dp(6) }
            } else {
                steerChip.setPadding(0, 0, 0, 0)
                steerChip.layoutParams = LinearLayout.LayoutParams(dp(36), dp(36)).apply { rightMargin = dp(6) }
            }
        }

        val nextMode = when {
            showStop -> "stop"
            hasText -> "send"
            lvActive -> "live_active:${lvSnap?.state?.name}"
            else -> "live_idle"
        }
        val modeChanged = adaptiveActionMode.isNotEmpty() && adaptiveActionMode != nextMode
        adaptiveActionMode = nextMode
        sendBtn.isLongClickable = !hasText && !showStop

        when {
            showStop -> {
                sendBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.STOP, dp(16), CockpitTheme.dangerRed))
                sendBtn.background = android.graphics.drawable.GradientDrawable().apply {
                    shape = android.graphics.drawable.GradientDrawable.OVAL
                    setColor(CockpitTheme.dangerTint)
                    setStroke(maxOf(1, dp(1)), CockpitTheme.dangerRed)
                }
                sendBtn.isEnabled = true
                sendBtn.alpha = 1f
                sendBtn.contentDescription = uiText("Stop turn", "Detener turno")
                sendBtn.setOnClickListener { stop() }
            }
            hasText -> {
                val canSend = localAiMode || node != null
                sendBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.ARROW_UP, dp(18), CockpitTheme.primaryFg))
                sendBtn.background = android.graphics.drawable.GradientDrawable().apply {
                    shape = android.graphics.drawable.GradientDrawable.OVAL
                    setColor(CockpitTheme.primaryBg)
                }
                sendBtn.isEnabled = canSend
                sendBtn.alpha = if (canSend) 1f else 0.35f
                sendBtn.contentDescription = if (showSteer) uiText("Queue message", "Poner mensaje en fila") else uiText("Send message", "Enviar mensaje")
                sendBtn.setOnClickListener { send() }
            }
            lvActive -> {
                val liveBg = when (lvSnap?.state) {
                    LiveVoiceState.CONNECTING -> CockpitTheme.workingAmber
                    LiveVoiceState.SPEAKING, LiveVoiceState.EXECUTING_TOOL -> CockpitTheme.primaryBg
                    else -> CockpitTheme.connectedGreen
                }
                sendBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.LIVE_VOICE_WAVE, dp(18), CockpitTheme.primaryFg))
                sendBtn.background = android.graphics.drawable.GradientDrawable().apply {
                    shape = android.graphics.drawable.GradientDrawable.OVAL
                    setColor(liveBg)
                }
                sendBtn.isEnabled = true
                sendBtn.alpha = 1f
                sendBtn.contentDescription = uiText("End Live Voice", "Finalizar Voz en Vivo")
                sendBtn.setOnClickListener { toggleLiveVoiceFromAdaptiveButton() }
            }
            else -> {
                sendBtn.setImageDrawable(CockpitIcons.drawable(CockpitIcon.LIVE_VOICE_WAVE, dp(18), CockpitTheme.primaryFg))
                sendBtn.background = android.graphics.drawable.GradientDrawable().apply {
                    shape = android.graphics.drawable.GradientDrawable.OVAL
                    setColor(CockpitTheme.primaryBg)
                }
                sendBtn.isEnabled = true
                sendBtn.alpha = 1f
                sendBtn.contentDescription = uiText("Start Live Voice", "Iniciar Voz en Vivo")
                sendBtn.setOnClickListener { toggleLiveVoiceFromAdaptiveButton() }
            }
        }

        if (modeChanged) {
            sendBtn.animate().cancel()
            if (!started || !sendBtn.isShown || !android.animation.ValueAnimator.areAnimatorsEnabled()) {
                sendBtn.scaleX = 1f
                sendBtn.scaleY = 1f
                return
            }
            sendBtn.scaleX = 0.84f
            sendBtn.scaleY = 0.84f
            sendBtn.animate()
                .scaleX(1f)
                .scaleY(1f)
                .setDuration(170L)
                .setInterpolator(android.view.animation.DecelerateInterpolator())
                .start()
        }
    }

    internal fun updateAiPillUi() {
        if (!::aiPill.isInitialized) return
        val landscape = isLandscape()
        val isAuto = selectedModelId.isNullOrBlank()
        aiPill.background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 16)
        if (localAiMode) {
            val k = store.get("phone_ai_key").orEmpty()
            val localLabel = if (k.startsWith("sk-or-")) "OpenRouter" else "Gemini"
            val localBrand = CockpitBrandIcons.resolve(localLabel, localLabel)
            aiPillIcon.setImageDrawable(CockpitBrandIcons.drawable(localBrand, dp(14)))
            aiPillLabel.text = localLabel
            aiPillPace.text = "· Local"
            aiPillPace.visibility = View.VISIBLE
            input.hint = uiText("Type without a PC…", "Escribe en modo sin PC…")
            updateSendStopUi()
            return
        }
        val activeThreadObj = threads().find { it.optString("id") == selected }
        val activeModelHint = activeThreadObj?.optString("model").orEmpty()
        val activeProviderHint = activeThreadObj?.optString("provider").orEmpty()
        val shortHint = shortModelDisplayName(activeModelHint)
        val fullModel = (selectedModelLabel ?: selectedModelId.orEmpty()).ifBlank { activeModelHint }
        val pillBrand = if (isAuto && activeModelHint.isBlank() && activeProviderHint.isBlank()) {
            CockpitAiBrand.AUTO
        } else {
            CockpitBrandIcons.resolve(activeProviderHint, fullModel.ifBlank { activeModelHint })
        }
        aiPillIcon.setImageDrawable(CockpitBrandIcons.drawable(pillBrand, dp(14)))
        val labelText = if (landscape) {
            if (isAuto) {
                if (activeModelHint.isNotBlank()) "Auto · $activeModelHint" else uiText("Automatic", "Automático")
            } else {
                fullModel.ifBlank { uiText("Automatic", "Automático") }
            }
        } else {
            if (isAuto) {
                if (shortHint.isNotBlank()) shortHint else "Auto"
            } else {
                shortModelDisplayName(selectedModelLabel ?: selectedModelId.orEmpty()).ifBlank { "Auto" }
            }
        }
        aiPillLabel.text = labelText
        val paceTag = if (proMode) {
            when (selectedEffort) {
                "low" -> uiText("Low", "Bajo")
                "medium" -> "Med"
                "high" -> uiText("High", "Alto")
                "xhigh" -> "XHigh"
                "max" -> uiText("Max", "Máx")
                else -> if (labelText.equals("Auto", ignoreCase = true) || labelText.startsWith("Auto ·")) "" else "Auto"
            }
        } else {
            if (selectedEffort == "xhigh") {
                "XHigh"
            } else {
                when (simplePaceIndex()) {
                    0 -> uiText("Fast", "Rápido")
                    2 -> uiText("Deep", "Profundo")
                    else -> if (landscape) uiText("Balanced", "Equilibrado") else uiText("Bal.", "Equil.")
                }
            }
        }
        val permTag = if (landscape && !localAiMode) {
            when (selectedProfile) {
                "AcceptEdits" -> uiText("Edit", "Editar")
                "FullAutoBypass" -> "Full Auto"
                else -> uiText("Read", "Lectura")
            }
        } else {
            ""
        }
        val metaParts = listOf(paceTag, permTag).filter { it.isNotBlank() }
        aiPillPace.text = if (metaParts.isNotEmpty()) "· ${metaParts.joinToString(" · ")}" else ""
        aiPillPace.visibility = if (metaParts.isNotEmpty()) View.VISIBLE else View.GONE
        input.hint = when {
            localAiMode -> uiText("Type on your phone…", "Escribe en modo teléfono…")
            proMode -> uiText("Type or guide the agent…", "Escribe o guía al agente…")
            else -> uiText("Type a message…", "Escribe un mensaje…")
        }
        updateSendStopUi()
    }

    internal fun updateLayoutForConnection() {
        val hasNode = node != null
        val inLocalAi = localAiMode
        if (!hasNode || inLocalAi) companion.bind(null)
        topBar.visibility = if (hasNode || inLocalAi) View.VISIBLE else View.GONE
        pairingScroll.visibility = if (hasNode || inLocalAi) View.GONE else View.VISIBLE
        chatScroll.visibility = if (hasNode || inLocalAi) View.VISIBLE else View.GONE
        dockContainer.visibility = if (hasNode || inLocalAi) View.VISIBLE else View.GONE
        menuBtn.visibility = if (hasNode || inLocalAi) View.VISIBLE else View.INVISIBLE
        if (::menuBtnIcon.isInitialized) {
            menuBtnIcon.setImageDrawable(CockpitIcons.drawable(CockpitIcon.PANEL_LEFT_CLOSED, dp(20), CockpitTheme.ink))
        }
        updateAiPillUi()
        updateTransportIndicator()
        if (!hasNode && !inLocalAi) {
            updateNavBarsHidden(false)
            setScrollTopButtonVisible(false)
            if (::runningStripScroll.isInitialized) runningStripScroll.visibility = View.GONE
            hostTitle.text = "Cockpit"
            headerStatusRow.visibility = View.GONE
            headerWorkingRipple.visibility = View.GONE
            statusLine.visibility = View.GONE
            hasActiveDiffs = false
        } else if (inLocalAi) {
            if (::runningStripScroll.isInitialized) runningStripScroll.visibility = View.GONE
            hostTitle.text = currentLocalChatTitle()
            headerWorkingRipple.visibility = View.GONE
            statusLine.text = uiText("Local AI · no PC", "IA local · sin PC")
            statusLine.visibility = View.VISIBLE
            headerStatusRow.visibility = View.VISIBLE
            hasActiveDiffs = false
        }
    }

    private fun updateChatProgress(target: Node) {
        if (localAiMode) {
            previousProgress = null
            prevRunningByThread = emptyMap()
            prevAttnByThread = emptyMap()
            return
        }
        if (prevProgressNodeUrl != target.url) {
            prevProgressNodeUrl = target.url
            prevRunningByThread = emptyMap()
            prevAttnByThread = emptyMap()
        }
        val all = threads()
        val nextRunning = HashMap<String, Boolean>(all.size)
        val nextAttn = HashMap<String, String>(all.size)
        for (t in all) {
            val id = t.optString("id").takeIf { it.isNotBlank() } ?: continue
            val isRun = t.optBoolean("running", false)
            nextRunning[id] = isRun
            val attn = t.optString("needs_attention").takeUnless { it.isBlank() || it == "null" }.orEmpty()
            nextAttn[id] = attn
            val cleanTitle = cleanMobileThreadTitle(t.optString("title"), t.optJSONArray("turns")).ifBlank { "Cockpit" }
            val watchingThis = started && id == selected
            val sig = CockpitBgWatcherService.threadCompletionSignature(t.optJSONArray("turns"))
            if (watchingThis) {
                if (!isRun && sig.isNotEmpty()) CockpitBgWatcherService.markThreadReplySeen(this, id, sig)
                if (attn.isNotBlank()) CockpitBgWatcherService.markThreadAttnSeen(this, id, attn)
                CockpitBgWatcherService.cancelThreadNotification(this, id)
            } else if (attn.isNotBlank() && attn != prevAttnByThread[id].orEmpty() && !CockpitBgWatcherService.isThreadAttnSeen(this, id, attn)) {
                CockpitBgWatcherService.markThreadAttnSeen(this, id, attn)
                postLocalAlert(
                    uiText("Attention · $cleanTitle", "Atención · $cleanTitle"),
                    attn,
                    CockpitBgWatcherService.notifIdForThread(id),
                    threadId = id,
                )
            } else if (prevRunningByThread[id] == true && !isRun && sig.isNotEmpty() && !CockpitBgWatcherService.isThreadReplySeen(this, id, sig)) {
                CockpitBgWatcherService.markThreadReplySeen(this, id, sig)
                val turnsArr = t.optJSONArray("turns")
                var snippet: String? = null
                if (turnsArr != null) {
                    for (ix in turnsArr.length() - 1 downTo 0) {
                        val tu = turnsArr.optJSONObject(ix) ?: continue
                        if (tu.optBoolean("user", false)) continue
                        snippet = tu.optString("error").takeUnless { it.isBlank() || it == "null" }
                            ?: tu.optString("text").lines()
                                .map { it.trim().trimStart('#', '-', '*', '>', '`', ' ') }
                                .firstOrNull { it.isNotBlank() }
                        if (snippet != null) break
                    }
                }
                postLocalAlert(
                    uiText("Chat complete · $cleanTitle", "Chat completado · $cleanTitle"),
                    snippet ?: uiText("Your agent on PC has finished.", "Tu agente en la PC terminó."),
                    CockpitBgWatcherService.notifIdForThread(id),
                    threadId = id,
                )
            }
        }
        prevRunningByThread = nextRunning
        prevAttnByThread = nextAttn

        val thread = all.find { it.optString("id") == selected }
        val current = ChatProgress(
            server = target.url, thread = thread?.optString("id"),
            running = thread?.optBoolean("running") == true,
            queued = (thread?.optInt("queued") ?: 0).coerceAtLeast(0), connected = isConnected,
        )
        if (started && hasWindowFocus()) {
            @Suppress("DEPRECATION")
            current.announcement(previousProgress)?.let { hostTitle.announceForAccessibility(it) }
        }
        previousProgress = current
    }

    internal fun refresh() {
        val ticket = refreshSession.current ?: return
        if (localAiMode) {
            ui.removeCallbacks(refreshTick)
            return
        }
        val target = node ?: run {
            updateLayoutForConnection()
            return
        }
        if (loading || isDestroyed) return
        loading = true
        pollWorker.execute {
            val result = runCatching {
                refreshSession.checkActive(ticket)
                if (hasPendingOutbox(target)) {
                    flushOutboxAsync(target)
                }
                refreshSession.checkActive(ticket)
                if (helloDoneForNodeUrl != target.url) {
                    stateEtag = null
                    lastPendingCheckMs = 0L
                    lastKnownPendingCount = null
                    consecutiveNotModified = 0
                }
                var trustedFromHello: Boolean? = null
                if (helloDoneForNodeUrl != target.url) {
                    val hello = runCatching { callNode(target, "/v1/hello") }.getOrNull()
                    if (hello != null) {
                        helloDoneForNodeUrl = target.url
                        if (hello.has("trusted")) trustedFromHello = hello.optBoolean("trusted")
                    }
                    refreshSession.checkActive(ticket)
                }
                val useLongPoll = stateEtag != null && isConnected
                val statePath = if (useLongPoll) "/v1/state?wait=8" else "/v1/state"
                val pollStartMs = System.currentTimeMillis()
                val stateRes = callNodeConditional(target, statePath, stateEtag)
                val pollElapsedMs = System.currentTimeMillis() - pollStartMs
                refreshSession.checkActive(ticket)
                val stateOpt: JSONObject? = if (stateRes.notModified) {
                    consecutiveNotModified = (consecutiveNotModified + 1).coerceAtMost(30)
                    null
                } else {
                    consecutiveNotModified = 0
                    stateEtag = stateRes.etag
                    stateRes.json
                }
                val trusted = if (stateOpt != null && stateOpt.has("trusted")) {
                    helloDoneForNodeUrl = target.url
                    stateOpt.optBoolean("trusted")
                } else {
                    trustedFromHello
                }
                val pendingCount: Int? = if (stateOpt != null && stateOpt.has("pending_device_requests")) {
                    stateOpt.optInt("pending_device_requests", 0).also { lastKnownPendingCount = it }
                } else if (stateRes.notModified) {
                    lastKnownPendingCount
                } else {
                    null
                }
                val nowMs = System.currentTimeMillis()
                val shouldCheckPending = if (pendingCount != null) {
                    pendingCount > 0
                } else {
                    (nowMs - lastPendingCheckMs) >= 30_000L
                }
                val pendingReq = if (shouldCheckPending) {
                    lastPendingCheckMs = nowMs
                    runCatching {
                        callNode(target, "/v1/device/pending").optJSONArray("requests")?.optJSONObject(0)
                    }.getOrNull()
                } else {
                    null
                }
                val serverLongPolled = useLongPoll && (!stateRes.notModified || pollElapsedMs >= 1_500L)
                Pair(Triple(stateOpt, trusted, pendingReq), Pair(!stateRes.notModified, serverLongPolled))
            }
            ui.post {
                loading = false
                if (!refreshSession.accepts(ticket) || node != target) {
                    if (started && !isDestroyed) refresh()
                    return@post
                }
                var stateChanged = false
                var serverLongPolled = false
                if (!isDestroyed) {
                    result.onSuccess { (triple, meta) ->
                        val (state, trusted, pendingReq) = triple
                        stateChanged = meta.first
                        serverLongPolled = meta.second
                        consecutivePollFailures = 0
                        isConnected = true
                        if (trusted != null) isTrustedDevice = trusted
                        if (state != null) {
                            snapshot = state
                            cacheCloudConfigFromDesktop(state)
                            if (themeSyncWithDesktop) {
                                val remoteTheme = state.optJSONObject("theme")
                                val rid = remoteTheme?.optString("id")?.takeIf { it.isNotBlank() }
                                val rmono = remoteTheme?.optBoolean("monochrome_accent", false) ?: false
                                val rglass = remoteTheme?.optBoolean("glass", true) ?: true
                                val rpct = remoteTheme?.optInt("glass_opacity_pct", 55) ?: 55
                                val rwpRev = remoteTheme?.optLong("wallpaper_rev", 0L) ?: 0L
                                if (rid != null && (rid != CockpitTheme.currentId || rmono != CockpitTheme.monochromeAccent || rglass != CockpitTheme.glassEnabled || rpct != CockpitTheme.glassOpacityPct)) {
                                    applyThemeAndRebuild(rid, rmono, persistManual = false, glass = rglass, glassOpacityPct = rpct)
                                }
                                if (remoteTheme != null && remoteTheme.has("wallpaper_rev")) {
                                    syncDesktopWallpaperIfNeeded(target, rwpRev)
                                }
                            }
                            renderState()
                            updateChatProgress(target)
                        } else {
                            updateTransportIndicator()
                        }
                        if (pushRegisteredFor != target.url) {
                            pushRegisteredFor = target.url
                            ensureNotificationPermissionIfNeeded()
                            worker.execute {
                                runCatching {
                                    callNode(
                                        target,
                                        "/v1/push/register",
                                        JSONObject().put("platform", "android"),
                                    )
                                }
                            }
                        }
                        if (pendingReq != null) {
                            val reqId = pendingReq.optString("id")
                            if (reqId.isNotBlank() && reqId != shownDeviceReqId) {
                                postLocalAlert(
                                    pendingReq.optString("title", uiText("Approval required", "Aprobación requerida")),
                                    pendingReq.optString("body", uiText("An agent on your PC needs confirmation.", "Un agente en tu PC espera confirmación.")),
                                    9012,
                                )
                            }
                            handleDeviceRequest(target, pendingReq)
                        }
                    }.onFailure { err ->
                        consecutivePollFailures = (consecutivePollFailures + 1).coerceAtMost(6)
                        isConnected = false
                        updateChatProgress(target)
                        updateTransportIndicator()
                        statusLine.text = shortNetError(err)
                        statusLine.visibility = View.VISIBLE
                    }
                }
                ui.removeCallbacks(refreshTick)
                if (localAiMode) return@post
                val recentlySent = (System.currentTimeMillis() - lastSentAtMs) < 15_000L
                val delayMs = when {
                    consecutivePollFailures > 0 -> (5_000L shl (consecutivePollFailures - 1).coerceAtMost(3)).coerceAtMost(30_000L)
                    !stateChanged && !serverLongPolled -> when {
                        isRunning || recentlySent -> 1_800L
                        consecutiveNotModified >= 12 -> 12_000L
                        consecutiveNotModified >= 6 -> 8_000L
                        else -> 5_000L
                    }
                    stateChanged -> if (isRunning || recentlySent) 120L else 250L
                    isRunning || recentlySent || consecutiveNotModified < 6 -> 150L
                    else -> 2_000L
                }
                if (started && !isDestroyed) ui.postDelayed(refreshTick, delayMs)
            }
        }
    }

    internal fun syncSelectedConfigFromThread(thread: JSONObject?, force: Boolean = false) {
        if (localAiMode || thread == null) return
        val hasMeta = thread.has("model_id") || thread.has("model_auto") ||
            thread.has("effort") || thread.has("profile")
        if (!hasMeta) return
        val tid = thread.optString("id")
        val modelAuto = thread.optBoolean("model_auto", false)
        val modelId = thread.optString("model_id").takeUnless { it.isBlank() || it == "null" }
        val modelLabel = thread.optString("model_label").takeUnless { it.isBlank() || it == "null" }
            ?: thread.optString("model").takeUnless { it.isBlank() || it == "null" }
        val effort = thread.optString("effort").takeUnless { it.isBlank() || it == "null" }
        val profile = thread.optString("profile").takeUnless { it.isBlank() || it == "null" }
        val key = "$tid|$modelAuto|${modelId.orEmpty()}|${modelLabel.orEmpty()}|${effort.orEmpty()}|${profile.orEmpty()}"
        if (!force) {
            if (key == lastSyncedThreadConfigKey) return
            if (System.currentTimeMillis() < suppressRemoteConfigUntilMs) return
        }
        lastSyncedThreadConfigKey = key
        if (modelAuto) {
            selectedModelId = null
            selectedModelLabel = null
        } else if (modelId != null) {
            selectedModelId = modelId
            selectedModelLabel = modelLabel
                ?: connectedModelsFromSnapshot().find { it.id == modelId }?.label
                ?: modelId
        }
        if (effort != null) selectedEffort = effort
        if (profile != null) selectedProfile = profile
    }

    internal fun pushThreadConfigToDesktop() {
        suppressRemoteConfigUntilMs = System.currentTimeMillis() + 2_500L
        if (localAiMode) return
        val target = node ?: return
        val threadId = selected ?: return
        val effModel = selectedModelId ?: "auto"
        val effEffort = selectedEffort
        val effProfile = selectedProfile
        lastSyncedThreadConfigKey = "$threadId|${selectedModelId == null}|${selectedModelId.orEmpty()}|${selectedModelLabel.orEmpty()}|$effEffort|$effProfile"
        stateEtag = null
        val body = JSONObject()
            .put("thread", threadId)
            .put("model", effModel)
            .put("effort", effEffort)
            .put("profile", effProfile)
        worker.execute {
            runCatching { callNode(target, "/v1/thread/config", body) }
        }
    }

    internal fun threads(): List<JSONObject> {
        val array = snapshot.optJSONArray("threads") ?: return emptyList()
        return (0 until array.length()).mapNotNull { array.optJSONObject(it) }
    }

    internal fun send() {
        inlineDictation?.stop()
        val text = input.text.toString().trim()
        val attachmentsToSend = pendingAttachments.toList()
        if (text.isEmpty() && attachmentsToSend.isEmpty()) return
        if (localAiMode) {
            if (text.isEmpty()) {
                showNotice(uiText("File attachments require a connected PC", "Adjuntar archivos requiere una PC conectada"))
                return
            }
            sendLocalAi(text)
            return
        }
        val target = node ?: return
        val submitted = chatDrafts.owner
        val thread = selected ?: UUID.randomUUID().toString().also { selected = it }
        if (text.toByteArray().size > 24_000) {
            statusLine.text = uiText("The message is too long.", "El mensaje supera el tamaño permitido.")
            statusLine.visibility = View.VISIBLE
            return
        }
        val promptText = text.ifEmpty { uiText("Attachment", "Adjunto") }
        val prompt = JSONObject().put("id", UUID.randomUUID().toString()).put("thread", thread).put("text", promptText)
        selectedProjectFilter?.let { prompt.put("project", it) }
        selectedModelId?.let { prompt.put("model", it) }
        if (selectedEffort != "auto") prompt.put("effort", selectedEffort)
        if (selectedProfile != "SafeReadOnly") prompt.put("profile", selectedProfile)
        sendBtn.isEnabled = false
        lastSentAtMs = System.currentTimeMillis()
        if (attachmentsToSend.isNotEmpty()) {
            pendingAttachments.clear()
            renderPendingAttachments()
            statusLine.text = uiText("Uploading attachments…", "Subiendo adjuntos…")
            statusLine.visibility = View.VISIBLE
        }
        worker.execute {
            val uploadedPaths = JSONArray()
            var uploadErr: String? = null
            for (att in attachmentsToSend) {
                val b64 = android.util.Base64.encodeToString(att.bytes, android.util.Base64.NO_WRAP)
                val upRes = runCatching {
                    callNode(target, "/v1/upload", JSONObject().put("name", att.name).put("data_b64", b64))
                }
                val savedPath = upRes.getOrNull()?.optString("path")?.trim().orEmpty()
                if (savedPath.isNotEmpty()) {
                    uploadedPaths.put(savedPath)
                } else {
                    uploadErr = upRes.exceptionOrNull()?.message ?: uiText("upload failed", "error al subir")
                    break
                }
            }
            if (uploadErr != null) {
                ui.post {
                    pendingAttachments.addAll(0, attachmentsToSend)
                    renderPendingAttachments()
                    statusLine.text = uiText("Upload failed: ", "Error al subir adjunto: ") + uploadErr
                    statusLine.visibility = View.VISIBLE
                    sendBtn.isEnabled = true
                    updateSendStopUi()
                }
                return@execute
            }
            if (uploadedPaths.length() > 0) {
                prompt.put("attachments", uploadedPaths)
            }
            val stored = runCatching {
                val name = "outbox:${target.url}"
                val pending = JSONArray(store.get(name) ?: "[]").put(prompt)
                store.put(name, pending.toString())
            }
            ui.post {
                if (stored.isSuccess) chatDrafts.finish(submitted, text)
                statusLine.text = if (stored.isSuccess) uiText("Sending…", "Enviando…") else uiText("Couldn’t save message", "No se pudo guardar el mensaje")
                statusLine.visibility = View.VISIBLE
                updateSendStopUi()
            }
            if (stored.isSuccess) {
                flushOutboxOnWorker(target)
            }
        }
    }

    private fun hasPendingOutbox(target: Node): Boolean = runCatching {
        val raw = store.get("outbox:${target.url}") ?: return false
        raw.length > 2 && JSONArray(raw).length() > 0
    }.getOrDefault(false)

    private fun flushOutboxAsync(target: Node) {
        worker.execute { flushOutboxOnWorker(target) }
    }

    /** Always runs on single-threaded `worker`, decoupled from `pollWorker` long-polls. */
    private fun flushOutboxOnWorker(target: Node) {
        val name = "outbox:${target.url}"
        var sentAny = false
        val res = runCatching {
            for (step in 0 until 8) {
                if (isDestroyed || node != target) break
                val array = JSONArray(store.get(name) ?: "[]")
                if (array.length() == 0) break
                val head = array.getJSONObject(0)
                callNode(target, "/v1/prompt", head)
                val latest = JSONArray(store.get(name) ?: "[]")
                val headId = head.optString("id")
                val remaining = JSONArray()
                var dropped = false
                for (j in 0 until latest.length()) {
                    val item = latest.getJSONObject(j)
                    if (!dropped && headId.isNotBlank() && item.optString("id") == headId) {
                        dropped = true
                    } else if (!dropped && headId.isBlank() && j == 0) {
                        dropped = true
                    } else {
                        remaining.put(item)
                    }
                }
                store.put(name, remaining.toString())
                sentAny = true
            }
        }
        ui.post {
            if (isDestroyed || node != target) return@post
            res.onSuccess {
                if (sentAny) {
                    consecutivePollFailures = 0
                    statusLine.visibility = View.GONE
                    // If pollWorker is idle between long-polls, kick it immediately; otherwise the open
                    // GET /v1/state?wait=8 wakes in <50 ms as soon as PC publishes the dispatched turn.
                    if (!loading && started) {
                        ui.removeCallbacks(refreshTick)
                        refresh()
                    }
                }
            }.onFailure { err ->
                statusLine.text = shortNetError(err)
                statusLine.visibility = View.VISIBLE
            }
        }
    }

    internal fun stop() {
        val target = node ?: return
        val thread = selected ?: return
        worker.execute {
            val sent = runCatching { callNode(target, "/v1/stop", JSONObject().put("thread", thread)) }.isSuccess
            ui.post {
                statusLine.text = if (sent) uiText("Stop requested", "Parada solicitada") else uiText("The device didn’t receive the request", "El equipo no recibió la solicitud")
                refresh()
            }
        }
    }

    internal fun steerNow() {
        val target = node ?: return
        val thread = selected ?: return
        val text = input.text.toString().trim()
        if (text.isEmpty()) {
            this.showNotice(uiText("Type your instructions in the message field first", "Escribe primero la guía en la caja de texto"))
            return
        }
        val submitted = chatDrafts.owner
        worker.execute {
            val res = runCatching { callNode(target, "/v1/steer", JSONObject().put("thread", thread).put("text", text)) }
            ui.post {
                if (res.isSuccess) {
                    chatDrafts.finish(submitted, text)
                    statusLine.text = uiText("Instructions sent to the running agent", "Guía enviada en vivo al agente")
                } else {
                    statusLine.text = uiText("Couldn’t guide the agent: ", "Error al guiar: ") + (res.exceptionOrNull()?.message ?: uiText("network", "red"))
                }
            }
        }
    }

    companion object {
        internal const val EXTRA_OPEN_THREAD_ID = "cockpit_open_thread_id"
        private const val REQUEST_POST_NOTIFICATIONS = 402
    }
}
