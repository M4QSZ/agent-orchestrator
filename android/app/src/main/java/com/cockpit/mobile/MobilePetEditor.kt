package com.cockpit.mobile

import android.app.AlertDialog
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.text.InputFilter
import android.util.Base64
import android.view.Gravity
import android.view.View
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

internal fun petColorLabel(hex: String): String = when (hex.lowercase()) {
    "e7eaf7" -> uiText("Pearl", "Perla")
    "f56ba8" -> uiText("Pink", "Rosa")
    "d366dc" -> uiText("Orchid", "Orquídea")
    "a361ff" -> uiText("Violet", "Violeta")
    "5984ff" -> uiText("Blue", "Azul")
    "15b7f5" -> uiText("Sky blue", "Celeste")
    "15bfa7" -> uiText("Turquoise", "Turquesa")
    "b7d924" -> uiText("Lime green", "Verde lima")
    "ffcb43" -> uiText("Golden yellow", "Amarillo dorado")
    "ff8267" -> "Coral"
    else -> "Color #$hex"
}

/** Previews are fetched once for this dialog, never as part of the polling loop. */
internal fun CockpitActivity.openAssistantEditor(thread: String?) {
    val host = node ?: return
    if (isTrustedDevice != true || !snapshot.optBoolean("assistant_editor")) return
    val id = thread ?: UUID.randomUUID().toString()
    val root = column().apply {
        setBackgroundColor(CockpitTheme.sidebarBg)
        setPadding(dp(16), dp(12), dp(16), dp(12))
    }
    val message = text(uiText("Loading assistants", "Cargando asistentes"), 14, CockpitTheme.ink)
    root.addView(message)
    val save = android.widget.Button(this).apply { text = uiText("Save", "Guardar") }
    val cancel = android.widget.Button(this).apply { text = uiText("Cancel", "Cancelar") }
    val content = column().apply {
        addView(ScrollView(context).apply { addView(root) }, LinearLayout.LayoutParams(-1, -2, 1f))
        addView(row().apply {
            gravity = Gravity.START or Gravity.CENTER_VERTICAL
            setPadding(dp(12), dp(4), dp(12), dp(8))
            addView(save)
            addView(cancel)
        })
    }
    val dialog = AlertDialog.Builder(this)
        .setTitle(if (thread == null) uiText("New assistant", "Nuevo asistente") else uiText("Edit assistant", "Editar asistente"))
        .setView(content)
        .show()
    cancel.setOnClickListener { dialog.dismiss() }
    save.isEnabled = false
    fun ready() = !isDestroyed && !isFinishing && dialog.isShowing && node == host && isTrustedDevice == true
    fun request(payload: JSONObject, done: (JSONObject?) -> Unit) {
        worker.execute {
            val result = runCatching { callNode(host, "/v1/assistant", payload) }.getOrNull()
            runOnUiThread {
                if (ready()) done(result) else if (dialog.isShowing) dialog.dismiss()
            }
        }
    }
    request(JSONObject().put("op", "catalog").put("thread", thread)) { data ->
        if (data == null || !data.has("shapes")) {
            message.text = uiText("Couldn’t load the editor. Check your connection.", "No se pudo cargar el editor. Comprueba la conexión.")
            return@request
        }
        root.removeAllViews()
        var pet = data.optString("pet", "")
        val parts = pet.split(':')
        var shape = parts.getOrNull(1)?.toIntOrNull() ?: 0
        var eyes = parts.getOrNull(2)?.toIntOrNull() ?: 0
        var color = data.optString("color", "5984ff")
        val name = EditText(this).apply {
            hint = uiText("Assistant name", "Nombre del asistente")
            setSingleLine()
            filters = arrayOf(InputFilter.LengthFilter(40))
            setText(data.optString("name"))
            setTextColor(CockpitTheme.ink)
            setHintTextColor(CockpitTheme.muted)
        }
        val preview = ImageView(this).apply { scaleType = ImageView.ScaleType.FIT_CENTER }
        root.addView(row().apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(preview, LinearLayout.LayoutParams(dp(60), dp(60)).apply { marginEnd = dp(8) })
            addView(name, LinearLayout.LayoutParams(0, -2, 1f))
        })
        val cache = mutableMapOf<String, Bitmap>()
        fun bitmap(item: JSONObject) = runCatching {
            val bytes = Base64.decode(item.getString("image"), Base64.DEFAULT)
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
        }.getOrNull()
        fun design() = if (pet.startsWith("simple:")) "simple:" + shape + ":" + eyes + ":" + color else pet
        var previewRequest: Runnable? = null
        val recent = android.util.LruCache<String, Bitmap>(12)
        fun refreshPreview() {
            previewRequest?.let { preview.removeCallbacks(it) }
            val key = design()
            val tint = color
            val variant = "$key/$tint"
            (cache[key] ?: recent.get(variant))?.let { preview.setImageBitmap(it); return }
            val action = Runnable {
                if (ready() && save.isEnabled) {
                    request(JSONObject().put("op", "preview").put("pet", key).put("color", tint)) { response ->
                        val image = response?.let { bitmap(it) }
                        if (image != null) recent.put(variant, image)
                        if (key == design() && tint == color) preview.setImageBitmap(image)
                    }
                }
            }
            previewRequest = action
            preview.postDelayed(action, 230)
        }
        val highlights = mutableListOf<() -> Unit>()
        fun select(v: View, test: () -> Boolean, onPick: () -> Unit) {
            highlights.add {
                v.isSelected = test()
                v.background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, if (v is ImageView) 12 else 24).apply {
                    if (v.isSelected) setStroke(dp(2), Color.parseColor("#" + color))
                }
            }
            v.setOnClickListener {
                if (!save.isEnabled) return@setOnClickListener
                onPick()
                highlights.forEach { it() }
                refreshPreview()
            }
        }
        fun section(title: String) = text(title, 15, CockpitTheme.ink, true).apply {
            gravity = Gravity.CENTER_VERTICAL or Gravity.START
            setPadding(0, 0, dp(8), 0)
            minimumHeight = dp(44)
        }
        val icon = text(uiText("Icon only", "Solo icono"), 14, CockpitTheme.ink).apply {
            gravity = Gravity.CENTER
            setPadding(dp(12), 0, dp(12), 0)
        }
        select(icon, { pet.isEmpty() }) { pet = "" }
        root.addView(row().apply {
            addView(section("Color"), LinearLayout.LayoutParams(-2, -2))
            addView(icon, LinearLayout.LayoutParams(-2, dp(48)))
        })
        fun grid(count: Int, columns: Int, height: Int, build: (Int) -> View): LinearLayout {
            val grid = column()
            for (offset in 0 until count step columns) {
                val line = row()
                repeat(columns) { col ->
                    val index = offset + col
                    val tile = if (index < count) build(index) else View(this)
                    line.addView(tile, LinearLayout.LayoutParams(0, dp(height), 1f).apply {
                        setMargins(dp(3), dp(3), dp(3), dp(3))
                    })
                }
                grid.addView(line)
            }
            root.addView(grid)
            return grid
        }
        val colors = data.optJSONArray("colors") ?: JSONArray()
        grid(colors.length(), 5, 48) { i ->
            val hex = colors.getString(i)
            ImageView(this).apply {
                contentDescription = petColorLabel(hex)
                setImageDrawable(circle(Color.parseColor("#" + hex)).apply { setSize(dp(28), dp(28)) })
                scaleType = ImageView.ScaleType.CENTER
                select(this, { hex == color }) { color = hex }
            }
        }
        fun tiles(title: String, key: String, selectedIndex: (Int, String) -> Boolean, pick: (Int, JSONObject) -> Unit) {
            val heading = section(title)
            root.addView(heading)
            val items = data.optJSONArray(key) ?: JSONArray()
            val tiles = grid(items.length(), 4, 60) { i ->
                val item = items.getJSONObject(i)
                val bitmap = bitmap(item)
                if (bitmap != null) cache[item.getString("id")] = bitmap
                val label = item.optString("label")
                val v = if (bitmap == null) text(label, 12, CockpitTheme.ink) else ImageView(this).apply {
                    setImageBitmap(bitmap)
                    contentDescription = label
                    setPadding(dp(6), dp(6), dp(6), dp(6))
                }
                select(v, { selectedIndex(i, item.optString("id")) }) { pick(i, item) }
                v
            }
            if (key == "pets") {
                fun expand(open: Boolean) {
                    tiles.visibility = if (open) View.VISIBLE else View.GONE
                    heading.contentDescription = if (open) uiText("Collapse pixel pets", "Contraer mascotas pixel") else uiText("Show pixel pets", "Mostrar mascotas pixel")
                    val icon = if (open) android.R.drawable.arrow_up_float else android.R.drawable.arrow_down_float
                    val arrow = getDrawable(icon)?.mutate()?.apply {
                        setTint(CockpitTheme.ink)
                        setBounds(0, 0, dp(20), dp(20))
                    }
                    heading.setCompoundDrawablesRelative(null, null, arrow, null)
                }
                heading.gravity = Gravity.CENTER_VERTICAL
                heading.minHeight = dp(48)
                heading.setPaddingRelative(dp(14), dp(8), dp(14), dp(8))
                heading.background = android.graphics.drawable.GradientDrawable().apply {
                    cornerRadius = dp(24).toFloat()
                    setColor(CockpitTheme.elevated)
                }
                heading.setOnClickListener { expand(tiles.visibility != View.VISIBLE) }
                expand(false)
            }
        }
        tiles(uiText("Customize Pit", "Personalizar Pit"), "shapes", { i, _ -> pet.startsWith("simple:") && i == shape }) { i, _ ->
            shape = i
            pet = "simple:"
        }
        tiles(uiText("Eyes", "Mirada"), "eyes", { i, _ -> pet.startsWith("simple:") && eyes == i }) { i, _ ->
            eyes = i
            pet = "simple:"
        }
        tiles(uiText("Pixel pets", "Mascotas pixel"), "pets", { _, token -> token == pet }) { _, item ->
            pet = item.getString("id")
            color = item.optString("color", color)
        }
        if (thread != null && data.optBoolean("removable")) {
            val remove = android.widget.Button(this).apply { text = uiText("Delete assistant", "Eliminar asistente") }
            root.addView(remove)
            remove.setOnClickListener {
                if (!ready() || !save.isEnabled) return@setOnClickListener
                AlertDialog.Builder(this)
                    .setTitle(uiText("Delete ", "¿Eliminar a ") + data.optString("name") + "?")
                    .setMessage(uiText("This assistant will be removed from Cockpit and Cluster. The chat will be archived with its memory, starred items and draft.", "Se eliminará de Cockpit y Cluster. Se archivará el chat con su memoria, destacados y borrador."))
                    .setNegativeButton(uiText("Cancel", "Cancelar"), null)
                    .setPositiveButton(uiText("Delete", "Eliminar")) { _, _ ->
                        if (!ready() || !save.isEnabled) return@setPositiveButton
                        remove.isEnabled = false
                        save.isEnabled = false
                        cancel.isEnabled = false
                        dialog.setCancelable(false)
                        val form = JSONObject().put("op", "remove").put("thread", id)
                            .put("confirmed", true).put("rev", data.optString("rev"))
                        request(form) { result ->
                            if (result?.optString("removed") == id) {
                                dialog.dismiss()
                                if (selected == id) {
                                    selected = null
                                    visibleTranscript = ""
                                }
                                updateLayoutForConnection()
                                refresh()
                            } else {
                                remove.isEnabled = true
                                save.isEnabled = true
                                cancel.isEnabled = true
                                dialog.setCancelable(true)
                                showNotice(uiText("Couldn’t delete the assistant. Check the profile and wait for the chat to finish.", "No se pudo eliminar. Revisa el perfil y espera a que termine el chat."))
                            }
                        }
                    }.show()
            }
        }
        highlights.forEach { it() }
        save.isEnabled = true
        refreshPreview()
        save.setOnClickListener {
            val clean = name.text.toString().trim()
            if (clean.isEmpty()) {
                name.error = uiText("Enter a name", "Escribe un nombre")
                name.requestFocus()
                return@setOnClickListener
            }
            val token = design()
            val form = JSONObject().put("op", "save").put("thread", id).put("create", thread == null)
                .put("rev", data.optString("rev")).put("name", clean).put("pet", token).put("color", color)
            fun busy(active: Boolean) {
                save.isEnabled = !active
                name.isEnabled = !active
                cancel.isEnabled = !active
                dialog.setCancelable(!active)
                save.text = if (active) uiText("Saving…", "Guardando…") else uiText("Save", "Guardar")
            }
            busy(true)
            request(form) { result ->
                busy(false)
                if (result?.optString("thread") != id) {
                    showNotice(uiText("Couldn’t save. Check your connection and profile.", "No se pudo guardar. Revisa la conexión y el perfil."))
                } else {
                    dialog.dismiss()
                    selected = id
                    selectedProjectFilter = null
                    localAiMode = false
                    visibleTranscript = ""
                    updateLayoutForConnection()
                    refresh()
                }
            }
        }
    }
}
