package com.cockpit.mobile

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.app.Dialog
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.Window
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import java.net.URI
import java.util.UUID
import kotlin.math.abs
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
    var closeAnimated: ((() -> Unit)?) -> Unit = {}
    val dialog = object : Dialog(this, android.R.style.Theme_Translucent_NoTitleBar) {
        override fun onBackPressed() {
            closeAnimated(null)
        }
    }
    dialog.requestWindowFeature(Window.FEATURE_NO_TITLE)
    dialog.setCanceledOnTouchOutside(true)

    val screenW = resources.displayMetrics.widthPixels
    val panelW = ViewGroup.LayoutParams.MATCH_PARENT
    val slideSpan = screenW.toFloat().coerceAtLeast(dp(320).toFloat())

    val scrim = View(this).apply {
        setBackgroundColor(Color.BLACK)
        alpha = 0f
    }

    var closing = false
    lateinit var panel: LinearLayout
    fun applyDrawerProgress(progress: Float) {
        val k = progress.coerceIn(0f, 1f)
        scrim.alpha = 0.22f * k
        setBackdropGlassProgress(k)
    }

    closeAnimated = { after ->
        if (!closing) {
            closing = true
            val startX = panel.translationX
            val startP = (1f + startX / slideSpan).coerceIn(0f, 1f)
            ValueAnimator.ofFloat(0f, 1f).apply {
                duration = 230L
                interpolator = COCKPIT_PANEL_CLOSE_INTERP
                addUpdateListener { anim ->
                    val f = anim.animatedValue as Float
                    panel.translationX = startX + (-slideSpan - startX) * f
                    panel.alpha = (1f - 0.08f * f).coerceIn(0f, 1f)
                    applyDrawerProgress(startP * (1f - f))
                }
                addListener(object : AnimatorListenerAdapter() {
                    override fun onAnimationEnd(animation: Animator) {
                        setBackdropGlassProgress(0f)
                        runCatching { dialog.dismiss() }
                        after?.invoke()
                    }
                })
                start()
            }
        }
    }

    val touchSlop = ViewConfiguration.get(this).scaledTouchSlop
    val outer = object : android.widget.FrameLayout(this) {
        private var downX = 0f
        private var downY = 0f
        private var dragging = false
        private var tracker: VelocityTracker? = null

        override fun onInterceptTouchEvent(ev: MotionEvent): Boolean {
            when (ev.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    downX = ev.rawX
                    downY = ev.rawY
                    dragging = false
                    tracker?.recycle()
                    tracker = VelocityTracker.obtain().apply { addMovement(ev) }
                }
                MotionEvent.ACTION_MOVE -> {
                    tracker?.addMovement(ev)
                    val dx = ev.rawX - downX
                    val dy = ev.rawY - downY
                    if (!dragging && dx < -touchSlop && abs(dx) > abs(dy) * 1.25f) {
                        dragging = true
                        return true
                    }
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    dragging = false
                    tracker?.recycle()
                    tracker = null
                }
            }
            return super.onInterceptTouchEvent(ev)
        }

        override fun onTouchEvent(ev: MotionEvent): Boolean {
            if (!dragging) return super.onTouchEvent(ev)
            tracker?.addMovement(ev)
            when (ev.actionMasked) {
                MotionEvent.ACTION_MOVE -> {
                    val dx = (ev.rawX - downX).coerceIn(-slideSpan, 0f)
                    panel.translationX = dx
                    applyDrawerProgress(1f + dx / slideSpan)
                    return true
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    tracker?.computeCurrentVelocity(1000)
                    val vx = tracker?.xVelocity ?: 0f
                    tracker?.recycle()
                    tracker = null
                    dragging = false
                    val shouldClose = panel.translationX < -slideSpan * 0.28f || vx < -dp(420)
                    if (shouldClose) {
                        closeAnimated(null)
                    } else {
                        val fromX = panel.translationX
                        val fromP = (1f + fromX / slideSpan).coerceIn(0f, 1f)
                        ValueAnimator.ofFloat(0f, 1f).apply {
                            duration = 240L
                            interpolator = COCKPIT_PANEL_OPEN_INTERP
                            addUpdateListener { anim ->
                                val f = anim.animatedValue as Float
                                panel.translationX = fromX * (1f - f)
                                applyDrawerProgress(fromP + (1f - fromP) * f)
                            }
                            start()
                        }
                    }
                    return true
                }
            }
            return super.onTouchEvent(ev)
        }
    }.apply {
        setBackgroundColor(Color.TRANSPARENT)
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        isFocusable = false
    }
    outer.addView(scrim, android.widget.FrameLayout.LayoutParams(-1, -1))
    scrim.setOnClickListener { closeAnimated(null) }

    panel = column().apply {
        background = liquidGlassSurface(
            CockpitTheme.panelTintBase,
            radiusDp = 0,
            borderColor = Color.TRANSPARENT,
            isFloatingPanel = true,
        )
        elevation = dp(20).toFloat()
        setPadding(dp(16), dp(14), dp(16), dp(14))
        isClickable = true
        importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        isFocusable = false
    }

    val spacesList = availableSpaces()
    val snapActiveSpaceId = if (snapshot.has("active_space_id")) snapshot.optLong("active_space_id") else activeSpaceId
    val activeSpace = spacesList.firstOrNull { sp ->
        if (sp.id != null && snapActiveSpaceId != null) sp.id == snapActiveSpaceId else sp.modeKey == activeSpaceKey
    } ?: spacesList.first()

    val top = row().apply {
        gravity = Gravity.CENTER_VERTICAL
    }
    val brandSpaceBtn = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        minimumHeight = dp(40)
        setPadding(dp(2), dp(4), dp(8), dp(4))
        isFocusable = true
        contentDescription = uiText("Switch space: ${activeSpace.name}", "Cambiar espacio: ${activeSpace.name}")
        addView(
            iconView(CockpitIcon.COCKPIT_LOGO, 20, CockpitTheme.ink),
            LinearLayout.LayoutParams(dp(20), dp(20)).apply { rightMargin = dp(9) },
        )
        addView(
            text("Cockpit", 17, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD },
            LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) },
        )
        addView(
            text(activeSpace.name, 15, CockpitTheme.muted).apply {
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            },
            LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(5) },
        )
        addView(
            iconView(CockpitIcon.CHEVRON_DOWN, 14, CockpitTheme.muted),
            LinearLayout.LayoutParams(dp(14), dp(14)),
        )
        setOnClickListener { anchor ->
            android.widget.PopupMenu(this@openChatsDrawer, anchor).apply {
                spacesList.forEachIndexed { idx, sp ->
                    val isCurSp = if (sp.id != null && snapActiveSpaceId != null) sp.id == snapActiveSpaceId else sp.modeKey == activeSpaceKey
                    menu.add(0, idx + 1, idx, sp.name).setCheckable(true).setChecked(isCurSp)
                }
                setOnMenuItemClickListener { item ->
                    val picked = spacesList.getOrNull(item.itemId - 1) ?: return@setOnMenuItemClickListener false
                    closeAnimated { switchSpace(picked) }
                    true
                }
                show()
            }
        }
    }
    top.addView(brandSpaceBtn, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(4) })

    var searchVisible = false
    lateinit var searchBoxView: View
    val searchToggleBtn = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(Color.TRANSPARENT, Color.TRANSPARENT, 17)
        isFocusable = true
        contentDescription = uiText("Search chats", "Buscar chats")
        addView(iconView(CockpitIcon.SEARCH, 18, CockpitTheme.muted), LinearLayout.LayoutParams(dp(18), dp(18)))
        setOnClickListener {
            searchVisible = !searchVisible
            searchBoxView.visibility = if (searchVisible) View.VISIBLE else View.GONE
            if (searchVisible) {
                (searchBoxView as? ViewGroup)?.let { vg ->
                    for (i in 0 until vg.childCount) {
                        val c = vg.getChildAt(i)
                        if (c is android.widget.EditText) {
                            c.requestFocus()
                            val imm = getSystemService(android.content.Context.INPUT_METHOD_SERVICE) as? android.view.inputmethod.InputMethodManager
                            imm?.showSoftInput(c, android.view.inputmethod.InputMethodManager.SHOW_IMPLICIT)
                        }
                    }
                }
            }
        }
    }
    top.addView(searchToggleBtn, LinearLayout.LayoutParams(dp(38), dp(38)).apply { rightMargin = dp(2) })

    val closeFullBtn = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(Color.TRANSPARENT, Color.TRANSPARENT, 17)
        isFocusable = true
        contentDescription = uiText("Hide chats sidebar", "Ocultar panel de chats")
        addView(iconView(CockpitIcon.PANEL_LEFT_OPEN, 19, CockpitTheme.muted), LinearLayout.LayoutParams(dp(19), dp(19)))
        setOnClickListener { closeAnimated(null) }
    }
    top.addView(closeFullBtn, LinearLayout.LayoutParams(dp(38), dp(38)))
    panel.addView(top, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

    val listContainer = column()
    val chats = threads()
    val assistants = chats.filter { it.assistantName() != null }.sortedBy { it.optInt("assistant_order") }
    val allThreads = chats.filter { it.assistantName() == null }
    val allProjects = snapshot.optJSONArray("projects") ?: JSONArray()
    val expandedProjects = mutableSetOf<String>()
    var currentSearchQuery = ""

    var draftsOpen = false
    lateinit var draftsBadgeText: android.widget.TextView
    val primaryActionRow = row().apply { gravity = Gravity.CENTER_VERTICAL }
    val newChatPill = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 22)
        setPadding(dp(14), dp(10), dp(14), dp(10))
        minimumHeight = dp(44)
        isFocusable = true
        addView(iconView(CockpitIcon.PLUS, 16, CockpitTheme.ink), LinearLayout.LayoutParams(dp(16), dp(16)).apply { rightMargin = dp(9) })
        addView(text(uiText("New chat", "Nuevo chat"), 14, CockpitTheme.ink, bold = true), LinearLayout.LayoutParams(0, -2, 1f))
        setOnClickListener {
            closeAnimated {
                if (localAiMode) startNewLocalChat() else startNewChat(selectedProjectFilter)
            }
        }
    }
    primaryActionRow.addView(newChatPill, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })

    val draftsCountInit = chatDrafts.visible().size
    draftsBadgeText = text(draftsCountInit.toString(), 12, if (draftsCountInit > 0) CockpitTheme.accent else CockpitTheme.muted, bold = true).apply {
        visibility = if (draftsCountInit > 0) View.VISIBLE else View.GONE
    }
    val draftsBtn = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 22)
        setPadding(dp(12), dp(10), dp(12), dp(10))
        minimumHeight = dp(44)
        isFocusable = true
        contentDescription = uiText("Drafts", "Borradores")
        addView(iconView(CockpitIcon.PENCIL, 15, if (draftsCountInit > 0) CockpitTheme.accent else CockpitTheme.ink), LinearLayout.LayoutParams(dp(15), dp(15)))
        addView(draftsBadgeText, LinearLayout.LayoutParams(-2, -2).apply { leftMargin = dp(5) })
    }
    primaryActionRow.addView(draftsBtn, LinearLayout.LayoutParams(-2, -2))
    panel.addView(primaryActionRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })

    fun populateDrawer(query: String) {
        currentSearchQuery = query
        listContainer.removeAllViews()
        val q = query.trim().lowercase()
        val drafts = chatDrafts.visible()
        draftsBadgeText.text = drafts.size.toString()
        draftsBadgeText.visibility = if (drafts.isNotEmpty()) View.VISIBLE else View.GONE
        if (draftsOpen) {
            val local = loadLocalChats()
            if (drafts.isEmpty()) listContainer.addView(text(uiText("No drafts", "No tienes borradores"), 12, CockpitTheme.muted).apply { setPadding(dp(10), dp(4), dp(10), dp(8)) })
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
                        closeAnimated {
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
                    closeAnimated { exitLocalAiMode() }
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
                            closeAnimated { selectLocalChat(cid) }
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
                    closeAnimated { openLocalAiKeySheet(openAfterSave = false) }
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
                        closeAnimated { showNodes() }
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
            closeAnimated {
                selected = t.optString("id")
                selectedProjectFilter = null
                localAiMode = false
                visibleTranscript = ""
                updateLayoutForConnection()
                renderState()
            }
        }

        val matches = assistants.filter { it.assistantName().orEmpty().lowercase().contains(q) }
        val editable = isTrustedDevice == true && snapshot.optBoolean("assistant_editor")
        fun editProfile(thread: String?) {
            closeAnimated { openAssistantEditor(thread) }
        }
        fun addThreadRow(t: JSONObject, showProject: Boolean, group: List<JSONObject> = emptyList()) {
            val tid = t.optString("id")
            val title = t.assistantName() ?: cleanMobileThreadTitle(t.optString("title"), t.optJSONArray("turns"))
            val proj = t.optString("project").orEmpty()
            val running = t.optBoolean("running")
            val queued = t.optInt("queued", 0)
            val rowBrand = CockpitBrandIcons.resolve(t.optString("provider"), t.optString("model"))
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
            }
            r.addView(text(title, 14, CockpitTheme.ink).apply {
                if (isCur) typeface = Typeface.DEFAULT_BOLD
                maxLines = 1
                ellipsize = TextUtils.TruncateAt.END
            }, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })
            if (running) {
                r.addView(
                    CockpitEqBarsView(this, CockpitBrandIcons.accentColor(rowBrand)),
                    LinearLayout.LayoutParams(dp(14), dp(11)).apply { leftMargin = dp(4) },
                )
            } else {
                val meta = when {
                    group.size > 1 -> "+${group.size - 1}  ⌄"
                    queued > 0 -> (if (MobileLanguage.english) "$queued queued" else "$queued cola")
                    showProject && proj.isNotBlank() -> proj.take(12)
                    else -> ""
                }
                if (meta.isNotBlank()) {
                    r.addView(text(meta, 11, CockpitTheme.dim))
                }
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
        val inProgress = filtered.filter { it.optBoolean("running") || it.optInt("queued", 0) > 0 }
        val inProgressIds = inProgress.map { it.optString("id") }.toSet()
        if (inProgress.isNotEmpty()) {
            listContainer.addView(
                sectionHeader(uiText("In progress", "En proceso"), "${inProgress.size}"),
                LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6); bottomMargin = dp(2) },
            )
            for (t in inProgress) addThreadRow(t, showProject = true)
        }

        val expanded = expandedProjects.filter { q.isEmpty() || it.lowercase().contains(q) }.map { it.lowercase() }.toSet()
        val outsideFolders = filtered.filterNot {
            it.optString("id") in inProgressIds || it.optString("project").lowercase() in expanded
        }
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
                            closeAnimated { startNewChat(pName) }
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
                            val ptTitle = cleanMobileThreadTitle(pt.optString("title"), pt.optJSONArray("turns"))
                            val ptRun = pt.optBoolean("running")
                            val ptCur = ptId == selected && !localAiMode
                            val ptBrand = CockpitBrandIcons.resolve(pt.optString("provider"), pt.optString("model"))
                            val ptRow = row().apply {
                                gravity = Gravity.CENTER_VERTICAL
                                background = cardDrawable(if (ptCur) CockpitTheme.elevated else Color.TRANSPARENT, Color.TRANSPARENT, 18)
                                setPadding(dp(12), dp(8), dp(10), dp(8))
                                setOnClickListener {
                                    closeAnimated {
                                        selected = ptId
                                        selectedProjectFilter = pName
                                        localAiMode = false
                                        visibleTranscript = ""
                                        updateLayoutForConnection()
                                        renderState()
                                    }
                                }
                            }
                            ptRow.addView(text(ptTitle, 13, CockpitTheme.ink).apply {
                                if (ptCur) typeface = Typeface.DEFAULT_BOLD
                                maxLines = 1
                                ellipsize = TextUtils.TruncateAt.END
                            }, LinearLayout.LayoutParams(0, -2, 1f))
                            if (ptRun) {
                                ptRow.addView(
                                    CockpitEqBarsView(this, CockpitBrandIcons.accentColor(ptBrand)),
                                    LinearLayout.LayoutParams(dp(13), dp(11)).apply { leftMargin = dp(6) },
                                )
                            }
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
                val lbl = cleanMobileDeviceName(n.host.ifBlank { runCatching { URI(n.url).host }.getOrDefault("PC") })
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
                        closeAnimated {
                            if (!isCur) {
                                localAiMode = false
                                switchNode(n)
                            }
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
                    closeAnimated { openLocalAiChat() }
                }
            }
            phoneRow.addView(iconView(CockpitIcon.SPARKLES, 13, CockpitTheme.accent), LinearLayout.LayoutParams(dp(13), dp(13)).apply { rightMargin = dp(8) })
            phoneRow.addView(text(uiText("AI on your phone (no PC)", "IA en Teléfono (sin PC)"), 13, CockpitTheme.ink), LinearLayout.LayoutParams(0, -2, 1f))
            listContainer.addView(phoneRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) })
        }
    }

    draftsBtn.setOnClickListener {
        draftsOpen = !draftsOpen
        populateDrawer(currentSearchQuery)
    }

    searchBoxView = searchField(uiText("Search chats…", "Buscar chats…")) { populateDrawer(it) }.apply {
        visibility = View.GONE
    }
    panel.addView(searchBoxView, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
    populateDrawer("")

    val scroll = ScrollView(this).apply { addView(listContainer, LinearLayout.LayoutParams(-1, -2)) }
    panel.addView(scroll, LinearLayout.LayoutParams(-1, 0, 1f).apply { bottomMargin = dp(8) })

    // Fila de actualización OTA directa (GitHub Releases)
    val verName = CockpitUpdater.currentVersionName(this)
    val avail = CockpitUpdater.availableRelease
    val updateRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = cardDrawable(
            if (avail != null) CockpitTheme.activeBg else CockpitTheme.elevated,
            if (avail != null) CockpitTheme.accentBorder else CockpitTheme.border,
            18,
        )
        setPadding(dp(12), dp(8), dp(12), dp(8))
        minimumHeight = dp(40)
        setOnClickListener {
            closeAnimated {
                val rel = CockpitUpdater.availableRelease
                if (rel != null) {
                    CockpitUpdater.startDownloadAndInstall(this@openChatsDrawer, rel)
                } else {
                    CockpitUpdater.checkForUpdate(this@openChatsDrawer, manual = true)
                }
            }
        }
    }
    updateRow.addView(
        iconView(CockpitIcon.DOWNLOAD, 14, if (avail != null) CockpitTheme.primaryBg else CockpitTheme.muted),
        LinearLayout.LayoutParams(dp(14), dp(14)).apply { rightMargin = dp(8) },
    )
    val updateText = if (avail != null) {
        uiText("Update to ${avail.tag}", "Actualizar a ${avail.tag}")
    } else {
        uiText("Check for updates · v$verName", "Buscar actualizaciones · v$verName")
    }
    updateRow.addView(
        text(updateText, 12, if (avail != null) CockpitTheme.ink else CockpitTheme.muted, bold = avail != null).apply {
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
        },
        LinearLayout.LayoutParams(0, -2, 1f),
    )
    panel.addView(updateRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) })

    // Pie inferior estilo Escritorio: píldora de Sesión/Perfil + acceso rápido a Personalización
    val footerRow = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(0, dp(6), 0, 0)
    }
    val email = cloudSessionEmail()
    val profileObj = snapshot.optJSONObject("user_profile")
    val displayName = profileObj?.optString("display_name")?.takeIf { it.isNotBlank() }
        ?: email
        ?: uiText("Sign in", "Iniciar sesión")
    val subText = if (email != null) {
        uiText("Active session · Account", "Sesión activa · Cuenta")
    } else {
        uiText("Enter your Cockpit session", "Entrar a tu sesión Cockpit")
    }
    val initialChar = displayName.trim().firstOrNull()?.uppercaseChar()?.toString() ?: "C"
    val sessionPill = row().apply {
        gravity = Gravity.CENTER_VERTICAL
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 24)
        setPadding(dp(10), dp(8), dp(12), dp(8))
        minimumHeight = dp(48)
        isFocusable = true
        setOnClickListener {
            closeAnimated { showCloudAccountSheet() }
        }
    }
    val avatarCircle = row().apply {
        gravity = Gravity.CENTER
        background = circle(CockpitTheme.activeBg)
        if (email != null) {
            addView(text(initialChar, 13, CockpitTheme.ink, bold = true))
        } else {
            addView(iconView(CockpitIcon.USER, 15, CockpitTheme.ink), LinearLayout.LayoutParams(dp(15), dp(15)))
        }
    }
    sessionPill.addView(avatarCircle, LinearLayout.LayoutParams(dp(30), dp(30)).apply { rightMargin = dp(9) })
    val sessionCol = column()
    sessionCol.addView(text(displayName, 13, CockpitTheme.ink, bold = true).apply {
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    })
    sessionCol.addView(text(subText, 11, CockpitTheme.muted).apply {
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    })
    sessionPill.addView(sessionCol, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })
    sessionPill.addView(iconView(CockpitIcon.CHEVRON_RIGHT, 13, CockpitTheme.muted), LinearLayout.LayoutParams(dp(13), dp(13)))
    footerRow.addView(sessionPill, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })

    val appearanceBtn = row().apply {
        gravity = Gravity.CENTER
        background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 24)
        minimumHeight = dp(48)
        minimumWidth = dp(48)
        isFocusable = true
        contentDescription = uiText("Appearance and wallpaper", "Apariencia y fondo de pantalla")
        addView(iconView(CockpitIcon.LAYERS, 18, CockpitTheme.ink), LinearLayout.LayoutParams(dp(18), dp(18)))
        setOnClickListener {
            closeAnimated { openThemePickerSheet() }
        }
    }
    footerRow.addView(appearanceBtn, LinearLayout.LayoutParams(dp(48), dp(48)))
    panel.addView(footerRow, LinearLayout.LayoutParams(-1, -2))

    val panelLp = android.widget.FrameLayout.LayoutParams(panelW, -1, Gravity.START)
    outer.addView(panel, panelLp)
    outer.setOnApplyWindowInsetsListener { _, insets ->
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R) {
            val bars = insets.getInsets(
                android.view.WindowInsets.Type.systemBars() or android.view.WindowInsets.Type.displayCutout(),
            )
            panel.setPadding(dp(16) + bars.left, dp(14) + bars.top, dp(16) + bars.right, dp(14) + bars.bottom)
        } else {
            @Suppress("DEPRECATION")
            panel.setPadding(
                dp(16) + insets.systemWindowInsetLeft,
                dp(14) + insets.systemWindowInsetTop,
                dp(16) + insets.systemWindowInsetRight,
                dp(14) + insets.systemWindowInsetBottom,
            )
        }
        insets
    }

    dialog.setOnDismissListener { setBackdropGlassProgress(0f) }
    dialog.setContentView(outer)
    dialog.window?.apply {
        configureEdgeToEdgeDialogWindow(this)
        setWindowAnimations(0)
        decorView.setPadding(0, 0, 0, 0)
        setGravity(Gravity.START)
        setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        applyLiquidGlassWindowBlur(this, 0f)
    }
    dialog.setTitle(uiText("Chats and projects", "Chats y proyectos"))
    panel.translationX = -slideSpan
    panel.alpha = 0.92f
    dialog.show()
    dialog.window?.let { applyDialogSystemBarAppearance(it) }
    closeFullBtn.requestFocus()
    outer.requestApplyInsets()
    panel.post {
        ValueAnimator.ofFloat(0f, 1f).apply {
            duration = 320L
            interpolator = COCKPIT_PANEL_OPEN_INTERP
            addUpdateListener { anim ->
                val f = anim.animatedValue as Float
                panel.translationX = -slideSpan * (1f - f)
                panel.alpha = 0.92f + 0.08f * f
                applyDrawerProgress(f)
            }
            start()
        }
    }
}
