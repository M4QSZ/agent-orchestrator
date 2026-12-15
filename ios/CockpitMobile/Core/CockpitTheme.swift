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
        // 1. Neutros (3)
        ThemeSpec(id: "cockpit-graphite", name: "Nadir", shortName: "Nadir", category: .neutral, isDark: true, tag: "Base B/N",
                  sidebar: 0x09090b, sidebarBorder: 0x1f1f24, sidebarAccent: 0x1c1c20, bg: 0x0d0d0f, card: 0x151518, secondary: 0x1c1c20, border: 0x27272d,
                  fg: 0xf4f4f6, muted: 0x8e8e98, primary: 0xfafafa, primaryFg: 0x0b0b0d, ok: 0x4ade80, warn: 0xfbbf24, err: 0xf87171, sel: 0xe4e4e7),
        ThemeSpec(id: "obsidian-oled", name: "Umbra", shortName: "Umbra", category: .neutral, isDark: true, tag: "OLED",
                  sidebar: 0x000000, sidebarBorder: 0x1a1a1f, sidebarAccent: 0x141418, bg: 0x000000, card: 0x0c0c0e, secondary: 0x16161a, border: 0x24242a,
                  fg: 0xffffff, muted: 0x888892, primary: 0xffffff, primaryFg: 0x000000, ok: 0x4ade80, warn: 0xfbbf24, err: 0xf87171, sel: 0xe4e4e7),
        ThemeSpec(id: "github-dimmed", name: "Ceres", shortName: "Ceres", category: .neutral, isDark: true, tag: "Suave 8h+",
                  sidebar: 0x1c2128, sidebarBorder: 0x2d333b, sidebarAccent: 0x2b313a, bg: 0x22272e, card: 0x272d36, secondary: 0x2d333b, border: 0x3d444d,
                  fg: 0xcdd9e5, muted: 0x8b949e, primary: 0x539bf5, primaryFg: 0x0d1117, ok: 0x57ab5a, warn: 0xc69026, err: 0xe5534b, sel: 0x539bf5),

        // 2. Clásicos Dev (6)
        ThemeSpec(id: "tokyo-night", name: "Vega", shortName: "Vega", category: .classic, isDark: true, tag: "Favorito",
                  sidebar: 0x16161e, sidebarBorder: 0x25293b, sidebarAccent: 0x23283d, bg: 0x1a1b26, card: 0x1f2335, secondary: 0x24283b, border: 0x323850,
                  fg: 0xc0caf5, muted: 0x828bb8, primary: 0x7aa2f7, primaryFg: 0x131520, ok: 0x9ece6a, warn: 0xe0af68, err: 0xf7768e, sel: 0x7aa2f7),
        ThemeSpec(id: "tokyo-storm", name: "Triton", shortName: "Triton", category: .classic, isDark: true, tag: "Cian",
                  sidebar: 0x1f2335, sidebarBorder: 0x323954, sidebarAccent: 0x2c324a, bg: 0x24283b, card: 0x292e42, secondary: 0x313750, border: 0x3e4666,
                  fg: 0xc0caf5, muted: 0x8d98c0, primary: 0x7dcfff, primaryFg: 0x161926, ok: 0x9ece6a, warn: 0xe0af68, err: 0xf7768e, sel: 0x7aa2f7),
        ThemeSpec(id: "catppuccin-mocha", name: "Lyra", shortName: "Lyra", category: .classic, isDark: true, tag: "Mauve",
                  sidebar: 0x181825, sidebarBorder: 0x2b2c3d, sidebarAccent: 0x28283b, bg: 0x1e1e2e, card: 0x242436, secondary: 0x2c2c40, border: 0x3b3d52,
                  fg: 0xcdd6f4, muted: 0x9399b2, primary: 0xcba6f7, primaryFg: 0x181825, ok: 0xa6e3a1, warn: 0xf9e2af, err: 0xf38ba8, sel: 0x89b4fa),
        ThemeSpec(id: "one-dark-pro", name: "Altair", shortName: "Altair", category: .classic, isDark: true, tag: "Clásico",
                  sidebar: 0x21252b, sidebarBorder: 0x30353f, sidebarAccent: 0x2c313a, bg: 0x282c34, card: 0x2d323b, secondary: 0x333842, border: 0x3e4451,
                  fg: 0xdcdfe4, muted: 0x8a919e, primary: 0x61afef, primaryFg: 0x1b1e24, ok: 0x98c379, warn: 0xe5c07b, err: 0xe06c75, sel: 0x61afef),
        ThemeSpec(id: "dracula", name: "Pulsar", shortName: "Pulsar", category: .classic, isDark: true, tag: "Vibrante",
                  sidebar: 0x21222c, sidebarBorder: 0x363848, sidebarAccent: 0x323446, bg: 0x282a36, card: 0x2e3140, secondary: 0x373a4c, border: 0x484c63,
                  fg: 0xf8f8f2, muted: 0x9aa4c4, primary: 0xbd93f9, primaryFg: 0x1b1c24, ok: 0x50fa7b, warn: 0xf1fa8c, err: 0xff6e6e, sel: 0xbd93f9),
        ThemeSpec(id: "nord", name: "Polaris", shortName: "Polaris", category: .classic, isDark: true, tag: "Ártico",
                  sidebar: 0x242933, sidebarBorder: 0x38404f, sidebarAccent: 0x343b49, bg: 0x2e3440, card: 0x353c4a, secondary: 0x3b4252, border: 0x495266,
                  fg: 0xeceff4, muted: 0x9aa6bc, primary: 0x88c0d0, primaryFg: 0x1d222b, ok: 0xa3be8c, warn: 0xebcb8b, err: 0xd06f79, sel: 0x81a1c1),

        // 3. Cálidos / Retro (6)
        ThemeSpec(id: "gruvbox-dark", name: "Io", shortName: "Io", category: .warm, isDark: true, tag: "Retro",
                  sidebar: 0x1d2021, sidebarBorder: 0x383533, sidebarAccent: 0x32302f, bg: 0x282828, card: 0x302e2d, secondary: 0x3c3836, border: 0x4d4743,
                  fg: 0xebdbb2, muted: 0xa89984, primary: 0xfabd2f, primaryFg: 0x1d2021, ok: 0xb8bb26, warn: 0xfe8019, err: 0xfb4934, sel: 0x83a598),
        ThemeSpec(id: "kanagawa-wave", name: "Nereida", shortName: "Nereida", category: .warm, isDark: true, tag: "Editorial",
                  sidebar: 0x16161d, sidebarBorder: 0x2a2a37, sidebarAccent: 0x262633, bg: 0x1f1f28, card: 0x252531, secondary: 0x2d2d3b, border: 0x3b3b4d,
                  fg: 0xdcd7ba, muted: 0x9893a8, primary: 0x7e9cd8, primaryFg: 0x16161d, ok: 0x98bb6c, warn: 0xe6c384, err: 0xff5d62, sel: 0x7e9cd8),
        ThemeSpec(id: "rose-pine", name: "Rosetta", shortName: "Rosetta", category: .warm, isDark: true, tag: "Elegante",
                  sidebar: 0x14121f, sidebarBorder: 0x29263b, sidebarAccent: 0x252236, bg: 0x191724, card: 0x1f1d2e, secondary: 0x26233a, border: 0x373352,
                  fg: 0xe0def4, muted: 0x9591b0, primary: 0xebbcba, primaryFg: 0x191724, ok: 0x9ccfd8, warn: 0xf6c177, err: 0xeb6f92, sel: 0xc4a7e7),
        ThemeSpec(id: "everforest-dark", name: "Borealis", shortName: "Borealis", category: .warm, isDark: true, tag: "Anti-fatiga",
                  sidebar: 0x232a2e, sidebarBorder: 0x394348, sidebarAccent: 0x333d42, bg: 0x2d353b, card: 0x333d43, secondary: 0x3b464d, border: 0x4b565c,
                  fg: 0xd3c6aa, muted: 0x9ea9a0, primary: 0x7fbbb3, primaryFg: 0x1e2326, ok: 0xa7c080, warn: 0xdbbc7f, err: 0xe67e80, sel: 0x7fbbb3),
        ThemeSpec(id: "ayu-mirage", name: "Helios", shortName: "Helios", category: .warm, isDark: true, tag: "Ámbar",
                  sidebar: 0x171b24, sidebarBorder: 0x293040, sidebarAccent: 0x242b3a, bg: 0x1f2430, card: 0x242a38, secondary: 0x2c3344, border: 0x394257,
                  fg: 0xd8d6ce, muted: 0x8c96ab, primary: 0xffcc66, primaryFg: 0x171b24, ok: 0x87d96c, warn: 0xffad66, err: 0xf28779, sel: 0x73d0ff),
        ThemeSpec(id: "monokai-pro", name: "Solaris", shortName: "Solaris", category: .warm, isDark: true, tag: "Clásico",
                  sidebar: 0x221f22, sidebarBorder: 0x383439, sidebarAccent: 0x353136, bg: 0x2d2a2e, card: 0x333035, secondary: 0x3d393f, border: 0x4d484f,
                  fg: 0xfcfcfa, muted: 0x9e9a9f, primary: 0xffd866, primaryFg: 0x221f22, ok: 0xa9dc76, warn: 0xfc9867, err: 0xff6188, sel: 0xab9df2),

        // 4. Claros (3)
        ThemeSpec(id: "paper-light", name: "Luna", shortName: "Luna", category: .light, isDark: false, tag: "Claro base",
                  sidebar: 0xf3f4f6, sidebarBorder: 0xe2e5ec, sidebarAccent: 0xe5e7ee, bg: 0xffffff, card: 0xf8f9fb, secondary: 0xeff1f5, border: 0xd5dae4,
                  fg: 0x18181b, muted: 0x5a6170, primary: 0x18181b, primaryFg: 0xffffff, ok: 0x15803d, warn: 0xb45309, err: 0xdc2626, sel: 0x2563eb),
        ThemeSpec(id: "tokyo-day", name: "Atlas", shortName: "Atlas", category: .light, isDark: false, tag: "Claro técnico",
                  sidebar: 0xd5d6db, sidebarBorder: 0xb5bad0, sidebarAccent: 0xc6cada, bg: 0xe1e2e7, card: 0xf2f3f7, secondary: 0xd6d9e4, border: 0xb0b6cc,
                  fg: 0x293252, muted: 0x4f5c87, primary: 0x246bd1, primaryFg: 0xffffff, ok: 0x2d6a62, warn: 0x8c6122, err: 0xc64343, sel: 0x246bd1),
        ThemeSpec(id: "catppuccin-latte", name: "Nova", shortName: "Nova", category: .light, isDark: false, tag: "Claro pastel",
                  sidebar: 0xe6e9ef, sidebarBorder: 0xcbd0de, sidebarAccent: 0xdce0e8, bg: 0xeff1f5, card: 0xf8f9fc, secondary: 0xe4e7ef, border: 0xc2c8d6,
                  fg: 0x4c4f69, muted: 0x62667d, primary: 0x8839ef, primaryFg: 0xffffff, ok: 0x2e8b22, warn: 0xb56d0b, err: 0xd20f39, sel: 0x1e66f5),
    ]

    static private(set) var currentSpec: ThemeSpec = presets[0]
    static private(set) var currentId: String = presets[0].id
    static private(set) var monochromeAccent: Bool = false
    static private(set) var isDark: Bool = true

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

    static func apply(id: String?, mono: Bool = false) {
        let s = findById(id)
        currentSpec = s
        currentId = s.id
        monochromeAccent = mono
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
        userPillBg = Color(hex: s.isDark ? blendHex(s.card, effPrimaryHex, t: 0.10) : blendHex(s.secondary, effPrimaryHex, t: 0.10))
        userPillBorder = Color(hex: blendHex(s.border, effPrimaryHex, t: 0.25))
        primaryBg = Color(hex: effPrimaryHex)
        primaryFg = Color(hex: effPrimaryFgHex)

        let isNeutral = s.id == "cockpit-graphite" || s.id == "obsidian-oled" || s.id == "paper-light" || mono
        let accentBaseHex = isNeutral ? s.fg : effPrimaryHex
        accent = Color(hex: accentBaseHex)
        accentTint = Color(hex: isNeutral ? s.secondary : blendHex(s.card, accentBaseHex, t: s.isDark ? 0.14 : 0.10))
        accentBorder = Color(hex: isNeutral ? strongHex : blendHex(s.border, accentBaseHex, t: s.isDark ? 0.38 : 0.34))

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
