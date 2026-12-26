package com.cockpit.mobile

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import android.media.audiofx.NoiseSuppressor
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.util.Base64
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.sqrt
import org.json.JSONArray
import org.json.JSONObject

internal enum class LiveVoiceState {
    DISCONNECTED,
    CONNECTING,
    LISTENING,
    SPEAKING,
    EXECUTING_TOOL,
    ERROR,
}

internal enum class LiveVoiceMode(val id: String) {
    CONTINUOUS("continuous"),
    PUSH_TO_TALK("push_to_talk");

    val label: String get() = when (this) {
        CONTINUOUS -> uiText("Continuous", "Continuo")
        PUSH_TO_TALK -> uiText("Push-to-Talk", "Pulsar para hablar")
    }

    companion object {
        fun fromId(raw: String?): LiveVoiceMode =
            if (raw.equals("push_to_talk", ignoreCase = true)) PUSH_TO_TALK else CONTINUOUS
    }
}

internal data class LiveVoiceSnapshot(
    val state: LiveVoiceState = LiveVoiceState.DISCONNECTED,
    val micActive: Boolean = false,
    val speakerMuted: Boolean = false,
    val collapsed: Boolean = false,
    val mode: LiveVoiceMode = LiveVoiceMode.CONTINUOUS,
    val voiceName: String = "Fola",
    val echoGuard: Boolean = true,
    val startedAtMs: Long = 0L,
    val inputTranscript: String = "",
    val outputTranscript: String = "",
    val notice: String? = null,
    val error: String? = null,
    val audioLevel: Float = 0f,
) {
    val isActive: Boolean
        get() = state != LiveVoiceState.DISCONNECTED && state != LiveVoiceState.ERROR

    val hasHud: Boolean
        get() = isActive || !error.isNullOrBlank() || !notice.isNullOrBlank()

    // No transcript, device, error detail, timer or audio level belongs in a live region.
    fun spokenStatus(): String = when (state) {
        LiveVoiceState.DISCONNECTED -> uiText("Live Voice ended", "Voz en Vivo finalizada")
        LiveVoiceState.CONNECTING -> uiText("Connecting Live Voice", "Conectando Voz en Vivo")
        LiveVoiceState.LISTENING -> if (micActive) uiText("Listening", "Escuchando") else uiText("Microphone muted", "Micrófono silenciado")
        LiveVoiceState.SPEAKING -> uiText("Speaking", "Hablando")
        LiveVoiceState.EXECUTING_TOOL -> uiText("Sending instructions", "Enviando instrucciones")
        LiveVoiceState.ERROR -> uiText("Live Voice error", "Error de Voz en Vivo")
    }

    fun elapsedLabel(): String? {
        if (!isActive || startedAtMs <= 0L) return null
        val secs = ((SystemClock.elapsedRealtime() - startedAtMs) / 1000L).coerceAtLeast(0L)
        return "%d:%02d".format(Locale.US, secs / 60L, secs % 60L)
    }
}

internal object LiveVoiceDefaults {
    const val MODEL = "gemini-live-1"
    const val WS_ENDPOINT =
        "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent"
    val VOICES = listOf("Fola", "Aoede", "Kore", "Puck", "Charon", "Fenrir", "Leda", "Zephyr")
    const val KEY_API = "live_voice_api_key"
    const val KEY_VOICE = "live_voice_name"
    const val KEY_MODE = "live_voice_mode"
    const val KEY_ECHO = "live_voice_echo_guard"

    fun resolveApiKey(store: PrivateStore): String {
        val dedicated = store.get(KEY_API)?.trim().orEmpty()
        if (dedicated.isNotEmpty()) return dedicated
        val phoneKey = store.get("phone_ai_key")?.trim().orEmpty()
        if (phoneKey.startsWith("AIza")) return phoneKey
        return ""
    }

    fun maskKey(key: String): String {
        val k = key.trim()
        if (k.length <= 8) return "••••"
        return "${k.take(4)}••••${k.takeLast(4)}"
    }

    fun redactKey(text: String, key: String): String {
        var out = if (key.isNotBlank()) text.replace(key.trim(), "[REDACTED_KEY]") else text
        val idx = out.indexOf("key=")
        if (idx >= 0) {
            val tail = out.substring(idx + 4)
            val end = tail.indexOfFirst { it.isWhitespace() || it in setOf('&', '"', '\'', ')', ']') }
                .let { if (it < 0) tail.length else it }
            if (end > 0) {
                out = out.substring(0, idx + 4) + "[REDACTED_KEY]" + tail.substring(end)
            }
        }
        return out
    }

    fun appendTranscript(existing: String, delta: String, maxChars: Int): String {
        if (delta.isEmpty()) return existing
        val noSpaceBefore = delta.first().let { it.isWhitespace() || it in ".,!?;:)]'\"" }
        val noSpaceAfter = existing.lastOrNull()?.let { it.isWhitespace() || it in "¡¿(['\"" } == true
        var combined = if (existing.isEmpty() || noSpaceBefore || noSpaceAfter) {
            existing + delta
        } else {
            "$existing $delta"
        }
        if (combined.length > maxChars) {
            combined = combined.takeLast(maxChars).trimStart()
        }
        return combined
    }

