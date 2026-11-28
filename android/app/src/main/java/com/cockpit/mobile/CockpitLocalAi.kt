package com.cockpit.mobile

import android.graphics.Typeface
import android.view.Gravity
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.Toast
import java.net.HttpURLConnection
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

/**
 * Modo de chat directo multi-conversación desde el teléfono sin depender de una PC encendida
 * (OpenRouter o Gemini mediante clave API propia almacenada en `PrivateStore`).
 */

private const val LOCAL_CHATS_KEY = "local_ai_chats"

internal fun CockpitActivity.loadLocalChats(): MutableList<JSONObject> {
    val raw = store.get(LOCAL_CHATS_KEY).orEmpty()
    val arr = runCatching { JSONArray(raw) }.getOrNull() ?: JSONArray()
    val list = mutableListOf<JSONObject>()
    for (i in 0 until arr.length()) {
        arr.optJSONObject(i)?.let { list.add(it) }
    }
    list.sortByDescending { it.optLong("updated_at", 0L) }
    return list
}

internal fun CockpitActivity.saveLocalChats(chats: List<JSONObject>) {
    val arr = JSONArray()
    for (c in chats.take(40)) arr.put(c)
    store.put(LOCAL_CHATS_KEY, arr.toString())
}

internal fun CockpitActivity.currentLocalChatTitle(): String {
    val id = activeLocalChatId ?: return "Nuevo chat local"
    val found = loadLocalChats().find { it.optString("id") == id }
    return found?.optString("title")?.takeIf { it.isNotBlank() } ?: "Nuevo chat local"
}

internal fun CockpitActivity.exitLocalAiMode() {
    localAiMode = false
    visibleTranscript = ""
    updateLayoutForConnection()
    if (node != null) renderState()
}

internal fun CockpitActivity.startNewLocalChat() {
    activeLocalChatId = UUID.randomUUID().toString()
    localTurns.clear()
    localAiMode = true
    showingInbox = false
    updateLayoutForConnection()
    renderLocalAiMessages()
}

internal fun CockpitActivity.selectLocalChat(chatId: String) {
    val chat = loadLocalChats().find { it.optString("id") == chatId }
    activeLocalChatId = chatId
    localTurns.clear()
    val turnsArr = chat?.optJSONArray("turns") ?: JSONArray()
    for (i in 0 until turnsArr.length()) {
        val t = turnsArr.optJSONObject(i) ?: continue
        localTurns.add(t.optBoolean("user") to t.optString("text"))
    }
    localAiMode = true
    showingInbox = false
    updateLayoutForConnection()
    renderLocalAiMessages()
}

internal fun CockpitActivity.deleteLocalChat(chatId: String) {
    val remaining = loadLocalChats().filter { it.optString("id") != chatId }
    saveLocalChats(remaining)
    if (activeLocalChatId == chatId) {
        val next = remaining.firstOrNull()
        if (next != null) {
            selectLocalChat(next.optString("id"))
        } else {
            startNewLocalChat()
        }
    }
}

private fun CockpitActivity.persistActiveLocalTurns(firstPromptHint: String? = null) {
    val id = activeLocalChatId ?: UUID.randomUUID().toString().also { activeLocalChatId = it }
    val chats = loadLocalChats()
    val existing = chats.find { it.optString("id") == id }
    val title = existing?.optString("title")?.takeIf { it.isNotBlank() }
        ?: firstPromptHint?.trim()?.replace(Regex("\\s+"), " ")?.take(44)?.takeIf { it.isNotBlank() }
        ?: localTurns.firstOrNull { it.first }?.second?.trim()?.replace(Regex("\\s+"), " ")?.take(44)
        ?: "Chat local"
    val turnsJson = JSONArray()
    for ((mine, txt) in localTurns.takeLast(80)) {
        turnsJson.put(JSONObject().put("user", mine).put("text", txt))
    }
    val updated = JSONObject()
        .put("id", id)
        .put("title", title)
        .put("updated_at", System.currentTimeMillis())
        .put("turns", turnsJson)
    val nextList = mutableListOf(updated)
    nextList.addAll(chats.filter { it.optString("id") != id })
    saveLocalChats(nextList)
}

