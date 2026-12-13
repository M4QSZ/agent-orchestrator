package com.cockpit.mobile

import android.content.Intent
import android.graphics.Typeface
import android.net.Uri
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import java.io.IOException
import java.net.SocketException
import java.net.SocketTimeoutException
import java.net.URI
import java.net.UnknownHostException
import org.json.JSONObject

internal const val REQUEST_QR_SCAN = 7042

/**
 * Emparejamiento con equipos de escritorio mediante escaneo QR nativo (Camera2 + ZXing),
 * descubrimiento automático por Wi-Fi LAN (`LanDiscovery`) o código manual de 8 dígitos.
 */

@Suppress("DEPRECATION")
internal fun CockpitActivity.scanPairing() {
    runCatching {
        startActivityForResult(Intent(this, QrScannerActivity::class.java), REQUEST_QR_SCAN)
    }.onFailure { err ->
        showErrorDialog(uiText("QR scanner unavailable", "Escáner QR no disponible"), err.message ?: uiText("Couldn’t open the camera.", "No se pudo abrir la cámara."), IncidentReports.Code.pairing)
    }
}

internal fun CockpitActivity.handleQrScanResult(raw: String) {
    val payload = parsePairing(raw)
    if (payload == null) {
        showErrorDialog(uiText("Unrecognized QR code", "QR no reconocido"), uiText("This isn’t a Cockpit pairing QR code.", "El código escaneado no es un QR de emparejamiento de Cockpit."), IncidentReports.Code.pairing)
        return
    }
    showQrVerificationDialog(payload)
}

/** Muestra el código de 8 dígitos y la dirección de la PC para confirmar antes de emparejar. */
internal fun CockpitActivity.showQrVerificationDialog(payload: PairingPayload) {
    val uri = runCatching { URI(payload.url) }.getOrNull()
    val hostLabel = payload.host?.takeIf { it.isNotBlank() }
        ?: uri?.let { if (it.port > 0) "${it.host}:${it.port}" else it.host }
        ?: payload.url

    showSheet(uiText("Confirm pairing", "Confirmar emparejamiento"), uiText("Check that the code matches the one on your PC", "Verifica que el código coincida en tu PC")) { dialog, body ->
        val hostCard = column().apply {
            background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
            setPadding(dp(14), dp(10), dp(14), dp(10))
        }
        hostCard.addView(text(uiText("Device detected", "Equipo detectado"), 11, CockpitTheme.muted))
        hostCard.addView(text(hostLabel, 15, CockpitTheme.ink).apply {
            typeface = Typeface.DEFAULT_BOLD
            setPadding(0, dp(2), 0, 0)
        })
        body.addView(hostCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })

        body.addView(text(uiText("Verification code", "Código de verificación"), 12, CockpitTheme.muted).apply { setPadding(dp(2), 0, 0, dp(6)) })
        val codeBox = text(formatOtp(payload.otp), 26, CockpitTheme.ink).apply {
            typeface = Typeface.MONOSPACE
            gravity = Gravity.CENTER
            background = cardDrawable(CockpitTheme.codeBg, CockpitTheme.accent, 12)
            setPadding(dp(16), dp(14), dp(16), dp(14))
        }
        body.addView(codeBox, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })
        body.addView(text(uiText("If the 8 digits match the code in Cockpit on your PC, tap Pair.", "Si los 8 dígitos coinciden con los de Cockpit en tu PC, pulsa Emparejar."), 12, CockpitTheme.muted).apply {
            setPadding(dp(2), 0, dp(2), dp(14))
        })

        val pairBtn = pillButton(uiText("Pair", "Emparejar"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 15, bold = true) {
            dialog.dismiss()
            connectNode(payload.url, payload.otp, expectedHost = payload.host, relayUrl = payload.relayUrl) { result ->
                result.onSuccess(::switchNode).onFailure { err ->
                    val msg = friendlyPairError(err)
                    statusLine.text = msg
                    showErrorDialog(uiText("Couldn’t pair", "No se pudo emparejar"), msg, IncidentReports.Code.pairing)
                }
            }
        }.apply {
            minHeight = dp(48)
            background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12)
        }
        body.addView(pairBtn, LinearLayout.LayoutParams(-1, -2))
    }
}

