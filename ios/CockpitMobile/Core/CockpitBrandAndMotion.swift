import SwiftUI

/// Logos vectoriales de marcas IA, acentos por proveedor y micro-animaciones nativas de Cockpit
/// (arco orbital, ondas de pensamiento y ecualizador de 3 barras) en paridad 1:1 con Desktop y Android.
enum CockpitAiBrand: String, Equatable {
    case auto
    case claude
    case openai
    case gemini
    case antigravity
    case copilot
    case opencode
    case deepseek
    case qwen
    case nvidia
    case meta
    case mistral
    case xai
    case openrouter

    static func resolve(provider: String?, model: String? = nil) -> CockpitAiBrand {
        let raw = "\(provider ?? "") \(model ?? "")".trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if raw.isEmpty || raw == "auto" || raw == "automático" || raw == "automatic" {
            return .auto
        }
        if raw.contains("antigravity") { return .antigravity }
        if raw.contains("gemini") || raw.contains("gemma") || raw.contains("google")
            || raw.contains("neon") || raw.contains("hydrogen") || raw.contains("argon")
            || raw.contains("carbon") || raw.contains("helium") || raw.contains("3.8 flash")
            || raw.contains("3.8-flash") {
            return .gemini
        }
        if raw.contains("claude") || raw.contains("anthropic") || raw.contains("opus")
            || raw.contains("sonnet") || raw.contains("haiku") || raw.contains("fable") {
            return .claude
        }
        if raw.contains("copilot") || raw.contains("github-copilot") { return .copilot }
        if raw.contains("deepseek") { return .deepseek }
        if raw.contains("qwen") || raw.contains("qwq") { return .qwen }
        if raw.contains("nvidia") || raw.contains("nemotron") { return .nvidia }
        if raw.contains("meta") || raw.contains("llama") { return .meta }
        if raw.contains("mistral") || raw.contains("codestral") || raw.contains("devstral") || raw.contains("mixtral") {
            return .mistral
        }
        if raw.contains("grok") || raw.contains("xai") || raw.contains("x-ai") { return .xai }
        if raw.contains("openrouter") { return .openrouter }
        if raw.contains("openai") || raw.contains("chatgpt") || raw.contains("codex")
            || raw.contains("gpt") || raw.contains("sol") || raw.contains("luna")
            || raw.contains("astra") || raw.contains("terra")
            || raw.hasPrefix("o1") || raw.hasPrefix("o3") || raw.hasPrefix("o4") {
            return .openai
        }
        if raw.contains("opencode") || raw.contains("zen") || raw.contains("big-pickle")
            || raw.contains("beam") || raw.contains("tidepool") {
            return .opencode
        }
        return .auto
    }

    var accentColor: Color {
        if CockpitTheme.monochromeAccent { return CockpitTheme.ink }
        let dark = CockpitTheme.isDark
        switch self {
        case .claude: return Color(hex: dark ? 0xD97757 : 0xC6613F)
        case .openai: return CockpitTheme.ink
        case .gemini, .antigravity: return Color(hex: dark ? 0x5B95FF : 0x1A73E8)
        case .copilot, .opencode, .xai: return CockpitTheme.ink
        case .deepseek: return Color(hex: dark ? 0x4D6BFE : 0x3B5BDB)
        case .qwen: return Color(hex: dark ? 0x615CED : 0x4F46E5)
        case .nvidia: return Color(hex: dark ? 0x76B900 : 0x5A8F00)
        case .meta: return Color(hex: dark ? 0x1877F2 : 0x0668E1)
        case .mistral: return Color(hex: dark ? 0xFA520F : 0xD94308)
        case .openrouter: return CockpitTheme.muted
        case .auto: return CockpitTheme.accent
        }
    }
}

struct CockpitBrandLogo: View {
    let brand: CockpitAiBrand
    var size: CGFloat = 14
    var tintOverride: Color? = nil

