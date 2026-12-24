package com.cockpit.mobile

import android.util.Base64
import java.io.IOException
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import org.json.JSONObject

/**
 * Cockpit Mesh E2EE v1 (AES-256-GCM, 96-bit CSPRNG nonce, 128-bit auth tag, AAD-bound).
 * Wire-compatible with `crates/runtime/src/mesh_crypto.rs` — zero third-party dependencies.
 */
object MeshCrypto {
    private const val MESH_VERSION = 1
    private const val B64_FLAGS = Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING
    private val rng = SecureRandom()

    data class MeshResponse(
        val status: Int,
        val contentType: String,
        val body: String?,
        val bodyB64: String?,
        val etag: String? = null,
    )

    fun decodeB64Url(encoded: String): ByteArray = Base64.decode(encoded.trim(), B64_FLAGS)

    private fun encodeB64Url(bytes: ByteArray): String = Base64.encodeToString(bytes, B64_FLAGS)

    /**
     * Seals an inner API request into a blind E2EE envelope (`POST /v1/mesh`).
     * Returns `(reqNonceB64, envelopeJson)` so the caller can bind response verification to `reqNonceB64`.
     */
    fun sealRequest(
        meshKeyB64: String,
        nodeId: String,
        deviceId: String,
        token: String,
        method: String,
        path: String,
        body: JSONObject? = null,
        ifNoneMatch: String? = null,
    ): Pair<String, JSONObject> {
        val keyBytes = decodeB64Url(meshKeyB64)
        if (keyBytes.size != 32) throw IOException(uiText("Invalid Cockpit Mesh key", "Clave Cockpit Mesh inválida"))

        val ts = System.currentTimeMillis() / 1000L
        val nonce = ByteArray(12).also { rng.nextBytes(it) }
        val nonceB64 = encodeB64Url(nonce)

        val inner = JSONObject()
            .put("method", method)
            .put("path", path)
            .put("token", token)
        if (body != null) inner.put("body", body)
        if (!ifNoneMatch.isNullOrBlank()) inner.put("if_none_match", ifNoneMatch)

        val aad = "cockpit-mesh-v1:req:$nodeId:$deviceId:$ts:$nonceB64".toByteArray(Charsets.UTF_8)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(keyBytes, "AES"), GCMParameterSpec(128, nonce))
        cipher.updateAAD(aad)
        val ct = cipher.doFinal(inner.toString().toByteArray(Charsets.UTF_8))

        val envelope = JSONObject()
            .put("v", MESH_VERSION)
            .put("dev", deviceId)
            .put("ts", ts)
            .put("nonce", nonceB64)
            .put("ct", encodeB64Url(ct))
        return nonceB64 to envelope
    }

    /**
     * Verifies and decrypts a blind E2EE response envelope bound to `reqNonce`.
     */
    fun openResponse(
        meshKeyB64: String,
        nodeId: String,
        deviceId: String,
        reqNonce: String,
        envelope: JSONObject,
    ): MeshResponse {
        val ver = envelope.optInt("v", 0)
        if (ver != MESH_VERSION) throw IOException((if (MobileLanguage.english) "Unsupported Cockpit Mesh version ($ver)" else "Versión Cockpit Mesh no soportada ($ver)"))
        val ts = envelope.optLong("ts", 0L)
        val nonceB64 = envelope.optString("nonce").trim()
        val ctB64 = envelope.optString("ct").trim()
        if (nonceB64.isEmpty() || ctB64.isEmpty()) throw IOException(uiText("Incomplete E2EE response", "Respuesta E2EE incompleta"))

        val keyBytes = decodeB64Url(meshKeyB64)
        if (keyBytes.size != 32) throw IOException(uiText("Invalid Cockpit Mesh key", "Clave Cockpit Mesh inválida"))
        val nonce = decodeB64Url(nonceB64)
        if (nonce.size != 12) throw IOException(uiText("Invalid E2EE nonce", "Nonce E2EE inválido"))
        val ct = decodeB64Url(ctB64)

        val aad = "cockpit-mesh-v1:res:$nodeId:$deviceId:$ts:$reqNonce".toByteArray(Charsets.UTF_8)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(keyBytes, "AES"), GCMParameterSpec(128, nonce))
        cipher.updateAAD(aad)
        val pt = try {
            cipher.doFinal(ct)
        } catch (e: Exception) {
            throw IOException(uiText("E2EE response verification failed", "Fallo de verificación E2EE en respuesta"), e)
        }

        val inner = JSONObject(String(pt, Charsets.UTF_8))
        return MeshResponse(
            status = inner.optInt("status", 200),
            contentType = inner.optString("content_type", "application/json"),
            body = inner.optString("body").takeIf { inner.has("body") && !inner.isNull("body") },
            bodyB64 = inner.optString("body_b64").takeIf { inner.has("body_b64") && !inner.isNull("body_b64") },
            etag = inner.optString("etag").takeIf { inner.has("etag") && !inner.isNull("etag") && it.isNotBlank() },
        )
    }
}
