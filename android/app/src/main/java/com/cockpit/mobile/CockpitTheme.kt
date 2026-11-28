package com.cockpit.mobile

import android.graphics.Color
import java.io.IOException
import kotlin.math.roundToInt

/**
 * Modelos de datos y sistema dinámico de 18 apariencias (paletas) sincronizadas
 * con Cockpit Desktop (`crates/ui/src/theme/presets*.rs`).
 */
internal data class Node(
    val url: String,
    val token: String,
    val host: String = "",
    val remoteUrl: String = "",
    val deviceId: String = "",
    val meshKey: String = "",
    val nodeId: String = "",
) {
    val hasMeshE2ee: Boolean
        get() = deviceId.isNotBlank() && meshKey.isNotBlank() && nodeId.isNotBlank()
}

/** Datos decodificados de un código QR `cockpit://pair?...`. */
internal data class PairingPayload(
    val url: String,
    val otp: String,
    val host: String? = null,
    val relayUrl: String? = null,
)

/** Opción de modelo IA conectado reportada por el escritorio en `/v1/state`. */
internal data class ConnectedModelOpt(
    val id: String?,
    val label: String,
    val provider: String,
    val free: Boolean,
    val remainingPct: Int?,
)

/** Excepción interna cuando el nodo remoto aún no expone `/v1/mesh`. */
internal class MeshNotSupportedException : IOException("Host sin /v1/mesh")

internal enum class ThemeCategory(val title: String, val subtitle: String) {
    NEUTRAL("Neutros", "Sin distracción cromática, minimalistas y de alto contraste"),
    CLASSIC("Clásicos Dev", "Los favoritos de IDEs y terminales modernos"),
    WARM("Cálidos / Retro", "Menos luz azul; ideales para sesiones largas"),
    LIGHT("Claros", "Superficies tipo papel con contraste limpio de día"),
}

internal data class ThemeSpec(
    val id: String,
    val name: String,
    val shortName: String,
    val category: ThemeCategory,
    val isDark: Boolean,
    val tag: String,
    val sidebar: Int,
    val sidebarBorder: Int,
    val sidebarAccent: Int,
    val bg: Int,
    val card: Int,
    val secondary: Int,
    val border: Int,
    val fg: Int,
    val muted: Int,
    val primary: Int,
    val primaryFg: Int,
    val ok: Int,
    val warn: Int,
    val err: Int,
    val sel: Int,
)

/** Paleta activa compartida por todas las vistas de Cockpit Android (18 presets + acento monocromo). */
internal object CockpitTheme {
    private fun hex(v: Int): Int = (0xFF shl 24) or (v and 0xFFFFFF)

    internal fun blend(a: Int, b: Int, t: Float): Int {
        val k = t.coerceIn(0f, 1f)
        val r = (Color.red(a) + (Color.red(b) - Color.red(a)) * k).roundToInt().coerceIn(0, 255)
        val g = (Color.green(a) + (Color.green(b) - Color.green(a)) * k).roundToInt().coerceIn(0, 255)
        val bl = (Color.blue(a) + (Color.blue(b) - Color.blue(a)) * k).roundToInt().coerceIn(0, 255)
        return Color.rgb(r, g, bl)
    }

