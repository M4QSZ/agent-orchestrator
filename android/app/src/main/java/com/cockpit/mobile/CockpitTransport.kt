package com.cockpit.mobile

import android.content.ClipboardManager
import android.content.Context
import android.view.Gravity
import android.widget.LinearLayout
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.SocketException
import java.net.SocketTimeoutException
import java.net.URI
import java.net.UnknownHostException
import java.util.zip.GZIPInputStream
import org.json.JSONObject

/**
 * Capa de transporte HTTP + cifrado extremo a extremo Cockpit Mesh (AES-256-GCM),
 * conmutación automática Wi-Fi LAN ↔ 4G/Relay y manejo de solicitudes interactivas.
 */

internal fun isPrivateLanIpv4(host: String): Boolean {
    val parts = host.split('.')
    if (parts.size != 4) return false
    val octets = parts.map { it.toIntOrNull() ?: return false }
    if (octets.any { it !in 0..255 }) return false
    return octets[0] == 10 ||
        (octets[0] == 192 && octets[1] == 168) ||
        (octets[0] == 172 && octets[1] in 16..31)
}

/** Valida direcciones LAN RFC1918 (`http://192.168.x.x:47823`) u orígenes remotos HTTPS. */
internal fun validNode(text: String): String? = runCatching {
    var raw = text.trim().trimEnd('/')
    if (!raw.contains("://")) {
        val hostPart = raw.substringBefore(':').substringBefore('/').lowercase()
        raw = when {
            isPrivateLanIpv4(hostPart) -> "http://$raw"
            hostPart.contains('.') -> "https://$raw"
            else -> return@runCatching null
        }
    }
    val uri = URI(raw)
    val host = uri.host?.lowercase() ?: return@runCatching null
    require(uri.userInfo == null && uri.query == null && uri.fragment == null)
    require(uri.port == -1 || uri.port in 1..65535)
    when (uri.scheme) {
        "https" -> {
            require(host.contains('.') && !host.startsWith('.') && !host.endsWith('.') && !host.contains(".."))
            val cleanPath = uri.path.orEmpty().trimEnd('/')
            if (cleanPath.isNotEmpty()) {
                require(cleanPath.matches(Regex("^/n/[A-Za-z0-9_-]{4,64}$")))
            }
            "https://$host${if (uri.port > 0 && uri.port != 443) ":${uri.port}" else ""}$cleanPath"
        }
        "http" -> {
            require(isPrivateLanIpv4(host))
            require(uri.path in listOf("", "/"))
            val port = if (uri.port > 0) uri.port else 47823
            "http://$host:$port"
        }
        else -> null
    }
}.getOrNull()

internal fun transportLabel(endpoint: String, target: Node): String {
    val net = if (endpoint.startsWith("http://")) "Wi-Fi" else "4G"
    return if (target.hasMeshE2ee) "Mesh · $net" else net
}

internal data class ConditionalResult(
    val notModified: Boolean,
    val etag: String?,
    val json: JSONObject,
)

private fun readStreamText(stream: InputStream, contentEncoding: String?): String {
    val decoded = if ("gzip".equals(contentEncoding, ignoreCase = true)) GZIPInputStream(stream) else stream
    return decoded.bufferedReader().use { it.readText() }
}

/**
 * Invoca un nodo con conmutación invisible entre Wi-Fi LAN y Relay 4G,
 * usando cifrado AES-256-GCM (`/v1/mesh`) automáticamente si hay clave compartida.
 */
internal fun CockpitActivity.callNode(target: Node, path: String, body: JSONObject? = null): JSONObject {
    return try {
        callWithFailover(target, path, body, ifNoneMatch = null).json
    } catch (error: Exception) {
        if (error !is InterruptedException && error !is java.util.concurrent.CancellationException) {
            IncidentReports.record(IncidentReports.Code.transport)
        }
        throw error
    }
}

internal fun CockpitActivity.callNodeConditional(
    target: Node,
    path: String,
    ifNoneMatch: String?,
): ConditionalResult {
    return try {
        callWithFailover(target, path, body = null, ifNoneMatch = ifNoneMatch)
    } catch (error: Exception) {
        if (error !is InterruptedException && error !is java.util.concurrent.CancellationException) {
            IncidentReports.record(IncidentReports.Code.transport)
        }
        throw error
    }
}

