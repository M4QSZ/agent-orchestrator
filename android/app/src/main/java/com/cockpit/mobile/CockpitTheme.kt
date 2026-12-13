package com.cockpit.mobile

import android.graphics.Color
import java.io.IOException
import kotlin.math.roundToInt

/**
 * Modelos de datos y sistema dinámico de 23 apariencias (paletas) sincronizadas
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

internal enum class ThemeCategory(val title: String) {
    SUITE("Suite"),
    NEUTRAL("Eclipse"),
    CLASSIC("Órbita"),
    WARM("Solsticio"),
    LIGHT("Alba");

    val subtitle: String get() = when (this) {
        SUITE -> uiText("App themes", "Temas de las apps")
        NEUTRAL -> uiText("Black and gray with subtle accents", "Negros y grises con acentos discretos")
        CLASSIC -> uiText("Blues and purples on dark backgrounds", "Azules y violetas sobre fondos oscuros")
        WARM -> uiText("Amber, pink and green on dark backgrounds", "Ámbar, rosa y verde sobre fondos oscuros")
        LIGHT -> uiText("Light backgrounds with ink, blue or lavender accents", "Fondos claros con acentos de tinta, azul o lavanda")
    }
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
) {
    val displayTag: String get() = when (tag) {
        "Base B/N" -> uiText("B&W base", tag)
        "Suave 8h+" -> uiText("Soft 8h+", tag)
        "Favorito" -> uiText("Favorite", tag)
        "Cian" -> uiText("Cyan", tag)
        "Clásico" -> uiText("Classic", tag)
        "Vibrante" -> uiText("Bright", tag)
        "Ártico" -> uiText("Arctic", tag)
        "Elegante" -> uiText("Elegant", tag)
        "Anti-fatiga" -> uiText("Low strain", tag)
        "Ámbar" -> uiText("Amber", tag)
        "Claro base" -> uiText("Light", tag)
        "Claro técnico" -> uiText("Technical light", tag)
        "Claro pastel" -> uiText("Pastel light", tag)
        else -> tag
    }
}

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
        ThemeSpec("suite-cockpit", "Cockpit", "Cockpit", ThemeCategory.SUITE, true, "Suite",
            hex(0x0d0b18), hex(0x302945), hex(0x2a2442), hex(0x141123), hex(0x1e1a31), hex(0x27213e), hex(0x403756),
            hex(0xf3efff), hex(0xb6aecf), hex(0xcebcff), hex(0x201537), hex(0x64dfb0), hex(0xffce88), hex(0xff888f), hex(0xb499ff)),
        ThemeSpec("suite-cluster", "Cluster", "Cluster", ThemeCategory.SUITE, true, "Suite",
            hex(0x081415), hex(0x19393c), hex(0x14383a), hex(0x0d1d20), hex(0x13292c), hex(0x193438), hex(0x305055),
            hex(0xedfffb), hex(0x9ebebb), hex(0x89f0df), hex(0x072422), hex(0x8be899), hex(0xffc57c), hex(0xff8d90), hex(0x57e7ce)),
        ThemeSpec("suite-kepler", "Kepler", "Kepler", ThemeCategory.SUITE, true, "Suite",
            hex(0x091220), hex(0x203957), hex(0x193655), hex(0x0e1c2d), hex(0x16273d), hex(0x1a314b), hex(0x354f6a),
            hex(0xeff7ff), hex(0xaac0d6), hex(0x99dfff), hex(0x09233a), hex(0x66e7ab), hex(0xffc977), hex(0xff8e94), hex(0x67bbff)),
        ThemeSpec("suite-tess", "Tess", "Tess", ThemeCategory.SUITE, true, "Suite",
            hex(0x1b0e10), hex(0x482d29), hex(0x4b2922), hex(0x251619), hex(0x321f20), hex(0x422926), hex(0x604038),
            hex(0xfff4ed), hex(0xd4b6ae), hex(0xffc093), hex(0x371909), hex(0x85dba5), hex(0xffdf8c), hex(0xff959b), hex(0xfc7354)),
        ThemeSpec("suite-obliterate", "Obliterate", "Obliterate", ThemeCategory.SUITE, true, "Suite",
            hex(0x050609), hex(0x303039), hex(0x352820), hex(0x07080c), hex(0x111218), hex(0x212129), hex(0x383840),
            hex(0xf6eee1), hex(0xbfbcc0), hex(0xffab82), hex(0x171514), hex(0x77dfaf), hex(0xffda83), hex(0xff8c90), hex(0xf6c6af)),
        // 1. Neutros (3)
        ThemeSpec("cockpit-graphite", "Nadir", "Nadir", ThemeCategory.NEUTRAL, true, "Base B/N",
            hex(0x09090b), hex(0x1f1f24), hex(0x1c1c20), hex(0x0d0d0f), hex(0x151518), hex(0x1c1c20), hex(0x27272d),
            hex(0xf4f4f6), hex(0x8e8e98), hex(0xfafafa), hex(0x0b0b0d), hex(0x4ade80), hex(0xfbbf24), hex(0xf87171), hex(0xe4e4e7)),
        ThemeSpec("obsidian-oled", "Umbra", "Umbra", ThemeCategory.NEUTRAL, true, "OLED",
            hex(0x000000), hex(0x1a1a1f), hex(0x141418), hex(0x000000), hex(0x0c0c0e), hex(0x16161a), hex(0x24242a),
            hex(0xffffff), hex(0x888892), hex(0xffffff), hex(0x000000), hex(0x4ade80), hex(0xfbbf24), hex(0xf87171), hex(0xe4e4e7)),
        ThemeSpec("github-dimmed", "Ceres", "Ceres", ThemeCategory.NEUTRAL, true, "Suave 8h+",
            hex(0x1c2128), hex(0x2d333b), hex(0x2b313a), hex(0x22272e), hex(0x272d36), hex(0x2d333b), hex(0x3d444d),
            hex(0xcdd9e5), hex(0x8b949e), hex(0x539bf5), hex(0x0d1117), hex(0x57ab5a), hex(0xc69026), hex(0xe5534b), hex(0x539bf5)),

        // 2. Clásicos Dev (6)
        ThemeSpec("tokyo-night", "Vega", "Vega", ThemeCategory.CLASSIC, true, "Favorito",
            hex(0x16161e), hex(0x25293b), hex(0x23283d), hex(0x1a1b26), hex(0x1f2335), hex(0x24283b), hex(0x323850),
            hex(0xc0caf5), hex(0x828bb8), hex(0x7aa2f7), hex(0x131520), hex(0x9ece6a), hex(0xe0af68), hex(0xf7768e), hex(0x7aa2f7)),
        ThemeSpec("tokyo-storm", "Triton", "Triton", ThemeCategory.CLASSIC, true, "Cian",
            hex(0x1f2335), hex(0x323954), hex(0x2c324a), hex(0x24283b), hex(0x292e42), hex(0x313750), hex(0x3e4666),
            hex(0xc0caf5), hex(0x8d98c0), hex(0x7dcfff), hex(0x161926), hex(0x9ece6a), hex(0xe0af68), hex(0xf7768e), hex(0x7aa2f7)),
        ThemeSpec("catppuccin-mocha", "Lyra", "Lyra", ThemeCategory.CLASSIC, true, "Mauve",
            hex(0x181825), hex(0x2b2c3d), hex(0x28283b), hex(0x1e1e2e), hex(0x242436), hex(0x2c2c40), hex(0x3b3d52),
            hex(0xcdd6f4), hex(0x9399b2), hex(0xcba6f7), hex(0x181825), hex(0xa6e3a1), hex(0xf9e2af), hex(0xf38ba8), hex(0x89b4fa)),
        ThemeSpec("one-dark-pro", "Altair", "Altair", ThemeCategory.CLASSIC, true, "Clásico",
            hex(0x21252b), hex(0x30353f), hex(0x2c313a), hex(0x282c34), hex(0x2d323b), hex(0x333842), hex(0x3e4451),
            hex(0xdcdfe4), hex(0x8a919e), hex(0x61afef), hex(0x1b1e24), hex(0x98c379), hex(0xe5c07b), hex(0xe06c75), hex(0x61afef)),
        ThemeSpec("dracula", "Pulsar", "Pulsar", ThemeCategory.CLASSIC, true, "Vibrante",
            hex(0x21222c), hex(0x363848), hex(0x323446), hex(0x282a36), hex(0x2e3140), hex(0x373a4c), hex(0x484c63),
            hex(0xf8f8f2), hex(0x9aa4c4), hex(0xbd93f9), hex(0x1b1c24), hex(0x50fa7b), hex(0xf1fa8c), hex(0xff6e6e), hex(0xbd93f9)),
        ThemeSpec("nord", "Polaris", "Polaris", ThemeCategory.CLASSIC, true, "Ártico",
            hex(0x242933), hex(0x38404f), hex(0x343b49), hex(0x2e3440), hex(0x353c4a), hex(0x3b4252), hex(0x495266),
            hex(0xeceff4), hex(0x9aa6bc), hex(0x88c0d0), hex(0x1d222b), hex(0xa3be8c), hex(0xebcb8b), hex(0xd06f79), hex(0x81a1c1)),

        // 3. Cálidos / Retro (6)
        ThemeSpec("gruvbox-dark", "Io", "Io", ThemeCategory.WARM, true, "Retro",
            hex(0x1d2021), hex(0x383533), hex(0x32302f), hex(0x282828), hex(0x302e2d), hex(0x3c3836), hex(0x4d4743),
            hex(0xebdbb2), hex(0xa89984), hex(0xfabd2f), hex(0x1d2021), hex(0xb8bb26), hex(0xfe8019), hex(0xfb4934), hex(0x83a598)),
        ThemeSpec("kanagawa-wave", "Nereida", "Nereida", ThemeCategory.WARM, true, "Editorial",
            hex(0x16161d), hex(0x2a2a37), hex(0x262633), hex(0x1f1f28), hex(0x252531), hex(0x2d2d3b), hex(0x3b3b4d),
            hex(0xdcd7ba), hex(0x9893a8), hex(0x7e9cd8), hex(0x16161d), hex(0x98bb6c), hex(0xe6c384), hex(0xff5d62), hex(0x7e9cd8)),
        ThemeSpec("rose-pine", "Rosetta", "Rosetta", ThemeCategory.WARM, true, "Elegante",
            hex(0x14121f), hex(0x29263b), hex(0x252236), hex(0x191724), hex(0x1f1d2e), hex(0x26233a), hex(0x373352),
            hex(0xe0def4), hex(0x9591b0), hex(0xebbcba), hex(0x191724), hex(0x9ccfd8), hex(0xf6c177), hex(0xeb6f92), hex(0xc4a7e7)),
        ThemeSpec("everforest-dark", "Borealis", "Borealis", ThemeCategory.WARM, true, "Anti-fatiga",
            hex(0x232a2e), hex(0x394348), hex(0x333d42), hex(0x2d353b), hex(0x333d43), hex(0x3b464d), hex(0x4b565c),
            hex(0xd3c6aa), hex(0x9ea9a0), hex(0x7fbbb3), hex(0x1e2326), hex(0xa7c080), hex(0xdbbc7f), hex(0xe67e80), hex(0x7fbbb3)),
        ThemeSpec("ayu-mirage", "Helios", "Helios", ThemeCategory.WARM, true, "Ámbar",
            hex(0x171b24), hex(0x293040), hex(0x242b3a), hex(0x1f2430), hex(0x242a38), hex(0x2c3344), hex(0x394257),
            hex(0xd8d6ce), hex(0x8c96ab), hex(0xffcc66), hex(0x171b24), hex(0x87d96c), hex(0xffad66), hex(0xf28779), hex(0x73d0ff)),
        ThemeSpec("monokai-pro", "Solaris", "Solaris", ThemeCategory.WARM, true, "Clásico",
            hex(0x221f22), hex(0x383439), hex(0x353136), hex(0x2d2a2e), hex(0x333035), hex(0x3d393f), hex(0x4d484f),
            hex(0xfcfcfa), hex(0x9e9a9f), hex(0xffd866), hex(0x221f22), hex(0xa9dc76), hex(0xfc9867), hex(0xff6188), hex(0xab9df2)),

        // 4. Claros (3)
        ThemeSpec("paper-light", "Luna", "Luna", ThemeCategory.LIGHT, false, "Claro base",
            hex(0xf3f4f6), hex(0xe2e5ec), hex(0xe5e7ee), hex(0xffffff), hex(0xf8f9fb), hex(0xeff1f5), hex(0xd5dae4),
            hex(0x18181b), hex(0x5a6170), hex(0x18181b), hex(0xffffff), hex(0x15803d), hex(0xb45309), hex(0xdc2626), hex(0x2563eb)),
        ThemeSpec("tokyo-day", "Atlas", "Atlas", ThemeCategory.LIGHT, false, "Claro técnico",
            hex(0xd5d6db), hex(0xb5bad0), hex(0xc6cada), hex(0xe1e2e7), hex(0xf2f3f7), hex(0xd6d9e4), hex(0xb0b6cc),
            hex(0x293252), hex(0x4f5c87), hex(0x246bd1), hex(0xffffff), hex(0x2d6a62), hex(0x8c6122), hex(0xc64343), hex(0x246bd1)),
        ThemeSpec("catppuccin-latte", "Nova", "Nova", ThemeCategory.LIGHT, false, "Claro pastel",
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
    var fieldHint: Int = 0; private set
    var dim: Int = 0; private set
    var inlineCodeBg: Int = 0; private set
    var inlineCodeFg: Int = 0; private set
    var diffHeader: Int = 0; private set

    init {
        apply("suite-cockpit", false)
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
        fieldHint = blend(s.muted, s.fg, 0.25f)
        dim = blend(s.muted, s.bg, if (s.isDark) 0.28f else 0.22f)
        inlineCodeBg = if (s.isDark) blend(s.secondary, liftTarget, 0.08f) else s.secondary
        inlineCodeFg = s.sel
        diffHeader = s.sel
    }
}
