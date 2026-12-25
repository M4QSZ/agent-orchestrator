package com.cockpit.mobile

import android.graphics.Color
import android.graphics.Typeface
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextPaint
import android.text.style.BackgroundColorSpan
import android.text.style.ClickableSpan
import android.text.style.ForegroundColorSpan
import android.text.style.StyleSpan
import android.text.style.TypefaceSpan
import android.view.View
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import org.json.JSONObject

data class DiscoveredHost(val host: String, val url: String)

sealed class MessageBlock {
    data class TextBlock(val text: String) : MessageBlock()
    data class CodeBlock(val lang: String, val code: String) : MessageBlock()
}

object LanDiscovery {
    private const val PORT = 47824

    /** Broadcasts COCKPIT_DISCOVER on the local Wi-Fi subnet and collects replying PCs/Laptops. */
    fun scan(timeoutMs: Int = 1200): List<DiscoveredHost> {
        val found = LinkedHashMap<String, DiscoveredHost>()
        runCatching {
            DatagramSocket().use { sock ->
                sock.broadcast = true
                sock.soTimeout = 350
                val payload = "COCKPIT_DISCOVER".toByteArray()
                val req = DatagramPacket(payload, payload.size, InetAddress.getByName("255.255.255.255"), PORT)
                sock.send(req)
                val deadline = System.currentTimeMillis() + timeoutMs
                val buf = ByteArray(1024)
                while (System.currentTimeMillis() < deadline) {
                    val resp = DatagramPacket(buf, buf.size)
                    try {
                        sock.receive(resp)
                        val json = JSONObject(String(resp.data, 0, resp.length))
                        val rawUrl = json.optString("url")
                        val validated = validNode(rawUrl)?.takeIf { it.startsWith("http://") }
                        if (validated != null) {
                            val host = json.optString("host").trim().take(60).ifBlank { validated }
                            found[validated] = DiscoveredHost(host, validated)
                        }
                    } catch (_: Exception) {
                        // Continue until deadline
                    }
                }
            }
        }
        return found.values.toList()
    }

    /** Splits markdown into alternating prose and fenced code blocks for rich native cards. */
    fun parseMessageBlocks(raw: String): List<MessageBlock> {
        val blocks = mutableListOf<MessageBlock>()
        val textBuf = StringBuilder()
        val codeBuf = StringBuilder()
        var inCode = false
        var lang = ""

        fun flushText() {
            val s = textBuf.toString().trim('\n')
            if (s.isNotBlank()) blocks.add(MessageBlock.TextBlock(s))
            textBuf.setLength(0)
        }

        fun flushCode() {
            val s = codeBuf.toString().trimEnd('\n')
            if (s.isNotEmpty()) blocks.add(MessageBlock.CodeBlock(lang, s))
            codeBuf.setLength(0)
            lang = ""
        }

        for (line in raw.lines()) {
            val trimmed = line.trimStart()
            if (trimmed.startsWith("```")) {
                if (!inCode) {
                    flushText()
                    inCode = true
                    lang = trimmed.removePrefix("```").trim().take(24)
                } else {
                    flushCode()
                    inCode = false
                }
            } else if (inCode) {
                if (codeBuf.isNotEmpty()) codeBuf.append('\n')
                codeBuf.append(line)
            } else {
                if (textBuf.isNotEmpty()) textBuf.append('\n')
                textBuf.append(line)
            }
        }
        if (inCode) flushCode() else flushText()
        if (blocks.isEmpty() && raw.isNotBlank()) {
            blocks.add(MessageBlock.TextBlock(raw))
        }
        return blocks
    }

