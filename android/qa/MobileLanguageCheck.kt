package com.cockpit.mobile

// JVM smoke test. Run against the compiled mobile classes without an Android device.
fun main() {
    val category = ThemeCategory.LIGHT
    val mode = LiveVoiceMode.CONTINUOUS
    val profile = Node("https://one.example.invalid", "fictional", host = "Mi PC")
    val busy = ChatProgress("one", "a", running = true, queued = 2, connected = true)
    val idle = busy.copy(running = false, queued = 0)
    val offline = busy.copy(connected = false)
    for (other in listOf(idle.copy(thread = "b"), idle.copy(thread = null), idle.copy(server = "two"))) {
        check(!other.finished(busy))
        check(other.announcement(busy) == null)
    }
    check(busy.announcement(null) == null)
    check(busy.announcement(busy) == null)
    check(!offline.finished(busy))
    check(offline.announcement(offline) == null)
    check(idle.finished(busy))
    val listening = LiveVoiceSnapshot(state = LiveVoiceState.LISTENING, inputTranscript = "Private QA input",
        outputTranscript = "Private QA output", error = "Private QA error", collapsed = true)
    MobileLanguage.restore(null, listOf("fr", "en"))
    check(idle.announcement(busy) == "Turn complete. Queue empty")
    check(busy.announcement(idle) == "Working. 2 queued")
    check(listening.spokenStatus() == "Microphone muted")
    check(listening.copy(micActive = true).spokenStatus() == "Listening")
    check(listening.copy(state = LiveVoiceState.ERROR).spokenStatus() == "Live Voice error")
    check(uiText("Close", "Cerrar") == "Close")
    check(category.subtitle.startsWith("Light backgrounds"))
    check(mode.label == "Continuous")
    MobileLanguage.restore("es", listOf("en"))
    check(offline.announcement(busy) == "Se perdió la conexión")
    check(busy.announcement(idle) == "Trabajando. 2 en fila")
    check(idle.announcement(offline) == "Conexión restablecida. Turno completado. Fila vacía")
    check(listening.spokenStatus() == "Micrófono silenciado")
    check(listening.copy(micActive = true).spokenStatus() == "Escuchando")
    println("PASS isolated chat status, queue, reconnect and private voice status in English and Spanish")
    check(category.subtitle.startsWith("Fondos claros"))
    check(mode.label == "Continuo")
    check(uiText("Close", "Cerrar") == "Cerrar")
    MobileLanguage.restore("en", listOf("es"))
    check(profile.host == "Mi PC")
    check(mode.id == "continuous")
    check(LiveVoiceMode.fromId(mode.id) == mode)
    check(mode.label == "Continuous")
    MobileLanguage.restore("unknown", listOf("fr"))
    check(!MobileLanguage.english)
    println("PASS language preference, fallback, live theme and voice labels, stable IDs and host name")
}
