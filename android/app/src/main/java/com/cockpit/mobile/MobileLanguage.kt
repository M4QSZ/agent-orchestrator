package com.cockpit.mobile

/** UI only. Never change the device locale, requests, or stored user content. */
internal object MobileLanguage {
    const val KEY = "mobile_ui_language"

    @Volatile
    var english = false
        private set

    fun restore(saved: String?, preferred: List<String>) {
        val supported = setOf("es", "en")
        val code = saved?.takeIf { it in supported }
            ?: preferred.firstOrNull { it in supported }
        english = code == "en"
    }
}

// Keep the argument order in sync with Cockpit Desktop and iOS.
internal fun uiText(en: String, es: String): String = if (MobileLanguage.english) en else es