    val presets: List<ThemeSpec> = listOf(
        // 1. Neutros (3)
        ThemeSpec("cockpit-graphite", "Cockpit Graphite", "Graphite", ThemeCategory.NEUTRAL, true, "Base B/N",
            hex(0x09090b), hex(0x1f1f24), hex(0x1c1c20), hex(0x0d0d0f), hex(0x151518), hex(0x1c1c20), hex(0x27272d),
            hex(0xf4f4f6), hex(0x8e8e98), hex(0xfafafa), hex(0x0b0b0d), hex(0x4ade80), hex(0xfbbf24), hex(0xf87171), hex(0xe4e4e7)),
        ThemeSpec("obsidian-oled", "Obsidian OLED", "Obsidian", ThemeCategory.NEUTRAL, true, "OLED",
            hex(0x000000), hex(0x1a1a1f), hex(0x141418), hex(0x000000), hex(0x0c0c0e), hex(0x16161a), hex(0x24242a),
            hex(0xffffff), hex(0x888892), hex(0xffffff), hex(0x000000), hex(0x4ade80), hex(0xfbbf24), hex(0xf87171), hex(0xe4e4e7)),
        ThemeSpec("github-dimmed", "GitHub Dark Dimmed", "GH Dimmed", ThemeCategory.NEUTRAL, true, "Suave 8h+",
            hex(0x1c2128), hex(0x2d333b), hex(0x2b313a), hex(0x22272e), hex(0x272d36), hex(0x2d333b), hex(0x3d444d),
            hex(0xcdd9e5), hex(0x8b949e), hex(0x539bf5), hex(0x0d1117), hex(0x57ab5a), hex(0xc69026), hex(0xe5534b), hex(0x539bf5)),

        // 2. Clásicos Dev (6)
        ThemeSpec("tokyo-night", "Tokyo Night", "Tokyo", ThemeCategory.CLASSIC, true, "Favorito",
            hex(0x16161e), hex(0x25293b), hex(0x23283d), hex(0x1a1b26), hex(0x1f2335), hex(0x24283b), hex(0x323850),
            hex(0xc0caf5), hex(0x828bb8), hex(0x7aa2f7), hex(0x131520), hex(0x9ece6a), hex(0xe0af68), hex(0xf7768e), hex(0x7aa2f7)),
        ThemeSpec("tokyo-storm", "Tokyo Night Storm", "Tokyo Storm", ThemeCategory.CLASSIC, true, "Cian",
            hex(0x1f2335), hex(0x323954), hex(0x2c324a), hex(0x24283b), hex(0x292e42), hex(0x313750), hex(0x3e4666),
            hex(0xc0caf5), hex(0x8d98c0), hex(0x7dcfff), hex(0x161926), hex(0x9ece6a), hex(0xe0af68), hex(0xf7768e), hex(0x7aa2f7)),
        ThemeSpec("catppuccin-mocha", "Catppuccin Mocha", "Mocha", ThemeCategory.CLASSIC, true, "Mauve",
            hex(0x181825), hex(0x2b2c3d), hex(0x28283b), hex(0x1e1e2e), hex(0x242436), hex(0x2c2c40), hex(0x3b3d52),
            hex(0xcdd6f4), hex(0x9399b2), hex(0xcba6f7), hex(0x181825), hex(0xa6e3a1), hex(0xf9e2af), hex(0xf38ba8), hex(0x89b4fa)),
        ThemeSpec("one-dark-pro", "One Dark Pro", "One Dark", ThemeCategory.CLASSIC, true, "Clásico",
            hex(0x21252b), hex(0x30353f), hex(0x2c313a), hex(0x282c34), hex(0x2d323b), hex(0x333842), hex(0x3e4451),
            hex(0xdcdfe4), hex(0x8a919e), hex(0x61afef), hex(0x1b1e24), hex(0x98c379), hex(0xe5c07b), hex(0xe06c75), hex(0x61afef)),
        ThemeSpec("dracula", "Dracula", "Dracula", ThemeCategory.CLASSIC, true, "Vibrante",
            hex(0x21222c), hex(0x363848), hex(0x323446), hex(0x282a36), hex(0x2e3140), hex(0x373a4c), hex(0x484c63),
            hex(0xf8f8f2), hex(0x9aa4c4), hex(0xbd93f9), hex(0x1b1c24), hex(0x50fa7b), hex(0xf1fa8c), hex(0xff6e6e), hex(0xbd93f9)),
        ThemeSpec("nord", "Nord", "Nord", ThemeCategory.CLASSIC, true, "Ártico",
            hex(0x242933), hex(0x38404f), hex(0x343b49), hex(0x2e3440), hex(0x353c4a), hex(0x3b4252), hex(0x495266),
            hex(0xeceff4), hex(0x9aa6bc), hex(0x88c0d0), hex(0x1d222b), hex(0xa3be8c), hex(0xebcb8b), hex(0xd06f79), hex(0x81a1c1)),

        // 3. Cálidos / Retro (6)
        ThemeSpec("gruvbox-dark", "Gruvbox Dark", "Gruvbox", ThemeCategory.WARM, true, "Retro",
            hex(0x1d2021), hex(0x383533), hex(0x32302f), hex(0x282828), hex(0x302e2d), hex(0x3c3836), hex(0x4d4743),
            hex(0xebdbb2), hex(0xa89984), hex(0xfabd2f), hex(0x1d2021), hex(0xb8bb26), hex(0xfe8019), hex(0xfb4934), hex(0x83a598)),
        ThemeSpec("kanagawa-wave", "Kanagawa Wave", "Kanagawa", ThemeCategory.WARM, true, "Editorial",
            hex(0x16161d), hex(0x2a2a37), hex(0x262633), hex(0x1f1f28), hex(0x252531), hex(0x2d2d3b), hex(0x3b3b4d),
            hex(0xdcd7ba), hex(0x9893a8), hex(0x7e9cd8), hex(0x16161d), hex(0x98bb6c), hex(0xe6c384), hex(0xff5d62), hex(0x7e9cd8)),
        ThemeSpec("rose-pine", "Rosé Pine", "Rosé Pine", ThemeCategory.WARM, true, "Elegante",
            hex(0x14121f), hex(0x29263b), hex(0x252236), hex(0x191724), hex(0x1f1d2e), hex(0x26233a), hex(0x373352),
            hex(0xe0def4), hex(0x9591b0), hex(0xebbcba), hex(0x191724), hex(0x9ccfd8), hex(0xf6c177), hex(0xeb6f92), hex(0xc4a7e7)),
        ThemeSpec("everforest-dark", "Everforest Dark", "Everforest", ThemeCategory.WARM, true, "Anti-fatiga",
            hex(0x232a2e), hex(0x394348), hex(0x333d42), hex(0x2d353b), hex(0x333d43), hex(0x3b464d), hex(0x4b565c),
            hex(0xd3c6aa), hex(0x9ea9a0), hex(0x7fbbb3), hex(0x1e2326), hex(0xa7c080), hex(0xdbbc7f), hex(0xe67e80), hex(0x7fbbb3)),
        ThemeSpec("ayu-mirage", "Ayu Mirage", "Ayu Mirage", ThemeCategory.WARM, true, "Ámbar",
            hex(0x171b24), hex(0x293040), hex(0x242b3a), hex(0x1f2430), hex(0x242a38), hex(0x2c3344), hex(0x394257),
            hex(0xd8d6ce), hex(0x8c96ab), hex(0xffcc66), hex(0x171b24), hex(0x87d96c), hex(0xffad66), hex(0xf28779), hex(0x73d0ff)),
        ThemeSpec("monokai-pro", "Monokai Pro", "Monokai", ThemeCategory.WARM, true, "Clásico",
            hex(0x221f22), hex(0x383439), hex(0x353136), hex(0x2d2a2e), hex(0x333035), hex(0x3d393f), hex(0x4d484f),
            hex(0xfcfcfa), hex(0x9e9a9f), hex(0xffd866), hex(0x221f22), hex(0xa9dc76), hex(0xfc9867), hex(0xff6188), hex(0xab9df2)),

        // 4. Claros (3)
        ThemeSpec("paper-light", "Paper Light", "Paper", ThemeCategory.LIGHT, false, "Claro base",
            hex(0xf3f4f6), hex(0xe2e5ec), hex(0xe5e7ee), hex(0xffffff), hex(0xf8f9fb), hex(0xeff1f5), hex(0xd5dae4),
            hex(0x18181b), hex(0x5a6170), hex(0x18181b), hex(0xffffff), hex(0x15803d), hex(0xb45309), hex(0xdc2626), hex(0x2563eb)),
        ThemeSpec("tokyo-day", "Tokyo Night Day", "Tokyo Day", ThemeCategory.LIGHT, false, "Claro técnico",
            hex(0xd5d6db), hex(0xb5bad0), hex(0xc6cada), hex(0xe1e2e7), hex(0xf2f3f7), hex(0xd6d9e4), hex(0xb0b6cc),
            hex(0x293252), hex(0x4f5c87), hex(0x246bd1), hex(0xffffff), hex(0x2d6a62), hex(0x8c6122), hex(0xc64343), hex(0x246bd1)),
        ThemeSpec("catppuccin-latte", "Catppuccin Latte", "Latte", ThemeCategory.LIGHT, false, "Claro pastel",
            hex(0xe6e9ef), hex(0xcbd0de), hex(0xdce0e8), hex(0xeff1f5), hex(0xf8f9fc), hex(0xe4e7ef), hex(0xc2c8d6),
            hex(0x4c4f69), hex(0x62667d), hex(0x8839ef), hex(0xffffff), hex(0x2e8b22), hex(0xb56d0b), hex(0xd20f39), hex(0x1e66f5)),
    )

