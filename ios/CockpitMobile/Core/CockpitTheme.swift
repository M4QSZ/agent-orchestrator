import SwiftUI

/// Categorías de apariencia en paridad 1:1 con Cockpit Desktop y Android (`CockpitTheme.kt`).
enum ThemeCategory: String, CaseIterable, Identifiable {
    case suite
    case neutral
    case classic
    case warm
    case light

    var id: String { rawValue }

    var title: String {
        switch self {
        case .suite: return "Suite"
        case .neutral: return "Eclipse"
        case .classic: return "Órbita"
        case .warm: return "Solsticio"
        case .light: return "Alba"
        }
    }

    var subtitle: String {
        switch self {
        case .suite: return uiText("App themes", "Temas de las apps")
        case .neutral: return uiText("Black and gray with subtle accents", "Negros y grises con acentos discretos")
        case .classic: return uiText("Blues and purples on dark backgrounds", "Azules y violetas sobre fondos oscuros")
        case .warm: return uiText("Amber, pink and green on dark backgrounds", "Ámbar, rosa y verde sobre fondos oscuros")
        case .light: return uiText("Light backgrounds with ink, blue or lavender accents", "Fondos claros con acentos de tinta, azul o lavanda")
        }
    }
}

struct ThemeSpec: Identifiable, Equatable {
    let id: String
    let name: String
    let shortName: String
    let category: ThemeCategory
    let isDark: Bool
    let tag: String
    var displayTag: String {
        switch tag {
        case "Base B/N": return uiText("B&W base", tag)
        case "Suave 8h+": return uiText("Soft 8h+", tag)
        case "Favorito": return uiText("Favorite", tag)
        case "Cian": return uiText("Cyan", tag)
        case "Clásico": return uiText("Classic", tag)
        case "Vibrante": return uiText("Bright", tag)
        case "Ártico": return uiText("Arctic", tag)
        case "Elegante": return uiText("Elegant", tag)
        case "Anti-fatiga": return uiText("Low strain", tag)
        case "Ámbar": return uiText("Amber", tag)
        case "Claro base": return uiText("Light", tag)
        case "Claro técnico": return uiText("Technical light", tag)
        case "Claro pastel": return uiText("Pastel light", tag)
        default: return tag
        }
    }
    let sidebar: UInt32
    let sidebarBorder: UInt32
    let sidebarAccent: UInt32
    let bg: UInt32
    let card: UInt32
    let secondary: UInt32
    let border: UInt32
    let fg: UInt32
    let muted: UInt32
    let primary: UInt32
    let primaryFg: UInt32
    let ok: UInt32
    let warn: UInt32
    let err: UInt32
    let sel: UInt32
}

