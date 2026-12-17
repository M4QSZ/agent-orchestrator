package com.cockpit.mobile

import android.graphics.Typeface
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import java.net.URI
import java.util.UUID
import org.json.JSONArray
import org.json.JSONObject

/**
 * Persistencia y administración de equipos (`Node`) emparejados, enlace directo entre PCs
 * (`peer-link`) y selección de equipo activo.
 */

internal fun CockpitActivity.nodes(): List<Node> {
    val items = JSONArray(store.get("nodes") ?: "[]")
    return (0 until items.length()).map {
        items.getJSONObject(it).let { json ->
            Node(
                json.getString("url"),
                json.getString("token"),
                json.optString("host"),
                json.optString("remote_url"),
                json.optString("device_id"),
                json.optString("mesh_key"),
                json.optString("node_id"),
            )
        }
    }
}

internal fun CockpitActivity.saveNodesList(list: List<Node>) {
    val array = JSONArray()
    list.forEach {
        val obj = JSONObject()
            .put("url", it.url)
            .put("token", it.token)
            .put("host", it.host)
        if (it.remoteUrl.isNotBlank()) obj.put("remote_url", it.remoteUrl)
        if (it.deviceId.isNotBlank()) obj.put("device_id", it.deviceId)
        if (it.meshKey.isNotBlank()) obj.put("mesh_key", it.meshKey)
        if (it.nodeId.isNotBlank()) obj.put("node_id", it.nodeId)
        array.put(obj)
    }
    store.put("nodes", array.toString())
}

internal fun CockpitActivity.removeNode(target: Node) {
    chatDrafts.flush()
    worker.execute {
        val remaining = runCatching {
            val kept = nodes().toMutableList()
            if (!kept.remove(target)) return@execute
            saveNodesList(kept)
            kept
        }.getOrElse {
            ui.post {
                if (!isDestroyed) showNotice(uiText("Couldn’t remove device", "No se pudo quitar el equipo"))
            }
            return@execute
        }
        ui.post {
            if (isDestroyed) return@post
            if (node?.url == target.url) {
                val fallback = remaining.lastOrNull()
                if (fallback != null) {
                    switchNode(fallback)
                } else {
                    node = null
                    selected = null
                    snapshot = JSONObject()
                    visibleTranscript = ""
                    visibleThread = null
                    isConnected = false
                    updateLayoutForConnection()
                }
            }
            this.showNotice(uiText("Device removed", "Equipo eliminado"))
        }
    }
}

internal fun CockpitActivity.switchNode(next: Node) {
    localAiMode = false
    node = next
    activeEndpoint = next.url
    activeTransportTag = transportLabel(next.url, next)
    lastLanProbeMs = 0L
    shownDeviceReqId = null
    selected = null
    isTrustedDevice = null
    snapshot = JSONObject()
    visibleTranscript = ""
    visibleThread = null
    isConnected = true
    updateLayoutForConnection()
    renderState()
    refresh()
}