internal fun CockpitActivity.parsePairing(raw: String): PairingPayload? = runCatching {
    val trimmed = raw.trim()
    require(trimmed.length in 16..768)
    val uri = Uri.parse(trimmed)
    require(uri.scheme.equals("cockpit", ignoreCase = true) && uri.encodedAuthority.equals("pair", ignoreCase = true))
    val version = uri.getQueryParameter("v")?.trim()
    require(version == null || version == "1" || version == "2")
    val rawUrl = uri.getQueryParameter("url")?.trim() ?: error("Missing url")
    val rawOtp = uri.getQueryParameter("otp")?.trim() ?: error("Missing otp")
    val address = validNode(rawUrl) ?: error("Invalid node")
    val otp = normalizeOtp(rawOtp) ?: error("Invalid OTP")
    val host = uri.getQueryParameter("host")?.takeIf { it.isNotBlank() }
    val relay = uri.getQueryParameter("relay")?.trim()?.let { validNode(it) }
    PairingPayload(address, otp, host, relay)
}.getOrNull()

internal fun normalizeOtp(raw: String): String? {
    val digits = raw.filter { !it.isWhitespace() && it != '-' }
    return if (digits.length == 8 && digits.all { it.isDigit() }) digits else null
}

internal fun formatOtp(otp: String): String {
    val d = normalizeOtp(otp) ?: return otp
    return "${d.substring(0, 4)}  ${d.substring(4)}"
}

internal fun CockpitActivity.showPairing(prefillUrl: String = "", prefillHost: String = "") {
    val title = if (prefillHost.isNotBlank()) (if (MobileLanguage.english) "Connect to $prefillHost" else "Conectar $prefillHost") else uiText("Pair device", "Emparejar equipo")
    showSheet(title, uiText("Enter the Wi-Fi address or 4G link and the 8-digit code", "Ingresa la dirección Wi-Fi o enlace 4G y el código de 8 dígitos"), hasInput = true) { dialog, body ->
        body.addView(text(uiText("Device address", "Dirección del equipo"), 12, CockpitTheme.muted).apply { setPadding(dp(2), 0, 0, dp(5)) })
        val url = field("http://192.168.1.10:47823", InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI).apply {
            contentDescription = uiText("Device address", "Dirección del equipo")
            if (prefillUrl.isNotBlank()) setText(prefillUrl)
        }
        body.addView(url, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })

        body.addView(text(uiText("8-digit code", "Código de 8 dígitos"), 12, CockpitTheme.muted).apply { setPadding(dp(2), 0, 0, dp(5)) })
        val code = field("1234 5678", InputType.TYPE_CLASS_NUMBER).apply {
            contentDescription = uiText("8-digit code", "Código de 8 dígitos")
            typeface = Typeface.MONOSPACE
        }
        body.addView(code, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

        val errView = text("", 12, CockpitTheme.ink).apply {
            accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
            background = cardDrawable(CockpitTheme.dangerTint, CockpitTheme.dangerRed, 10)
            setPadding(dp(10), dp(8), dp(10), dp(8))
            visibility = View.GONE
        }
        body.addView(errView, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(10) })

        lateinit var submitBtn: TextView
        submitBtn = pillButton(uiText("Pair", "Emparejar"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 15, bold = true) {
            errView.visibility = View.GONE
            val address = validNode(url.text.toString())
            val otp = normalizeOtp(code.text.toString())
            if (address == null) {
                errView.text = uiText("Enter a local IP address (e.g. 192.168.1.10:47823) or a valid HTTPS 4G Relay link.", "Usa una dirección IP local (ej. 192.168.1.10:47823) o enlace Relay 4G HTTPS válido.")
                errView.visibility = View.VISIBLE
                return@pillButton
            }
            if (otp == null) {
                errView.text = uiText("Enter all 8 digits of the code", "Introduce los 8 dígitos del código")
                errView.visibility = View.VISIBLE
                return@pillButton
            }
            submitBtn.isEnabled = false
            submitBtn.alpha = 0.5f
            submitBtn.text = uiText("Pairing…", "Emparejando…")
            connectNode(address, otp, expectedHost = prefillHost.ifBlank { null }) { next ->
                next.onSuccess {
                    dialog.dismiss()
                    switchNode(it)
                }.onFailure { err ->
                    errView.text = friendlyPairError(err)
                    errView.visibility = View.VISIBLE
                    submitBtn.isEnabled = true
                    submitBtn.alpha = 1f
                    submitBtn.text = uiText("Pair", "Emparejar")
                }
            }
        }.apply {
            minHeight = dp(48)
            background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12)
        }
        body.addView(submitBtn, LinearLayout.LayoutParams(-1, -2))
    }
}