/// Sistema dinámico de 23 apariencias + acento monocromo sincronizado con Cockpit Desktop y Android.
enum CockpitTheme {
    static let presets: [ThemeSpec] = [
        ThemeSpec(id: "suite-cockpit", name: "Cockpit", shortName: "Cockpit", category: .suite, isDark: true, tag: "Suite",
                  sidebar: 0x1a1829, sidebarBorder: 0x353052, sidebarAccent: 0x2d2847, bg: 0x221f34, card: 0x2b2740, secondary: 0x35314d, border: 0x4a4469,
                  fg: 0xd0cce2, muted: 0x958fb3, primary: 0xa886e8, primaryFg: 0x181229, ok: 0x15b79d, warn: 0xffc43b, err: 0xf4609e, sel: 0x9956ff),
        ThemeSpec(id: "suite-cluster", name: "Cluster", shortName: "Cluster", category: .suite, isDark: true, tag: "Suite",
                  sidebar: 0x142226, sidebarBorder: 0x29444b, sidebarAccent: 0x213a40, bg: 0x1b2c30, card: 0x23373c, secondary: 0x2c444a, border: 0x3e5c64,
                  fg: 0xcbe0dc, muted: 0x89aba6, primary: 0x52c4b0, primaryFg: 0x0c211e, ok: 0xaed421, warn: 0xffc43b, err: 0xff775c, sel: 0x15aef4),
        ThemeSpec(id: "suite-kepler", name: "Kepler", shortName: "Kepler", category: .suite, isDark: true, tag: "Suite",
                  sidebar: 0x152030, sidebarBorder: 0x2a4060, sidebarAccent: 0x223654, bg: 0x1c293e, card: 0x24344d, secondary: 0x2d405e, border: 0x40587c,
                  fg: 0xcddbeb, muted: 0x8ba3be, primary: 0x5cb3e3, primaryFg: 0x0d1c2e, ok: 0x15b79d, warn: 0xffc43b, err: 0xff775c, sel: 0x4f79ff),
        ThemeSpec(id: "suite-tess", name: "Tess", shortName: "Tess", category: .suite, isDark: true, tag: "Suite",
                  sidebar: 0x24191c, sidebarBorder: 0x4a3339, sidebarAccent: 0x3f2a30, bg: 0x2e2024, card: 0x39282d, secondary: 0x463238, border: 0x5e464d,
                  fg: 0xe0d1cc, muted: 0xae948d, primary: 0xe08f7c, primaryFg: 0x26120e, ok: 0x15b79d, warn: 0xffc43b, err: 0xf4609e, sel: 0xff775c),
        ThemeSpec(id: "suite-obliterate", name: "Obliterate", shortName: "Obliterate", category: .suite, isDark: true, tag: "Suite",
                  sidebar: 0x161720, sidebarBorder: 0x313445, sidebarAccent: 0x2e292b, bg: 0x1e202b, card: 0x272936, secondary: 0x313444, border: 0x464a5e,
                  fg: 0xd4d0c7, muted: 0x9493a1, primary: 0xe0ba60, primaryFg: 0x1c1709, ok: 0x15b79d, warn: 0xffc43b, err: 0xf4609e, sel: 0xffc43b),
        // 1. Neutros (3) — 1:1 exact Desktop presets_catalog.rs
        ThemeSpec(id: "cockpit-graphite", name: "Nadir", shortName: "Nadir", category: .neutral, isDark: true, tag: "Base B/N",
                  sidebar: 0x121215, sidebarBorder: 0x25252d, sidebarAccent: 0x222229, bg: 0x18181c, card: 0x1e1e23, secondary: 0x202026, border: 0x2b2b34,
                  fg: 0xccced6, muted: 0x8a8b98, primary: 0xe8e8ed, primaryFg: 0x16161a, ok: 0x15b79d, warn: 0xffc43b, err: 0xff775c, sel: 0x4f79ff),
        ThemeSpec(id: "obsidian-oled", name: "Umbra", shortName: "Umbra", category: .neutral, isDark: true, tag: "OLED",
                  sidebar: 0x0f1117, sidebarBorder: 0x1d202b, sidebarAccent: 0x171923, bg: 0x161821, card: 0x1f222d, secondary: 0x282c3a, border: 0x3a3f52,
                  fg: 0xc8ccd9, muted: 0x82889b, primary: 0xd0d6eb, primaryFg: 0x11131c, ok: 0x15b79d, warn: 0xffc43b, err: 0xff775c, sel: 0x15aef4),
        ThemeSpec(id: "github-dimmed", name: "Ceres", shortName: "Ceres", category: .neutral, isDark: true, tag: "Suave 8h+",
                  sidebar: 0x181e27, sidebarBorder: 0x2c3647, sidebarAccent: 0x293345, bg: 0x202733, card: 0x283140, secondary: 0x323d50, border: 0x404e66,
                  fg: 0xd2dae8, muted: 0x8a97ad, primary: 0x6b90ff, primaryFg: 0x0b1121, ok: 0x15b79d, warn: 0xffc43b, err: 0xff775c, sel: 0x4f79ff),

        // 2. Clásicos Dev (6) — 1:1 exact Desktop presets_catalog.rs
        ThemeSpec(id: "tokyo-night", name: "Vega", shortName: "Vega", category: .classic, isDark: true, tag: "Favorito",
                  sidebar: 0x161926, sidebarBorder: 0x272d47, sidebarAccent: 0x252c47, bg: 0x1e2233, card: 0x262c42, secondary: 0x2b324e, border: 0x3c456b,
                  fg: 0xd4daf0, muted: 0x8c96b8, primary: 0x7696eb, primaryFg: 0x0d1226, ok: 0x15b79d, warn: 0xffc43b, err: 0xf4609e, sel: 0x4f79ff),
        ThemeSpec(id: "tokyo-storm", name: "Triton", shortName: "Triton", category: .classic, isDark: true, tag: "Cian",
                  sidebar: 0x1b2033, sidebarBorder: 0x313a5c, sidebarAccent: 0x2f3859, bg: 0x232940, card: 0x2c3452, secondary: 0x364064, border: 0x46527d,
                  fg: 0xd4daf0, muted: 0x8f9bc2, primary: 0x58bcf0, primaryFg: 0x0a1a29, ok: 0xaed421, warn: 0xffc43b, err: 0xf4609e, sel: 0x15aef4),
        ThemeSpec(id: "catppuccin-mocha", name: "Lyra", shortName: "Lyra", category: .classic, isDark: true, tag: "Mauve",
                  sidebar: 0x181826, sidebarBorder: 0x2e2e4a, sidebarAccent: 0x2c2a47, bg: 0x202033, card: 0x292940, secondary: 0x32324f, border: 0x454469,
                  fg: 0xd7d5eb, muted: 0x9593b2, primary: 0xc982d4, primaryFg: 0x1a0b1e, ok: 0x15b79d, warn: 0xffc43b, err: 0xf4609e, sel: 0xcd5bd7),
        ThemeSpec(id: "one-dark-pro", name: "Altair", shortName: "Altair", category: .classic, isDark: true, tag: "Clásico",
                  sidebar: 0x1c2028, sidebarBorder: 0x303745, sidebarAccent: 0x303847, bg: 0x242933, card: 0x2d3440, secondary: 0x373f4e, border: 0x475166,
                  fg: 0xd3d8e2, muted: 0x8c95a6, primary: 0x52b4e8, primaryFg: 0x0b1924, ok: 0xaed421, warn: 0xffc43b, err: 0xff775c, sel: 0x15aef4),
        ThemeSpec(id: "dracula", name: "Pulsar", shortName: "Pulsar", category: .classic, isDark: true, tag: "Vibrante",
                  sidebar: 0x1c1d2a, sidebarBorder: 0x353852, sidebarAccent: 0x353554, bg: 0x252738, card: 0x2f3247, secondary: 0x3b3e59, border: 0x4f5375,
                  fg: 0xdad8eb, muted: 0x979cbd, primary: 0xa880eb, primaryFg: 0x150b26, ok: 0x15b79d, warn: 0xffc43b, err: 0xf4609e, sel: 0x9956ff),
        ThemeSpec(id: "nord", name: "Polaris", shortName: "Polaris", category: .classic, isDark: true, tag: "Ártico",
                  sidebar: 0x212733, sidebarBorder: 0x374154, sidebarAccent: 0x343f54, bg: 0x2a3140, card: 0x333c4f, secondary: 0x3d475e, border: 0x4e5b75,
                  fg: 0xd8e0ec, muted: 0x95a2ba, primary: 0x6ac0e8, primaryFg: 0x0d1b26, ok: 0x15b79d, warn: 0xffc43b, err: 0xff775c, sel: 0x4f79ff),

        // 3. Cálidos / Retro (6) — 1:1 exact Desktop presets_catalog_warm.rs
        ThemeSpec(id: "gruvbox-dark", name: "Io", shortName: "Io", category: .warm, isDark: true, tag: "Retro",
                  sidebar: 0x1d1e1f, sidebarBorder: 0x383430, sidebarAccent: 0x36322d, bg: 0x272625, card: 0x32312f, secondary: 0x3d3a36, border: 0x524c45,
                  fg: 0xdcd1b6, muted: 0xa69884, primary: 0xe6bc58, primaryFg: 0x1c1708, ok: 0xaed421, warn: 0xff775c, err: 0xf4609e, sel: 0xffc43b),
        ThemeSpec(id: "kanagawa-wave", name: "Nereida", shortName: "Nereida", category: .warm, isDark: true, tag: "Editorial",
                  sidebar: 0x171822, sidebarBorder: 0x2b2e40, sidebarAccent: 0x2a2d40, bg: 0x20222f, card: 0x292c3c, secondary: 0x313447, border: 0x424661,
                  fg: 0xd6d0bc, muted: 0x9692a8, primary: 0x7c9ceb, primaryFg: 0x101526, ok: 0x15b79d, warn: 0xffc43b, err: 0xff775c, sel: 0x4f79ff),
        ThemeSpec(id: "rose-pine", name: "Rosetta", shortName: "Rosetta", category: .warm, isDark: true, tag: "Elegante",
                  sidebar: 0x181524, sidebarBorder: 0x2e2645, sidebarAccent: 0x2d2440, bg: 0x211d30, card: 0x2a253d, secondary: 0x312a47, border: 0x453b63,
                  fg: 0xdad4e6, muted: 0x9b93b5, primary: 0xe07aa8, primaryFg: 0x1c0814, ok: 0x15b79d, warn: 0xffc43b, err: 0xff775c, sel: 0xcd5bd7),
        ThemeSpec(id: "everforest-dark", name: "Borealis", shortName: "Borealis", category: .warm, isDark: true, tag: "Anti-fatiga",
                  sidebar: 0x1f2629, sidebarBorder: 0x37454a, sidebarAccent: 0x344245, bg: 0x293236, card: 0x333e43, secondary: 0x3e4b50, border: 0x506066,
                  fg: 0xd4cbb6, muted: 0x9ba89f, primary: 0x3ebea8, primaryFg: 0x081e1a, ok: 0xaed421, warn: 0xffc43b, err: 0xff775c, sel: 0x15b79d),
        ThemeSpec(id: "ayu-mirage", name: "Helios", shortName: "Helios", category: .warm, isDark: true, tag: "Ámbar",
                  sidebar: 0x181d28, sidebarBorder: 0x2c354a, sidebarAccent: 0x2b344a, bg: 0x212836, card: 0x2a3245, secondary: 0x323c52, border: 0x43506e,
                  fg: 0xd6d4cc, muted: 0x909bb0, primary: 0xe8be5a, primaryFg: 0x191408, ok: 0x15b79d, warn: 0xff775c, err: 0xf4609e, sel: 0x15aef4),
        ThemeSpec(id: "monokai-pro", name: "Solaris", shortName: "Solaris", category: .warm, isDark: true, tag: "Clásico",
                  sidebar: 0x1f1c21, sidebarBorder: 0x3d3642, sidebarAccent: 0x3d3440, bg: 0x2a262d, card: 0x353039, secondary: 0x423c47, border: 0x564e5c,
                  fg: 0xded9d2, muted: 0xa098a6, primary: 0xe0745e, primaryFg: 0x1e0906, ok: 0xaed421, warn: 0xffc43b, err: 0xf4609e, sel: 0xcd5bd7),

        // 4. Claros (3) — 1:1 exact Desktop presets_catalog_warm.rs
        ThemeSpec(id: "paper-light", name: "Luna", shortName: "Luna", category: .light, isDark: false, tag: "Claro base",
                  sidebar: 0xedf0f6, sidebarBorder: 0xe3e7f2, sidebarAccent: 0xe3e7f6, bg: 0xf5f6fa, card: 0xfcfdfe, secondary: 0xedf0f8, border: 0xd8deec,
                  fg: 0x353845, muted: 0x676d7d, primary: 0x343847, primaryFg: 0xf5f6fa, ok: 0x0e8a75, warn: 0xb57400, err: 0xd94330, sel: 0x3b66f5),
        ThemeSpec(id: "tokyo-day", name: "Atlas", shortName: "Atlas", category: .light, isDark: false, tag: "Claro técnico",
                  sidebar: 0xe6ebf5, sidebarBorder: 0xd4dcef, sidebarAccent: 0xdce4f7, bg: 0xf0f3fa, card: 0xf8f9fd, secondary: 0xe4eaf7, border: 0xc6d0e8,
                  fg: 0x303954, muted: 0x5c688a, primary: 0x456ae0, primaryFg: 0xf8f9fd, ok: 0x0f8a75, warn: 0xb37400, err: 0xd13372, sel: 0x4f79ff),
        ThemeSpec(id: "catppuccin-latte", name: "Nova", shortName: "Nova", category: .light, isDark: false, tag: "Claro pastel",
                  sidebar: 0xede8f6, sidebarBorder: 0xe0d7f3, sidebarAccent: 0xe3daf7, bg: 0xf4f1fa, card: 0xfaf8fd, secondary: 0xebe5f8, border: 0xd3c8ec,
                  fg: 0x3a3452, muted: 0x696185, primary: 0x784ae0, primaryFg: 0xfaf8fd, ok: 0x0f8a75, warn: 0xb57400, err: 0xcf2f74, sel: 0x9956ff),
    ]