private fun CockpitActivity.callWithFailover(
    target: Node,
    path: String,
    body: JSONObject?,
    ifNoneMatch: String?,
): ConditionalResult {
    val hasRelay = target.remoteUrl.isNotBlank() && !target.remoteUrl.equals(target.url, ignoreCase = true)
    val now = System.currentTimeMillis()
    // Never stall interactive POST actions (/v1/prompt, /v1/stop, /v1/thread/config) on a 1.8s LAN re-probe while on 4G.
    val preferRelay = hasRelay && activeEndpoint == target.remoteUrl && (body != null || (now - lastLanProbeMs) < 60_000L)

    fun sendToEndpoint(endpoint: String, connectMs: Int): ConditionalResult {
        if (target.hasMeshE2ee) {
            return try {
                callMeshConditional(endpoint, target, path, body, ifNoneMatch, connectMs)
            } catch (_: MeshNotSupportedException) {
                callConditional(endpoint, path, target.token, body, ifNoneMatch, connectMs = connectMs)
            }
        }
        return callConditional(endpoint, path, target.token, body, ifNoneMatch, connectMs = connectMs)
    }

    if (preferRelay) {
        return try {
            val res = sendToEndpoint(target.remoteUrl, connectMs = 5_000)
            activeEndpoint = target.remoteUrl
            activeTransportTag = transportLabel(target.remoteUrl, target)
            res
        } catch (_: Exception) {
            lastLanProbeMs = now
            val res = sendToEndpoint(target.url, connectMs = 2_000)
            activeEndpoint = target.url
            activeTransportTag = transportLabel(target.url, target)
            res
        }
    }

    if (hasRelay && activeEndpoint == target.remoteUrl) {
        lastLanProbeMs = now
    }
    return try {
        val lanTimeout = if (hasRelay && target.url.startsWith("http://")) 1_800 else 4_500
        val res = sendToEndpoint(target.url, connectMs = lanTimeout)
        activeEndpoint = target.url
        activeTransportTag = transportLabel(target.url, target)
        res
    } catch (lanErr: Exception) {
        val isUnreachable = lanErr is SocketException ||
            lanErr is SocketTimeoutException ||
            lanErr is UnknownHostException
        if (isUnreachable && hasRelay) {
            val res = sendToEndpoint(target.remoteUrl, connectMs = 5_000)
            activeEndpoint = target.remoteUrl
            activeTransportTag = transportLabel(target.remoteUrl, target)
            lastLanProbeMs = now
            res
        } else {
            throw lanErr
        }
    }
}

internal fun callMeshRaw(
    endpoint: String,
    target: Node,
    method: String,
    path: String,
    body: JSONObject? = null,
    connectMs: Int = 4_500,
    ifNoneMatch: String? = null,
): MeshCrypto.MeshResponse {
    val (reqNonce, envelope) = MeshCrypto.sealRequest(
        meshKeyB64 = target.meshKey,
        nodeId = target.nodeId,
        deviceId = target.deviceId,
        token = target.token,
        method = method,
        path = path,
        body = body,
        ifNoneMatch = ifNoneMatch,
    )
    val connection = URI("${endpoint.trimEnd('/')}/v1/mesh").toURL().openConnection() as HttpURLConnection
    return try {
        connection.connectTimeout = connectMs
        connection.readTimeout = 18_000
        connection.instanceFollowRedirects = false
        connection.requestMethod = "POST"
        connection.doOutput = true
        connection.setRequestProperty("Content-Type", "application/json")
        connection.setRequestProperty("Accept-Encoding", "gzip")
        connection.outputStream.use { it.write(envelope.toString().toByteArray(Charsets.UTF_8)) }
        val code = connection.responseCode
        if (code == 404) throw MeshNotSupportedException()
        if (code !in 200..299) {
            val errBody = runCatching {
                connection.errorStream?.let { readStreamText(it, connection.contentEncoding) }
            }.getOrNull().orEmpty()
            val serverMsg = runCatching { JSONObject(errBody).optString("error") }.getOrNull().orEmpty()
            throw IOException(serverMsg.ifBlank { if (code == 401) uiText("Cockpit Mesh session revoked or expired.", "Sesión Cockpit Mesh revocada o expirada.") else (if (MobileLanguage.english) "Mesh HTTP error $code" else "Error Mesh HTTP $code") })
        }
        val rawResp = readStreamText(connection.inputStream, connection.contentEncoding)
        MeshCrypto.openResponse(
            meshKeyB64 = target.meshKey,
            nodeId = target.nodeId,
            deviceId = target.deviceId,
            reqNonce = reqNonce,
            envelope = JSONObject(rawResp),
        )
    } catch (err: Exception) {
        runCatching { connection.disconnect() }
        throw err
    }
}