/**
 * Empareja el dispositivo con la PC usando la dirección directa, el relay opcional
 * o reintentando contra los equipos descubiertos por Wi-Fi LAN con el mismo OTP.
 */
internal fun CockpitActivity.connectNode(
    address: String,
    otp: String,
    expectedHost: String? = null,
    relayUrl: String? = null,
    done: (Result<Node>) -> Unit,
) {
    statusLine.text = uiText("Pairing device…", "Emparejando equipo…")
    worker.execute {
        val next = runCatching {
            val cleanOtp = normalizeOtp(otp) ?: throw IOException(uiText("The code must have 8 digits.", "El código debe tener 8 dígitos."))
            val payload = JSONObject().put("otp", cleanOtp).put("label", android.os.Build.MODEL)
            var finalUrl = address
            val lanTimeout = if (!relayUrl.isNullOrBlank() && address.startsWith("http://")) 2_200 else 4_500
            val response = try {
                call(address, "/v1/pair", null, payload, connectMs = lanTimeout)
            } catch (netErr: Exception) {
                val isUnreachable = netErr is SocketException ||
                    netErr is SocketTimeoutException ||
                    netErr is UnknownHostException
                if (!isUnreachable) throw netErr

                val relayAttempt = relayUrl?.takeIf { it.isNotBlank() && it != address }?.let { r ->
                    runCatching { call(r, "/v1/pair", null, payload) }.getOrNull()
                        ?.takeIf { it.optString("token").isNotBlank() }
                        ?.let { r to it }
                }
                if (relayAttempt != null) {
                    finalUrl = relayAttempt.first
                    relayAttempt.second
                } else {
                    val discovered = if (!expectedHost.isNullOrBlank()) {
                        LanDiscovery.scan(1400)
                            .filter { it.url != address && it.host.equals(expectedHost, ignoreCase = true) }
                    } else {
                        emptyList()
                    }
                    var matched: Pair<String, JSONObject>? = null
                    for (cand in discovered) {
                        val attempt = runCatching { call(cand.url, "/v1/pair", null, payload) }.getOrNull()
                        if (attempt != null && attempt.optString("token").isNotBlank()) {
                            matched = cand.url to attempt
                            break
                        }
                    }
                    if (matched != null) {
                        finalUrl = matched.first
                        matched.second
                    } else {
                        throw netErr
                    }
                }
            }

            val host = response.optString("host").ifBlank { runCatching { URI(finalUrl).host }.getOrDefault("PC") }
            val serverRelay = response.optString("relay_url").trim().takeIf { it.isNotBlank() }?.let { validNode(it) }
            val savedRelay = serverRelay ?: relayUrl.orEmpty()
            val primaryUrl = if (address.startsWith("http://") && finalUrl != address && savedRelay == finalUrl) address else finalUrl
            val connected = Node(
                url = primaryUrl,
                token = response.getString("token"),
                host = host,
                remoteUrl = savedRelay,
                deviceId = response.optString("device_id"),
                meshKey = response.optString("mesh_key"),
                nodeId = response.optString("node_id"),
            )
            saveNodesList(nodes().filter { it.url != primaryUrl } + connected)
            connected
        }
        ui.post { if (!isDestroyed) done(next) }
    }
}

