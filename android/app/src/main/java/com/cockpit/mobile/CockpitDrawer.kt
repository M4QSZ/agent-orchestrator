package com.cockpit.mobile

import android.app.Dialog
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.Window
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import java.net.URI
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

/**
 * Cajón lateral deslizable de conversaciones, proyectos, equipos guardados
 * y conmutador de Modo Sencillo / Modo Programador.
 */

internal fun CockpitActivity.startNewChat(project: String? = null) {
    selected = UUID.randomUUID().toString()
    selectedProjectFilter = project
    localAiMode = false
    visibleTranscript = ""
    updateLayoutForConnection()
    renderState()
}

internal fun CockpitActivity.openChatsDrawer() {
    val dialog = Dialog(this, android.R.style.Theme_Material_NoActionBar)
    dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
    dialog.setCanceledOnTouchOutside(true)

    val outer = android.widget.FrameLayout(this).apply {
        setBackgroundColor(Color.TRANSPARENT)
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        setOnClickListener { dialog.dismiss() }
        isFocusable = false
    }

    val screenWidth = resources.displayMetrics.widthPixels
    val compactWidth = (screenWidth * 0.76f).toInt().coerceAtMost(dp(320))
    var expandedFull = false
    val panel = column().apply {
        setBackgroundColor(CockpitTheme.sidebarBg)
        setPadding(dp(16), dp(18), dp(16), dp(18))
        isClickable = true
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        isFocusable = false
    }

    lateinit var expandBtn: LinearLayout
    lateinit var expandIcon: android.widget.ImageView
    lateinit var closeFullBtn: View
    var widthAnimation: android.animation.ValueAnimator? = null
    fun setDrawerExpanded(full: Boolean, animate: Boolean = true) {
        if (expandedFull == full) return
        widthAnimation?.cancel()
        expandedFull = full
        val targetW = if (full) screenWidth else compactWidth
        expandIcon.setImageDrawable(
            CockpitIcons.drawable(
                if (full) CockpitIcon.ARROW_LEFT else CockpitIcon.CHEVRON_RIGHT,
                dp(15),
                CockpitTheme.ink,
            ),
        )
        expandBtn.contentDescription = if (full) uiText("Narrow sidebar", "Reducir barra lateral") else uiText("Expand sidebar", "Ampliar barra lateral")
        closeFullBtn.visibility = if (full) View.VISIBLE else View.GONE
        val lp = panel.layoutParams ?: return
        if (!animate || !panel.isShown || !android.animation.ValueAnimator.areAnimatorsEnabled()) {
            lp.width = targetW
            panel.layoutParams = lp
            return
        }
        val startW = if (lp.width > 0) lp.width else compactWidth
        widthAnimation = android.animation.ValueAnimator.ofInt(startW, targetW).apply {
            duration = 180L
            interpolator = android.view.animation.DecelerateInterpolator()
            addUpdateListener { anim ->
                val nextWidth = anim.animatedValue as Int
                if (nextWidth != lp.width) {
                    lp.width = nextWidth
                    panel.layoutParams = lp
                }
            }
            start()
        }
    }

    val top = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        var dragStartX = 0f
        setOnTouchListener { _, ev ->
            when (ev.actionMasked) {
                android.view.MotionEvent.ACTION_DOWN -> {
                    dragStartX = ev.rawX
                    false
                }
                android.view.MotionEvent.ACTION_UP -> {
                    val dx = ev.rawX - dragStartX
                    when {
                        dx > dp(36) && !expandedFull -> {
                            setDrawerExpanded(true)
                            true
                        }
                        dx < -dp(36) && expandedFull -> {
                            setDrawerExpanded(false)
                            true
                        }
                        dx < -dp(56) && !expandedFull -> {
                            dialog.dismiss()
                            true
                        }
                        else -> false
                    }
                }
                else -> false
            }
        }
    }
    top.addView(
        iconView(CockpitIcon.COCKPIT_LOGO, 20, CockpitTheme.ink),
        LinearLayout.LayoutParams(dp(20), dp(20)).apply { rightMargin = dp(10) },
    )
    top.addView(
        text("Cockpit", 17, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD },
        LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) },
    )

    expandIcon = iconView(CockpitIcon.CHEVRON_RIGHT, 15, CockpitTheme.ink)
    expandBtn = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 17)
        isFocusable = true
        contentDescription = uiText("Expand sidebar", "Ampliar barra lateral")
        addView(expandIcon, LinearLayout.LayoutParams(dp(15), dp(15)))
        setOnClickListener { setDrawerExpanded(!expandedFull) }
    }
    top.addView(expandBtn, LinearLayout.LayoutParams(dp(34), dp(34)).apply { rightMargin = dp(6) })

    closeFullBtn = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 17)
        contentDescription = uiText("Close sidebar", "Cerrar cajón")
        visibility = View.GONE
        addView(iconView(CockpitIcon.CLOSE, 15, CockpitTheme.muted), LinearLayout.LayoutParams(dp(15), dp(15)))
        setOnClickListener { dialog.dismiss() }
    }
    top.addView(closeFullBtn, LinearLayout.LayoutParams(dp(34), dp(34)).apply { rightMargin = dp(6) })

    val newBtn = iconPillButton(CockpitIcon.PLUS, uiText("New", "Nuevo"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12, bold = true) {
        dialog.dismiss()
        if (localAiMode) startNewLocalChat() else startNewChat(selectedProjectFilter)
    }.apply {
        minimumHeight = dp(34)
        background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 17)
        setPadding(dp(11), dp(7), dp(13), dp(7))
    }
    top.addView(newBtn, LinearLayout.LayoutParams(-2, -2))
    panel.addView(top, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(14) })

    val listContainer = column()
    val chats = threads()
    val assistants = chats.filter { it.assistantName() != null }.sortedBy { it.optInt("assistant_order") }
    val allThreads = chats.filter { it.assistantName() == null }
    val allProjects = snapshot.optJSONArray("projects") ?: JSONArray()
    val expandedProjects = mutableSetOf<String>()
    var currentSearchQuery = ""

    var draftsOpen = false
    fun populateDrawer(query: String) {
        currentSearchQuery = query
        listContainer.removeAllViews()
        val q = query.trim().lowercase()
        val drafts = chatDrafts.visible()
        val draftButton = row().apply {
            gravity = Gravity.CENTER_VERTICAL
            background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 22)
            setPadding(dp(12), dp(10), dp(12), dp(10))
            setOnClickListener {
                draftsOpen = !draftsOpen
                populateDrawer(query)
            }
        }
        draftButton.addView(iconView(CockpitIcon.PENCIL, 15, CockpitTheme.ink),
            LinearLayout.LayoutParams(dp(15), dp(15)).apply { rightMargin = dp(9) })
        draftButton.addView(text(uiText("Drafts", "Borradores"), 14, CockpitTheme.ink, bold = true), LinearLayout.LayoutParams(0, -2, 1f))
        draftButton.addView(text(drafts.size.toString(), 13, CockpitTheme.muted))
        listContainer.addView(draftButton, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        if (draftsOpen) {
            val local = loadLocalChats()
            if (drafts.isEmpty()) listContainer.addView(text(uiText("No drafts", "No tienes borradores"), 12, CockpitTheme.muted))
            for (draft in drafts) {
                val thread = draft.getString("thread")
                val offline = draft.getString("server") == "local"
                val title = (if (offline) local else allThreads).find { it.optString("id") == thread }
                    ?.optString("title").orEmpty().ifBlank { if (offline) uiText("Local chat", "Chat local") else draft.optString("project").ifBlank { uiText("New chat", "Chat nuevo") } }
                val line = column().apply {
                    setPadding(dp(12), dp(8), dp(12), dp(8))
                    addView(text(title, 14, CockpitTheme.ink, bold = true).apply { maxLines = 1; ellipsize = TextUtils.TruncateAt.END })
                    addView(text(draft.getString("text"), 12, CockpitTheme.muted).apply { maxLines = 2; ellipsize = TextUtils.TruncateAt.END })
                    setOnClickListener {
                        dialog.dismiss()
                        val project = draft.optString("project").takeIf { it.isNotEmpty() }
                        if (offline) {
                            selectLocalChat(thread)
                        } else if (thread == "new") {
                            val text = draft.getString("text")
                            startNewChat(project)
                            input.setText(text)
                            input.setSelection(text.length)
                            chatDrafts.finish(draft.getString("server") + "|new", text.trim())
                        } else {
                            selected = thread
                            selectedProjectFilter = project
                            localAiMode = false
                            showingInbox = false
                            visibleTranscript = ""
                            updateLayoutForConnection()
                            renderState()
                        }
                    }
                }
                listContainer.addView(line)
            }
        }

        if (localAiMode) {
            val exitRow = row().apply {
                gravity = Gravity.CENTER_VERTICAL
                background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 11)
                setPadding(dp(10), dp(10), dp(10), dp(10))
                setOnClickListener {
                    dialog.dismiss()
                    exitLocalAiMode()
                }
            }
            exitRow.addView(iconView(CockpitIcon.ARROW_LEFT, 15, CockpitTheme.ink), LinearLayout.LayoutParams(dp(15), dp(15)).apply { rightMargin = dp(9) })
            exitRow.addView(text(if (node != null) uiText("Back to my PC", "Volver a mi PC") else uiText("Exit local AI", "Salir de IA local"), 13, CockpitTheme.ink, bold = true), LinearLayout.LayoutParams(0, -2, 1f))
            listContainer.addView(exitRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

            val localChats = loadLocalChats()
            val matchingLocal = if (q.isEmpty()) localChats else localChats.filter {
                it.optString("title").lowercase().contains(q)
            }
            listContainer.addView(sectionHeader(uiText("Chats on this phone", "Chats en teléfono"), "${matchingLocal.size}"), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) })
            if (matchingLocal.isEmpty()) {
                listContainer.addView(text(uiText("Tap + New or type to start a chat.", "Pulsa + Nuevo o escribe para empezar un chat."), 12, CockpitTheme.muted).apply {
                    setPadding(dp(8), dp(8), dp(8), dp(10))
                })
            } else {
                for (lc in matchingLocal) {
                    val cid = lc.optString("id")
                    val cTitle = lc.optString("title").ifBlank { uiText("Local chat", "Chat local") }
                    val msgCount = lc.optJSONArray("turns")?.length() ?: 0
                    val isCur = cid == activeLocalChatId
                    val lcRow = row().apply {
                        gravity = Gravity.CENTER_VERTICAL
                        background = cardDrawable(if (isCur) CockpitTheme.elevated else Color.TRANSPARENT, if (isCur) CockpitTheme.border else Color.TRANSPARENT, 11)
                        setPadding(dp(10), dp(9), dp(6), dp(9))
                        setOnClickListener {
                            dialog.dismiss()
                            selectLocalChat(cid)
                        }
                    }
                    lcRow.addView(text(cTitle, 14, CockpitTheme.ink).apply {
                        if (isCur) typeface = Typeface.DEFAULT_BOLD
                        maxLines = 1
                        ellipsize = TextUtils.TruncateAt.END
                    }, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })
                    if (msgCount > 0) {
                        lcRow.addView(text("$msgCount", 11, CockpitTheme.dim), LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) })
                    }
                    val del = android.widget.ImageView(this).apply {
                        setImageDrawable(
                            CockpitIcons.drawable(
                                CockpitIcon.TRASH,
                                dp(14),
                                CockpitIcons.themeColor(CockpitIconRole.TRASH, active = false),
                            ),
                        )
                        scaleType = android.widget.ImageView.ScaleType.CENTER
                        contentDescription = uiText("Delete local chat", "Eliminar chat local") + ", " + cTitle
                        isFocusable = true
                        setOnClickListener {
                            confirmRemoval(
                                uiText("Delete local chat?", "¿Eliminar chat local?"),
                                cTitle + "\n" + uiText(
                                    "This deletes the conversation on this phone. Your draft will be kept.",
                                    "Se borrará la conversación de este teléfono. Se conservará el borrador."
                                ),
                                uiText("Delete", "Eliminar"),
                            ) {
                                deleteLocalChat(cid)
                                populateDrawer(currentSearchQuery)
                            }
                        }
                    }
                    lcRow.addView(del, LinearLayout.LayoutParams(dp(44), dp(44)))
                    listContainer.addView(lcRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(2) })
                }
            }

            listContainer.addView(sectionHeader(uiText("Options", "Opciones")), LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(10); bottomMargin = dp(4) })
            val keyRow = row().apply {
                gravity = Gravity.CENTER_VERTICAL
                setPadding(dp(10), dp(9), dp(10), dp(9))
                setOnClickListener {
                    dialog.dismiss()
                    openLocalAiKeySheet(openAfterSave = false)
                }
            }
            keyRow.addView(iconView(CockpitIcon.KEYBOARD, 14, CockpitTheme.muted), LinearLayout.LayoutParams(dp(14), dp(14)).apply { rightMargin = dp(9) })
            keyRow.addView(text(uiText("Change API key", "Cambiar API key"), 13, CockpitTheme.ink), LinearLayout.LayoutParams(0, -2, 1f))
            listContainer.addView(keyRow, LinearLayout.LayoutParams(-1, -2))

            if (node == null) {
                val pcRow = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    setPadding(dp(10), dp(9), dp(10), dp(9))
                    setOnClickListener {
                        dialog.dismiss()
                        showNodes()
                    }
                }
                pcRow.addView(iconView(CockpitIcon.MONITOR, 14, CockpitTheme.muted), LinearLayout.LayoutParams(dp(14), dp(14)).apply { rightMargin = dp(9) })
                pcRow.addView(text(uiText("Connect a PC", "Conectar una PC"), 13, CockpitTheme.ink), LinearLayout.LayoutParams(0, -2, 1f))
                listContainer.addView(pcRow, LinearLayout.LayoutParams(-1, -2))
            }
            return
        }

        val filtered = if (q.isEmpty()) allThreads else allThreads.filter {
            it.optString("title").lowercase().contains(q) || it.optString("project").lowercase().contains(q)
        }

        fun openThread(t: JSONObject) {
            selected = t.optString("id")
            selectedProjectFilter = null
            localAiMode = false
            visibleTranscript = ""
            dialog.dismiss()
            updateLayoutForConnection()
            renderState()
        }

        val matches = assistants.filter { it.assistantName().orEmpty().lowercase().contains(q) }
        val editable = isTrustedDevice == true && snapshot.optBoolean("assistant_editor")
        fun editProfile(thread: String?) {
            dialog.dismiss()
            openAssistantEditor(thread)
        }
        fun addThreadRow(t: JSONObject, showProject: Boolean, group: List<JSONObject> = emptyList()) {
            val tid = t.optString("id")
            val title = t.assistantName() ?: t.optString("title").ifBlank { uiText("Untitled chat", "Chat sin título") }
            val proj = t.optString("project").orEmpty()
            val running = t.optBoolean("running")
            val queued = t.optInt("queued", 0)
            val isCur = !localAiMode && (tid == selected || group.any { it.optString("id") == selected })
            val r = row().apply {
                gravity = Gravity.CENTER_VERTICAL
                minimumHeight = dp(48)
                setPadding(dp(10), dp(10), dp(10), dp(10))
                setOnClickListener { anchor ->
                    if (group.size < 2) openThread(t)
                    else android.widget.PopupMenu(this@openChatsDrawer, anchor).apply {
                        group.forEachIndexed { i, chat ->
                            menu.add(0, i + 1, i, chat.assistantName().orEmpty())
                                .setCheckable(true).setChecked(chat.optString("id") == selected)
                        }
                        setOnMenuItemClickListener { item -> openThread(group[item.itemId - 1]); true }
                        show()
                    }
                }
            }
            val glyph = t.petBitmap("assistant_head")
            if (glyph != null) {
                r.addView(ImageView(this).apply { setImageBitmap(glyph) },
                    LinearLayout.LayoutParams(dp(16), dp(16)).apply { rightMargin = dp(8) })
            } else
            r.addView(View(this).apply {
                background = circle(CockpitTheme.workingAmber)
                visibility = if (running) View.VISIBLE else View.INVISIBLE
            }, LinearLayout.LayoutParams(dp(7), dp(7)).apply {
                // Match the 16 dp assistant icon column plus its 8 dp gap.
                leftMargin = dp(4)
                rightMargin = dp(13)
            })
            r.addView(text(title, 14, CockpitTheme.ink).apply {
                if (isCur) typeface = Typeface.DEFAULT_BOLD
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            }, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })
            val meta = when {
                group.size > 1 -> "+${group.size - 1}  ⌄"
                running -> uiText("In progress", "En curso")
                queued > 0 -> (if (MobileLanguage.english) "$queued queued" else "$queued cola")
                showProject && proj.isNotBlank() -> proj.take(12)
                else -> ""
            }
            if (meta.isNotBlank()) {
                r.addView(text(meta, 11, if (running) CockpitTheme.workingAmber else CockpitTheme.dim))
            }
            val entry = if (!editable || group.isEmpty()) r else row().apply {
                gravity = Gravity.CENTER_VERTICAL
                addView(r, LinearLayout.LayoutParams(0, -2, 1f))
                addView(iconView(CockpitIcon.PENCIL, 17, CockpitTheme.ink).apply {
                    contentDescription = uiText("Edit assistant", "Editar asistente")
                    scaleType = ImageView.ScaleType.CENTER
                    setOnClickListener { anchor ->
                        if (group.size == 1) editProfile(tid)
                        else android.widget.PopupMenu(this@openChatsDrawer, anchor).apply {
                            group.forEachIndexed { i, chat -> menu.add(0, i + 1, i, chat.assistantName().orEmpty()) }
                            setOnMenuItemClickListener { item -> editProfile(group[item.itemId - 1].getString("id")); true }
                            show()
                        }
                    }
                }, LinearLayout.LayoutParams(dp(48), dp(48)))
                addView(iconView(CockpitIcon.PLUS, 17, CockpitTheme.ink).apply {
                    contentDescription = uiText("Add assistant", "Añadir asistente")
                    scaleType = ImageView.ScaleType.CENTER
                    setOnClickListener { editProfile(null) }
                }, LinearLayout.LayoutParams(dp(48), dp(48)))
            }
            if (group.isNotEmpty() || isCur) {
                entry.background = cardDrawable(
                    if (isCur) CockpitTheme.elevated else CockpitTheme.card, CockpitTheme.border, 24
                )
            }
            listContainer.addView(entry, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(2) })
        }

        matches.firstOrNull()?.let { addThreadRow(it, false, matches) }
        if (editable && matches.isEmpty() && q.isEmpty()) {
            listContainer.addView(row().apply {
                gravity = Gravity.CENTER_VERTICAL
                minimumHeight = dp(48)
                background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 24)
                addView(iconView(CockpitIcon.PLUS, 16, CockpitTheme.ink), LinearLayout.LayoutParams(dp(36), dp(16)))
                addView(text(uiText("Add assistant", "Añadir asistente"), 14, CockpitTheme.ink))
                setOnClickListener { editProfile(null) }
            })
        }
        val expanded = expandedProjects.filter { q.isEmpty() || it.lowercase().contains(q) }.map { it.lowercase() }.toSet()
        val outsideFolders = filtered.filterNot { it.optString("project").lowercase() in expanded }
        val pinned = outsideFolders.filter { it.optBoolean("pinned") }
        if (pinned.isNotEmpty()) {
            listContainer.addView(sectionHeader(uiText("Pinned", "Fijados"), "${pinned.size}"), LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(2) })
            for (t in pinned) addThreadRow(t, showProject = false)
        }

        val projCounts = LinkedHashMap<String, Int>()
        for (i in 0 until allProjects.length()) {
            val name = allProjects.optJSONObject(i)?.optString("name").orEmpty()
            if (name.isNotBlank()) projCounts[name] = 0
        }
        for (t in allThreads) {
            val p = t.optString("project").trim()
            if (p.isNotBlank()) projCounts[p] = (projCounts[p] ?: 0) + 1
        }
        val matchingProjs = projCounts.entries.filter { q.isEmpty() || it.key.lowercase().contains(q) }
        if (matchingProjs.isNotEmpty()) {
            listContainer.addView(sectionHeader(uiText("Folders", "Carpetas")), LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8); bottomMargin = dp(2) })
            for ((pName, cnt) in matchingProjs) {
                val isExpanded = expandedProjects.contains(pName)
                val pRow = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    minimumHeight = dp(44)
                    setPadding(dp(10), dp(10), dp(10), dp(10))
                    setOnClickListener {
                        if (isExpanded) expandedProjects.remove(pName) else expandedProjects.add(pName)
                        populateDrawer(currentSearchQuery)
                    }
                }
                pRow.addView(
                    iconView(if (isExpanded) CockpitIcon.CHEVRON_DOWN else CockpitIcon.CHEVRON_RIGHT, 12, CockpitTheme.dim),
                    LinearLayout.LayoutParams(dp(12), dp(12)).apply { rightMargin = dp(6) },
                )
                pRow.addView(
                    ImageView(this).apply {
                        setImageDrawable(
                            CockpitIcons.drawable(
                                CockpitIcon.FOLDER,
                                dp(14),
                                CockpitIcons.themeColor(CockpitIconRole.FOLDER, active = isExpanded),
                                filled = isExpanded,
                            ),
                        )
                    },
                    LinearLayout.LayoutParams(dp(14), dp(14)).apply { rightMargin = dp(8) },
                )
                pRow.addView(text(pName, 14, CockpitTheme.ink).apply {
                    if (isExpanded) typeface = Typeface.DEFAULT_BOLD
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                }, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })
                if (cnt > 0) {
                    pRow.addView(badgePill("$cnt", CockpitTheme.muted, CockpitTheme.elevated, CockpitTheme.border))
                }
                listContainer.addView(pRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(2) })

                if (isExpanded) {
                    val projBox = column().apply { setPadding(dp(18), dp(2), dp(2), dp(6)) }
                    val newInProj = row().apply {
                        gravity = Gravity.CENTER_VERTICAL
                        setPadding(dp(10), dp(8), dp(10), dp(8))
                        setOnClickListener {
                            dialog.dismiss()
                            startNewChat(pName)
                        }
                    }
                    newInProj.addView(iconView(CockpitIcon.PLUS, 13, CockpitTheme.muted), LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(8) })
                    newInProj.addView(text((if (MobileLanguage.english) "New chat in $pName" else "Nuevo chat en $pName"), 13, CockpitTheme.muted))
                    projBox.addView(newInProj, LinearLayout.LayoutParams(-1, -2))

                    val projThreads = filtered.filter { it.optString("project").equals(pName, ignoreCase = true) }
                    if (projThreads.isEmpty()) {
                        projBox.addView(text(uiText("No chats in this folder.", "Sin chats en esta carpeta."), 12, CockpitTheme.dim).apply { setPadding(dp(10), dp(4), dp(10), dp(6)) })
                    } else {
                        for (pt in projThreads) {
                            val ptId = pt.optString("id")
                            val ptTitle = pt.optString("title").ifBlank { uiText("Untitled chat", "Chat sin título") }
                            val ptRun = pt.optBoolean("running")
                            val ptCur = ptId == selected && !localAiMode
                            val ptRow = row().apply {
                                gravity = Gravity.CENTER_VERTICAL
                                background = cardDrawable(if (ptCur) CockpitTheme.elevated else Color.TRANSPARENT, if (ptCur) CockpitTheme.border else Color.TRANSPARENT, 10)
                                setPadding(dp(10), dp(8), dp(10), dp(8))
                                setOnClickListener {
                                    selected = ptId
                                    selectedProjectFilter = pName
                                    localAiMode = false
                                    visibleTranscript = ""
                                    dialog.dismiss()
                                    updateLayoutForConnection()
                                    renderState()
                                }
                            }
                            ptRow.addView(View(this).apply {
                                background = circle(CockpitTheme.workingAmber)
                                visibility = if (ptRun) View.VISIBLE else View.INVISIBLE
                            }, LinearLayout.LayoutParams(dp(7), dp(7)).apply { rightMargin = dp(8) })
                            ptRow.addView(text(ptTitle, 13, CockpitTheme.ink).apply {
                                if (ptCur) typeface = Typeface.DEFAULT_BOLD
                                maxLines = 1
                                ellipsize = TextUtils.TruncateAt.END
                            }, LinearLayout.LayoutParams(0, -2, 1f))
                            projBox.addView(ptRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(2) })
                        }
                    }
                    listContainer.addView(projBox, LinearLayout.LayoutParams(-1, -2))
                }
            }
        }

        val recents = outsideFolders.filter { !it.optBoolean("pinned") }
        if (recents.isNotEmpty()) {
            listContainer.addView(sectionHeader(uiText("Recent", "Recientes"), "${recents.size}"), LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8); bottomMargin = dp(2) })
            for (t in recents.take(24)) addThreadRow(t, showProject = true)
        } else if (filtered.isEmpty() && matches.isEmpty()) {
            listContainer.addView(text(uiText("No chats yet.", "Sin chats todavía."), 13, CockpitTheme.muted).apply { setPadding(dp(10), dp(18), dp(10), dp(12)) })
        }

        val savedNodes = runCatching { nodes() }.getOrDefault(emptyList())
        if (proMode || savedNodes.size >= 2) {
            listContainer.addView(sectionHeader(uiText("Devices", "Equipos")), LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(10); bottomMargin = dp(2) })
            for (n in savedNodes) {
                val isCur = n.url == node?.url && !localAiMode
                val lbl = n.host.removePrefix("Cockpit · ").ifBlank { runCatching { URI(n.url).host }.getOrDefault("PC") }
                val resShort = if (isCur) snapshot.optString("resources").takeIf { it.isNotBlank() } else null
                val meta = listOfNotNull(
                    if (isCur && activeTransportTag.isNotBlank()) activeTransportTag
                    else if (n.hasMeshE2ee) (if (n.remoteUrl.isNotBlank()) "Mesh · Wi-Fi · 4G" else "Mesh · Wi-Fi")
                    else if (n.remoteUrl.isNotBlank()) "Wi-Fi · 4G" else "Wi-Fi",
                    resShort,
                ).joinToString(" · ")
                val nRow = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    background = cardDrawable(if (isCur) CockpitTheme.elevated else Color.TRANSPARENT, if (isCur) CockpitTheme.border else Color.TRANSPARENT, 11)
                    setPadding(dp(10), dp(9), dp(10), dp(9))
                    setOnClickListener {
                        dialog.dismiss()
                        if (!isCur) {
                            localAiMode = false
                            switchNode(n)
                        }
                    }
                }
                nRow.addView(View(this).apply { background = circle(if (isCur && isConnected) CockpitTheme.connectedGreen else CockpitTheme.dim) }, LinearLayout.LayoutParams(dp(7), dp(7)).apply { rightMargin = dp(8) })
                nRow.addView(text(lbl, 13, CockpitTheme.ink).apply { maxLines = 1; ellipsize = TextUtils.TruncateAt.END }, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })
                nRow.addView(text(meta, 11, CockpitTheme.dim))
                listContainer.addView(nRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(2) })
            }
            val phoneRow = row().apply {
                gravity = Gravity.CENTER_VERTICAL
                background = cardDrawable(if (localAiMode) CockpitTheme.elevated else Color.TRANSPARENT, if (localAiMode) CockpitTheme.border else Color.TRANSPARENT, 11)
                setPadding(dp(10), dp(9), dp(10), dp(9))
                setOnClickListener {
                    dialog.dismiss()
                    openLocalAiChat()
                }
            }
            phoneRow.addView(iconView(CockpitIcon.SPARKLES, 13, CockpitTheme.accent), LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(8) })
            phoneRow.addView(text(uiText("AI on your phone (no PC)", "IA en Teléfono (sin PC)"), 13, CockpitTheme.ink), LinearLayout.LayoutParams(0, -2, 1f))
            listContainer.addView(phoneRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) })
        }
    }

    val searchBox = searchField(uiText("Search chats…", "Buscar chats…")) { populateDrawer(it) }
    panel.addView(searchBox, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })
    populateDrawer("")

    val scroll = ScrollView(this).apply { addView(listContainer, LinearLayout.LayoutParams(-1, -2)) }
    panel.addView(scroll, LinearLayout.LayoutParams(-1, 0, 1f))

    panel.addView(divider(), LinearLayout.LayoutParams(-1, maxOf(1, dp(1))).apply { topMargin = dp(8); bottomMargin = dp(8) })
    val themeSpec = CockpitTheme.currentSpec
    val themeRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 11)
        setPadding(dp(10), dp(9), dp(10), dp(9))
        setOnClickListener {
            dialog.dismiss()
            openThemePickerSheet()
        }
    }
    val swatchMini = row().apply { gravity = Gravity.CENTER_VERTICAL }
    for (col in listOf(themeSpec.bg, themeSpec.card, CockpitTheme.primaryBg)) {
        swatchMini.addView(
            View(this).apply { background = cardDrawable(col, CockpitTheme.border, 4) },
            LinearLayout.LayoutParams(dp(9), dp(9)).apply { rightMargin = dp(3) },
        )
    }
    themeRow.addView(swatchMini, LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(7) })
    val themeCol = column()
    themeCol.addView(text((if (MobileLanguage.english) "Appearance · ${themeSpec.shortName}" else "Apariencia · ${themeSpec.shortName}"), 13, CockpitTheme.ink).apply {
        typeface = Typeface.DEFAULT_BOLD
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    })
    themeCol.addView(text(
        if (themeSyncWithDesktop) (if (MobileLanguage.english) "${CockpitTheme.presets.size} palettes · Synced with PC" else "${CockpitTheme.presets.size} paletas · Igualada con PC") else (if (MobileLanguage.english) "${CockpitTheme.presets.size} palettes · Manual" else "${CockpitTheme.presets.size} paletas · Manual"),
        11,
        CockpitTheme.muted,
    ))
    themeRow.addView(themeCol, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })
    themeRow.addView(iconView(CockpitIcon.CHEVRON_RIGHT, 14, CockpitTheme.muted), LinearLayout.LayoutParams(dp(14), dp(14)))
    panel.addView(themeRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

    val footer = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(4), dp(6), dp(4), dp(4))
        setOnClickListener {
            proMode = !proMode
            store.put("mobile_pro_mode", if (proMode) "1" else "0")
            visibleTranscript = ""
            dialog.dismiss()
            updateLayoutForConnection()
            renderState()
            this@openChatsDrawer.showNotice(if (proMode) uiText("Developer mode enabled", "Modo Programador activado") else uiText("Simple mode enabled", "Modo Sencillo activado"))
        }
    }
    val modeCol = column()
    modeCol.addView(text(if (proMode) uiText("Developer", "Programador") else uiText("Simple", "Sencillo"), 13, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD })
    modeCol.addView(text(if (proMode) uiText("Technical controls", "Controles técnicos") else uiText("Simple interface", "Interfaz limpia"), 11, CockpitTheme.muted))
    footer.addView(modeCol, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })

    val toggleTrack = row().apply {
        gravity = if (proMode) Gravity.END or Gravity.CENTER_VERTICAL else Gravity.START or Gravity.CENTER_VERTICAL
        background = cardDrawable(if (proMode) CockpitTheme.primaryBg else CockpitTheme.elevated, if (proMode) CockpitTheme.primaryBg else CockpitTheme.hairlineStrong, 12)
        setPadding(dp(3), dp(3), dp(3), dp(3))
        addView(View(this@openChatsDrawer).apply {
            background = circle(if (proMode) CockpitTheme.primaryFg else CockpitTheme.muted)
        }, LinearLayout.LayoutParams(dp(16), dp(16)))
    }
    footer.addView(toggleTrack, LinearLayout.LayoutParams(dp(38), dp(22)))
    panel.addView(footer, LinearLayout.LayoutParams(-1, -2))

    outer.addView(panel, android.widget.FrameLayout.LayoutParams(compactWidth, -1, Gravity.START))
    outer.setOnApplyWindowInsetsListener { _, insets ->
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
            val bars = insets.getInsets(
                android.view.WindowInsets.Type.systemBars() or android.view.WindowInsets.Type.displayCutout(),
            )
            panel.setPadding(dp(16), dp(16) + bars.top, dp(14), dp(18) + bars.bottom)
        }
        insets
    }

    dialog.setContentView(outer)
    dialog.window?.apply {
        setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
        decorView.setPadding(0, 0, 0, 0)
        setGravity(Gravity.START)
        setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        addFlags(android.view.WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        setDimAmount(0.60f)
    }
    dialog.setTitle(uiText("Chats and projects", "Chats y proyectos"))
    dialog.show()
    expandBtn.requestFocus()
    outer.requestApplyInsets()
}