internal fun CockpitActivity.openLocalAiKeySheet(openAfterSave: Boolean = true) {
    val existingKey = store.get("phone_ai_key").orEmpty()
    showSheet(
        "IA en el Teléfono (sin PC)",
        "Usa tu API key de OpenRouter o Gemini para chatear directo",
        hasInput = true,
    ) { dialog, body ->
        val keyInput = EditText(this).apply {
            hint = "Pega tu API key (OpenRouter sk-or-... o Gemini AIza...)"
            if (existingKey.isNotBlank()) setText(existingKey)
            setTextColor(CockpitTheme.ink)
            setHintTextColor(CockpitTheme.muted)
            background = cardDrawable(CockpitTheme.inputBg, CockpitTheme.border, 10)
            setPadding(dp(12), dp(10), dp(12), dp(10))
        }
        body.addView(keyInput, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })
        body.addView(iconPillButton(
            CockpitIcon.SPARKLES,
            if (openAfterSave) "Guardar y abrir chat" else "Guardar API key",
            CockpitTheme.primaryFg,
            CockpitTheme.primaryBg,
            CockpitTheme.primaryBg,
            14,
            bold = true,
        ) {
            val k = keyInput.text.toString().trim()
            if (k.isNotEmpty()) {
                store.put("phone_ai_key", k)
                dialog.dismiss()
                if (openAfterSave) {
                    enterLocalAiView()
                } else {
                    updateAiPillUi()
                    Toast.makeText(this@openLocalAiKeySheet, "API key guardada", Toast.LENGTH_SHORT).show()
                }
            }
        })
    }
}

