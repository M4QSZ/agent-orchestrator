import SwiftUI

/// Rol semántico de ícono en iOS: resuelve colores 100% reactivos a `CockpitTheme`
/// (todos los 18 presets + modo Claro/Oscuro + Monocromo), en paridad 1:1 con Desktop y Android.
enum CockpitIconRole {
    case neutral
    case folder
    case todo
    case star
    case inbox
    case trash
}

enum CockpitIconStyle {
    static func color(for role: CockpitIconRole, active: Bool) -> Color {
        if !active {
            return CockpitTheme.muted
        }
        if CockpitTheme.monochromeAccent {
            return CockpitTheme.ink
        }
        switch role {
        case .neutral: return CockpitTheme.ink
        case .folder: return CockpitTheme.primaryBg
        case .todo: return CockpitTheme.connectedGreen
        case .star: return CockpitTheme.workingAmber
        case .inbox: return CockpitTheme.accent
        case .trash: return CockpitTheme.dangerRed
        }
    }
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

            let strokeStyle = StrokeStyle(lineWidth: 1.95, lineCap: .round, lineJoin: .round)
            let wash = color.opacity(0.15)

            switch glyph {
            case .folder:
                var folder = Path()
                folder.move(to: CGPoint(x: 3, y: 7.5))
                folder.addQuadCurve(to: CGPoint(x: 6.5, y: 4), control: CGPoint(x: 3, y: 4))
                folder.addLine(to: CGPoint(x: 9.4, y: 4))
                folder.addQuadCurve(to: CGPoint(x: 11.7, y: 5.3), control: CGPoint(x: 11.0, y: 4))
                folder.addLine(to: CGPoint(x: 12.3, y: 6.2))
                folder.addQuadCurve(to: CGPoint(x: 13.6, y: 6.95), control: CGPoint(x: 12.8, y: 6.95))
                folder.addLine(to: CGPoint(x: 17.5, y: 6.95))
                folder.addQuadCurve(to: CGPoint(x: 21, y: 10.45), control: CGPoint(x: 21, y: 6.95))
                folder.addLine(to: CGPoint(x: 21, y: 16.5))
                folder.addQuadCurve(to: CGPoint(x: 17.5, y: 20), control: CGPoint(x: 21, y: 20))
                folder.addLine(to: CGPoint(x: 6.5, y: 20))
                folder.addQuadCurve(to: CGPoint(x: 3, y: 16.5), control: CGPoint(x: 3, y: 20))
                folder.closeSubpath()

                if filled {
                    ctx.fill(folder, with: .color(color))
                    var flap = Path()
                    flap.move(to: CGPoint(x: 5.8, y: 10.6))
                    flap.addLine(to: CGPoint(x: 18.2, y: 10.6))
                    ctx.blendMode = .destinationOut
                    ctx.stroke(flap, with: .color(.black), style: StrokeStyle(lineWidth: 1.9, lineCap: .round))
                } else {
                    ctx.fill(folder, with: .color(wash))
                    ctx.stroke(folder, with: .color(color), style: strokeStyle)
                }

            case .trash:
                var lid = Path()
                lid.move(to: CGPoint(x: 4.2, y: 6.8))
                lid.addLine(to: CGPoint(x: 19.8, y: 6.8))
                lid.move(to: CGPoint(x: 9.2, y: 6.8))
                lid.addLine(to: CGPoint(x: 9.2, y: 5.1))
                lid.addQuadCurve(to: CGPoint(x: 11.1, y: 3.2), control: CGPoint(x: 9.2, y: 3.2))
                lid.addLine(to: CGPoint(x: 12.9, y: 3.2))
                lid.addQuadCurve(to: CGPoint(x: 14.8, y: 5.1), control: CGPoint(x: 14.8, y: 3.2))
                lid.addLine(to: CGPoint(x: 14.8, y: 6.8))
                ctx.stroke(lid, with: .color(color), style: strokeStyle)

                var body = Path()
                body.move(to: CGPoint(x: 5.7, y: 6.8))
                body.addLine(to: CGPoint(x: 6.8, y: 17.7))
                body.addQuadCurve(to: CGPoint(x: 10.0, y: 20.55), control: CGPoint(x: 7.1, y: 20.55))
                body.addLine(to: CGPoint(x: 14.0, y: 20.55))
                body.addQuadCurve(to: CGPoint(x: 17.2, y: 17.7), control: CGPoint(x: 16.9, y: 20.55))
                body.addLine(to: CGPoint(x: 18.3, y: 6.8))
                body.closeSubpath()

                ctx.fill(body, with: .color(filled ? color : wash))
                if !filled {
                    ctx.stroke(body, with: .color(color), style: strokeStyle)
                }

                var grooves = Path()
                grooves.move(to: CGPoint(x: 10.1, y: 11.1))
                grooves.addLine(to: CGPoint(x: 10.1, y: 16.2))
                grooves.move(to: CGPoint(x: 13.9, y: 11.1))
                grooves.addLine(to: CGPoint(x: 13.9, y: 16.2))
                if filled {
                    ctx.blendMode = .destinationOut
                    ctx.stroke(grooves, with: .color(.black), style: StrokeStyle(lineWidth: 1.9, lineCap: .round))
                } else {
                    ctx.stroke(grooves, with: .color(color), style: StrokeStyle(lineWidth: 1.9, lineCap: .round))
                }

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
                let box = Path(roundedRect: CGRect(x: 3.5, y: 3.5, width: 17, height: 17), cornerRadius: 5.0)
                var tray = Path()
                tray.move(to: CGPoint(x: 3.5, y: 13.0))
                tray.addLine(to: CGPoint(x: 7.4, y: 13.0))
                tray.addQuadCurve(to: CGPoint(x: 12.0, y: 16.0), control: CGPoint(x: 9.2, y: 16.0))
                tray.addQuadCurve(to: CGPoint(x: 16.6, y: 13.0), control: CGPoint(x: 14.8, y: 16.0))
                tray.addLine(to: CGPoint(x: 20.5, y: 13.0))
                tray.addLine(to: CGPoint(x: 20.5, y: 15.5))
                tray.addQuadCurve(to: CGPoint(x: 15.5, y: 20.5), control: CGPoint(x: 20.5, y: 20.5))
                tray.addLine(to: CGPoint(x: 8.5, y: 20.5))
                tray.addQuadCurve(to: CGPoint(x: 3.5, y: 15.5), control: CGPoint(x: 3.5, y: 20.5))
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
                let body = Path(roundedRect: CGRect(x: 3.5, y: 4.75, width: 17, height: 16), cornerRadius: 4.8)
                var tabs = Path()
                tabs.move(to: CGPoint(x: 8.5, y: 2.8))
                tabs.addLine(to: CGPoint(x: 8.5, y: 5.0))
                tabs.move(to: CGPoint(x: 15.5, y: 2.8))
                tabs.addLine(to: CGPoint(x: 15.5, y: 5.0))
                ctx.stroke(tabs, with: .color(color), style: strokeStyle)
                ctx.fill(body, with: .color(filled ? color : wash))
                if !filled {
                    ctx.stroke(body, with: .color(color), style: strokeStyle)
                }
                var check = Path()
                check.move(to: CGPoint(x: 8.6, y: 13.1))
                check.addLine(to: CGPoint(x: 10.95, y: 15.45))
                check.addLine(to: CGPoint(x: 15.65, y: 10.45))
                if filled {
                    ctx.blendMode = .destinationOut
                    ctx.stroke(check, with: .color(.black), style: StrokeStyle(lineWidth: 2.25, lineCap: .round, lineJoin: .round))
                } else {
                    ctx.stroke(check, with: .color(color), style: strokeStyle)
                }
            }
        }
        .frame(width: size, height: size)
    }
}