internal fun callMeshJson(
    endpoint: String,
    target: Node,
    path: String,
    body: JSONObject? = null,
    connectMs: Int = 4_500,
): JSONObject = callMeshConditional(endpoint, target, path, body, null, connectMs).json

internal fun callMeshConditional(
    endpoint: String,
    target: Node,
    path: String,
    body: JSONObject? = null,
    ifNoneMatch: String? = null,
    connectMs: Int = 4_500,
): ConditionalResult {
    val method = if (body != null) "POST" else "GET"
    val res = callMeshRaw(endpoint, target, method, path, body, connectMs, ifNoneMatch)
    if (res.status == 304) {
        return ConditionalResult(notModified = true, etag = res.etag ?: ifNoneMatch, json = JSONObject())
    }
    if (res.status !in 200..299) {
        val serverMsg = res.body?.let { runCatching { JSONObject(it).optString("error") }.getOrNull() }.orEmpty()
        throw IOException(serverMsg.ifBlank { (if (MobileLanguage.english) "Internal HTTP error ${res.status}" else "Error interno HTTP ${res.status}") })
    }
    val txt = res.body.orEmpty().trim()
    val json = if (txt.isEmpty() || txt == "null") JSONObject() else JSONObject(txt)
    return ConditionalResult(notModified = false, etag = res.etag, json = json)
}

/** Atiende solicitudes interactivas enviadas por un agente desde la PC (`/v1/device/pending`). */
internal fun CockpitActivity.handleDeviceRequest(target: Node, req: JSONObject) {
    val reqId = req.optString("id").takeIf { it.isNotBlank() } ?: return
    if (shownDeviceReqId == reqId) return
    shownDeviceReqId = reqId
    val kind = req.optString("kind", "approve")
    val title = req.optString("title", uiText("Agent request", "Solicitud del agente"))
    val detail = req.optString("body", "")

    showSheet(title, uiText("Request from", "Solicitud enviada desde") + " " + target.host.ifBlank { uiText("your PC", "tu PC") }) { dialog, body ->
        if (detail.isNotBlank()) {
            body.addView(text(detail, 13, CockpitTheme.ink).apply {
                background = cardDrawable(CockpitTheme.card, CockpitTheme.border, 12)
                setPadding(dp(12), dp(10), dp(12), dp(10))
                setLineSpacing(dp(2).toFloat(), 1.15f)
            }, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(12) })
        }
        fun sendReply(approved: Boolean, replyText: String = "") {
            dialog.dismiss()
            worker.execute {
                runCatching {
                    callNode(
                        target,
                        "/v1/device/respond",
                        JSONObject()
                            .put("request_id", reqId)
                            .put("approved", approved)
                            .put("text", replyText),
                    )
                }
            }
        }
        if (kind == "clipboard") {
            val clipBtn = pillButton(uiText("Send clipboard to PC", "Enviar portapapeles a la PC"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 14, bold = true) {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                val clip = cm.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString().orEmpty()
                sendReply(true, clip)
            }.apply { minHeight = dp(46); background = cardDrawable(CockpitTheme.primaryBg, CockpitTheme.primaryBg, 12) }
            body.addView(clipBtn, LinearLayout.LayoutParams(-1, -2).apply { bottomMargin = dp(8) })
        }
        val actions = row().apply { gravity = Gravity.CENTER_VERTICAL }
        val rejectBtn = pillButton(uiText("Reject", "Rechazar"), CockpitTheme.dangerRed, CockpitTheme.dangerTint, CockpitTheme.dangerRed, 14, bold = true) {
            sendReply(false, "Rechazado desde Android")
        }.apply { minHeight = dp(46) }
        val approveBtn = pillButton(uiText("Approve", "Aprobar"), CockpitTheme.primaryFg, CockpitTheme.primaryBg, CockpitTheme.primaryBg, 14, bold = true) {
            sendReply(true, "Aprobado desde Android")
        }.apply { minHeight = dp(46) }
        actions.addView(rejectBtn, LinearLayout.LayoutParams(0, -2, 1f).apply { rightMargin = dp(8) })
        actions.addView(approveBtn, LinearLayout.LayoutParams(0, -2, 1f))
        body.addView(actions, LinearLayout.LayoutParams(-1, -2))
    }
}