    fun normalizeDispatchModel(raw: String?): String? {
        val s = raw?.trim().orEmpty()
        if (s.isEmpty()) return null
        if (s.equals("auto", ignoreCase = true) ||
            s.equals("default", ignoreCase = true) ||
            s.equals("current", ignoreCase = true)
        ) {
            return null
        }
        return s
    }
}

internal enum class PreferredAudioRoute {
    HEADPHONES_WIRED_OR_USB,
    HEADPHONES_BLUETOOTH_SCO,
    HEADPHONES_BLUETOOTH_A2DP,
    SPEAKER,
}

@Suppress("InlinedApi")
internal object LiveVoiceAudioRouting {
    private val wiredOrUsbTypes = intArrayOf(
        AudioDeviceInfo.TYPE_WIRED_HEADSET,
        AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
        AudioDeviceInfo.TYPE_USB_HEADSET,
        AudioDeviceInfo.TYPE_USB_DEVICE,
    )

    private fun bluetoothScoTypes(sdkInt: Int): IntArray =
        if (sdkInt >= Build.VERSION_CODES.S) {
            intArrayOf(AudioDeviceInfo.TYPE_BLE_HEADSET, AudioDeviceInfo.TYPE_BLUETOOTH_SCO)
        } else {
            intArrayOf(AudioDeviceInfo.TYPE_BLUETOOTH_SCO)
        }

    private fun bluetoothA2dpTypes(sdkInt: Int): IntArray = when {
        sdkInt >= Build.VERSION_CODES.S -> intArrayOf(
            AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
            AudioDeviceInfo.TYPE_BLE_SPEAKER,
            AudioDeviceInfo.TYPE_HEARING_AID,
        )
        sdkInt >= Build.VERSION_CODES.P -> intArrayOf(
            AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
            AudioDeviceInfo.TYPE_HEARING_AID,
        )
        else -> intArrayOf(AudioDeviceInfo.TYPE_BLUETOOTH_A2DP)
    }

    fun isBluetoothHeadphoneType(
        type: Int,
        sdkInt: Int = Build.VERSION.SDK_INT,
    ): Boolean = type in bluetoothScoTypes(sdkInt) || type in bluetoothA2dpTypes(sdkInt)

    fun pickPreferredCommunicationDeviceType(
        availableTypes: List<Int>,
        sdkInt: Int = Build.VERSION.SDK_INT,
    ): Int? {
        for (preferred in wiredOrUsbTypes) {
            if (preferred in availableTypes) return preferred
        }
        for (preferred in bluetoothScoTypes(sdkInt)) {
            if (preferred in availableTypes) return preferred
        }
        for (preferred in bluetoothA2dpTypes(sdkInt)) {
            if (preferred in availableTypes) return preferred
        }
        return null
    }

    fun pickPreferredOutputDeviceType(
        outputTypes: List<Int>,
        sdkInt: Int = Build.VERSION.SDK_INT,
    ): Int? = pickPreferredCommunicationDeviceType(outputTypes, sdkInt)

    fun resolveOutputRoute(
        outputDeviceTypes: List<Int>,
        sdkInt: Int = Build.VERSION.SDK_INT,
    ): PreferredAudioRoute {
        if (outputDeviceTypes.any { it in wiredOrUsbTypes }) {
            return PreferredAudioRoute.HEADPHONES_WIRED_OR_USB
        }
        if (outputDeviceTypes.any { it in bluetoothScoTypes(sdkInt) }) {
            return PreferredAudioRoute.HEADPHONES_BLUETOOTH_SCO
        }
        if (outputDeviceTypes.any { it in bluetoothA2dpTypes(sdkInt) }) {
            return PreferredAudioRoute.HEADPHONES_BLUETOOTH_A2DP
        }
        return PreferredAudioRoute.SPEAKER
    }
}

/**
 * Motor nativo de Voz en Vivo (Gemini Live 1 · BidiGenerateContent) para Android:
 * - Captura PCM 16 kHz mono con cancelación de eco por hardware (`VOICE_COMMUNICATION`).
 * - Reproducción fluida PCM 24 kHz mono con barge-in inmediato (`interrupted`) y mute.
 * - Tools asíncronas (`NON_BLOCKING`): `dispatch_to_cockpit` y `get_cockpit_status`.
 */