internal fun CockpitActivity.showNodes() {
    val items = runCatching { nodes() }.getOrDefault(emptyList())
    showSheet(uiText("Devices", "Equipos"), if (items.isEmpty()) uiText("No saved PCs", "Sin PCs guardadas") else (if (MobileLanguage.english) "Saved devices: ${items.size}" else "${items.size} equipo(s) guardado(s)")) { dialog, body ->
        if (localAiMode) {
            body.addView(
                sheetOptionCard(
                    title = if (node != null) uiText("Back to my PC", "Volver a mi PC") else uiText("Exit local AI", "Salir de IA local"),
                    subtitle = if (node != null) uiText("Return to the chat on your PC", "Regresar al chat de tu PC") else uiText("Back to the home screen", "Volver a la pantalla de inicio"),
                    leadingIcon = CockpitIcon.ARROW_LEFT,
                ) {
                    dialog.dismiss()
                    exitLocalAiMode()
                },
                LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) },
            )
        }
        if (items.isNotEmpty()) {
            body.addView(sectionHeader(uiText("My devices", "Mis equipos"), "${items.size}", CockpitIcon.MONITOR))
            for (n in items) {
                val isCurrent = n.url == node?.url
                val host = n.host.ifBlank { runCatching { URI(n.url).host }.getOrDefault(n.url) }
                val cleanUrl = n.url.removePrefix("http://").removePrefix("https://")
                val cardRow = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    background = cardDrawable(if (isCurrent) CockpitTheme.activeBg else CockpitTheme.card, if (isCurrent) CockpitTheme.accent else CockpitTheme.border, 12)
                    setPadding(dp(12), dp(11), dp(8), dp(11))
                    minimumHeight = dp(52)
                    setOnClickListener {
                        dialog.dismiss()
                        switchNode(n)
                    }
                }
                val dotColor = when {
                    isCurrent && isConnected -> CockpitTheme.connectedGreen
                    isCurrent -> CockpitTheme.workingAmber
                    else -> CockpitTheme.dim
                }
                cardRow.addView(View(this).apply { background = circle(dotColor) }, LinearLayout.LayoutParams(dp(9), dp(9)).apply { rightMargin = dp(10) })

                val info = column()
                info.addView(text(host, 14, CockpitTheme.ink).apply {
                    typeface = Typeface.DEFAULT_BOLD
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                })
                info.addView(text(cleanUrl, 11, CockpitTheme.muted).apply {
                    typeface = Typeface.MONOSPACE
                    maxLines = 1
                    ellipsize = TextUtils.TruncateAt.END
                    setPadding(0, dp(2), 0, 0)
                })
                cardRow.addView(info, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(6) })

                if (isCurrent) {
                    cardRow.addView(badgePill(uiText("Active", "Activo"), CockpitTheme.connectedGreen, CockpitTheme.greenTint).apply {
                        layoutParams = LinearLayout.LayoutParams(-2, -2).apply { rightMargin = dp(6) }
                    })
                }

                val delBtn = ImageView(this).apply {
                    setImageDrawable(CockpitIcons.drawable(CockpitIcon.TRASH, dp(14), CockpitTheme.muted))
                    scaleType = ImageView.ScaleType.CENTER
                    background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 9)
                    contentDescription = uiText("Remove device", "Quitar equipo") + ", " + host
                    isFocusable = true
                    setOnClickListener {
                        confirmRemoval(
                            uiText("Remove device?", "¿Quitar equipo?"),
                            host + "\n" + uiText(
                                "You’ll need to pair again to reconnect.",
                                "Tendrás que volver a emparejarlo para conectarte."
                            ),
                            uiText("Remove", "Quitar"),
                        ) {
                            dialog.dismiss()
                            removeNode(n)
                        }
                    }
                }
                cardRow.addView(delBtn, LinearLayout.LayoutParams(dp(44), dp(44)))
                body.addView(cardRow, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
            }
        }

        if (items.size >= 2) {
            body.addView(
                sheetOptionCard(
                    title = uiText("Link my PCs", "Conectar mis PCs entre sí"),
                    subtitle = uiText("Send a request to two PCs. They’ll link when both accept.", "Envía solicitud a 2 PCs · si ambas pulsan Aceptar se enlazan solas"),
                    leadingIcon = CockpitIcon.SHIELD,
                    badgeText = uiText("Easy", "Fácil"),
                    badgeFg = CockpitTheme.accent,
                    badgeBg = CockpitTheme.accentTint,
                ) {
                    dialog.dismiss()
                    showLinkPcsSheet(items)
                },
                LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(2); bottomMargin = dp(10) },
            )
        }

        val cloudEmail = cloudSessionEmail()
        if (cloudEmail != null) {
            body.addView(sectionHeader(uiText("PCs on your account", "PCs en tu cuenta")).apply {
                layoutParams = LinearLayout.LayoutParams(-1, -2).apply { topMargin = if (items.isNotEmpty()) dp(8) else 0; bottomMargin = dp(4) }
            })
            val cloudBox = column()
            val cloudStatus = text(uiText("Looking for PCs on $cloudEmail…", "Buscando PCs en $cloudEmail…"), 12, CockpitTheme.muted).apply {
                setPadding(dp(4), dp(4), dp(4), dp(8))
            }
            cloudBox.addView(cloudStatus)
            body.addView(cloudBox, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) })
            worker.execute {
                val res = runCatching { fetchCloudDevicesBlocking() }
                ui.post {
                    if (isDestroyed || !dialog.isShowing) return@post
                    cloudBox.removeAllViews()
                    res.onSuccess { devices ->
                        if (devices.isEmpty()) {
                            cloudBox.addView(text(
                                uiText("No PCs announced on this account yet. Sign in on Cockpit Desktop.", "Aún no hay PCs anunciadas en esta cuenta. Inicia sesión en Cockpit Desktop."),
                                12, CockpitTheme.muted,
                            ).apply { setPadding(dp(4), dp(2), dp(4), dp(6)) })
                        } else {
                            val nowSec = System.currentTimeMillis() / 1000L
                            for (dev in devices) {
                                val canAutoPair = dev.autoOtp.length == 8 && dev.otpExpiresEpoch > nowSec + 5 &&
                                    (dev.lanOrigin.isNotBlank() || dev.relayOrigin.isNotBlank())
                                val targetUrl = dev.lanOrigin.ifBlank { dev.relayOrigin }
                                val rowCard = row().apply {
                                    gravity = Gravity.CENTER_VERTICAL
                                    background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
                                    setPadding(dp(12), dp(10), dp(10), dp(10))
                                }
                                rowCard.addView(
                                    View(this@showNodes).apply {
                                        background = circle(if (dev.online) CockpitTheme.connectedGreen else CockpitTheme.dim)
                                    },
                                    LinearLayout.LayoutParams(dp(9), dp(9)).apply { rightMargin = dp(10) },
                                )
                                val info = column()
                                info.addView(text(dev.deviceName, 14, CockpitTheme.ink).apply {
                                    typeface = Typeface.DEFAULT_BOLD
                                    maxLines = 1
                                    ellipsize = TextUtils.TruncateAt.END
                                })
                                info.addView(text(
                                    "${dev.platform} · ${if (dev.online) uiText("Online", "En línea") else uiText("Offline", "Sin conexión")}",
                                    11, CockpitTheme.muted,
                                ))
                                rowCard.addView(info, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })
                                if (canAutoPair) {
                                    rowCard.addView(
                                        pillButton(uiText("Connect", "Conectar"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12, bold = true) {
                                            dialog.dismiss()
                                            connectNode(
                                                address = targetUrl,
                                                otp = dev.autoOtp,
                                                expectedHost = dev.deviceName,
                                                relayUrl = dev.relayOrigin.ifBlank { null },
                                            ) { pairRes ->
                                                pairRes.onSuccess(::switchNode).onFailure { err ->
                                                    showErrorDialog(uiText("Couldn’t connect", "No se pudo conectar"), friendlyPairError(err))
                                                }
                                            }
                                        },
                                        LinearLayout.LayoutParams(-2, dp(34)),
                                    )
                                } else {
                                    rowCard.addView(badgePill(uiText("Offline", "Sin conexión"), CockpitTheme.muted, CockpitTheme.elevated))
                                }
                                cloudBox.addView(rowCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
                            }
                        }
                    }.onFailure { e ->
                        cloudBox.addView(text(
                            e.message ?: uiText("Session expired. Tap My Cockpit account to sign in again.", "Sesión caducada. Toca Mi sesión Cockpit para entrar de nuevo."),
                            12, CockpitTheme.dangerRed,
                        ).apply { setPadding(dp(4), dp(2), dp(4), dp(6)) })
                    }
                }
            }
        }

        body.addView(sectionHeader(uiText("Connect device", "Conectar equipo")).apply {
            layoutParams = LinearLayout.LayoutParams(-1, -2).apply { topMargin = if (items.isNotEmpty() || cloudEmail != null) dp(8) else 0; bottomMargin = dp(4) }
        })
        val addCard = column().apply {
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 14)
        }
        addCard.addView(minimalListRow(
            CockpitIcon.SHIELD,
            if (cloudEmail != null) uiText("My Cockpit account", "Mi sesión Cockpit") else uiText("Cockpit account", "Sesión Cockpit"),
            cloudEmail ?: uiText("No QR", "Sin QR"),
        ) {
            dialog.dismiss()
            showCloudAccountSheet()
        })
        addCard.addView(divider(), LinearLayout.LayoutParams(-1, maxOf(1, dp(1))).apply { leftMargin = dp(42) })
        addCard.addView(minimalListRow(
            CockpitIcon.WIFI,
            uiText("Search Wi-Fi", "Buscar en Wi-Fi"),
            null,
        ) {
            dialog.dismiss()
            discoverLanDialog()
        })
        addCard.addView(divider(), LinearLayout.LayoutParams(-1, maxOf(1, dp(1))).apply { leftMargin = dp(42) })
        addCard.addView(minimalListRow(
            CockpitIcon.QR,
            uiText("Scan QR", "Escanear QR"),
            null,
        ) {
            dialog.dismiss()
            scanPairing()
        })
        addCard.addView(divider(), LinearLayout.LayoutParams(-1, maxOf(1, dp(1))).apply { leftMargin = dp(42) })
        addCard.addView(minimalListRow(
            CockpitIcon.KEYBOARD,
            uiText("Manual code", "Código manual"),
            null,
        ) {
            dialog.dismiss()
            showPairing()
        })
        body.addView(addCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(4) })
    }
}

