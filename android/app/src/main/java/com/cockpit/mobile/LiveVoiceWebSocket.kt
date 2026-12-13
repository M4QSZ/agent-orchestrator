package com.cockpit.mobile

import android.util.Base64
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.EOFException
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.URI
import java.security.SecureRandom
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SNIHostName
import javax.net.ssl.SSLPeerUnverifiedException
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory

/**
 * Cliente WebSocket RFC 6455 sobre TLS (`SSLSocketFactory`) sin dependencias externas.
 * Soporta handshake HTTP/1.1 Upgrade, tramas de texto/binario fragmentadas, Ping/Pong y cierre limpio.
 */
internal class LiveVoiceWebSocket(
    private val url: String,
    private val onOpen: () -> Unit,
    private val onMessage: (String) -> Unit,
    private val onClosed: (Int, String) -> Unit,
    private val onFailure: (Throwable) -> Unit,
) {
    private val closed = AtomicBoolean(false)
    private val writeLock = Any()
    private val random = SecureRandom()

    @Volatile private var socket: SSLSocket? = null
    @Volatile private var output: OutputStream? = null
    @Volatile private var readerThread: Thread? = null

    fun connect(connectTimeoutMs: Int = 12_000) {
        val thread = Thread({
            try {
                val uri = URI(url)
                val host = uri.host ?: throw IOException(uiText("Invalid WebSocket host", "Host WebSocket inválido"))
                val port = if (uri.port > 0) uri.port else 443
                val rawPath = uri.rawPath?.takeIf { it.isNotEmpty() } ?: "/"
                val target = if (!uri.rawQuery.isNullOrEmpty()) "$rawPath?${uri.rawQuery}" else rawPath

                val factory = SSLSocketFactory.getDefault() as SSLSocketFactory
                val ssl = factory.createSocket() as SSLSocket
                ssl.connect(InetSocketAddress(host, port), connectTimeoutMs)
                ssl.soTimeout = connectTimeoutMs
                runCatching {
                    val params = ssl.sslParameters
                    params.endpointIdentificationAlgorithm = "HTTPS"
                    if (host.any { it.isLetter() }) {
                        params.serverNames = listOf(SNIHostName(host))
                    }
                    ssl.sslParameters = params
                }
                ssl.startHandshake()
                if (!HttpsURLConnection.getDefaultHostnameVerifier().verify(host, ssl.session)) {
                    throw SSLPeerUnverifiedException("TLS hostname verification failed for $host")
                }

                val keyBytes = ByteArray(16).also { random.nextBytes(it) }
                val secKey = Base64.encodeToString(keyBytes, Base64.NO_WRAP)

                val out = ssl.outputStream
                val req = buildString {
                    append("GET ").append(target).append(" HTTP/1.1\r\n")
                    append("Host: ").append(host).append(if (port != 443) ":$port" else "").append("\r\n")
                    append("Upgrade: websocket\r\n")
                    append("Connection: Upgrade\r\n")
                    append("Sec-WebSocket-Key: ").append(secKey).append("\r\n")
                    append("Sec-WebSocket-Version: 13\r\n")
                    append("\r\n")
                }
                out.write(req.toByteArray(Charsets.US_ASCII))
                out.flush()

                val input = BufferedInputStream(ssl.inputStream, 32_768)
                val statusLine = readHeaderLine(input) ?: throw IOException(uiText("Server closed the connection during the handshake", "Servidor cerró conexión en handshake"))
                if (!statusLine.contains(" 101 ")) {
                    val detail = readRemainingHeadersSummary(input)
                    throw IOException((if (MobileLanguage.english) "WebSocket handshake rejected ($statusLine)$detail" else "Handshake WebSocket rechazado ($statusLine)$detail"))
                }
                while (true) {
                    val line = readHeaderLine(input) ?: break
                    if (line.isEmpty()) break
                }

                ssl.soTimeout = 0
                socket = ssl
                output = out
                if (!closed.get()) {
                    onOpen()
                    readLoop(input)
                }
            } catch (t: Throwable) {
                if (!closed.getAndSet(true)) {
                    onFailure(t)
                }
            } finally {
                closeQuietly()
            }
        }, "cockpit-live-ws")
        thread.isDaemon = true
        readerThread = thread
        thread.start()
    }

    fun sendText(payload: String): Boolean {
        if (closed.get()) return false
        return try {
            writeFrame(0x1, payload.toByteArray(Charsets.UTF_8))
            true
        } catch (t: Throwable) {
            if (!closed.getAndSet(true)) {
                onFailure(t)
            }
            closeQuietly()
            false
        }
    }

    fun close(code: Int = 1000, reason: String = "Client closed") {
        if (closed.getAndSet(true)) return
        runCatching {
            val reasonBytes = reason.toByteArray(Charsets.UTF_8)
            val body = ByteArray(2 + reasonBytes.size)
            body[0] = ((code shr 8) and 0xFF).toByte()
            body[1] = (code and 0xFF).toByte()
            System.arraycopy(reasonBytes, 0, body, 2, reasonBytes.size)
            writeFrame(0x8, body)
        }
        closeQuietly()
    }

    private fun readLoop(input: InputStream) {
        val fragBuffer = ByteArrayOutputStream()
        var fragOpcode = -1
        while (!closed.get()) {
            val b0 = input.read()
            if (b0 < 0) {
                if (!closed.getAndSet(true)) onClosed(1006, uiText("Connection closed", "Conexión cerrada"))
                return
            }
            val b1 = input.read()
            if (b1 < 0) throw EOFException(uiText("Truncated WebSocket frame", "Trama WebSocket truncada"))

            val fin = (b0 and 0x80) != 0
            val opcode = b0 and 0x0F
            val masked = (b1 and 0x80) != 0
            var payloadLen = (b1 and 0x7F).toLong()
            when (payloadLen) {
                126L -> {
                    val hi = readExactByte(input)
                    val lo = readExactByte(input)
                    payloadLen = ((hi shl 8) or lo).toLong()
                }
                127L -> {
                    var len = 0L
                    for (i in 0 until 8) {
                        len = (len shl 8) or readExactByte(input).toLong()
                    }
                    payloadLen = len
                }
            }
            if (payloadLen < 0 || payloadLen > 16 * 1024 * 1024) {
                throw IOException((if (MobileLanguage.english) "Invalid WebSocket frame size: $payloadLen" else "Tamaño de trama WebSocket inválido: $payloadLen"))
            }
            val maskKey = if (masked) ByteArray(4).also { readFully(input, it) } else null
            val payload = ByteArray(payloadLen.toInt())
            if (payload.isNotEmpty()) {
                readFully(input, payload)
                if (maskKey != null) {
                    for (i in payload.indices) {
                        payload[i] = (payload[i].toInt() xor maskKey[i and 3].toInt()).toByte()
                    }
                }
            }

            when (opcode) {
                0x8 -> { // Close
                    val closeCode = if (payload.size >= 2) {
                        ((payload[0].toInt() and 0xFF) shl 8) or (payload[1].toInt() and 0xFF)
                    } else {
                        1000
                    }
                    val closeReason = if (payload.size > 2) {
                        String(payload, 2, payload.size - 2, Charsets.UTF_8)
                    } else {
                        ""
                    }
                    if (!closed.getAndSet(true)) onClosed(closeCode, closeReason)
                    return
                }
                0x9 -> { // Ping -> respond Pong
                    runCatching { writeFrame(0xA, payload) }
                }
                0xA -> { // Pong -> ignore
                }
                0x1, 0x2 -> { // Text or Binary (Gemini Live sends UTF-8 JSON in text or binary frames)
                    if (fin) {
                        onMessage(String(payload, Charsets.UTF_8))
                    } else {
                        fragOpcode = opcode
                        fragBuffer.reset()
                        fragBuffer.write(payload)
                    }
                }
                0x0 -> { // Continuation
                    if (fragOpcode != -1) {
                        fragBuffer.write(payload)
                        if (fin) {
                            val merged = fragBuffer.toString(Charsets.UTF_8.name())
                            fragBuffer.reset()
                            fragOpcode = -1
                            onMessage(merged)
                        }
                    }
                }
            }
        }
    }

    private fun writeFrame(opcode: Int, payload: ByteArray) {
        synchronized(writeLock) {
            val out = output ?: throw IOException(uiText("No WebSocket output stream", "WebSocket sin flujo de salida"))
            val mask = ByteArray(4).also { random.nextBytes(it) }
            val header = ByteArrayOutputStream(14)
            header.write(0x80 or (opcode and 0x0F))
            val len = payload.size
            when {
                len <= 125 -> header.write(0x80 or len)
                len <= 65_535 -> {
                    header.write(0x80 or 126)
                    header.write((len shr 8) and 0xFF)
                    header.write(len and 0xFF)
                }
                else -> {
                    header.write(0x80 or 127)
                    val len64 = len.toLong()
                    for (shift in 56 downTo 0 step 8) {
                        header.write(((len64 ushr shift) and 0xFF).toInt())
                    }
                }
            }
            header.write(mask)
            val maskedPayload = ByteArray(len)
            for (i in 0 until len) {
                maskedPayload[i] = (payload[i].toInt() xor mask[i and 3].toInt()).toByte()
            }
            out.write(header.toByteArray())
            if (maskedPayload.isNotEmpty()) out.write(maskedPayload)
            out.flush()
        }
    }

    private fun readHeaderLine(input: InputStream): String? {
        val buf = ByteArrayOutputStream(128)
        while (true) {
            val ch = input.read()
            if (ch < 0) return if (buf.size() == 0) null else buf.toString(Charsets.US_ASCII.name())
            if (ch == '\n'.code) {
                val bytes = buf.toByteArray()
                val end = if (bytes.isNotEmpty() && bytes.last() == '\r'.code.toByte()) bytes.size - 1 else bytes.size
                return String(bytes, 0, end, Charsets.US_ASCII)
            }
            buf.write(ch)
        }
    }

    private fun readRemainingHeadersSummary(input: InputStream): String {
        return runCatching {
            val sb = StringBuilder()
            var lines = 0
            while (lines < 12) {
                val l = readHeaderLine(input) ?: break
                if (l.isEmpty()) break
                lines++
            }
            val avail = minOf(input.available(), 240)
            if (avail > 0) {
                val extra = ByteArray(avail)
                val n = input.read(extra)
                if (n > 0) sb.append(" · ").append(String(extra, 0, n, Charsets.UTF_8).trim())
            }
            sb.toString()
        }.getOrDefault("")
    }

    private fun readExactByte(input: InputStream): Int {
        val v = input.read()
        if (v < 0) throw EOFException(uiText("Unexpected end of WebSocket stream", "Fin inesperado del stream WebSocket"))
        return v
    }

    private fun readFully(input: InputStream, dst: ByteArray) {
        var off = 0
        while (off < dst.size) {
            val n = input.read(dst, off, dst.size - off)
            if (n < 0) throw EOFException(uiText("Unexpected end of WebSocket stream", "Fin inesperado del stream WebSocket"))
            off += n
        }
    }

    private fun closeQuietly() {
        runCatching { output?.close() }
        runCatching { socket?.close() }
        output = null
        socket = null
    }
}