    var currentSpec: ThemeSpec = presets.first()
        private set
    var currentId: String = currentSpec.id
        private set
    var monochromeAccent: Boolean = false
        private set
    var isDark: Boolean = true
        private set

    var bg: Int = 0; private set
    var sidebarBg: Int = 0; private set
    var dockBg: Int = 0; private set
    var card: Int = 0; private set
    var popoverBg: Int = 0; private set
    var elevated: Int = 0; private set
    var hoverBg: Int = 0; private set
    var activeBg: Int = 0; private set
    var inputBg: Int = 0; private set
    var codeBg: Int = 0; private set
    var border: Int = 0; private set
    var hairlineStrong: Int = 0; private set
    var userPillBg: Int = 0; private set
    var userPillBorder: Int = 0; private set
    var primaryBg: Int = 0; private set
    var primaryFg: Int = 0; private set
    var accent: Int = 0; private set
    var accentTint: Int = 0; private set
    var accentBorder: Int = 0; private set
    var connectedGreen: Int = 0; private set
    var greenTint: Int = 0; private set
    var workingAmber: Int = 0; private set
    var amberTint: Int = 0; private set
    var dangerRed: Int = 0; private set
    var dangerTint: Int = 0; private set
    var ink: Int = 0; private set
    var muted: Int = 0; private set
    var dim: Int = 0; private set
    var inlineCodeBg: Int = 0; private set
    var inlineCodeFg: Int = 0; private set
    var diffHeader: Int = 0; private set