internal fun CockpitActivity.showLinkPcsSheet(items: List<Node>) {
    if (items.size < 2) return
    var firstIdx = 0
    var secondIdx = 1
    showSheet(uiText("Link PCs", "Conectar PCs entre sí"), uiText("The PCs will be linked when both accept", "Si ambas PCs pulsan Aceptar, quedan enlazadas")) { dialog, body ->
        val infoBox = text(
            uiText("Your phone will send a private invitation to both PCs. Select \"Accept and connect\" under Devices in Cockpit Desktop on each PC.", "Tu teléfono enviará una invitación privada a las dos PCs. Solo tienes que pulsar \"Aceptar y conectar\" en Cockpit Desktop › Equipos en cada PC."),
            13, CockpitTheme.muted,
        ).apply {
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
            setPadding(dp(12), dp(10), dp(12), dp(10))
            setLineSpacing(dp(2).toFloat(), 1.15f)
        }
        body.addView(infoBox, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })

        fun hostOf(n: Node) = n.host.ifBlank { runCatching { URI(n.url).host }.getOrDefault(n.url) }
        val pairSummary = text("${hostOf(items[firstIdx])}  ↔  ${hostOf(items[secondIdx])}", 15, CockpitTheme.ink).apply {
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
            background = cardDrawable(CockpitTheme.activeBg, CockpitTheme.accent, 12)
            setPadding(dp(12), dp(12), dp(12), dp(12))
        }
        body.addView(pairSummary, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })

        if (items.size > 2) {
            body.addView(text(uiText("Tap to choose which two PCs to link", "Toca para cambiar qué 2 PCs enlazar:"), 12, CockpitTheme.muted).apply { setPadding(dp(2), 0, 0, dp(6)) })
            for ((ix, n) in items.withIndex()) {
                body.addView(
                    sheetOptionCard(hostOf(n), n.url, selectedItem = ix == firstIdx || ix == secondIdx, leadingIcon = CockpitIcon.MONITOR) {
                        if (ix != firstIdx) {
                            secondIdx = firstIdx
                            firstIdx = ix
                            pairSummary.text = "${hostOf(items[firstIdx])}  ↔  ${hostOf(items[secondIdx])}"
                        }
                    },
                    LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(6) },
                )
            }
        }

        val statusMsg = text("", 12, CockpitTheme.muted).apply {
            visibility = View.GONE
            setPadding(dp(2), dp(4), dp(2), dp(8))
        }
        body.addView(statusMsg)

        lateinit var sendBtnSheet: TextView
        sendBtnSheet = pillButton(uiText("Send request to both PCs", "Enviar solicitud a ambas PCs"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 14, bold = true) {
            val a = items[firstIdx]
            val b = items[secondIdx]
            sendBtnSheet.isEnabled = false
            sendBtnSheet.alpha = 0.5f
            sendBtnSheet.text = uiText("Sending requests…", "Enviando solicitudes…")
            statusMsg.visibility = View.GONE
            worker.execute {
                val secret = UUID.randomUUID().toString().replace("-", "") + UUID.randomUUID().toString().replace("-", "")
                val peerUrlB = b.remoteUrl.ifBlank { b.url }
                val peerUrlA = a.remoteUrl.ifBlank { a.url }
                val resA = runCatching {
                    callNode(a, "/v1/peer-link/propose", JSONObject()
                        .put("secret", secret)
                        .put("peer_url", peerUrlB)
                        .put("peer_host", hostOf(b))
                        .put("trusted", true))
                }
                val resB = runCatching {
                    callNode(b, "/v1/peer-link/propose", JSONObject()
                        .put("secret", secret)
                        .put("peer_url", peerUrlA)
                        .put("peer_host", hostOf(a))
                        .put("trusted", true))
                }
                ui.post {
                    if (isDestroyed) return@post
                    if (resA.isSuccess && resB.isSuccess) {
                        dialog.dismiss()
                        this.showNotice((if (MobileLanguage.english) "Request sent to ${hostOf(a)} and ${hostOf(b)}. Select Accept on both PCs." else "Solicitud enviada a ${hostOf(a)} y ${hostOf(b)}. Pulsa Aceptar en ambas PCs."))
                    } else {
                        sendBtnSheet.isEnabled = true
                        sendBtnSheet.alpha = 1f
                        sendBtnSheet.text = uiText("Try again", "Reintentar")
                        val errA = resA.exceptionOrNull()?.message?.let { "${hostOf(a)}: $it" }
                        val errB = resB.exceptionOrNull()?.message?.let { "${hostOf(b)}: $it" }
                        statusMsg.setTextColor(CockpitTheme.dangerRed)
                        statusMsg.text = listOfNotNull(errA, errB).joinToString("\n")
                        statusMsg.visibility = View.VISIBLE
                    }
                }
            }
        }.apply {
            minHeight = dp(48)
            background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12)
        }
        body.addView(sendBtnSheet, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(4) })
    }
}