internal fun CockpitActivity.openLocalAiControlSheet() {
    val key = store.get("phone_ai_key").orEmpty()
    val prov = if (key.startsWith("sk-or-")) "OpenRouter (openrouter/free)" else "Gemini (gemini-2.5-flash)"
    showSheet("IA local en teléfono", prov) { dialog, body ->
        body.addView(sheetOptionCard(
            title = "Nueva conversación local",
            subtitle = "Empieza un chat separado en el teléfono",
            leadingIcon = CockpitIcon.PLUS,
        ) {
            dialog.dismiss()
            startNewLocalChat()
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        body.addView(sheetOptionCard(
            title = "Ver mis chats locales",
            subtitle = "${loadLocalChats().size} conversación(es) guardada(s)",
            leadingIcon = CockpitIcon.MENU,
        ) {
            dialog.dismiss()
            openChatsDrawer()
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        body.addView(sheetOptionCard(
            title = "Cambiar API key",
            subtitle = if (key.isNotBlank()) "Configurada (${key.take(6)}…)" else "Sin configurar",
            leadingIcon = CockpitIcon.KEYBOARD,
        ) {
            dialog.dismiss()
            openLocalAiKeySheet(openAfterSave = false)
        }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        body.addView(sheetOptionCard(
            title = if (node != null) "Volver a mi PC" else "Salir de IA local",
            subtitle = if (node != null) "Regresar al chat de tu PC" else "Volver a la pantalla de inicio",
            leadingIcon = CockpitIcon.ARROW_LEFT,
        ) {
            dialog.dismiss()
            exitLocalAiMode()
        }, LinearLayout.LayoutParams(-1, -2))
    }
}

private fun CockpitActivity.enterLocalAiView() {
    val chats = loadLocalChats()
    val targetId = activeLocalChatId?.takeIf { id -> chats.any { it.optString("id") == id } }
        ?: chats.firstOrNull()?.optString("id")
    if (targetId != null) {
        selectLocalChat(targetId)
    } else {
        startNewLocalChat()
    }
}

internal fun CockpitActivity.openLocalAiChat() {
    val existingKey = store.get("phone_ai_key").orEmpty()
    if (existingKey.isBlank()) {
        openLocalAiKeySheet(openAfterSave = true)
        return
    }
    enterLocalAiView()
}

internal fun CockpitActivity.renderLocalAiMessages() {
    hostTitle.text = currentLocalChatTitle()
    messages.removeAllViews()
    if (localTurns.isEmpty()) {
        val empty = column().apply {
            gravity = Gravity.CENTER
            setPadding(dp(24), dp(64), dp(24), dp(24))
        }
        empty.addView(
            iconView(CockpitIcon.COCKPIT_LOGO, 34, CockpitTheme.ink),
            LinearLayout.LayoutParams(dp(34), dp(34)).apply { bottomMargin = dp(14) },
        )
        empty.addView(text("IA local en el teléfono", 18, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD })
        empty.addView(text("Usa ☰ para crear o cambiar de chat, o ✕ arriba a la derecha para salir.", 13, CockpitTheme.muted).apply {
            gravity = Gravity.CENTER
            setPadding(0, dp(6), 0, 0)
        })
        messages.addView(empty)
    } else {
        for ((mine, txt) in localTurns) {
            if (mine) addUserBubble(txt, null) else addAssistantCard(txt, null, null, null)
        }
    }
    chatScroll.post { chatScroll.scrollTo(0, messages.height) }
}

internal fun CockpitActivity.sendLocalAi(text: String) {
    val key = store.get("phone_ai_key").orEmpty()
    if (key.isBlank()) {
        openLocalAiKeySheet(openAfterSave = true)
        return
    }
    if (activeLocalChatId == null) {
        activeLocalChatId = UUID.randomUUID().toString()
    }
    val targetChatId = activeLocalChatId!!
    localTurns.add(true to text)
    persistActiveLocalTurns(firstPromptHint = text)
    val historySnapshot = localTurns.takeLast(12).toList()
    renderLocalAiMessages()
    input.setText("")
    statusLine.text = "Pensando en teléfono…"
    worker.execute {
        val reply = runCatching {
            val isOpenRouter = key.startsWith("sk-or-")
            if (isOpenRouter) {
                val msgs = JSONArray()
                for ((mine, txt) in historySnapshot) {
                    msgs.put(JSONObject().put("role", if (mine) "user" else "assistant").put("content", txt))
                }
                val body = JSONObject()
                    .put("model", "openrouter/free")
                    .put("messages", msgs)
                val conn = java.net.URL("https://openrouter.ai/api/v1/chat/completions").openConnection() as HttpURLConnection
                try {
                    conn.connectTimeout = 8_000
                    conn.readTimeout = 30_000
                    conn.instanceFollowRedirects = false
                    conn.requestMethod = "POST"
                    conn.doOutput = true
                    conn.setRequestProperty("Authorization", "Bearer $key")
                    conn.setRequestProperty("Content-Type", "application/json")
                    conn.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
                    val res = JSONObject(conn.inputStream.bufferedReader().use { it.readText() })
                    res.getJSONArray("choices").getJSONObject(0).getJSONObject("message").getString("content")
                } finally {
                    conn.disconnect()
                }
            } else {
                val contents = JSONArray()
                for ((mine, txt) in historySnapshot) {
                    contents.put(
                        JSONObject()
                            .put("role", if (mine) "user" else "model")
                            .put("parts", JSONArray().put(JSONObject().put("text", txt))),
                    )
                }
                val body = JSONObject().put("contents", contents)
                val conn = java.net.URL("https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent").openConnection() as HttpURLConnection
                try {
                    conn.connectTimeout = 8_000
                    conn.readTimeout = 30_000
                    conn.instanceFollowRedirects = false
                    conn.requestMethod = "POST"
                    conn.doOutput = true
                    conn.setRequestProperty("x-goog-api-key", key)
                    conn.setRequestProperty("Content-Type", "application/json")
                    conn.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
                    val res = JSONObject(conn.inputStream.bufferedReader().use { it.readText() })
                    res.getJSONArray("candidates").getJSONObject(0).getJSONObject("content").getJSONArray("parts").getJSONObject(0).getString("text")
                } finally {
                    conn.disconnect()
                }
            }
        }.getOrElse { "Error IA teléfono: ${it.message}" }
        ui.post {
            if (isDestroyed) return@post
            if (activeLocalChatId == targetChatId) {
                localTurns.add(false to reply)
                persistActiveLocalTurns()
                statusLine.text = "IA local · sin PC"
                renderLocalAiMessages()
            } else {
                // El usuario cambió de chat local mientras respondía: guardar en el chat original.
                val chats = loadLocalChats()
                val orig = chats.find { it.optString("id") == targetChatId }
                if (orig != null) {
                    val tArr = orig.optJSONArray("turns") ?: JSONArray()
                    tArr.put(JSONObject().put("user", false).put("text", reply))
                    orig.put("turns", tArr).put("updated_at", System.currentTimeMillis())
                    saveLocalChats(chats)
                }
            }
        }
    }
}
