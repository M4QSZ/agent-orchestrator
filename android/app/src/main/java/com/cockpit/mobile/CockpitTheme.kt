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
            hex(0x1a1829), hex(0x353052), hex(0x2d2847), hex(0x221f34), hex(0x2b2740), hex(0x35314d), hex(0x4a4469),
            hex(0xd0cce2), hex(0x958fb3), hex(0xa886e8), hex(0x181229), hex(0x15b79d), hex(0xffc43b), hex(0xf4609e), hex(0x9956ff)),
        ThemeSpec("suite-cluster", "Cluster", "Cluster", ThemeCategory.SUITE, true, "Suite",
            hex(0x142226), hex(0x29444b), hex(0x213a40), hex(0x1b2c30), hex(0x23373c), hex(0x2c444a), hex(0x3e5c64),
            hex(0xcbe0dc), hex(0x89aba6), hex(0x52c4b0), hex(0x0c211e), hex(0xaed421), hex(0xffc43b), hex(0xff775c), hex(0x15aef4)),
        ThemeSpec("suite-kepler", "Kepler", "Kepler", ThemeCategory.SUITE, true, "Suite",
            hex(0x152030), hex(0x2a4060), hex(0x223654), hex(0x1c293e), hex(0x24344d), hex(0x2d405e), hex(0x40587c),
            hex(0xcddbeb), hex(0x8ba3be), hex(0x5cb3e3), hex(0x0d1c2e), hex(0x15b79d), hex(0xffc43b), hex(0xff775c), hex(0x4f79ff)),
        ThemeSpec("suite-tess", "Tess", "Tess", ThemeCategory.SUITE, true, "Suite",
            hex(0x24191c), hex(0x4a3339), hex(0x3f2a30), hex(0x2e2024), hex(0x39282d), hex(0x463238), hex(0x5e464d),
            hex(0xe0d1cc), hex(0xae948d), hex(0xe08f7c), hex(0x26120e), hex(0x15b79d), hex(0xffc43b), hex(0xf4609e), hex(0xff775c)),
        ThemeSpec("suite-obliterate", "Obliterate", "Obliterate", ThemeCategory.SUITE, true, "Suite",
            hex(0x161720), hex(0x313445), hex(0x2e292b), hex(0x1e202b), hex(0x272936), hex(0x313444), hex(0x464a5e),
            hex(0xd4d0c7), hex(0x9493a1), hex(0xe0ba60), hex(0x1c1709), hex(0x15b79d), hex(0xffc43b), hex(0xf4609e), hex(0xffc43b)),
        // 1. Neutros (3) — 1:1 exact Desktop presets_catalog.rs
        ThemeSpec("cockpit-graphite", "Nadir", "Nadir", ThemeCategory.NEUTRAL, true, "Base B/N",
            hex(0x121215), hex(0x25252d), hex(0x222229), hex(0x18181c), hex(0x1e1e23), hex(0x202026), hex(0x2b2b34),
            hex(0xccced6), hex(0x8a8b98), hex(0xe8e8ed), hex(0x16161a), hex(0x15b79d), hex(0xffc43b), hex(0xff775c), hex(0x4f79ff)),
        ThemeSpec("obsidian-oled", "Umbra", "Umbra", ThemeCategory.NEUTRAL, true, "OLED",
            hex(0x0f1117), hex(0x1d202b), hex(0x171923), hex(0x161821), hex(0x1f222d), hex(0x282c3a), hex(0x3a3f52),
            hex(0xc8ccd9), hex(0x82889b), hex(0xd0d6eb), hex(0x11131c), hex(0x15b79d), hex(0xffc43b), hex(0xff775c), hex(0x15aef4)),
        ThemeSpec("github-dimmed", "Ceres", "Ceres", ThemeCategory.NEUTRAL, true, "Suave 8h+",
            hex(0x181e27), hex(0x2c3647), hex(0x293345), hex(0x202733), hex(0x283140), hex(0x323d50), hex(0x404e66),
            hex(0xd2dae8), hex(0x8a97ad), hex(0x6b90ff), hex(0x0b1121), hex(0x15b79d), hex(0xffc43b), hex(0xff775c), hex(0x4f79ff)),

        // 2. Clásicos Dev (6) — 1:1 exact Desktop presets_catalog.rs
        ThemeSpec("tokyo-night", "Vega", "Vega", ThemeCategory.CLASSIC, true, "Favorito",
            hex(0x161926), hex(0x272d47), hex(0x252c47), hex(0x1e2233), hex(0x262c42), hex(0x2b324e), hex(0x3c456b),
            hex(0xd4daf0), hex(0x8c96b8), hex(0x7696eb), hex(0x0d1226), hex(0x15b79d), hex(0xffc43b), hex(0xf4609e), hex(0x4f79ff)),
        ThemeSpec("tokyo-storm", "Triton", "Triton", ThemeCategory.CLASSIC, true, "Cian",
            hex(0x1b2033), hex(0x313a5c), hex(0x2f3859), hex(0x232940), hex(0x2c3452), hex(0x364064), hex(0x46527d),
            hex(0xd4daf0), hex(0x8f9bc2), hex(0x58bcf0), hex(0x0a1a29), hex(0xaed421), hex(0xffc43b), hex(0xf4609e), hex(0x15aef4)),
        ThemeSpec("catppuccin-mocha", "Lyra", "Lyra", ThemeCategory.CLASSIC, true, "Mauve",
            hex(0x181826), hex(0x2e2e4a), hex(0x2c2a47), hex(0x202033), hex(0x292940), hex(0x32324f), hex(0x454469),
            hex(0xd7d5eb), hex(0x9593b2), hex(0xc982d4), hex(0x1a0b1e), hex(0x15b79d), hex(0xffc43b), hex(0xf4609e), hex(0xcd5bd7)),
        ThemeSpec("one-dark-pro", "Altair", "Altair", ThemeCategory.CLASSIC, true, "Clásico",
            hex(0x1c2028), hex(0x303745), hex(0x303847), hex(0x242933), hex(0x2d3440), hex(0x373f4e), hex(0x475166),
            hex(0xd3d8e2), hex(0x8c95a6), hex(0x52b4e8), hex(0x0b1924), hex(0xaed421), hex(0xffc43b), hex(0xff775c), hex(0x15aef4)),
        ThemeSpec("dracula", "Pulsar", "Pulsar", ThemeCategory.CLASSIC, true, "Vibrante",
            hex(0x1c1d2a), hex(0x353852), hex(0x353554), hex(0x252738), hex(0x2f3247), hex(0x3b3e59), hex(0x4f5375),
            hex(0xdad8eb), hex(0x979cbd), hex(0xa880eb), hex(0x150b26), hex(0x15b79d), hex(0xffc43b), hex(0xf4609e), hex(0x9956ff)),
        ThemeSpec("nord", "Polaris", "Polaris", ThemeCategory.CLASSIC, true, "Ártico",
            hex(0x212733), hex(0x374154), hex(0x343f54), hex(0x2a3140), hex(0x333c4f), hex(0x3d475e), hex(0x4e5b75),
            hex(0xd8e0ec), hex(0x95a2ba), hex(0x6ac0e8), hex(0x0d1b26), hex(0x15b79d), hex(0xffc43b), hex(0xff775c), hex(0x4f79ff)),

        // 3. Cálidos / Retro (6) — 1:1 exact Desktop presets_catalog_warm.rs
        ThemeSpec("gruvbox-dark", "Io", "Io", ThemeCategory.WARM, true, "Retro",
            hex(0x1d1e1f), hex(0x383430), hex(0x36322d), hex(0x272625), hex(0x32312f), hex(0x3d3a36), hex(0x524c45),
            hex(0xdcd1b6), hex(0xa69884), hex(0xe6bc58), hex(0x1c1708), hex(0xaed421), hex(0xff775c), hex(0xf4609e), hex(0xffc43b)),
        ThemeSpec("kanagawa-wave", "Nereida", "Nereida", ThemeCategory.WARM, true, "Editorial",
            hex(0x171822), hex(0x2b2e40), hex(0x2a2d40), hex(0x20222f), hex(0x292c3c), hex(0x313447), hex(0x424661),
            hex(0xd6d0bc), hex(0x9692a8), hex(0x7c9ceb), hex(0x101526), hex(0x15b79d), hex(0xffc43b), hex(0xff775c), hex(0x4f79ff)),
        ThemeSpec("rose-pine", "Rosetta", "Rosetta", ThemeCategory.WARM, true, "Elegante",
            hex(0x181524), hex(0x2e2645), hex(0x2d2440), hex(0x211d30), hex(0x2a253d), hex(0x312a47), hex(0x453b63),
            hex(0xdad4e6), hex(0x9b93b5), hex(0xe07aa8), hex(0x1c0814), hex(0x15b79d), hex(0xffc43b), hex(0xff775c), hex(0xcd5bd7)),
        ThemeSpec("everforest-dark", "Borealis", "Borealis", ThemeCategory.WARM, true, "Anti-fatiga",
            hex(0x1f2629), hex(0x37454a), hex(0x344245), hex(0x293236), hex(0x333e43), hex(0x3e4b50), hex(0x506066),
            hex(0xd4cbb6), hex(0x9ba89f), hex(0x3ebea8), hex(0x081e1a), hex(0xaed421), hex(0xffc43b), hex(0xff775c), hex(0x15b79d)),
        ThemeSpec("ayu-mirage", "Helios", "Helios", ThemeCategory.WARM, true, "Ámbar",
            hex(0x181d28), hex(0x2c354a), hex(0x2b344a), hex(0x212836), hex(0x2a3245), hex(0x323c52), hex(0x43506e),
            hex(0xd6d4cc), hex(0x909bb0), hex(0xe8be5a), hex(0x191408), hex(0x15b79d), hex(0xff775c), hex(0xf4609e), hex(0x15aef4)),
        ThemeSpec("monokai-pro", "Solaris", "Solaris", ThemeCategory.WARM, true, "Clásico",
            hex(0x1f1c21), hex(0x3d3642), hex(0x3d3440), hex(0x2a262d), hex(0x353039), hex(0x423c47), hex(0x564e5c),
            hex(0xded9d2), hex(0xa098a6), hex(0xe0745e), hex(0x1e0906), hex(0xaed421), hex(0xffc43b), hex(0xf4609e), hex(0xcd5bd7)),

        // 4. Claros (3) — 1:1 exact Desktop presets_catalog_warm.rs
        ThemeSpec("paper-light", "Luna", "Luna", ThemeCategory.LIGHT, false, "Claro base",
            hex(0xedf0f6), hex(0xe3e7f2), hex(0xe3e7f6), hex(0xf5f6fa), hex(0xfcfdfe), hex(0xedf0f8), hex(0xd8deec),
            hex(0x353845), hex(0x676d7d), hex(0x343847), hex(0xf5f6fa), hex(0x0e8a75), hex(0xb57400), hex(0xd94330), hex(0x3b66f5)),
        ThemeSpec("tokyo-day", "Atlas", "Atlas", ThemeCategory.LIGHT, false, "Claro técnico",
            hex(0xe6ebf5), hex(0xd4dcef), hex(0xdce4f7), hex(0xf0f3fa), hex(0xf8f9fd), hex(0xe4eaf7), hex(0xc6d0e8),
            hex(0x303954), hex(0x5c688a), hex(0x456ae0), hex(0xf8f9fd), hex(0x0f8a75), hex(0xb37400), hex(0xd13372), hex(0x4f79ff)),
        ThemeSpec("catppuccin-latte", "Nova", "Nova", ThemeCategory.LIGHT, false, "Claro pastel",
            hex(0xede8f6), hex(0xe0d7f3), hex(0xe3daf7), hex(0xf4f1fa), hex(0xfaf8fd), hex(0xebe5f8), hex(0xd3c8ec),
            hex(0x3a3452), hex(0x696185), hex(0x784ae0), hex(0xfaf8fd), hex(0x0f8a75), hex(0xb57400), hex(0xcf2f74), hex(0x9956ff)),
    )

    var currentSpec: ThemeSpec = presets.first()
        private set
    var currentId: String = currentSpec.id
        private set
    var monochromeAccent: Boolean = false
        private set
    var glassEnabled: Boolean = true
        private set
    var glassOpacityPct: Int = 55
        private set
    var isDark: Boolean = true
        private set

    var panelTintBase: Int = 0; private set
    var glassPanelBorder: Int = 0; private set
    var glassComposerBorder: Int = 0; private set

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

    fun apply(id: String?, mono: Boolean = false, glass: Boolean = glassEnabled, opacityPct: Int = glassOpacityPct) {
        val s = findById(id)
        currentSpec = s
        currentId = s.id
        monochromeAccent = mono
        glassEnabled = glass
        glassOpacityPct = if (opacityPct <= 0) 55 else opacityPct.coerceIn(20, 95)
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
        userPillBg = if (s.id == "cockpit-graphite") hex(0x1c1c22) else if (s.isDark) blend(s.secondary, effPrimary, 0.04f) else s.secondary
        userPillBorder = if (s.isDark) blend(s.border, Color.WHITE, 0.08f) else s.border
        primaryBg = effPrimary
        primaryFg = effPrimaryFg

        val isNeutral = s.id == "cockpit-graphite" || s.id == "obsidian-oled" || s.id == "paper-light" || mono
        val accentBase = if (isNeutral) s.fg else effPrimary
        accent = accentBase
        accentTint = if (isNeutral) s.secondary else blend(s.card, accentBase, if (s.isDark) 0.14f else 0.10f)
        accentBorder = if (isNeutral) hairlineStrong else blend(s.border, accentBase, if (s.isDark) 0.38f else 0.34f)

        // Desktop-harmonized Liquid Glass panel tint & specular borders (`apply.rs` parity)
        val surfaceTint = if (s.isDark) blend(s.sidebar, s.card, 0.50f) else blend(s.sidebar, Color.WHITE, 0.28f)
        panelTintBase = if (mono || isNeutral) {
            surfaceTint
        } else {
            blend(surfaceTint, effPrimary, if (s.isDark) 0.07f else 0.05f)
        }
        glassPanelBorder = if (mono || isNeutral) {
            if (s.isDark) 0x2EFFFFFF else 0x24000000
        } else {
            val rim = blend(if (s.isDark) Color.WHITE else s.fg, effPrimary, 0.30f)
            Color.argb(if (s.isDark) 0x3A else 0x34, Color.red(rim), Color.green(rim), Color.blue(rim))
        }
        glassComposerBorder = if (mono || isNeutral) {
            if (s.isDark) 0x33D6D8E3 else 0x2C18181B
        } else {
            val rim = blend(if (s.isDark) Color.WHITE else s.fg, effPrimary, 0.45f)
            Color.argb(if (s.isDark) 0x46 else 0x3E, Color.red(rim), Color.green(rim), Color.blue(rim))
        }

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
