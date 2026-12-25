package com.cockpit.mobile

import org.json.JSONObject

/** One private on-device draft per computer and conversation, including local AI. */
internal class ChatDrafts(private val host: CockpitActivity) {
    private val key = "unsent_chat_drafts_v1"
    private val data = runCatching { JSONObject(host.store.get(key) ?: "{}") }.getOrDefault(JSONObject())
    private val write = Runnable { flush() }
    private var restoring = false
    private var dirty = false
    var owner: String? = null
        private set

    fun hasDraft(server: String, id: String) = data.has(server + "|" + id)

    fun visible(): List<JSONObject> = data.keys().asSequence().mapNotNull { data.optJSONObject(it) }
        .filter { it.optString("server") == "local" || it.optString("server") == host.node?.url }
        .sortedByDescending { it.optLong("updated") }.toList()

    fun bind() {
        val server = if (host.localAiMode) "local" else host.node?.url
        val thread = if (host.localAiMode) host.activeLocalChatId else host.selected
        val next = server?.let { it + "|" + (thread ?: "new") }
        if (owner == next) return
        flush()
        owner = next
        val value = next?.let { data.optJSONObject(it)?.optString("text") }.orEmpty()
        restoring = true
        try {
            host.input.setText(value)
            host.input.setSelection(value.length)
        } finally { restoring = false }
    }

    fun changed(text: String) {
        val id = owner ?: return
        if (restoring) return
        if (text.isBlank()) {
            data.remove(id)
        } else {
            data.put(id, JSONObject()
                .put("server", id.substringBeforeLast('|'))
                .put("thread", id.substringAfterLast('|'))
                .put("project", host.selectedProjectFilter)
                .put("text", text)
                .put("updated", System.currentTimeMillis()))
        }
        dirty = true
        host.ui.removeCallbacks(write)
        if (text.isBlank()) flush() else host.ui.postDelayed(write, 600)
    }

    fun flush() {
        host.ui.removeCallbacks(write)
        if (!dirty) return
        runCatching { host.store.put(key, data.toString()) }
            .onSuccess { dirty = false }
            .onFailure { host.showNotice(uiText("Couldn’t save draft", "No se pudo guardar el borrador")) }
    }

    // An async send can finish after another chat was opened or further text typed.
    fun finish(id: String?, text: String) {
        if (id == null || data.optJSONObject(id)?.optString("text")?.trim() != text) return
        if (id == owner && host.input.text.toString().trim() == text) host.input.setText("")
        data.remove(id)
        dirty = true
        flush()
    }
}
