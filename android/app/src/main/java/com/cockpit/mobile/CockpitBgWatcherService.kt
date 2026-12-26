package com.cockpit.mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import java.net.HttpURLConnection
import java.net.URI
import java.util.concurrent.atomic.AtomicBoolean
import org.json.JSONArray
import org.json.JSONObject

/**
 * Lightweight pure-SDK background turn watcher.
 * Started ONLY when the user leaves Cockpit while one or more PC chats are actively running,
 * and stops itself automatically as soon as all running chats finish (or when Cockpit resumes).
 */
class CockpitBgWatcherService : Service() {
    private val runningFlag = AtomicBoolean(false)
    private var workerThread: Thread? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        val url = intent?.getStringExtra(EXTRA_URL).orEmpty()
        val token = intent?.getStringExtra(EXTRA_TOKEN).orEmpty()
        if (url.isBlank() || token.isBlank()) {
            stopSelf()
            return START_NOT_STICKY
        }
        val node = Node(
            url = url,
            token = token,
            host = intent?.getStringExtra(EXTRA_HOST).orEmpty(),
            remoteUrl = intent?.getStringExtra(EXTRA_REMOTE_URL).orEmpty(),
            deviceId = intent?.getStringExtra(EXTRA_DEVICE_ID).orEmpty(),
            meshKey = intent?.getStringExtra(EXTRA_MESH_KEY).orEmpty(),
            nodeId = intent?.getStringExtra(EXTRA_NODE_ID).orEmpty(),
        )
        val activeEp = intent?.getStringExtra(EXTRA_ACTIVE_EP).orEmpty()
        val initialRunning = intent?.getStringArrayListExtra(EXTRA_RUNNING_IDS)?.toSet().orEmpty()

        startAsForeground(node.host.ifBlank { "PC" })

        runningFlag.set(false)
        workerThread?.interrupt()
        runningFlag.set(true)
        workerThread = Thread({
            watchLoop(node, activeEp, initialRunning)
            stopSelf()
        }, "cockpit-bg-watcher").apply {
            isDaemon = true
            start()
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        runningFlag.set(false)
        workerThread?.interrupt()
        workerThread = null
        super.onDestroy()
    }