internal class CockpitLiveVoiceManager(
    private val context: Context,
    private val store: PrivateStore,
    private val onStateChanged: (LiveVoiceSnapshot) -> Unit,
    private val onDispatchPrompt: (prompt: String, model: String?, newChat: Boolean) -> JSONObject,
    private val onStatusQuery: () -> JSONObject,
) {
    private val mainHandler = Handler(Looper.getMainLooper())
    private val running = AtomicBoolean(false)
    private val micEnabled = AtomicBoolean(false)
    private val speakerMutedFlag = AtomicBoolean(false)
    private val echoGuardFlag = AtomicBoolean(true)
    private val lastSpeakerPlayMs = AtomicLong(0L)

    @Volatile private var ws: LiveVoiceWebSocket? = null
    @Volatile private var audioRecord: AudioRecord? = null
    @Volatile private var audioTrack: AudioTrack? = null
    @Volatile private var aec: AcousticEchoCanceler? = null
    @Volatile private var ns: NoiseSuppressor? = null
    @Volatile private var captureThread: Thread? = null
    @Volatile private var audioDeviceCallback: AudioDeviceCallback? = null
    @Volatile private var btScoReceiver: BroadcastReceiver? = null
    @Volatile private var preferredOutputDevice: AudioDeviceInfo? = null
    @Volatile private var btScoStarted = false
    @Volatile private var activeKey: String = ""
    @Volatile private var inputTurnDone = false
    @Volatile private var outputTurnDone = false
    @Volatile private var activeTools = 0

    var snapshot: LiveVoiceSnapshot = loadInitialSnapshot()
        private set

    private val timerTick = object : Runnable {
        override fun run() {
            if (snapshot.isActive) {
                emit(snapshot)
                mainHandler.postDelayed(this, 1_000L)
            }
        }
    }

    private fun loadInitialSnapshot(): LiveVoiceSnapshot {
        val voice = store.get(LiveVoiceDefaults.KEY_VOICE)?.takeIf { it in LiveVoiceDefaults.VOICES } ?: "Fola"
        val mode = LiveVoiceMode.fromId(store.get(LiveVoiceDefaults.KEY_MODE))
        val echo = store.get(LiveVoiceDefaults.KEY_ECHO) != "0"
        echoGuardFlag.set(echo)
        return LiveVoiceSnapshot(voiceName = voice, mode = mode, echoGuard = echo)
    }

    fun hasApiKey(): Boolean = LiveVoiceDefaults.resolveApiKey(store).isNotBlank()

    fun saveSettings(apiKey: String?, voiceName: String, mode: LiveVoiceMode, echoGuard: Boolean) {
        if (apiKey != null) {
            val trimmed = apiKey.trim()
            if (trimmed.isEmpty()) store.remove(LiveVoiceDefaults.KEY_API)
            else store.put(LiveVoiceDefaults.KEY_API, trimmed)
        }
        val cleanVoice = voiceName.takeIf { it in LiveVoiceDefaults.VOICES } ?: "Fola"
        store.put(LiveVoiceDefaults.KEY_VOICE, cleanVoice)
        store.put(LiveVoiceDefaults.KEY_MODE, mode.id)
        store.put(LiveVoiceDefaults.KEY_ECHO, if (echoGuard) "1" else "0")
        echoGuardFlag.set(echoGuard)
        emit(snapshot.copy(voiceName = cleanVoice, mode = mode, echoGuard = echoGuard))
    }

    fun start() {
        stop(clearBanner = true)
        val key = LiveVoiceDefaults.resolveApiKey(store)
        if (key.isBlank()) {
            emit(snapshot.copy(state = LiveVoiceState.ERROR, error = uiText("Set up your GEMINI_API_KEY to use Live Voice.", "Configura tu GEMINI_API_KEY para usar Voz en Vivo.")))
            return
        }
        activeKey = key
        inputTurnDone = false
        outputTurnDone = false
        activeTools = 0
        val startMicOn = snapshot.mode == LiveVoiceMode.CONTINUOUS
        micEnabled.set(startMicOn)
        speakerMutedFlag.set(false)
        echoGuardFlag.set(snapshot.echoGuard)
        running.set(true)

        emit(
            snapshot.copy(
                state = LiveVoiceState.CONNECTING,
                micActive = startMicOn,
                speakerMuted = false,
                collapsed = false,
                startedAtMs = SystemClock.elapsedRealtime(),
                inputTranscript = "",
                outputTranscript = "",
                notice = null,
                error = null,
                audioLevel = 0f,
            ),
        )
        mainHandler.removeCallbacks(timerTick)
        mainHandler.postDelayed(timerTick, 1_000L)

        setupAudioSession(active = true)
        initAudioTrack()

        val wsUrl = "${LiveVoiceDefaults.WS_ENDPOINT}?key=$key"
        val client = LiveVoiceWebSocket(
            url = wsUrl,
            onOpen = {
                val setupMsg = buildSetupMessage(snapshot.voiceName)
                ws?.sendText(setupMsg.toString())
            },
            onMessage = { raw -> handleServerMessage(raw) },
            onClosed = { code, reason ->
                if (running.get()) {
                    val msg = if (code == 1000) null else uiText("Session closed", "Sesión cerrada") + " ($code${if (reason.isNotBlank()) ": $reason" else ""})"
                    stopInternal(errorMsg = msg?.let { LiveVoiceDefaults.redactKey(it, activeKey) })
                }
            },
            onFailure = { err ->
                IncidentReports.record(IncidentReports.Code.voice)
                if (running.get()) {
                    val clean = LiveVoiceDefaults.redactKey(err.message ?: uiText("WebSocket connection error", "Error de conexión WebSocket"), activeKey)
                    stopInternal(errorMsg = clean)
                }
            },
        )
        ws = client
        client.connect()
    }

    fun stop(clearBanner: Boolean = false) {
        stopInternal(errorMsg = null, clearBanner = clearBanner)
    }

    fun toggleMic() {
        if (!snapshot.isActive) return
        val next = !micEnabled.get()
        micEnabled.set(next)
        if (!next) {
            sendAudioStreamEnd()
        }
        emit(snapshot.copy(micActive = next, audioLevel = if (next) snapshot.audioLevel else 0f))
    }

    fun setMicActive(active: Boolean) {
        if (!snapshot.isActive) return
        val prev = micEnabled.getAndSet(active)
        if (prev && !active) {
            sendAudioStreamEnd()
        }
        emit(snapshot.copy(micActive = active, audioLevel = if (active) snapshot.audioLevel else 0f))
    }

    fun toggleSpeakerMuted() {
        if (!snapshot.isActive) return
        val next = !speakerMutedFlag.get()
        speakerMutedFlag.set(next)
        if (next) flushPlayback()
        emit(snapshot.copy(speakerMuted = next))
    }

    fun sendTextTurn(text: String) {
        val clean = text.trim()
        if (!snapshot.isActive || clean.isEmpty()) return
        val msg = JSONObject().put("realtimeInput", JSONObject().put("text", clean))
        ws?.sendText(msg.toString())
        emit(snapshot.copy(inputTranscript = clean))
    }

    fun toggleCollapsed() {
        emit(snapshot.copy(collapsed = !snapshot.collapsed))
    }

    fun dismissNoticeOrError() {
        emit(snapshot.copy(error = null, notice = null))
    }

    private fun stopInternal(errorMsg: String?, clearBanner: Boolean = false) {
        running.set(false)
        micEnabled.set(false)
        mainHandler.removeCallbacks(timerTick)
        ws?.close()
        ws = null
        teardownAudio()
        setupAudioSession(active = false)
        val nextState = if (errorMsg != null) LiveVoiceState.ERROR else LiveVoiceState.DISCONNECTED
        emit(
            snapshot.copy(
                state = nextState,
                micActive = false,
                speakerMuted = false,
                startedAtMs = 0L,
                audioLevel = 0f,
                error = if (clearBanner) null else errorMsg,
                notice = if (clearBanner) null else snapshot.notice,
            ),
        )
    }

    private fun emit(next: LiveVoiceSnapshot) {
        snapshot = next
        mainHandler.post { onStateChanged(next) }
    }

    private fun buildSetupMessage(voiceName: String): JSONObject {
        val dispatchProps = JSONObject()
            .put("prompt", JSONObject().put("type", "STRING").put("description", "Clear, actionable instruction for Cockpit's agent."))
            .put("model", JSONObject().put("type", "STRING").put("description", "Optional model id ONLY if the user explicitly asks to switch models; omit to use Cockpit's selected model."))
            .put("new_chat", JSONObject().put("type", "BOOLEAN").put("description", "Set true to start a brand new chat thread."))
        val dispatchDecl = JSONObject()
            .put("name", "dispatch_to_cockpit")
            .put("description", "Dispatch a coding, debugging, or research prompt to Cockpit without blocking this voice conversation.")
            .put("behavior", "NON_BLOCKING")
            .put("parameters", JSONObject()
                .put("type", "OBJECT")
                .put("properties", dispatchProps)
                .put("required", JSONArray().put("prompt")))
        val statusDecl = JSONObject()
            .put("name", "get_cockpit_status")
            .put("description", "Inspect current active Cockpit connection, thread, and status.")
            .put("behavior", "NON_BLOCKING")
            .put("parameters", JSONObject().put("type", "OBJECT").put("properties", JSONObject()))

        val setup = JSONObject()
            .put("model", "models/${LiveVoiceDefaults.MODEL}")
            .put("generationConfig", JSONObject()
                .put("responseModalities", JSONArray().put("AUDIO"))
                .put("speechConfig", JSONObject().put("voiceConfig", JSONObject().put("prebuiltVoiceConfig", JSONObject().put("voiceName", voiceName)))))
            .put("systemInstruction", JSONObject().put("parts", JSONArray().put(JSONObject().put(
                "text",
                "You are Cockpit Live Voice on mobile, a concise real-time voice copilot inside Cockpit. Match the user's language (Spanish or English). Keep spoken replies brief and natural. Whenever the user asks to edit code, run commands, inspect files, or execute work, call `dispatch_to_cockpit` asynchronously and briefly confirm what you sent. Always omit `model` unless the user explicitly asks for a specific model. Use `get_cockpit_status` when asked about current status.",
            ))))
            .put("inputAudioTranscription", JSONObject())
            .put("outputAudioTranscription", JSONObject())
            .put("contextWindowCompression", JSONObject().put("slidingWindow", JSONObject()))
            .put("sessionResumption", JSONObject())
            .put("tools", JSONArray().put(JSONObject().put("functionDeclarations", JSONArray().put(dispatchDecl).put(statusDecl))))

        return JSONObject().put("setup", setup)
    }

    private fun handleServerMessage(raw: String) {
        if (!running.get()) return
        val json = runCatching { JSONObject(raw) }.getOrNull() ?: return

        if (json.has("setupComplete")) {
            startAudioCapture()
            emit(snapshot.copy(state = LiveVoiceState.LISTENING))
        }

        val serverContent = json.optJSONObject("serverContent")
        if (serverContent != null) {
            if (serverContent.optBoolean("interrupted", false)) {
                flushPlayback()
                outputTurnDone = true
                emit(snapshot.copy(state = LiveVoiceState.LISTENING, audioLevel = 0f))
            }

            serverContent.optJSONObject("inputTranscription")?.optString("text")?.takeIf { it.isNotEmpty() }?.let { txt ->
                val base = if (inputTurnDone) { inputTurnDone = false; "" } else snapshot.inputTranscript
                emit(snapshot.copy(inputTranscript = LiveVoiceDefaults.appendTranscript(base, txt, 400)))
            }

            serverContent.optJSONObject("outputTranscription")?.optString("text")?.takeIf { it.isNotEmpty() }?.let { txt ->
                val base = if (outputTurnDone) { outputTurnDone = false; "" } else snapshot.outputTranscript
                emit(snapshot.copy(outputTranscript = LiveVoiceDefaults.appendTranscript(base, txt, 2400)))
            }

            val parts = serverContent.optJSONObject("modelTurn")?.optJSONArray("parts")
            if (parts != null) {
                for (i in 0 until parts.length()) {
                    val inline = parts.optJSONObject(i)?.optJSONObject("inlineData") ?: continue
                    val mime = inline.optString("mimeType")
                    val b64 = inline.optString("data")
                    if (mime.startsWith("audio/pcm") && b64.isNotEmpty()) {
                        val pcm = runCatching { Base64.decode(b64, Base64.DEFAULT) }.getOrNull() ?: continue
                        if (pcm.size <= 4 && pcm.all { it == 0.toByte() }) continue
                        playPcm24k(pcm)
                        inputTurnDone = true
                        val lvl = computePcmLevel(pcm, pcm.size)
                        if (snapshot.state != LiveVoiceState.SPEAKING || kotlin.math.abs(lvl - snapshot.audioLevel) > 0.08f) {
                            emit(snapshot.copy(state = LiveVoiceState.SPEAKING, audioLevel = lvl))
                        }
                    }
                }
            }

            val interactionStatus = serverContent.optString("interactionStatus")
            val turnDone = serverContent.optBoolean("turnComplete", false) || interactionStatus.equals("IDLE", ignoreCase = true)
            if (turnDone) {
                outputTurnDone = true
                if (activeTools == 0) {
                    emit(snapshot.copy(state = LiveVoiceState.LISTENING, audioLevel = 0f))
                }
            }
        }

        val toolCall = json.optJSONObject("toolCall")
        val fcs = toolCall?.optJSONArray("functionCalls")
        if (fcs != null && fcs.length() > 0) {
            for (i in 0 until fcs.length()) {
                val fc = fcs.optJSONObject(i) ?: continue
                val callId = fc.optString("id")
                val name = fc.optString("name")
                val args = fc.optJSONObject("args") ?: JSONObject()
                if (callId.isNotEmpty() && name.isNotEmpty()) {
                    activeTools += 1
                    emit(snapshot.copy(state = LiveVoiceState.EXECUTING_TOOL))
                    executeToolAsync(callId, name, args)
                }
            }
        }
    }

    private fun executeToolAsync(callId: String, name: String, args: JSONObject) {
        Thread({
            val responseObj = try {
                when (name) {
                    "dispatch_to_cockpit" -> {
                        val prompt = args.optString("prompt").trim()
                        val model = LiveVoiceDefaults.normalizeDispatchModel(args.optString("model").takeIf { it.isNotBlank() })
                        val newChat = args.optBoolean("new_chat", false)
                        if (prompt.isEmpty()) {
                            JSONObject().put("ok", false).put("error", "Missing prompt")
                        } else {
                            val res = onDispatchPrompt(prompt, model, newChat)
                            if (res.optBoolean("ok", false)) {
                                emit(snapshot.copy(notice = (if (MobileLanguage.english) "Sent to Cockpit: ${prompt.take(64)}" else "Enviado a Cockpit: ${prompt.take(64)}")))
                            }
                            res
                        }
                    }
                    "get_cockpit_status" -> onStatusQuery()
                    else -> JSONObject().put("ok", false).put("error", "Unknown tool $name")
                }
            } catch (t: Throwable) {
                JSONObject().put("ok", false).put("error", t.message ?: "tool error")
            }

            val wrapped = JSONObject()
                .put("result", responseObj)
                .put("scheduling", "WHEN_IDLE")
            val msg = JSONObject().put(
                "toolResponse",
                JSONObject().put(
                    "functionResponses",
                    JSONArray().put(
                        JSONObject()
                            .put("id", callId)
                            .put("name", name)
                            .put("response", wrapped),
                    ),
                ),
            )
            ws?.sendText(msg.toString())
            activeTools = (activeTools - 1).coerceAtLeast(0)
            if (running.get() && activeTools == 0) {
                emit(snapshot.copy(state = LiveVoiceState.LISTENING))
            }
        }, "cockpit-live-tool").start()
    }

    private fun sendAudioStreamEnd() {
        val msg = JSONObject().put("realtimeInput", JSONObject().put("audioStreamEnd", true))
        ws?.sendText(msg.toString())
    }

    private fun setupAudioSession(active: Boolean) {
        runCatching {
            val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
            if (active) {
                am.mode = AudioManager.MODE_IN_COMMUNICATION
                registerAudioDeviceCallback(am)
                registerBluetoothScoReceiver(am)
                updateAudioOutputRoute(am)
            } else {
                unregisterBluetoothScoReceiver()
                unregisterAudioDeviceCallback(am)
                preferredOutputDevice = null
                runCatching { audioTrack?.setPreferredDevice(null) }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    runCatching { am.clearCommunicationDevice() }
                }
                stopBluetoothScoIfNeeded(am)
                @Suppress("DEPRECATION")
                am.isSpeakerphoneOn = false
                am.mode = AudioManager.MODE_NORMAL
            }
        }
    }

    private fun registerBluetoothScoReceiver(am: AudioManager) {
        if (btScoReceiver != null) return
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(ctx: Context?, intent: Intent?) {
                if (!running.get()) return
                if (intent?.action != AudioManager.ACTION_SCO_AUDIO_STATE_UPDATED) return
                val state = intent.getIntExtra(
                    AudioManager.EXTRA_SCO_AUDIO_STATE,
                    AudioManager.SCO_AUDIO_STATE_DISCONNECTED,
                )
                when (state) {
                    AudioManager.SCO_AUDIO_STATE_CONNECTED -> {
                        if (btScoStarted) {
                            runCatching {
                                @Suppress("DEPRECATION")
                                am.isSpeakerphoneOn = false
                                @Suppress("DEPRECATION")
                                am.isBluetoothScoOn = true
                            }
                        }
                    }
                    AudioManager.SCO_AUDIO_STATE_DISCONNECTED -> {
                        if (btScoStarted) {
                            btScoStarted = false
                            runCatching { updateAudioOutputRoute(am) }
                        }
                    }
                }
            }
        }
        btScoReceiver = receiver
        val filter = IntentFilter(AudioManager.ACTION_SCO_AUDIO_STATE_UPDATED)
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
            } else {
                @Suppress("UnspecifiedRegisterReceiverFlag")
                context.registerReceiver(receiver, filter)
            }
        }
    }

    private fun unregisterBluetoothScoReceiver() {
        val receiver = btScoReceiver ?: return
        btScoReceiver = null
        runCatching { context.unregisterReceiver(receiver) }
    }

    private fun registerAudioDeviceCallback(am: AudioManager) {
        if (audioDeviceCallback != null) return
        val cb = object : AudioDeviceCallback() {
            override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) {
                if (running.get()) {
                    runCatching { updateAudioOutputRoute(am) }
                }
            }

            override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) {
                if (running.get()) {
                    runCatching { updateAudioOutputRoute(am) }
                }
            }
        }
        audioDeviceCallback = cb
        runCatching { am.registerAudioDeviceCallback(cb, mainHandler) }
    }

    private fun unregisterAudioDeviceCallback(am: AudioManager) {
        val cb = audioDeviceCallback ?: return
        audioDeviceCallback = null
        runCatching { am.unregisterAudioDeviceCallback(cb) }
    }

    private fun stopBluetoothScoIfNeeded(am: AudioManager) {
        if (!btScoStarted) return
        btScoStarted = false
        runCatching {
            @Suppress("DEPRECATION")
            am.isBluetoothScoOn = false
            @Suppress("DEPRECATION")
            am.stopBluetoothSco()
        }
    }

    private fun updateAudioOutputRoute(am: AudioManager) {
        val outputDevices = am.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
        val outputTypes = outputDevices.map { it.type }
        val route = LiveVoiceAudioRouting.resolveOutputRoute(outputTypes, Build.VERSION.SDK_INT)
        val preferredOutType = LiveVoiceAudioRouting.pickPreferredOutputDeviceType(outputTypes, Build.VERSION.SDK_INT)
        val preferredOutDevice = preferredOutType?.let { wanted ->
            outputDevices.firstOrNull { it.type == wanted }
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val commDevices = am.availableCommunicationDevices
            val preferredType = LiveVoiceAudioRouting.pickPreferredCommunicationDeviceType(
                commDevices.map { it.type },
                Build.VERSION.SDK_INT,
            )
            if (preferredType != null) {
                val target = commDevices.firstOrNull { it.type == preferredType }
                if (target != null) {
                    am.setCommunicationDevice(target)
                    applyPreferredTrackOutput(preferredOutDevice ?: target)
                    return
                }
            }
            if (route != PreferredAudioRoute.SPEAKER) {
                // External Bluetooth/wired headphones (e.g. A2DP-only or BLE speaker) connected; avoid forcing speakerphone.
                runCatching { am.clearCommunicationDevice() }
                @Suppress("DEPRECATION")
                am.isSpeakerphoneOn = false
                applyPreferredTrackOutput(preferredOutDevice)
                return
            }
            applyPreferredTrackOutput(null)
            val speaker = commDevices.firstOrNull { it.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER }
            if (speaker != null) {
                am.setCommunicationDevice(speaker)
            } else {
                @Suppress("DEPRECATION")
                am.isSpeakerphoneOn = true
            }
            return
        }

        when (route) {
            PreferredAudioRoute.HEADPHONES_WIRED_OR_USB,
            PreferredAudioRoute.HEADPHONES_BLUETOOTH_A2DP -> {
                stopBluetoothScoIfNeeded(am)
                @Suppress("DEPRECATION")
                am.isSpeakerphoneOn = false
                applyPreferredTrackOutput(preferredOutDevice)
            }
            PreferredAudioRoute.HEADPHONES_BLUETOOTH_SCO -> {
                @Suppress("DEPRECATION")
                am.isSpeakerphoneOn = false
                applyPreferredTrackOutput(preferredOutDevice)
                if (am.isBluetoothScoAvailableOffCall && !btScoStarted) {
                    runCatching {
                        @Suppress("DEPRECATION")
                        am.startBluetoothSco()
                        @Suppress("DEPRECATION")
                        am.isBluetoothScoOn = true
                        btScoStarted = true
                    }
                }
            }
            PreferredAudioRoute.SPEAKER -> {
                stopBluetoothScoIfNeeded(am)
                applyPreferredTrackOutput(null)
                @Suppress("DEPRECATION")
                am.isSpeakerphoneOn = true
            }
        }
    }

    private fun applyPreferredTrackOutput(device: AudioDeviceInfo?) {
        preferredOutputDevice = device
        runCatching { audioTrack?.setPreferredDevice(device) }
    }

    private fun initAudioTrack() {
        runCatching {
            val sampleRate = 24_000
            val minBuf = AudioTrack.getMinBufferSize(
                sampleRate,
                AudioFormat.CHANNEL_OUT_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
            ).coerceAtLeast(4800)
            val attrs = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                .build()
            val fmt = AudioFormat.Builder()
                .setSampleRate(sampleRate)
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                .build()
            val track = AudioTrack.Builder()
                .setAudioAttributes(attrs)
                .setAudioFormat(fmt)
                .setBufferSizeInBytes(minBuf * 2)
                .setTransferMode(AudioTrack.MODE_STREAM)
                .build()
            preferredOutputDevice?.let { dev -> runCatching { track.setPreferredDevice(dev) } }
            track.play()
            audioTrack = track
        }
    }

    private fun playPcm24k(pcm: ByteArray) {
        if (speakerMutedFlag.get()) return
        val track = audioTrack ?: return
        lastSpeakerPlayMs.set(SystemClock.elapsedRealtime())
        runCatching { track.write(pcm, 0, pcm.size) }
    }

    private fun flushPlayback() {
        runCatching {
            audioTrack?.let { t ->
                t.pause()
                t.flush()
                t.play()
            }
        }
        lastSpeakerPlayMs.set(0L)
    }

    private fun startAudioCapture() {
        if (captureThread != null) return
        val t = Thread({
            try {
                val sampleRate = 16_000
                val minBuf = AudioRecord.getMinBufferSize(
                    sampleRate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                ).coerceAtLeast(3200)
                @Suppress("MissingPermission")
                val rec = AudioRecord(
                    MediaRecorder.AudioSource.VOICE_COMMUNICATION,
                    sampleRate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                    minBuf * 2,
                )
                if (rec.state != AudioRecord.STATE_INITIALIZED) {
                    rec.release()
                    stopInternal(errorMsg = uiText("Couldn’t initialize the microphone.", "No se pudo inicializar el micrófono."))
                    return@Thread
                }
                audioRecord = rec
                if (AcousticEchoCanceler.isAvailable()) {
                    aec = runCatching { AcousticEchoCanceler.create(rec.audioSessionId)?.apply { enabled = true } }.getOrNull()
                }
                if (NoiseSuppressor.isAvailable()) {
                    ns = runCatching { NoiseSuppressor.create(rec.audioSessionId)?.apply { enabled = true } }.getOrNull()
                }
                rec.startRecording()

                val chunk = ByteArray(1280) // 40ms @ 16kHz PCM16 mono
                var lastLevelEmitMs = 0L
                while (running.get()) {
                    val read = rec.read(chunk, 0, chunk.size)
                    if (read <= 0) continue
                    if (!micEnabled.get()) continue

                    val recentlySpoke = SystemClock.elapsedRealtime() - lastSpeakerPlayMs.get() < 350L
                    if (echoGuardFlag.get() && recentlySpoke && !speakerMutedFlag.get()) {
                        continue
                    }

                    val now = SystemClock.elapsedRealtime()
                    if (now - lastLevelEmitMs >= 120L && snapshot.state == LiveVoiceState.LISTENING) {
                        lastLevelEmitMs = now
                        val lvl = computePcmLevel(chunk, read)
                        if (kotlin.math.abs(lvl - snapshot.audioLevel) > 0.06f) {
                            emit(snapshot.copy(audioLevel = lvl))
                        }
                    }

                    val b64 = Base64.encodeToString(chunk, 0, read, Base64.NO_WRAP)
                    val frame = JSONObject().put(
                        "realtimeInput",
                        JSONObject().put(
                            "audio",
                            JSONObject()
                                .put("mimeType", "audio/pcm;rate=16000")
                                .put("data", b64),
                        ),
                    )
                    ws?.sendText(frame.toString())
                }
            } catch (sec: SecurityException) {
                if (running.get()) stopInternal(errorMsg = uiText("Allow microphone access to use Live Voice.", "Activa el permiso de Micrófono para Voz en Vivo."))
            } catch (e: Throwable) {
                if (running.get()) stopInternal(errorMsg = e.message ?: uiText("Audio capture error.", "Error de captura de audio."))
            }
        }, "cockpit-live-mic")
        t.isDaemon = true
        captureThread = t
        t.start()
    }

    private fun computePcmLevel(buf: ByteArray, len: Int): Float {
        if (len < 2) return 0f
        var sumSq = 0.0
        var samples = 0
        var i = 0
        while (i + 1 < len) {
            val s = (buf[i].toInt() and 0xFF) or (buf[i + 1].toInt() shl 8)
            val norm = s / 32768.0
            sumSq += norm * norm
            samples++
            i += 2
        }
        if (samples == 0) return 0f
        val rms = sqrt(sumSq / samples).toFloat()
        return (rms * 5.2f).coerceIn(0f, 1f)
    }

    private fun teardownAudio() {
        captureThread = null
        runCatching { aec?.release() }; aec = null
        runCatching { ns?.release() }; ns = null
        runCatching {
            audioRecord?.let { r ->
                if (r.recordingState == AudioRecord.RECORDSTATE_RECORDING) r.stop()
                r.release()
            }
        }
        audioRecord = null
        runCatching {
            audioTrack?.let { t ->
                t.pause()
                t.flush()
                t.release()
            }
        }
        audioTrack = null
    }
}