    /** Lightweight native Markdown formatter (bold, inline code, headings, clickable links, bullets) with zero deps. */
    fun formatMarkdown(raw: String, onLinkClick: ((String) -> Unit)? = null): CharSequence {
        val out = SpannableStringBuilder()
        val lines = raw.lines()
        val hrRegex = Regex("^(?:[-*_]\\s*){3,}$")
        var wrote = false
        for (line in lines) {
            val trimmed = line.trimStart()
            if (hrRegex.matches(trimmed.trimEnd())) continue
            if (wrote) out.append('\n')
            wrote = true
            val start = out.length
            if (trimmed.startsWith("### ") || trimmed.startsWith("## ") || trimmed.startsWith("# ")) {
                val heading = trimmed.trimStart('#').trim()
                out.append(heading)
                out.setSpan(StyleSpan(Typeface.BOLD), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                out.setSpan(ForegroundColorSpan(CockpitTheme.ink), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                continue
            }
            if (trimmed.startsWith("- ") || trimmed.startsWith("* ")) {
                val indent = line.length - trimmed.length
                if (indent > 0) out.append(" ".repeat(minOf(indent, 6)))
                out.append("• ")
                appendInline(out, trimmed.substring(2), onLinkClick)
                continue
            }
            appendInline(out, line, onLinkClick)
        }
        return out
    }

    private fun makeLinkSpan(url: String, underline: Boolean, onLinkClick: (String) -> Unit) = object : ClickableSpan() {
        override fun onClick(widget: View) {
            onLinkClick(url)
        }
        override fun updateDrawState(ds: TextPaint) {
            ds.color = CockpitTheme.accent
            ds.isUnderlineText = underline
        }
    }

    private fun appendInline(out: SpannableStringBuilder, line: String, onLinkClick: ((String) -> Unit)?) {
        var i = 0
        while (i < line.length) {
            if (line.startsWith("**", i)) {
                val end = line.indexOf("**", i + 2)
                if (end > i + 2) {
                    val s = out.length
                    out.append(line.substring(i + 2, end))
                    out.setSpan(StyleSpan(Typeface.BOLD), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    i = end + 2
                    continue
                }
            }
            if (line[i] == '[') {
                val closeBracket = line.indexOf("](", i + 1)
                if (closeBracket > i + 1) {
                    val closeParen = line.indexOf(')', closeBracket + 2)
                    if (closeParen > closeBracket + 2) {
                        val label = line.substring(i + 1, closeBracket)
                        val url = line.substring(closeBracket + 2, closeParen)
                        if (url.startsWith("file://") || url.startsWith("http://") || url.startsWith("https://")) {
                            val s = out.length
                            if (url.startsWith("file://")) {
                                out.append(" $label ")
                                out.setSpan(TypefaceSpan("monospace"), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                                out.setSpan(BackgroundColorSpan(CockpitTheme.inlineCodeBg), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                                out.setSpan(ForegroundColorSpan(CockpitTheme.inlineCodeFg), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                                if (onLinkClick != null) {
                                    out.setSpan(makeLinkSpan(url, underline = false, onLinkClick = onLinkClick), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                                }
                            } else {
                                out.append(label)
                                out.setSpan(StyleSpan(Typeface.BOLD), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                                if (onLinkClick != null) {
                                    out.setSpan(makeLinkSpan(url, underline = true, onLinkClick = onLinkClick), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                                } else {
                                    out.setSpan(ForegroundColorSpan(CockpitTheme.accent), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                                }
                            }
                            i = closeParen + 1
                            continue
                        }
                    }
                }
            }
            if (line.startsWith("https://", i) || line.startsWith("http://", i)) {
                var end = i
                while (end < line.length && !line[end].isWhitespace() && line[end] !in charArrayOf('<', '>', '"', '\'', ')', ']')) {
                    end++
                }
                while (end > i && line[end - 1] in charArrayOf('.', ',', ';', ':', '!', '?')) {
                    end--
                }
                if (end > i + 8) {
                    val url = line.substring(i, end)
                    val s = out.length
                    out.append(url)
                    if (onLinkClick != null) {
                        out.setSpan(makeLinkSpan(url, underline = true, onLinkClick = onLinkClick), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    } else {
                        out.setSpan(ForegroundColorSpan(CockpitTheme.accent), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    }
                    i = end
                    continue
                }
            }
            if (line[i] == '`') {
                val end = line.indexOf('`', i + 1)
                if (end > i + 1) {
                    val s = out.length
                    out.append(" ${line.substring(i + 1, end)} ")
                    out.setSpan(TypefaceSpan("monospace"), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    out.setSpan(BackgroundColorSpan(CockpitTheme.inlineCodeBg), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    out.setSpan(ForegroundColorSpan(CockpitTheme.inlineCodeFg), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    i = end + 1
                    continue
                }
            }
            out.append(line[i])
            i++
        }
    }
}
