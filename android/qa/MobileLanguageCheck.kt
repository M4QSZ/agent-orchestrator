package com.cockpit.mobile

// JVM smoke test. Run against the compiled mobile classes without an Android device.
fun main() {
    val requests = listOf(REQUEST_DICTATION, REQUEST_QR_SCAN, REQUEST_ATTACH_PICK, REQUEST_WALLPAPER_PICK)
    check(requests.distinct().size == requests.size) { "Duplicate activity request codes: $requests" }
    println("PASS wallpaper, QR, attachment and dictation results have distinct codes")

    val session = RefreshSession()
    check(session.current == null)
    session.start()
    val beforePause = checkNotNull(session.current)
    session.checkActive(beforePause)
    session.stop()
    check(!session.accepts(beforePause))
    session.start()
    val afterResume = checkNotNull(session.current)
    check(runCatching { session.checkActive(beforePause) }.exceptionOrNull() is java.util.concurrent.CancellationException)
    session.checkActive(afterResume)
    println("PASS stopped and stale foreground responses rejected")
    val colors = listOf("e7eaf7", "f56ba8", "d366dc", "a361ff", "5984ff", "15b7f5", "15bfa7", "b7d924", "ffcb43", "ff8267")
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
    check(colors.map(::petColorLabel) == listOf("Pearl", "Pink", "Orchid", "Violet", "Blue", "Sky blue", "Turquoise", "Lime green", "Golden yellow", "Coral"))
    check(petColorLabel("15BFA7") == "Turquoise")
    check(petColorLabel("112233") == "Color #112233")
    check(uiText("Close", "Cerrar") == "Close")
    check(category.subtitle.startsWith("Light backgrounds"))
    check(mode.label == "Continuous")
    MobileLanguage.restore("es", listOf("en"))
    check(colors.map(::petColorLabel) == listOf("Perla", "Rosa", "Orquídea", "Violeta", "Azul", "Celeste", "Turquesa", "Verde lima", "Amarillo dorado", "Coral"))
    println("PASS 10 color names in both languages")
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

    // Bilingual EN + ES predictive composer checks
    check(ComposerPredictor.detectEnglish("please fix the build", null, uiEnglish = false))
    check(!ComposerPredictor.detectEnglish("revisa los cambios", null, uiEnglish = true))
    val enPred = ComposerPredictor.suggest(
        draft = "fix ",
        lastAssistantText = null,
        lastTurnHasError = false,
        recentFiles = emptyList(),
        recentUserPrompts = emptyList(),
        isRunning = false,
        hasReplyChoices = false,
        uiEnglish = false,
    )
    check(enPred.any { it.replacement.contains("tests") })
    val esPred = ComposerPredictor.suggest(
        draft = "revi",
        lastAssistantText = null,
        lastTurnHasError = false,
        recentFiles = emptyList(),
        recentUserPrompts = emptyList(),
        isRunning = false,
        hasReplyChoices = false,
        uiEnglish = true,
    )
    check(esPred.any { it.replacement.contains("cambios") })
    val slashEn = ComposerPredictor.suggest(
        draft = "/fix",
        lastAssistantText = null,
        lastTurnHasError = false,
        recentFiles = emptyList(),
        recentUserPrompts = emptyList(),
        isRunning = false,
        hasReplyChoices = false,
        uiEnglish = true,
    )
    check(slashEn.firstOrNull()?.kind == SuggestionKind.SLASH)
    val trivial = ComposerPredictor.suggest(
        draft = "",
        lastAssistantText = "OK",
        lastTurnHasError = false,
        recentFiles = emptyList(),
        recentUserPrompts = emptyList(),
        isRunning = false,
        hasReplyChoices = false,
        uiEnglish = true,
    )
    check(trivial.isEmpty())
    val rc = ReplyChoices.parseCached("Que quieres hacer?\n1. Probar\n2. Subir")
    check(rc != null && rc.labels.size == 2)
    println("PASS bilingual EN/ES predictive composer and cached reply choices")
}