    private fun startAsForeground(hostName: String) {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val ch = NotificationChannel(
                WATCH_CHANNEL_ID,
                uiText("Active PC tasks", "Tareas activas en PC"),
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                setShowBadge(false)
            }
            nm?.createNotificationChannel(ch)
        }
        val openIntent = Intent(this, CockpitActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val pi = PendingIntent.getActivity(
            this,
            9001,
            openIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, WATCH_CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        val notif = builder
            .setSmallIcon(R.mipmap.ic_launcher)
            .setContentTitle("Cockpit · $hostName")
            .setContentText(uiText("Waiting for agent reply…", "Esperando respuesta del agente…"))
            .setOngoing(true)
            .setContentIntent(pi)
            .build()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(WATCH_NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            startForeground(WATCH_NOTIF_ID, notif)
        }
    }

    private fun watchLoop(node: Node, initialEp: String, initialRunning: Set<String>) {
        var etag: String? = null
        var prevRunning = initialRunning.associateWith { true }.toMutableMap()
        val prevAttn = mutableMapOf<String, String>()
        var consecutiveErrors = 0
        val deadlineMs = System.currentTimeMillis() + 45L * 60_000L

        while (runningFlag.get() && System.currentTimeMillis() < deadlineMs) {
            val res = runCatching { fetchStateOnce(node, initialEp, etag) }.getOrNull()
            if (!runningFlag.get()) break
            if (res == null) {
                consecutiveErrors = (consecutiveErrors + 1).coerceAtMost(6)
                try {
                    Thread.sleep(minOf(15_000L, 2_500L * consecutiveErrors))
                } catch (_: InterruptedException) {
                    break
                }
                continue
            }
            consecutiveErrors = 0
            if (res.etag != null) etag = res.etag
            val state = res.json ?: continue
            val threads = state.optJSONArray("threads") ?: JSONArray()
            val nowRunning = mutableMapOf<String, Boolean>()
            var anyRunning = false

            for (i in 0 until threads.length()) {
                val t = threads.optJSONObject(i) ?: continue
                val id = t.optString("id").takeIf { it.isNotBlank() } ?: continue
                val isRun = t.optBoolean("running", false)
                if (isRun) anyRunning = true
                nowRunning[id] = isRun

                val title = cleanMobileThreadTitle(t.optString("title"), t.optJSONArray("turns")).ifBlank { "Cockpit" }
                val attn = t.optString("needs_attention").takeUnless { it.isBlank() || it == "null" }.orEmpty()
                val oldAttn = prevAttn[id].orEmpty()
                val sig = threadCompletionSignature(t.optJSONArray("turns"))

                if (attn.isNotBlank() && attn != oldAttn && !isThreadAttnSeen(this, id, attn)) {
                    markThreadAttnSeen(this, id, attn)
                    postAlertNotification(
                        title = uiText("Attention · $title", "Atención · $title"),
                        body = attn,
                        notifId = notifIdForThread(id),
                        threadId = id,
                    )
                } else if (prevRunning[id] == true && !isRun && sig.isNotEmpty() && !isThreadReplySeen(this, id, sig)) {
                    markThreadReplySeen(this, id, sig)
                    val snippet = extractLastReplySnippet(t.optJSONArray("turns"))
                        ?: uiText("Your agent on PC has finished.", "Tu agente en la PC terminó.")
                    postAlertNotification(
                        title = uiText("Chat complete · $title", "Chat completado · $title"),
                        body = snippet,
                        notifId = notifIdForThread(id),
                        threadId = id,
                    )
                }
                prevAttn[id] = attn
            }
            prevRunning = nowRunning
            if (!anyRunning) break
            try {
                Thread.sleep(600L)
            } catch (_: InterruptedException) {
                break
            }
        }
    }

    private data class PollReply(val json: JSONObject?, val etag: String?)

    private fun fetchStateOnce(node: Node, activeEp: String, etag: String?): PollReply? {
        val path = if (etag != null) "/v1/state?wait=12" else "/v1/state"
        val bases = listOf(activeEp, node.url, node.remoteUrl)
            .map { it.trim().trimEnd('/') }
            .filter { it.isNotBlank() }
            .distinct()
        for (base in bases) {
            val hit = runCatching {
                if (node.hasMeshE2ee) {
                    val res = callMeshRaw(base, node, "GET", path, null, connectMs = 5_000, ifNoneMatch = etag)
                    when (res.status) {
                        304 -> PollReply(null, res.etag ?: etag)
                        in 200..299 -> PollReply(JSONObject(res.body ?: "{}"), res.etag)
                        else -> null
                    }
                } else {
                    val conn = (URI("$base$path").toURL().openConnection() as HttpURLConnection)
                    try {
                        conn.connectTimeout = 5_000
                        conn.readTimeout = 18_000
                        conn.instanceFollowRedirects = false
                        conn.setRequestProperty("Authorization", "Bearer ${node.token}")
                        if (!etag.isNullOrBlank()) conn.setRequestProperty("If-None-Match", etag)
                        when (conn.responseCode) {
                            304 -> PollReply(null, conn.getHeaderField("ETag") ?: etag)
                            in 200..299 -> {
                                val text = conn.inputStream.bufferedReader().use { it.readText() }
                                PollReply(JSONObject(text), conn.getHeaderField("ETag"))
                            }
                            else -> null
                        }
                    } finally {
                        conn.disconnect()
                    }
                }
            }.getOrNull()
            if (hit != null) return hit
        }
        return null
    }

    private fun extractLastReplySnippet(turns: JSONArray?): String? {
        if (turns == null) return null
        for (i in turns.length() - 1 downTo 0) {
            val tu = turns.optJSONObject(i) ?: continue
            if (tu.optBoolean("user", false)) continue
            val err = tu.optString("error").takeUnless { it.isBlank() || it == "null" }
            if (err != null) return err.take(180)
            val txt = tu.optString("text")
            val line = txt.lines()
                .map { it.trim().trimStart('#', '-', '*', '>', '`', ' ') }
                .firstOrNull { it.isNotBlank() }
            if (line != null) return line.take(180)
        }
        return null
    }

    private fun postAlertNotification(title: String, body: String, notifId: Int, threadId: String) {
        runCatching {
            val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val ch = NotificationChannel(
                    ALERT_CHANNEL_ID,
                    uiText("Cockpit alerts", "Alertas de Cockpit"),
                    NotificationManager.IMPORTANCE_HIGH,
                ).apply {
                    enableVibration(true)
                }
                nm.createNotificationChannel(ch)
            }
            val openIntent = Intent(this, CockpitActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
                putExtra(CockpitActivity.EXTRA_OPEN_THREAD_ID, threadId)
            }
            val pi = PendingIntent.getActivity(
                this,
                notifId,
                openIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                Notification.Builder(this, ALERT_CHANNEL_ID)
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

    companion object {
        private const val WATCH_CHANNEL_ID = "cockpit_bg_watch"
        private const val ALERT_CHANNEL_ID = "cockpit_alerts"
        private const val NOTIF_SEEN_PREFS = "cockpit_notif_seen"
        private const val WATCH_NOTIF_ID = 9001

        internal fun notifIdForThread(threadId: String): Int = 9100 + (threadId.hashCode() and 0x3FF)

        internal fun threadCompletionSignature(turns: JSONArray?): String {
            if (turns == null || turns.length() == 0) return ""
            for (i in turns.length() - 1 downTo 0) {
                val tu = turns.optJSONObject(i) ?: continue
                if (tu.optBoolean("user", false)) continue
                val err = tu.optString("error").takeUnless { it.isBlank() || it == "null" }.orEmpty()
                val txt = tu.optString("text")
                return "${turns.length()}:$i:${txt.length}:${txt.hashCode()}:${err.hashCode()}"
            }
            return ""
        }

        internal fun isThreadReplySeen(context: Context, threadId: String, sig: String): Boolean {
            if (sig.isEmpty()) return true
            val prefs = context.getSharedPreferences(NOTIF_SEEN_PREFS, Context.MODE_PRIVATE)
            return prefs.getString("reply:$threadId", null) == sig
        }

        internal fun markThreadReplySeen(context: Context, threadId: String, sig: String) {
            if (sig.isEmpty()) return
            context.getSharedPreferences(NOTIF_SEEN_PREFS, Context.MODE_PRIVATE)
                .edit()
                .putString("reply:$threadId", sig)
                .apply()
        }

        internal fun isThreadAttnSeen(context: Context, threadId: String, attn: String): Boolean {
            if (attn.isBlank()) return true
            val prefs = context.getSharedPreferences(NOTIF_SEEN_PREFS, Context.MODE_PRIVATE)
            return prefs.getString("attn:$threadId", null) == attn
        }

        internal fun markThreadAttnSeen(context: Context, threadId: String, attn: String) {
            if (attn.isBlank()) return
            context.getSharedPreferences(NOTIF_SEEN_PREFS, Context.MODE_PRIVATE)
                .edit()
                .putString("attn:$threadId", attn)
                .apply()
        }

        internal fun cancelThreadNotification(context: Context, threadId: String?) {
            if (threadId.isNullOrBlank()) return
            runCatching {
                val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                nm?.cancel(notifIdForThread(threadId))
            }
        }
        private const val ACTION_STOP = "com.cockpit.mobile.STOP_WATCHER"
        private const val EXTRA_URL = "url"
        private const val EXTRA_TOKEN = "token"
        private const val EXTRA_HOST = "host"
        private const val EXTRA_REMOTE_URL = "remote_url"
        private const val EXTRA_DEVICE_ID = "device_id"
        private const val EXTRA_MESH_KEY = "mesh_key"
        private const val EXTRA_NODE_ID = "node_id"
        private const val EXTRA_ACTIVE_EP = "active_ep"
        private const val EXTRA_RUNNING_IDS = "running_ids"

        internal fun start(context: Context, node: Node, activeEndpoint: String, runningThreadIds: List<String>) {
            if (runningThreadIds.isEmpty()) return
            val intent = Intent(context, CockpitBgWatcherService::class.java).apply {
                putExtra(EXTRA_URL, node.url)
                putExtra(EXTRA_TOKEN, node.token)
                putExtra(EXTRA_HOST, node.host)
                putExtra(EXTRA_REMOTE_URL, node.remoteUrl)
                putExtra(EXTRA_DEVICE_ID, node.deviceId)
                putExtra(EXTRA_MESH_KEY, node.meshKey)
                putExtra(EXTRA_NODE_ID, node.nodeId)
                putExtra(EXTRA_ACTIVE_EP, activeEndpoint)
                putStringArrayListExtra(EXTRA_RUNNING_IDS, ArrayList(runningThreadIds))
            }
            runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            }
        }

        fun stop(context: Context) {
            runCatching { context.stopService(Intent(context, CockpitBgWatcherService::class.java)) }
        }
    }
}
