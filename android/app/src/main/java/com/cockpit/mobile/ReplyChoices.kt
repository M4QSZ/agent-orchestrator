package com.cockpit.mobile

/** Presentation only. A choice always goes through the editable composer. */
internal class ReplyChoices(
    val before: String,
    val after: String,
    val labels: List<String>,
    private val prompts: List<String>,
) {
    fun draft(current: String, index: Int): String {
        val last = current.substringAfterLast('\n')
        val prefix = when {
            last in prompts -> current.dropLast(last.length)
            last.isEmpty() -> current
            else -> "$current\n"
        }
        return prefix + prompts[index]
    }

    companion object {
        private val marker = Regex("""(?:[-*+•▪◦]|\**[1-9a-hA-H][.)]\**)\s+(.+)""")
        private val spanish = listOf(
            "elige", "escoge", "selecciona", "prefieres", "cual ", "cual quieres",
            "que quieres", "que te gustaria", "por donde", "puedo ayudarte",
            "opciones:", "responde con", "te gustaria", "siguiente paso", "quieres que", "como quieres",
        )
        private val english = listOf(
            "choose", "pick one", "pick a", "select one", "select an", "select a ", "which ",
            "would you like", "do you prefer", "what do you want", "where should we", "i can help",
            "reply with", "options:", "next step", "how would you like", "want me to", "shall i",
            "should i", "let me know",
        )
        private val cache = object : LinkedHashMap<String, ReplyChoices?>(64, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, ReplyChoices?>?): Boolean = size > 64
        }

        fun parseCached(text: String): ReplyChoices? {
            if (text.length < 16) return null
            val key = "${MobileLanguage.english}:${text.length}:${text.hashCode()}:${text.takeLast(48)}"
            synchronized(cache) {
                if (cache.containsKey(key)) return cache[key]
            }
            val parsed = parse(text)
            synchronized(cache) { cache[key] = parsed }
            return parsed
        }

        fun parse(text: String): ReplyChoices? {
            val lines = text.lines()
            val labels = mutableListOf<String>()
            val closing = mutableListOf<String>()
            var start = lines.size
            var indent: Int? = null
            for (index in lines.indices.reversed()) {
                val line = lines[index]
                val trimmed = line.trim()
                if (trimmed.isEmpty()) continue
                val match = marker.matchEntire(trimmed)
                if (match == null) {
                    if (labels.isNotEmpty()) break
                    if (closing.size == 2 || trimmed.toByteArray().size > 320 ||
                        trimmed.startsWith("```") || trimmed.startsWith("~~~")) return null
                    closing.add(0, trimmed)
                    continue
                }
                val label = match.groupValues[1].replace("**", "").replace("__", "").trim('*', ' ')
                val spaces = line.length - line.trimStart().length
                if (indent != null && indent != spaces) return null
                indent = spaces
                if (labels.size == 8 || line.startsWith("    ") || line.startsWith('\t') ||
                    label.isBlank() || label.length > 100 || label in labels ||
                    "://" in label || label.any { it in "[]`|<>" }) return null
                labels.add(0, label)
                start = index
            }
            if (labels.size < 2) return null
            val lead = lines.take(start)
            if (lead.count { it.trimStart().let { s -> s.startsWith("```") || s.startsWith("~~~") } } % 2 != 0) return null
            val after = closing.joinToString("\n")
            val context = ComposerPredictor.foldDiacritics(lead.lastOrNull { it.isNotBlank() }.orEmpty() + "\n" + after)
            val esHits = spanish.count { it in context }
            val enHits = english.count { it in context }
            if (esHits == 0 && enHits == 0) return null
            val es = if (esHits != enHits) esHits > enHits else !MobileLanguage.english
            val prompts = labels.map { label ->
                val icon = label.substringBefore(' ').none { it.isLetterOrDigit() }
                val title = if (icon) label.substringAfter(' ').trimStart() else label
                if (es) "Elijo «$title»." else "I choose “$title”."
            }
            return ReplyChoices(lead.joinToString("\n"), after, labels, prompts)
        }
    }
}
