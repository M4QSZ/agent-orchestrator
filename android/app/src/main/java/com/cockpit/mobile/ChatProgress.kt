package com.cockpit.mobile

/** Compare successive polls for the same remote chat. Do not announce private content. */
internal data class ChatProgress(
    val server: String,
    val thread: String?,
    val running: Boolean,
    val queued: Int,
    val connected: Boolean,
) {
    fun finished(previous: ChatProgress?): Boolean =
        connected && !thread.isNullOrEmpty() && previous != null &&
            server == previous.server && thread == previous.thread && previous.running && !running

    fun announcement(previous: ChatProgress?): String? {
        if (previous == null || previous.server != server) return null
        if (!connected) return if (previous.connected) uiText("Connection lost", "Se perdió la conexión") else null
        val changes = mutableListOf<String>()
        if (!previous.connected) changes.add(uiText("Reconnected", "Conexión restablecida"))
        if (!thread.isNullOrEmpty() && thread == previous.thread) {
            if (finished(previous)) {
                changes.add(uiText("Turn complete", "Turno completado"))
            } else if (running && !previous.running) {
                changes.add(uiText("Working", "Trabajando"))
            }
            if (queued != previous.queued) {
                changes.add(if (queued > 0) uiText("$queued queued", "$queued en fila") else uiText("Queue empty", "Fila vacía"))
            }
        }
        return changes.joinToString(". ").ifEmpty { null }
    }
}