internal fun CockpitActivity.discoverLanInline() {
    discoveryHint.visibility = View.VISIBLE
    discoveryHint.text = uiText("Looking for PCs running Cockpit on your Wi-Fi network…", "Buscando PCs con Cockpit en tu Wi-Fi…")
    discoveryContainer.removeAllViews()
    worker.execute {
        val found = LanDiscovery.scan()
        ui.post {
            if (isDestroyed) return@post
            if (found.isEmpty()) {
                discoveryHint.text = uiText("No PCs found on Wi-Fi. Open Cockpit on your PC and check firewall ports 47823 and 47824.", "No se detectaron PCs en Wi-Fi. Abre Cockpit en tu PC y verifica el firewall (47823/47824).")
                return@post
            }
            discoveryHint.text = uiText("Devices found on your Wi-Fi network", "Equipos encontrados en tu Wi-Fi:")
            for (item in found) {
                val rowCard = row().apply {
                    gravity = Gravity.CENTER_VERTICAL
                    background = cardDrawable(CockpitTheme.elevated, CockpitTheme.border, 12)
                    setPadding(dp(12), dp(10), dp(12), dp(10))
                    setOnClickListener { showPairing(item.url, item.host) }
                }
                val dot = View(this).apply { background = circle(CockpitTheme.connectedGreen) }
                rowCard.addView(dot, LinearLayout.LayoutParams(dp(8), dp(8)).apply { rightMargin = dp(10) })
                val info = column()
                info.addView(text(item.host, 14, CockpitTheme.ink).apply { typeface = Typeface.DEFAULT_BOLD })
                info.addView(text(item.url, 11, CockpitTheme.muted))
                rowCard.addView(info, LinearLayout.LayoutParams(0, -2, 1f))
                val connectTag = text(uiText("Connect", "Conectar"), 12, CockpitTheme.accent).apply {
                    typeface = Typeface.DEFAULT_BOLD
                    setPadding(dp(8), dp(6), dp(4), dp(6))
                }
                rowCard.addView(connectTag)
                discoveryContainer.addView(rowCard, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(8) })
            }
        }
    }
}

internal fun CockpitActivity.discoverLanDialog() {
    statusLine.text = uiText("Looking for PCs running Cockpit on your Wi-Fi network…", "Buscando PCs con Cockpit en tu Wi-Fi…")
    worker.execute {
        val found = LanDiscovery.scan()
        ui.post {
            if (isDestroyed) return@post
            if (found.isEmpty()) {
                showErrorDialog(uiText("No devices found on Wi-Fi", "Sin equipos en Wi-Fi"), uiText("No PCs found on Wi-Fi. Open Cockpit on your PC and check that the firewall allows TCP 47823 and UDP 47824.", "No se detectaron PCs en Wi-Fi. Abre Cockpit en tu PC y revisa que el firewall permita TCP 47823 y UDP 47824."))
                return@post
            }
            showSheet(uiText("Devices on Wi-Fi", "Equipos en Wi-Fi"), (if (MobileLanguage.english) "Devices found: ${found.size}" else "${found.size} equipo(s) detectado(s)")) { dialog, body ->
                for (item in found) {
                    val rowCard = sheetOptionCard(
                        title = item.host,
                        subtitle = item.url,
                        badgeText = uiText("Connect", "Conectar"),
                        badgeFg = CockpitTheme.accent,
                        badgeBg = CockpitTheme.accentTint,
                        dotColor = CockpitTheme.connectedGreen,
                    ) {
                        dialog.dismiss()
                        showPairing(item.url, item.host)
                    }
                    body.addView(rowCard, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
                }
            }
        }
    }
}
