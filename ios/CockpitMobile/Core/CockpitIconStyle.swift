import SwiftUI

/// Paleta semántica compartida "Cockpit Soft Duotone" en paridad 1:1 con Desktop (macOS/Windows/Linux),
/// Cockpit Tasks y Android.
enum CockpitIconPalette {
    static let emerald = Color(hex: 0x10C697)
    static let amber = Color(hex: 0xFF9F0A)
    static let blue = Color(hex: 0x0D7BFF)
    static let coral = Color(hex: 0xFF2958)
    static let violet = Color(hex: 0xA86BF5)
}

/// Íconos vectoriales insignia estilo squircle redondeado con lavado duotone (inactivo)
/// y silueta sólida con recorte negativo (activo).
enum CockpitDuotoneGlyph {
    case folder
    case trash
    case star
    case inbox
    case calendarCheck
}

struct CockpitDuotoneIcon: View {
    let glyph: CockpitDuotoneGlyph
    var size: CGFloat = 15
    var color: Color
    var filled: Bool = false

    var body: some View {
        Canvas { ctx, canvasSize in
            let s = min(canvasSize.width, canvasSize.height) / 24.0
            let dx = (canvasSize.width - 24.0 * s) / 2.0
            let dy = (canvasSize.height - 24.0 * s) / 2.0
            ctx.translateBy(x: dx, y: dy)
            ctx.scaleBy(x: s, y: s)

            let strokeStyle = StrokeStyle(lineWidth: 2.15, lineCap: .round, lineJoin: .round)
            let wash = color.opacity(0.16)

            switch glyph {
            case .folder:
                let body = Path(roundedRect: CGRect(x: 3, y: 4.25, width: 18, height: 15.5), cornerRadius: 5.1)
                if filled {
                    ctx.fill(body, with: .color(color))
                    var cutout = Path()
                    cutout.move(to: CGPoint(x: 12.2, y: 5.5))
                    cutout.addLine(to: CGPoint(x: 17.5, y: 5.5))
                    cutout.addQuadCurve(to: CGPoint(x: 19.6, y: 7.7), control: CGPoint(x: 19.3, y: 5.7))
                    cutout.addLine(to: CGPoint(x: 14.8, y: 7.7))
                    cutout.addQuadCurve(to: CGPoint(x: 12.8, y: 6.4), control: CGPoint(x: 13.6, y: 7.7))
                    cutout.closeSubpath()
                    ctx.blendMode = .destinationOut
                    ctx.fill(cutout, with: .color(.black))
                } else {
                    ctx.fill(body, with: .color(wash))
                    ctx.stroke(body, with: .color(color), style: strokeStyle)
                    var tab = Path()
                    tab.move(to: CGPoint(x: 10.4, y: 4.3))
                    tab.addQuadCurve(to: CGPoint(x: 13.0, y: 6.1), control: CGPoint(x: 12.1, y: 4.3))
                    tab.addQuadCurve(to: CGPoint(x: 15.6, y: 7.85), control: CGPoint(x: 13.8, y: 7.85))
                    tab.addLine(to: CGPoint(x: 20.6, y: 7.85))
                    ctx.stroke(tab, with: .color(color), style: strokeStyle)
                }

            case .trash:
                var cup = Path()
                cup.move(to: CGPoint(x: 4.6, y: 6.8))
                cup.addLine(to: CGPoint(x: 6.0, y: 18.1))
                cup.addQuadCurve(to: CGPoint(x: 9.2, y: 20.9), control: CGPoint(x: 6.3, y: 20.9))
                cup.addLine(to: CGPoint(x: 14.8, y: 20.9))
                cup.addQuadCurve(to: CGPoint(x: 18.0, y: 18.1), control: CGPoint(x: 17.7, y: 20.9))
                cup.addLine(to: CGPoint(x: 19.4, y: 6.8))
                let rim = Path(ellipseIn: CGRect(x: 4.6, y: 4.2, width: 14.8, height: 4.8))
                ctx.fill(cup, with: .color(filled ? color : wash))
                ctx.stroke(cup, with: .color(color), style: strokeStyle)
                if filled {
                    ctx.blendMode = .destinationOut
                    ctx.fill(rim, with: .color(.black))
                    ctx.blendMode = .normal
                }
                ctx.stroke(rim, with: .color(color), style: strokeStyle)

            case .star:
                var p = Path()
                let pts: [(CGFloat, CGFloat)] = [
                    (12, 3.1), (14.7, 8.4), (20.6, 9.3), (16.3, 13.5), (17.3, 19.4),
                    (12, 16.6), (6.7, 19.4), (7.7, 13.5), (3.4, 9.3), (9.3, 8.4)
                ]
                p.move(to: CGPoint(x: pts[0].0, y: pts[0].1))
                for pt in pts.dropFirst() {
                    p.addLine(to: CGPoint(x: pt.0, y: pt.1))
                }
                p.closeSubpath()
                ctx.fill(p, with: .color(filled ? color : wash))
                ctx.stroke(p, with: .color(color), style: strokeStyle)

            case .inbox:
                let box = Path(roundedRect: CGRect(x: 3.5, y: 3.5, width: 17, height: 17), cornerRadius: 5.2)
                var tray = Path()
                tray.move(to: CGPoint(x: 3.5, y: 13.0))
                tray.addLine(to: CGPoint(x: 7.4, y: 13.0))
                tray.addQuadCurve(to: CGPoint(x: 12.0, y: 16.0), control: CGPoint(x: 9.2, y: 16.0))
                tray.addQuadCurve(to: CGPoint(x: 16.6, y: 13.0), control: CGPoint(x: 14.8, y: 16.0))
                tray.addLine(to: CGPoint(x: 20.5, y: 13.0))
                tray.addLine(to: CGPoint(x: 20.5, y: 15.3))
                tray.addQuadCurve(to: CGPoint(x: 15.3, y: 20.5), control: CGPoint(x: 20.5, y: 20.5))
                tray.addLine(to: CGPoint(x: 8.7, y: 20.5))
                tray.addQuadCurve(to: CGPoint(x: 3.5, y: 15.3), control: CGPoint(x: 3.5, y: 20.5))
                tray.closeSubpath()
                ctx.fill(tray, with: .color(filled ? color : wash))
                ctx.stroke(box, with: .color(color), style: strokeStyle)
                if !filled {
                    var line = Path()
                    line.move(to: CGPoint(x: 3.7, y: 13.0))
                    line.addLine(to: CGPoint(x: 7.4, y: 13.0))
                    line.addQuadCurve(to: CGPoint(x: 12.0, y: 16.0), control: CGPoint(x: 9.2, y: 16.0))
                    line.addQuadCurve(to: CGPoint(x: 16.6, y: 13.0), control: CGPoint(x: 14.8, y: 16.0))
                    line.addLine(to: CGPoint(x: 20.3, y: 13.0))
                    ctx.stroke(line, with: .color(color), style: strokeStyle)
                }

            case .calendarCheck:
                let body = Path(roundedRect: CGRect(x: 3.5, y: 4.75, width: 17, height: 16), cornerRadius: 5.0)
                var tabs = Path()
                tabs.move(to: CGPoint(x: 8.5, y: 2.75))
                tabs.addLine(to: CGPoint(x: 8.5, y: 4.95))
                tabs.move(to: CGPoint(x: 15.5, y: 2.75))
                tabs.addLine(to: CGPoint(x: 15.5, y: 4.95))
                ctx.stroke(tabs, with: .color(color), style: strokeStyle)
                ctx.fill(body, with: .color(filled ? color : wash))
                if !filled {
                    ctx.stroke(body, with: .color(color), style: strokeStyle)
                }
                var check = Path()
                check.move(to: CGPoint(x: 8.5, y: 13.1))
                check.addLine(to: CGPoint(x: 10.9, y: 15.5))
                check.addLine(to: CGPoint(x: 15.75, y: 10.4))
                if filled {
                    ctx.blendMode = .destinationOut
                    ctx.stroke(check, with: .color(.black), style: StrokeStyle(lineWidth: 2.4, lineCap: .round, lineJoin: .round))
                } else {
                    ctx.stroke(check, with: .color(color), style: strokeStyle)
                }
            }
        }
        .frame(width: size, height: size)
    }
}