    var body: some View {
        let mono = CockpitTheme.monochromeAccent || tintOverride != nil
        let color = tintOverride ?? brand.accentColor
        Canvas { ctx, canvasSize in
            let s = min(canvasSize.width, canvasSize.height) / 24.0
            let dx = (canvasSize.width - 24.0 * s) / 2.0
            let dy = (canvasSize.height - 24.0 * s) / 2.0
            ctx.translateBy(x: dx, y: dy)
            ctx.scaleBy(x: s, y: s)

            let stroke = StrokeStyle(lineWidth: 1.95, lineCap: .round, lineJoin: .round)

            switch brand {
            case .claude:
                for i in 0..<12 {
                    let deg = Double(i) * 30.0 - 12.0
                    let rad = deg * .pi / 180.0
                    let inner: Double = (i % 2 == 0) ? 2.2 : 2.8
                    let outer: Double = (i % 3 == 0) ? 9.8 : ((i % 2 == 0) ? 8.4 : 7.4)
                    var ray = Path()
                    ray.move(to: CGPoint(x: 12.0 + cos(rad) * inner, y: 12.0 + sin(rad) * inner))
                    ray.addLine(to: CGPoint(x: 12.0 + cos(rad) * outer, y: 12.0 + sin(rad) * outer))
                    ctx.stroke(ray, with: .color(color), style: stroke)
                }
                ctx.fill(Path(ellipseIn: CGRect(x: 9.7, y: 9.7, width: 4.6, height: 4.6)), with: .color(color))

            case .openai:
                let petalStroke = StrokeStyle(lineWidth: 1.65, lineCap: .round, lineJoin: .round)
                for i in 0..<6 {
                    var sub = ctx
                    sub.translateBy(x: 12, y: 12)
                    sub.rotate(by: .degrees(Double(i) * 60.0))
                    sub.translateBy(x: -12, y: -12)
                    var p = Path()
                    p.move(to: CGPoint(x: 12, y: 8.2))
                    p.addLine(to: CGPoint(x: 15.4, y: 6.2))
                    p.addCurve(to: CGPoint(x: 18.6, y: 10.3), control1: CGPoint(x: 17.9, y: 4.8), control2: CGPoint(x: 20.4, y: 7.6))
                    p.addLine(to: CGPoint(x: 15.3, y: 12.2))
                    sub.stroke(p, with: .color(color), style: petalStroke)
                }

            case .gemini:
                var star = Path()
                star.move(to: CGPoint(x: 12, y: 1.8))
                star.addCurve(to: CGPoint(x: 22.2, y: 12), control1: CGPoint(x: 12.6, y: 8.2), control2: CGPoint(x: 15.8, y: 11.4))
                star.addCurve(to: CGPoint(x: 12, y: 22.2), control1: CGPoint(x: 15.8, y: 12.6), control2: CGPoint(x: 12.6, y: 15.8))
                star.addCurve(to: CGPoint(x: 1.8, y: 12), control1: CGPoint(x: 11.4, y: 15.8), control2: CGPoint(x: 8.2, y: 12.6))
                star.addCurve(to: CGPoint(x: 12, y: 1.8), control1: CGPoint(x: 8.2, y: 11.4), control2: CGPoint(x: 11.4, y: 8.2))
                star.closeSubpath()
                if mono {
                    ctx.fill(star, with: .color(color))
                } else {
                    let grad = Gradient(colors: [
                        Color(hex: 0xEA4335),
                        Color(hex: 0xFBBC04),
                        Color(hex: 0x34A853),
                        Color(hex: 0x4285F4),
                    ])
                    ctx.fill(star, with: .linearGradient(grad, startPoint: CGPoint(x: 2, y: 2), endPoint: CGPoint(x: 22, y: 22)))
                }

            case .antigravity:
                var ribbon = Path()
                ribbon.move(to: CGPoint(x: 4.2, y: 19.6))
                ribbon.addCurve(to: CGPoint(x: 12.0, y: 4.2), control1: CGPoint(x: 7.4, y: 11.0), control2: CGPoint(x: 9.6, y: 4.2))
                ribbon.addCurve(to: CGPoint(x: 19.8, y: 19.6), control1: CGPoint(x: 14.4, y: 4.2), control2: CGPoint(x: 16.6, y: 11.0))
                ribbon.addCurve(to: CGPoint(x: 12.0, y: 15.6), control1: CGPoint(x: 16.6, y: 17.0), control2: CGPoint(x: 14.3, y: 15.6))
                ribbon.addCurve(to: CGPoint(x: 4.2, y: 19.6), control1: CGPoint(x: 9.7, y: 15.6), control2: CGPoint(x: 7.4, y: 17.0))
                ribbon.closeSubpath()
                if mono {
                    ctx.fill(ribbon, with: .color(color))
                } else {
                    let grad = Gradient(colors: [
                        Color(hex: 0x4285F4),
                        Color(hex: 0x34A853),
                        Color(hex: 0xFBBC04),
                        Color(hex: 0xEA4335),
                    ])
                    ctx.fill(ribbon, with: .linearGradient(grad, startPoint: CGPoint(x: 4, y: 4), endPoint: CGPoint(x: 20, y: 20)))
                }

            case .copilot:
                let box = Path(roundedRect: CGRect(x: 3.5, y: 7.2, width: 17, height: 10.6), cornerRadius: 4.2)
                ctx.stroke(box, with: .color(color), style: stroke)
                var eyes = Path()
                eyes.move(to: CGPoint(x: 9.2, y: 11.0))
                eyes.addLine(to: CGPoint(x: 9.2, y: 14.2))
                eyes.move(to: CGPoint(x: 14.8, y: 11.0))
                eyes.addLine(to: CGPoint(x: 14.8, y: 14.2))
                ctx.stroke(eyes, with: .color(color), style: stroke)
                var band = Path()
                band.addArc(center: CGPoint(x: 12, y: 7.2), radius: 5.2, startAngle: .degrees(180), endAngle: .degrees(0), clockwise: false)
                ctx.stroke(band, with: .color(color), style: stroke)

            case .opencode:
                ctx.stroke(Path(roundedRect: CGRect(x: 4, y: 4, width: 16, height: 16), cornerRadius: 4.2), with: .color(color), style: stroke)
                ctx.fill(Path(roundedRect: CGRect(x: 8.5, y: 8.5, width: 7, height: 7), cornerRadius: 1.8), with: .color(color))

            case .deepseek:
                var wave = Path()
                wave.move(to: CGPoint(x: 3.5, y: 13.5))
                wave.addCurve(to: CGPoint(x: 19.5, y: 11.5), control1: CGPoint(x: 6.5, y: 6.0), control2: CGPoint(x: 14.5, y: 5.5))
                wave.addCurve(to: CGPoint(x: 4.8, y: 15.6), control1: CGPoint(x: 17.5, y: 17.5), control2: CGPoint(x: 9.0, y: 19.2))
                wave.closeSubpath()
                ctx.stroke(wave, with: .color(color), style: stroke)
                ctx.fill(Path(ellipseIn: CGRect(x: 13.0, y: 9.7, width: 3.0, height: 3.0)), with: .color(color))

            case .qwen:
                var hex = Path()
                for i in 0..<6 {
                    let a = (Double(i) * 60.0 - 30.0) * .pi / 180.0
                    let pt = CGPoint(x: 12.0 + cos(a) * 8.5, y: 12.0 + sin(a) * 8.5)
                    if i == 0 { hex.move(to: pt) } else { hex.addLine(to: pt) }
                }
                hex.closeSubpath()
                ctx.stroke(hex, with: .color(color), style: stroke)
                ctx.fill(Path(ellipseIn: CGRect(x: 9.2, y: 9.2, width: 5.6, height: 5.6)), with: .color(color))

            case .nvidia:
                var outer = Path()
                outer.addArc(center: CGPoint(x: 12, y: 12), radius: 7.6, startAngle: .degrees(195), endAngle: .degrees(345), clockwise: false)
                ctx.stroke(outer, with: .color(color), style: stroke)
                var inner = Path()
                inner.addArc(center: CGPoint(x: 12, y: 12), radius: 4.8, startAngle: .degrees(15), endAngle: .degrees(180), clockwise: false)
                ctx.stroke(inner, with: .color(color), style: stroke)
                ctx.fill(Path(ellipseIn: CGRect(x: 10, y: 10, width: 4, height: 4)), with: .color(color))

            case .meta:
                var inf = Path()
                inf.move(to: CGPoint(x: 12, y: 12))
                inf.addCurve(to: CGPoint(x: 3.8, y: 12.2), control1: CGPoint(x: 9.0, y: 7.2), control2: CGPoint(x: 3.8, y: 7.6))
                inf.addCurve(to: CGPoint(x: 12, y: 12), control1: CGPoint(x: 3.8, y: 16.6), control2: CGPoint(x: 8.8, y: 16.8))
                inf.addCurve(to: CGPoint(x: 20.2, y: 12.2), control1: CGPoint(x: 15.2, y: 7.2), control2: CGPoint(x: 20.2, y: 7.6))
                inf.addCurve(to: CGPoint(x: 12, y: 12), control1: CGPoint(x: 20.2, y: 16.6), control2: CGPoint(x: 15.0, y: 16.8))
                ctx.stroke(inf, with: .color(color), style: stroke)

            case .mistral:
                ctx.fill(Path(CGRect(x: 3.5, y: 5, width: 4, height: 14)), with: .color(color))
                ctx.fill(Path(CGRect(x: 16.5, y: 5, width: 4, height: 14)), with: .color(color))
                ctx.fill(Path(CGRect(x: 7.5, y: 8.5, width: 3.7, height: 4)), with: .color(color))
                ctx.fill(Path(CGRect(x: 12.8, y: 8.5, width: 3.7, height: 4)), with: .color(color))
                ctx.fill(Path(CGRect(x: 10.0, y: 12.5, width: 4.0, height: 3.7)), with: .color(color))

            case .xai:
                var x = Path()
                x.move(to: CGPoint(x: 5.5, y: 18.5))
                x.addLine(to: CGPoint(x: 18.5, y: 5.5))
                x.move(to: CGPoint(x: 6.0, y: 6.0))
                x.addLine(to: CGPoint(x: 11.2, y: 11.2))
                x.move(to: CGPoint(x: 13.2, y: 13.2))
                x.addLine(to: CGPoint(x: 18.2, y: 18.2))
                ctx.stroke(x, with: .color(color), style: StrokeStyle(lineWidth: 2.15, lineCap: .round))

            case .openrouter:
                var lines = Path()
                lines.move(to: CGPoint(x: 4, y: 12))
                lines.addLine(to: CGPoint(x: 11, y: 12))
                lines.addLine(to: CGPoint(x: 18.5, y: 7))
                lines.move(to: CGPoint(x: 11, y: 12))
                lines.addLine(to: CGPoint(x: 18.5, y: 17))
                ctx.stroke(lines, with: .color(color), style: stroke)
                ctx.fill(Path(ellipseIn: CGRect(x: 2.8, y: 10.3, width: 3.4, height: 3.4)), with: .color(color))
                ctx.fill(Path(ellipseIn: CGRect(x: 17.3, y: 5.3, width: 3.4, height: 3.4)), with: .color(color))
                ctx.fill(Path(ellipseIn: CGRect(x: 17.3, y: 15.3, width: 3.4, height: 3.4)), with: .color(color))

            case .auto:
                var big = Path()
                big.move(to: CGPoint(x: 10.2, y: 3.2))
                big.addQuadCurve(to: CGPoint(x: 17.2, y: 11.0), control: CGPoint(x: 11.1, y: 10.1))
                big.addQuadCurve(to: CGPoint(x: 10.2, y: 18.8), control: CGPoint(x: 11.1, y: 11.9))
                big.addQuadCurve(to: CGPoint(x: 3.2, y: 11.0), control: CGPoint(x: 9.3, y: 11.9))
                big.addQuadCurve(to: CGPoint(x: 10.2, y: 3.2), control: CGPoint(x: 9.3, y: 10.1))
                big.closeSubpath()
                ctx.fill(big, with: .color(color))
                var small = Path()
                small.move(to: CGPoint(x: 18.0, y: 14.2))
                small.addQuadCurve(to: CGPoint(x: 20.8, y: 17.4), control: CGPoint(x: 18.4, y: 17.0))
                small.addQuadCurve(to: CGPoint(x: 18.0, y: 20.6), control: CGPoint(x: 18.4, y: 17.8))
                small.addQuadCurve(to: CGPoint(x: 15.2, y: 17.4), control: CGPoint(x: 17.6, y: 17.8))
                small.addQuadCurve(to: CGPoint(x: 18.0, y: 14.2), control: CGPoint(x: 17.6, y: 17.0))
                small.closeSubpath()
                ctx.fill(small, with: .color(color))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Arco orbital continuo de Cockpit (paridad con `usage_ring::orbital_arc`).
struct CockpitOrbitalSpinner: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var size: CGFloat = 15
    var color: Color = CockpitTheme.accent

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 24.0, paused: reduceMotion)) { ctx in
            let t = reduceMotion ? 0.15 : (ctx.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.15) / 1.15)
            let startDeg = t * 360.0 - 90.0
            let sweepDeg = 105.0 + 35.0 * sin(t * 2.0 * .pi)
            Canvas { g, sz in
                let side = min(sz.width, sz.height)
                let lw = max(1.6, min(2.8, side * 0.125))
                let r = (side - lw) / 2.0
                let center = CGPoint(x: sz.width / 2.0, y: sz.height / 2.0)
                let track = Path(ellipseIn: CGRect(x: center.x - r, y: center.y - r, width: r * 2, height: r * 2))
                g.stroke(track, with: .color(color.opacity(0.18)), style: StrokeStyle(lineWidth: lw))
                var arc = Path()
                arc.addArc(center: center, radius: r, startAngle: .degrees(startDeg), endAngle: .degrees(startDeg + sweepDeg), clockwise: false)
                g.stroke(arc, with: .color(color), style: StrokeStyle(lineWidth: lw, lineCap: .round))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Ondas concéntricas de pensamiento (paridad con `usage_ring::thinking_ripple`).
struct CockpitThinkingRipple: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var size: CGFloat = 15
    var color: Color = CockpitTheme.accent

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 20.0, paused: reduceMotion)) { ctx in
            let phase = reduceMotion ? 0.35 : (ctx.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.6) / 1.6)
            Canvas { g, sz in
                let side = min(sz.width, sz.height)
                let center = CGPoint(x: sz.width / 2.0, y: sz.height / 2.0)
                let maxR = side * 0.45
                let lw = max(1.1, min(2.0, side * 0.09))
                for i in 0..<2 {
                    let t = (phase + Double(i) * 0.5).truncatingRemainder(dividingBy: 1.0)
                    let r = maxR * (0.28 + 0.72 * t)
                    let ring = Path(ellipseIn: CGRect(x: center.x - r, y: center.y - r, width: r * 2, height: r * 2))
                    g.stroke(ring, with: .color(color.opacity((1.0 - t) * 0.72)), style: StrokeStyle(lineWidth: lw))
                }
                let coreR = maxR * 0.30
                let core = Path(ellipseIn: CGRect(x: center.x - coreR, y: center.y - coreR, width: coreR * 2, height: coreR * 2))
                g.fill(core, with: .color(color.opacity(0.88)))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Ecualizador de 3 barras animado (paridad con `usage_ring::sidebar_eq_bars`).
struct CockpitEqBars: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var color: Color = CockpitTheme.accent
    var size: CGSize = CGSize(width: 13, height: 12)

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 20.0, paused: reduceMotion)) { ctx in
            let phase = reduceMotion ? 0.0 : (ctx.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.1) / 1.1)
            Canvas { g, sz in
                let barW = max(1.8, min(3.2, sz.width / 5.2))
                let gap = max(1.2, (sz.width - barW * 3.0) / 2.0)
                let midY = sz.height / 2.0
                for i in 0..<3 {
                    let wave: Double = reduceMotion ? [0.45, 0.85, 0.60][i] : (0.5 + 0.5 * sin((phase + Double(i) * 0.33) * 2.0 * .pi))
                    let h = sz.height * (0.30 + 0.65 * wave)
                    let x = CGFloat(i) * (barW + gap)
                    let rect = CGRect(x: x, y: midY - h / 2.0, width: barW, height: h)
                    g.fill(Path(roundedRect: rect, cornerRadius: barW / 2.0), with: .color(color.opacity(0.45 + 0.55 * wave)))
                }
            }
        }
        .frame(width: size.width, height: size.height)
        .accessibilityHidden(true)
    }
}