    init {
        apply("cockpit-graphite", false)
    }

    fun findById(id: String?): ThemeSpec {
        val clean = id?.trim().orEmpty()
        return presets.firstOrNull { it.id.equals(clean, ignoreCase = true) } ?: presets.first()
    }

    fun apply(id: String?, mono: Boolean = false) {
        val s = findById(id)
        currentSpec = s
        currentId = s.id
        monochromeAccent = mono
        isDark = s.isDark

        val liftTarget = if (s.isDark) Color.WHITE else Color.BLACK
        val effPrimary = if (mono) s.fg else s.primary
        val effPrimaryFg = if (mono) {
            if (s.isDark) s.sidebar else if (s.bg == Color.WHITE) Color.WHITE else s.card
        } else {
            s.primaryFg
        }

        bg = s.bg
        sidebarBg = s.sidebar
        dockBg = s.bg
        card = s.card
        popoverBg = if (s.isDark) blend(s.sidebar, s.bg, 0.55f) else blend(s.card, Color.WHITE, 0.45f)
        elevated = s.secondary
        hoverBg = blend(s.secondary, liftTarget, if (s.isDark) 0.06f else 0.05f)
        activeBg = blend(s.secondary, liftTarget, if (s.isDark) 0.11f else 0.09f)
        inputBg = if (s.isDark) blend(s.bg, s.secondary, 0.65f) else s.card
        codeBg = if (s.isDark) blend(s.sidebar, s.bg, 0.30f) else blend(s.sidebar, s.bg, 0.55f)
        border = s.border
        hairlineStrong = blend(s.border, liftTarget, if (s.isDark) 0.16f else 0.14f)
        userPillBg = if (s.isDark) blend(s.card, effPrimary, 0.10f) else blend(s.secondary, effPrimary, 0.10f)
        userPillBorder = blend(s.border, effPrimary, 0.25f)
        primaryBg = effPrimary
        primaryFg = effPrimaryFg

        val isNeutral = s.id == "cockpit-graphite" || s.id == "obsidian-oled" || s.id == "paper-light" || mono
        val accentBase = if (isNeutral) s.fg else effPrimary
        accent = accentBase
        accentTint = if (isNeutral) s.secondary else blend(s.card, accentBase, if (s.isDark) 0.14f else 0.10f)
        accentBorder = if (isNeutral) hairlineStrong else blend(s.border, accentBase, if (s.isDark) 0.38f else 0.34f)

        connectedGreen = s.ok
        greenTint = blend(s.card, s.ok, if (s.isDark) 0.16f else 0.12f)
        workingAmber = s.warn
        amberTint = blend(s.card, s.warn, if (s.isDark) 0.18f else 0.13f)
        dangerRed = s.err
        dangerTint = blend(s.card, s.err, if (s.isDark) 0.18f else 0.12f)

        ink = s.fg
        muted = s.muted
        dim = blend(s.muted, s.bg, if (s.isDark) 0.28f else 0.22f)
        inlineCodeBg = if (s.isDark) blend(s.secondary, liftTarget, 0.08f) else s.secondary
        inlineCodeFg = s.sel
        diffHeader = s.sel
    }
}