internal fun call(
    url: String,
    path: String,
    token: String?,
    body: JSONObject? = null,
    connectMs: Int = 4_500,
): JSONObject = callConditional(url, path, token, body, null, connectMs).json

internal fun callConditional(
    url: String,
    path: String,
    token: String?,
    body: JSONObject? = null,
    ifNoneMatch: String? = null,
    connectMs: Int = 4_500,
): ConditionalResult {
    val connection = URI(url + path).toURL().openConnection() as HttpURLConnection
    return try {
        connection.connectTimeout = connectMs
        connection.readTimeout = 18_000
        connection.instanceFollowRedirects = false
        connection.setRequestProperty("Accept-Encoding", "gzip")
        if (token != null) connection.setRequestProperty("Authorization", "Bearer $token")
        if (!ifNoneMatch.isNullOrBlank()) connection.setRequestProperty("If-None-Match", ifNoneMatch)
        if (body != null) {
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/json")
            connection.outputStream.use { it.write(body.toString().toByteArray()) }
        }
        val code = connection.responseCode
        val respEtag = connection.getHeaderField("ETag")
        if (code == 304) {
            runCatching { connection.inputStream?.close() }
            return ConditionalResult(notModified = true, etag = respEtag ?: ifNoneMatch, json = JSONObject())
        }
        if (code !in 200..299) {
            val errBody = runCatching {
                connection.errorStream?.let { readStreamText(it, connection.contentEncoding) }
            }.getOrNull().orEmpty()
            val serverMsg = runCatching { JSONObject(errBody).optString("error") }.getOrNull().orEmpty()
            val detail = serverMsg.ifBlank {
                when (code) {
                    401 -> uiText("Session revoked or expired. Pair again.", "Sesión revocada o expirada. Vuelve a emparejar.")
                    403 -> uiText("Incorrect 8-digit code or inactive QR code on your PC.", "Código de 8 dígitos incorrecto o QR no activo en la PC.")
                    429 -> uiText("The QR code expired after 120 seconds. Generate a new one on your PC.", "El código QR caducó (120 s). Genera uno nuevo en tu PC.")
                    else -> (if (MobileLanguage.english) "HTTP error $code" else "Error HTTP $code")
                }
            }
            throw IOException(detail)
        }
        val result = readStreamText(connection.inputStream, connection.contentEncoding)
        val json = if (result == "null" || result.isBlank()) JSONObject() else JSONObject(result)
        ConditionalResult(notModified = false, etag = respEtag, json = json)
    } catch (err: Exception) {
        runCatching { connection.disconnect() }
        throw err
    }
}

internal fun friendlyPairError(err: Throwable): String = when (err) {
    is SocketException, is SocketTimeoutException, is UnknownHostException ->
        uiText("Couldn’t reach your PC. Check that both devices are on the same Wi-Fi network or 4G Relay is active, and the firewall allows port 47823.", "No se pudo conectar con la PC. Verifica que ambos estén en el mismo Wi-Fi (o 4G Relay activo) y que el firewall permita el puerto 47823.")
    else -> err.message?.takeIf { it.isNotBlank() } ?: uiText("Couldn’t pair. Generate a new QR code and try again.", "No se pudo emparejar. Genera un nuevo QR e inténtalo otra vez.")
}

internal fun shortNetError(err: Throwable): String = when (err) {
    is SocketException, is SocketTimeoutException, is UnknownHostException -> uiText("PC unreachable", "PC inalcanzable")
    else -> err.message?.take(36) ?: uiText("retrying…", "reintentando…")
}