    static private(set) var currentSpec: ThemeSpec = presets[0]
    static private(set) var currentId: String = presets[0].id
    static private(set) var monochromeAccent: Bool = false
    static private(set) var glassEnabled: Bool = true
    static private(set) var glassOpacityPct: Int = 55
    static private(set) var isDark: Bool = true
    static private(set) var panelTintBase = Color(hex: 0x1f1c2e)
    static private(set) var glassPanelBorder = Color.white.opacity(0.18)
    static private(set) var glassComposerBorder = Color.white.opacity(0.22)

    static private(set) var bg = Color(hex: 0x0d0d0f)
    static private(set) var sidebarBg = Color(hex: 0x09090b)
    static var drawerBg: Color { sidebarBg }
    static private(set) var dockBg = Color(hex: 0x0d0d0f)
    static private(set) var card = Color(hex: 0x151518)
    static private(set) var popoverBg = Color(hex: 0x0b0b0d)
    static private(set) var elevated = Color(hex: 0x1c1c20)
    static private(set) var hoverBg = Color(hex: 0x29292e)
    static private(set) var activeBg = Color(hex: 0x35353b)
    static private(set) var inputBg = Color(hex: 0x17171a)
    static private(set) var codeBg = Color(hex: 0x0a0a0c)
    static private(set) var border = Color(hex: 0x27272d)
    static private(set) var hairlineStrong = Color(hex: 0x4a4a50)
    static private(set) var userPillBg = Color(hex: 0x2b2b2e)
    static private(set) var userPillBorder = Color(hex: 0x5c5c61)
    static private(set) var primaryBg = Color(hex: 0xfafafa)
    static private(set) var primaryFg = Color(hex: 0x0b0b0d)
    static private(set) var accent = Color(hex: 0xf4f4f6)
    static private(set) var accentTint = Color(hex: 0x1c1c20)
    static private(set) var accentBorder = Color(hex: 0x4a4a50)
    static private(set) var connectedGreen = Color(hex: 0x4ade80)
    static private(set) var greenTint = Color(hex: 0x1d3528)
    static private(set) var workingAmber = Color(hex: 0xfbbf24)
    static private(set) var amberTint = Color(hex: 0x3e331a)
    static private(set) var dangerRed = Color(hex: 0xf87171)
    static private(set) var dangerTint = Color(hex: 0x3e2528)
    static private(set) var ink = Color(hex: 0xf4f4f6)
    static private(set) var muted = Color(hex: 0x8e8e98)
    static private(set) var fieldHint = Color(hex: 0xb6aecf)
    static private(set) var dim = Color(hex: 0x6a6a72)
    static private(set) var inlineCodeBg = Color(hex: 0x2e2e32)
    static private(set) var inlineCodeFg = Color(hex: 0xe4e4e7)
    static private(set) var diffHeader = Color(hex: 0xe4e4e7)

