package com.cockpit.mobile

import android.content.Context
import android.widget.Switch
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject

/** Only fixed codes. Never enqueue a Throwable, a URL, a message or a stack trace. */
internal object IncidentReports {
    enum class Code { panic, transport, pairing, voice, auth, ui }
    private val worker = Executors.newSingleThreadScheduledExecutor()
    private var installed = false
    private var scheduled = false
    private lateinit var app: Context
    private val prefs get() = app.getSharedPreferences("incident-privacy", Context.MODE_PRIVATE)
    private val dir get() = File(app.noBackupFilesDir, "incident-outbox")
    private val enabled get() = installed && prefs.getBoolean("share", false)

    @Synchronized fun start(context: Context) {
        if (installed) return
        app = context.applicationContext
        installed = true
        val prior = Thread.getDefaultUncaughtExceptionHandler()
        if (prior != null) Thread.setDefaultUncaughtExceptionHandler { thread, cause ->
            try { if (enabled) save(Code.panic) } finally { prior.uncaughtException(thread, cause) }
        }
        worker.execute { if (enabled) flush() else purge() }
    }

    @Suppress("DEPRECATION")
    fun toggle(context: Context) = Switch(context).apply {
        text = uiText("Send error reports to Cockpit\nOnly the app, platform, version, time and error type are included.", "Enviar errores a Cockpit\nSolo app, plataforma, versión, hora y tipo de fallo.")
        textSize = 13f
        setTextColor(CockpitTheme.ink)
        isChecked = enabled
        setOnCheckedChangeListener { _, checked ->
            prefs.edit().putBoolean("share", checked).apply()
            worker.execute { if (checked) flush() else purge() }
        }
    }

    fun record(code: Code) {
        if (enabled) worker.execute { if (enabled) { save(code); flush() } }
    }

    private fun purge() { dir.listFiles()?.forEach { it.delete() } }

    @Suppress("DEPRECATION")
    private fun save(code: Code) {
        runCatching {
            val version = app.packageManager.getPackageInfo(app.packageName, 0).versionName ?: "0.0.0"
            val id = UUID.randomUUID().toString().replace("-", "")
            val event = JSONObject().put("id", id).put("app", "Cockpit").put("platform", "android")
                .put("area", "mobile").put("version", version).put("code", code.name)
                .put("line", 0).put("exit", JSONObject.NULL).put("at", System.currentTimeMillis() / 1000)
            dir.mkdirs()
            File(dir, "$id.tmp").apply { writeText(event.toString()); renameTo(File(dir, "$id.json")) }
        }
    }

    private fun flush() {
        if (!enabled || scheduled) return
        val files = dir.listFiles()?.filter { it.extension == "json" }?.take(64).orEmpty()
        if (files.isEmpty()) return
        val accepted = runCatching {
            val data = JSONArray().apply { files.forEach { put(JSONObject(it.readText())) } }.toString().toByteArray()
            val conn = URL("https://cockpit-bug-inbox.maqzdev.workers.dev/v1/events").openConnection() as HttpURLConnection
            try {
                conn.instanceFollowRedirects = false
                conn.connectTimeout = 5000
                conn.readTimeout = 10000
                conn.requestMethod = "POST"
                conn.setRequestProperty("Content-Type", "application/json")
                conn.setRequestProperty("User-Agent", "Cockpit-Runtime/1.0")
                conn.doOutput = true
                conn.setFixedLengthStreamingMode(data.size)
                if (!enabled) return@runCatching false
                conn.outputStream.use { it.write(data) }
                conn.responseCode == 200 &&
                    conn.inputStream.bufferedReader().use { JSONObject(it.readText()).optInt("accepted") } == files.size
            } finally { conn.disconnect() }
        }.getOrDefault(false)
        if (accepted) files.forEach { it.delete() }
        scheduled = true
        worker.schedule({ scheduled = false; flush() }, if (accepted) 2L else 60L, TimeUnit.SECONDS)
    }
}
