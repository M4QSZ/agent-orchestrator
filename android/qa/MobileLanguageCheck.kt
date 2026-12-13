package com.cockpit.mobile

// JVM smoke test. Run against the compiled mobile classes without an Android device.
fun main() {
    val category = ThemeCategory.LIGHT
    val mode = LiveVoiceMode.CONTINUOUS
    val profile = Node("https://one.example.invalid", "fictional", host = "Mi PC")
    MobileLanguage.restore(null, listOf("fr", "en"))
    check(uiText("Close", "Cerrar") == "Close")
    check(category.subtitle.startsWith("Light backgrounds"))
    check(mode.label == "Continuous")
    MobileLanguage.restore("es", listOf("en"))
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