    static func findById(_ id: String?) -> ThemeSpec {
        let clean = (id ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        return presets.first { $0.id.caseInsensitiveCompare(clean) == .orderedSame } ?? presets[0]
    }

    static func blendHex(_ a: UInt32, _ b: UInt32, t: Double) -> UInt32 {
        let k = max(0.0, min(1.0, t))
        let ar = Double((a >> 16) & 0xFF), ag = Double((a >> 8) & 0xFF), ab = Double(a & 0xFF)
        let br = Double((b >> 16) & 0xFF), bgc = Double((b >> 8) & 0xFF), bb = Double(b & 0xFF)
        let r = UInt32(max(0, min(255, Int((ar + (br - ar) * k).rounded()))))
        let g = UInt32(max(0, min(255, Int((ag + (bgc - ag) * k).rounded()))))
        let bl = UInt32(max(0, min(255, Int((ab + (bb - ab) * k).rounded()))))
        return (r << 16) | (g << 8) | bl
    }

    static func apply(id: String?, mono: Bool = false, glass: Bool = glassEnabled, opacityPct: Int = glassOpacityPct) {
        let s = findById(id)
        currentSpec = s
        currentId = s.id
        monochromeAccent = mono
        glassEnabled = glass
        glassOpacityPct = opacityPct <= 0 ? 55 : max(20, min(95, opacityPct))
        isDark = s.isDark

        let liftTarget: UInt32 = s.isDark ? 0xFFFFFF : 0x000000
        let effPrimaryHex: UInt32 = mono ? s.fg : s.primary
        let effPrimaryFgHex: UInt32 = mono
            ? (s.isDark ? s.sidebar : (s.bg == 0xFFFFFF ? 0xFFFFFF : s.card))
            : s.primaryFg

        bg = Color(hex: s.bg)
        sidebarBg = Color(hex: s.sidebar)
        dockBg = Color(hex: s.bg)
        card = Color(hex: s.card)
        popoverBg = Color(hex: s.isDark ? blendHex(s.sidebar, s.bg, t: 0.55) : blendHex(s.card, 0xFFFFFF, t: 0.45))
        elevated = Color(hex: s.secondary)
        hoverBg = Color(hex: blendHex(s.secondary, liftTarget, t: s.isDark ? 0.06 : 0.05))
        activeBg = Color(hex: blendHex(s.secondary, liftTarget, t: s.isDark ? 0.11 : 0.09))
        inputBg = Color(hex: s.isDark ? blendHex(s.bg, s.secondary, t: 0.65) : s.card)
        codeBg = Color(hex: s.isDark ? blendHex(s.sidebar, s.bg, t: 0.30) : blendHex(s.sidebar, s.bg, t: 0.55))
        border = Color(hex: s.border)
        let strongHex = blendHex(s.border, liftTarget, t: s.isDark ? 0.16 : 0.14)
        hairlineStrong = Color(hex: strongHex)
        userPillBg = Color(hex: s.id == "cockpit-graphite" ? 0x1c1c22 : (s.isDark ? blendHex(s.secondary, effPrimaryHex, t: 0.04) : s.secondary))
        userPillBorder = Color(hex: s.isDark ? blendHex(s.border, 0xFFFFFF, t: 0.08) : s.border)
        primaryBg = Color(hex: effPrimaryHex)
        primaryFg = Color(hex: effPrimaryFgHex)

        let isNeutral = s.id == "cockpit-graphite" || s.id == "obsidian-oled" || s.id == "paper-light" || mono
        let accentBaseHex = isNeutral ? s.fg : effPrimaryHex
        accent = Color(hex: accentBaseHex)
        accentTint = Color(hex: isNeutral ? s.secondary : blendHex(s.card, accentBaseHex, t: s.isDark ? 0.14 : 0.10))
        accentBorder = Color(hex: isNeutral ? strongHex : blendHex(s.border, accentBaseHex, t: s.isDark ? 0.38 : 0.34))

        let surfaceTintHex = s.isDark ? blendHex(s.sidebar, s.card, t: 0.50) : blendHex(s.sidebar, 0xFFFFFF, t: 0.28)
        let tintHex = (mono || isNeutral) ? surfaceTintHex : blendHex(surfaceTintHex, effPrimaryHex, t: s.isDark ? 0.07 : 0.05)
        panelTintBase = Color(hex: tintHex)
        if mono || isNeutral {
            glassPanelBorder = s.isDark ? Color.white.opacity(0.18) : Color.black.opacity(0.14)
            glassComposerBorder = s.isDark ? Color(hex: 0xd6d8e3, opacity: 0.22) : Color(hex: 0x18181b, opacity: 0.17)
        } else {
            let rimHex = blendHex(s.isDark ? 0xFFFFFF : s.fg, effPrimaryHex, t: 0.30)
            let compRimHex = blendHex(s.isDark ? 0xFFFFFF : s.fg, effPrimaryHex, t: 0.45)
            glassPanelBorder = Color(hex: rimHex, opacity: s.isDark ? 0.23 : 0.20)
            glassComposerBorder = Color(hex: compRimHex, opacity: s.isDark ? 0.27 : 0.24)
        }

        connectedGreen = Color(hex: s.ok)
        greenTint = Color(hex: blendHex(s.card, s.ok, t: s.isDark ? 0.16 : 0.12))
        workingAmber = Color(hex: s.warn)
        amberTint = Color(hex: blendHex(s.card, s.warn, t: s.isDark ? 0.18 : 0.13))
        dangerRed = Color(hex: s.err)
        dangerTint = Color(hex: blendHex(s.card, s.err, t: s.isDark ? 0.18 : 0.12))

        ink = Color(hex: s.fg)
        muted = Color(hex: s.muted)
        fieldHint = Color(hex: blendHex(s.muted, s.fg, t: 0.25))
        dim = Color(hex: blendHex(s.muted, s.bg, t: s.isDark ? 0.28 : 0.22))
        inlineCodeBg = Color(hex: s.isDark ? blendHex(s.secondary, liftTarget, t: 0.08) : s.secondary)
        inlineCodeFg = Color(hex: s.sel)
        diffHeader = Color(hex: s.sel)
    }
}

/// Logo vectorial oficial de Cockpit (64x64) idéntico a Desktop y Android (`CockpitIcons.kt`).
struct CockpitLogoShape: Shape {
    func path(in rect: CGRect) -> Path {
        let sc = min(rect.width, rect.height) / 64.0
        let ox = rect.minX + (rect.width - 64.0 * sc) / 2.0
        let oy = rect.minY + (rect.height - 64.0 * sc) / 2.0
        func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            CGPoint(x: ox + x * sc, y: oy + y * sc)
        }
        var p = Path()
        p.move(to: pt(8, 8))
        p.addLine(to: pt(44, 8))
        p.addLine(to: pt(56, 20))
        p.addLine(to: pt(20, 20))
        p.addLine(to: pt(20, 36))
        p.addLine(to: pt(8, 24))
        p.closeSubpath()

        p.move(to: pt(56, 56))
        p.addLine(to: pt(20, 56))
        p.addLine(to: pt(8, 44))
        p.addLine(to: pt(44, 44))
        p.addLine(to: pt(44, 28))
        p.addLine(to: pt(56, 40))
        p.closeSubpath()
        return p
    }
}

extension Color {
    /// Inicializa un color SwiftUI desde un entero RGB hexadecimal (`0xRRGGBB`).
    init(hex: UInt32, opacity: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: opacity)
    }
}