/**
 * Dictado inline nativo en Android (`SpeechRecognizer`) que escribe resultados parciales
 * directo en el compositor con nivel RMS en vivo, y cae limpiamente a `RecognizerIntent` si no está disponible.
 */
internal class CockpitInlineDictation(
    private val context: Context,
    private val onStateChanged: (recording: Boolean, level: Float) -> Unit,
    private val onTranscript: (String) -> Unit,
    private val onError: (String) -> Unit,
) {
    private var recognizer: SpeechRecognizer? = null
    var isRecording: Boolean = false
        private set

    fun isAvailable(): Boolean = runCatching { SpeechRecognizer.isRecognitionAvailable(context) }.getOrDefault(false)

    fun start() {
        stop()
        if (!isAvailable()) {
            onError("fallback_intent")
            return
        }
        val rec = SpeechRecognizer.createSpeechRecognizer(context)
        recognizer = rec
        rec.setRecognitionListener(object : RecognitionListener {
            override fun onReadyForSpeech(params: Bundle?) {
                isRecording = true
                onStateChanged(true, 0.15f)
            }
            override fun onBeginningOfSpeech() {}
            override fun onRmsChanged(rmsdB: Float) {
                val lvl = ((rmsdB + 2f) / 12f).coerceIn(0f, 1f)
                if (isRecording) onStateChanged(true, lvl)
            }
            override fun onBufferReceived(buffer: ByteArray?) {}
            override fun onEndOfSpeech() {}
            override fun onError(error: Int) {
                val msg = when (error) {
                    SpeechRecognizer.ERROR_AUDIO -> uiText("Microphone error", "Error de micrófono")
                    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> uiText("Microphone permission required", "Permiso de micrófono requerido")
                    SpeechRecognizer.ERROR_NETWORK, SpeechRecognizer.ERROR_NETWORK_TIMEOUT -> uiText("No network for dictation", "Sin red para dictado")
                    SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> ""
                    else -> uiText("Dictation interrupted", "Dictado interrumpido")
                }
                stop()
                if (msg.isNotEmpty()) onError(msg)
            }
            override fun onResults(results: Bundle?) {
                val spoken = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty()
                if (spoken.isNotBlank()) onTranscript(spoken)
                stop()
            }
            override fun onPartialResults(partialResults: Bundle?) {
                val spoken = partialResults?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull().orEmpty()
                if (spoken.isNotBlank()) onTranscript(spoken)
            }
            override fun onEvent(eventType: Int, params: Bundle?) {}
        })
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_LANGUAGE, Locale.getDefault())
            putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
        }
        isRecording = true
        onStateChanged(true, 0.1f)
        rec.startListening(intent)
    }

    fun stop() {
        val was = isRecording
        isRecording = false
        runCatching { recognizer?.stopListening() }
        runCatching { recognizer?.destroy() }
        recognizer = null
        if (was) onStateChanged(false, 0f)
    }
}
