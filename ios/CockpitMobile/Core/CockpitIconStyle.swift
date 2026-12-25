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
/// y silueta sólida con recorte negativo (activo), en paridad 1:1 con `crates/ui/src/duotone_icons.rs`.
enum CockpitDuotoneGlyph {
    case folder
    case trash
    case star
    case inbox
    case calendarCheck
    case panelLeftClosed
    case panelLeftOpen
    case panelRightClosed
    case panelRightOpen
    case fileText
    case fileDiff
    case copy
    case download
    case share
    case externalLink
    case globe
    case paperclip
    case shieldCheck
    case search
    case plus
    case close
    case pencil
    case squarePen
    case mic
    case micOff
    case compass
    case layers
    case image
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

            case .panelLeftClosed:
                let box = Path(roundedRect: CGRect(x: 3.5, y: 3.5, width: 17, height: 17), cornerRadius: 4.8)
                ctx.fill(box, with: .color(color.opacity(0.13)))
                ctx.stroke(box, with: .color(color), style: strokeStyle)
                var rail = Path()
                rail.move(to: CGPoint(x: 9.3, y: 3.8))
                rail.addLine(to: CGPoint(x: 9.3, y: 20.2))
                ctx.stroke(rail, with: .color(color), style: strokeStyle)

            case .panelLeftOpen:
                var leftFill = Path()
                leftFill.move(to: CGPoint(x: 8.1, y: 3.5))
                leftFill.addLine(to: CGPoint(x: 9.3, y: 3.5))
                leftFill.addLine(to: CGPoint(x: 9.3, y: 20.5))
                leftFill.addLine(to: CGPoint(x: 8.1, y: 20.5))
                leftFill.addQuadCurve(to: CGPoint(x: 3.5, y: 15.9), control: CGPoint(x: 3.5, y: 20.5))
                leftFill.addLine(to: CGPoint(x: 3.5, y: 8.1))
                leftFill.addQuadCurve(to: CGPoint(x: 8.1, y: 3.5), control: CGPoint(x: 3.5, y: 3.5))
                leftFill.closeSubpath()
                ctx.fill(leftFill, with: .color(color.opacity(0.34)))
                let box = Path(roundedRect: CGRect(x: 3.5, y: 3.5, width: 17, height: 17), cornerRadius: 4.8)
                ctx.stroke(box, with: .color(color), style: strokeStyle)
                var rail = Path()
                rail.move(to: CGPoint(x: 9.3, y: 3.8))
                rail.addLine(to: CGPoint(x: 9.3, y: 20.2))
                ctx.stroke(rail, with: .color(color), style: strokeStyle)

            case .panelRightClosed:
                let box = Path(roundedRect: CGRect(x: 3.5, y: 3.5, width: 17, height: 17), cornerRadius: 4.8)
                ctx.fill(box, with: .color(color.opacity(0.13)))
                ctx.stroke(box, with: .color(color), style: strokeStyle)
                var rail = Path()
                rail.move(to: CGPoint(x: 14.7, y: 3.8))
                rail.addLine(to: CGPoint(x: 14.7, y: 20.2))
                ctx.stroke(rail, with: .color(color), style: strokeStyle)

            case .panelRightOpen:
                var rightFill = Path()
                rightFill.move(to: CGPoint(x: 14.7, y: 3.5))
                rightFill.addLine(to: CGPoint(x: 15.9, y: 3.5))
                rightFill.addQuadCurve(to: CGPoint(x: 20.5, y: 8.1), control: CGPoint(x: 20.5, y: 3.5))
                rightFill.addLine(to: CGPoint(x: 20.5, y: 15.9))
                rightFill.addQuadCurve(to: CGPoint(x: 15.9, y: 20.5), control: CGPoint(x: 20.5, y: 20.5))
                rightFill.addLine(to: CGPoint(x: 14.7, y: 20.5))
                rightFill.closeSubpath()
                ctx.fill(rightFill, with: .color(color.opacity(0.34)))
                let box = Path(roundedRect: CGRect(x: 3.5, y: 3.5, width: 17, height: 17), cornerRadius: 4.8)
                ctx.stroke(box, with: .color(color), style: strokeStyle)
                var rail = Path()
                rail.move(to: CGPoint(x: 14.7, y: 3.8))
                rail.addLine(to: CGPoint(x: 14.7, y: 20.2))
                ctx.stroke(rail, with: .color(color), style: strokeStyle)

            case .fileText:
                let box = Path(roundedRect: CGRect(x: 4.5, y: 3, width: 15, height: 18), cornerRadius: 4.4)
                ctx.fill(box, with: .color(wash))
                ctx.stroke(box, with: .color(color), style: strokeStyle)
                var lines = Path()
                lines.move(to: CGPoint(x: 8.5, y: 9)); lines.addLine(to: CGPoint(x: 15.5, y: 9))
                lines.move(to: CGPoint(x: 8.5, y: 13)); lines.addLine(to: CGPoint(x: 15.5, y: 13))
                lines.move(to: CGPoint(x: 8.5, y: 16.8)); lines.addLine(to: CGPoint(x: 12.7, y: 16.8))
                ctx.stroke(lines, with: .color(color), style: strokeStyle)

            case .fileDiff:
                let box = Path(roundedRect: CGRect(x: 4.5, y: 3, width: 15, height: 18), cornerRadius: 4.6)
                ctx.fill(box, with: .color(wash))
                ctx.stroke(box, with: .color(color), style: strokeStyle)
                var lines = Path()
                lines.move(to: CGPoint(x: 9.5, y: 11.5)); lines.addLine(to: CGPoint(x: 14.5, y: 11.5))
                lines.move(to: CGPoint(x: 12, y: 9)); lines.addLine(to: CGPoint(x: 12, y: 14))
                lines.move(to: CGPoint(x: 9.5, y: 16.8)); lines.addLine(to: CGPoint(x: 14.5, y: 16.8))
                ctx.stroke(lines, with: .color(color), style: strokeStyle)

            case .copy:
                let front = Path(roundedRect: CGRect(x: 8.2, y: 8.2, width: 12.3, height: 12.3), cornerRadius: 3.6)
                ctx.fill(front, with: .color(wash))
                ctx.stroke(front, with: .color(color), style: strokeStyle)
                var back = Path()
                back.move(to: CGPoint(x: 5.4, y: 15.6))
                back.addQuadCurve(to: CGPoint(x: 2.5, y: 12.7), control: CGPoint(x: 2.5, y: 15.6))
                back.addLine(to: CGPoint(x: 2.5, y: 6.2))
                back.addQuadCurve(to: CGPoint(x: 6.2, y: 2.5), control: CGPoint(x: 2.5, y: 2.5))
                back.addLine(to: CGPoint(x: 12.7, y: 2.5))
                back.addQuadCurve(to: CGPoint(x: 15.6, y: 5.4), control: CGPoint(x: 15.6, y: 2.5))
                ctx.stroke(back, with: .color(color), style: strokeStyle)

            case .download:
                var tray = Path()
                tray.move(to: CGPoint(x: 4, y: 15.2)); tray.addLine(to: CGPoint(x: 4, y: 16.8))
                tray.addQuadCurve(to: CGPoint(x: 7.7, y: 20.5), control: CGPoint(x: 4, y: 20.5))
                tray.addLine(to: CGPoint(x: 16.3, y: 20.5))
                tray.addQuadCurve(to: CGPoint(x: 20, y: 16.8), control: CGPoint(x: 20, y: 20.5))
                tray.addLine(to: CGPoint(x: 20, y: 15.2))
                ctx.fill(tray, with: .color(wash))
                ctx.stroke(tray, with: .color(color), style: strokeStyle)
                var arr = Path()
                arr.move(to: CGPoint(x: 12, y: 4)); arr.addLine(to: CGPoint(x: 12, y: 15.2))
                arr.move(to: CGPoint(x: 7.8, y: 11.4)); arr.addLine(to: CGPoint(x: 12, y: 15.6)); arr.addLine(to: CGPoint(x: 16.2, y: 11.4))
                ctx.stroke(arr, with: .color(color), style: strokeStyle)

            case .share:
                var tray = Path()
                tray.move(to: CGPoint(x: 4, y: 14.8)); tray.addLine(to: CGPoint(x: 4, y: 16.8))
                tray.addQuadCurve(to: CGPoint(x: 7.7, y: 20.5), control: CGPoint(x: 4, y: 20.5))
                tray.addLine(to: CGPoint(x: 16.3, y: 20.5))
                tray.addQuadCurve(to: CGPoint(x: 20, y: 16.8), control: CGPoint(x: 20, y: 20.5))
                tray.addLine(to: CGPoint(x: 20, y: 14.8))
                ctx.fill(tray, with: .color(wash))
                ctx.stroke(tray, with: .color(color), style: strokeStyle)
                var arr = Path()
                arr.move(to: CGPoint(x: 12, y: 15)); arr.addLine(to: CGPoint(x: 12, y: 4.2))
                arr.move(to: CGPoint(x: 8, y: 8.2)); arr.addLine(to: CGPoint(x: 12, y: 4.2)); arr.addLine(to: CGPoint(x: 16, y: 8.2))
                ctx.stroke(arr, with: .color(color), style: strokeStyle)

            case .externalLink:
                var box = Path()
                box.move(to: CGPoint(x: 18.5, y: 13.5)); box.addLine(to: CGPoint(x: 18.5, y: 16.2))
                box.addQuadCurve(to: CGPoint(x: 14.2, y: 20.5), control: CGPoint(x: 18.5, y: 20.5))
                box.addLine(to: CGPoint(x: 8.3, y: 20.5))
                box.addQuadCurve(to: CGPoint(x: 4, y: 16.2), control: CGPoint(x: 4, y: 20.5))
                box.addLine(to: CGPoint(x: 4, y: 10.3))
                box.addQuadCurve(to: CGPoint(x: 8.3, y: 6), control: CGPoint(x: 4, y: 6))
                box.addLine(to: CGPoint(x: 11, y: 6))
                ctx.fill(box, with: .color(wash))
                ctx.stroke(box, with: .color(color), style: strokeStyle)
                var arr = Path()
                arr.move(to: CGPoint(x: 14.5, y: 4)); arr.addLine(to: CGPoint(x: 19.5, y: 4)); arr.addLine(to: CGPoint(x: 19.5, y: 9))
                arr.move(to: CGPoint(x: 11, y: 13)); arr.addLine(to: CGPoint(x: 19.3, y: 4.7))
                ctx.stroke(arr, with: .color(color), style: strokeStyle)

            case .globe:
                let circle = Path(ellipseIn: CGRect(x: 3.25, y: 3.25, width: 17.5, height: 17.5))
                ctx.fill(circle, with: .color(wash))
                ctx.stroke(circle, with: .color(color), style: strokeStyle)
                ctx.stroke(Path(ellipseIn: CGRect(x: 8, y: 3.25, width: 8, height: 17.5)), with: .color(color), style: strokeStyle)
                var eq = Path()
                eq.move(to: CGPoint(x: 3.6, y: 12)); eq.addLine(to: CGPoint(x: 20.4, y: 12))
                ctx.stroke(eq, with: .color(color), style: strokeStyle)

            case .paperclip:
                var p = Path()
                p.move(to: CGPoint(x: 19.2, y: 11.4))
                p.addLine(to: CGPoint(x: 11.6, y: 19.0))
                p.addQuadCurve(to: CGPoint(x: 4.4, y: 18.8), control: CGPoint(x: 8.0, y: 22.4))
                p.addQuadCurve(to: CGPoint(x: 4.4, y: 11.8), control: CGPoint(x: 1.2, y: 15.2))
                p.addLine(to: CGPoint(x: 12.6, y: 3.6))
                p.addQuadCurve(to: CGPoint(x: 17.6, y: 3.6), control: CGPoint(x: 15.2, y: 1.2))
                p.addQuadCurve(to: CGPoint(x: 17.6, y: 8.4), control: CGPoint(x: 20.0, y: 6.0))
                p.addLine(to: CGPoint(x: 9.7, y: 16.3))
                p.addQuadCurve(to: CGPoint(x: 7.2, y: 16.3), control: CGPoint(x: 8.3, y: 17.5))
                p.addQuadCurve(to: CGPoint(x: 7.3, y: 13.9), control: CGPoint(x: 6.1, y: 15.1))
                p.addLine(to: CGPoint(x: 14.3, y: 6.9))
                ctx.stroke(p, with: .color(color), style: strokeStyle)

            case .shieldCheck:
                var sh = Path()
                sh.move(to: CGPoint(x: 12, y: 3.2))
                sh.addLine(to: CGPoint(x: 19.6, y: 6.2))
                sh.addLine(to: CGPoint(x: 19.6, y: 12.2))
                sh.addQuadCurve(to: CGPoint(x: 12, y: 21.4), control: CGPoint(x: 19.6, y: 17.8))
                sh.addQuadCurve(to: CGPoint(x: 4.4, y: 12.2), control: CGPoint(x: 4.4, y: 17.8))
                sh.addLine(to: CGPoint(x: 4.4, y: 6.2))
                sh.closeSubpath()
                ctx.fill(sh, with: .color(wash))
                ctx.stroke(sh, with: .color(color), style: strokeStyle)
                var chk = Path()
                chk.move(to: CGPoint(x: 8.8, y: 12.3)); chk.addLine(to: CGPoint(x: 11, y: 14.5)); chk.addLine(to: CGPoint(x: 15.3, y: 10.1))
                ctx.stroke(chk, with: .color(color), style: strokeStyle)

            case .search:
                let lens = Path(ellipseIn: CGRect(x: 3.8, y: 3.8, width: 14, height: 14))
                ctx.fill(lens, with: .color(wash))
                ctx.stroke(lens, with: .color(color), style: strokeStyle)
                var handle = Path()
                handle.move(to: CGPoint(x: 16.1, y: 16.1)); handle.addLine(to: CGPoint(x: 20.3, y: 20.3))
                ctx.stroke(handle, with: .color(color), style: StrokeStyle(lineWidth: 2.2, lineCap: .round))

            case .plus:
                var p = Path()
                p.move(to: CGPoint(x: 12, y: 5.5)); p.addLine(to: CGPoint(x: 12, y: 18.5))
                p.move(to: CGPoint(x: 5.5, y: 12)); p.addLine(to: CGPoint(x: 18.5, y: 12))
                ctx.stroke(p, with: .color(color), style: StrokeStyle(lineWidth: 2.2, lineCap: .round))

            case .close:
                var p = Path()
                p.move(to: CGPoint(x: 6.5, y: 6.5)); p.addLine(to: CGPoint(x: 17.5, y: 17.5))
                p.move(to: CGPoint(x: 17.5, y: 6.5)); p.addLine(to: CGPoint(x: 6.5, y: 17.5))
                ctx.stroke(p, with: .color(color), style: StrokeStyle(lineWidth: 2.2, lineCap: .round))

            case .pencil:
                var p = Path()
                p.move(to: CGPoint(x: 16.2, y: 3.8))
                p.addLine(to: CGPoint(x: 20.2, y: 7.8))
                p.addLine(to: CGPoint(x: 8.8, y: 19.2))
                p.addLine(to: CGPoint(x: 4, y: 20))
                p.addLine(to: CGPoint(x: 4.8, y: 15.2))
                p.closeSubpath()
                ctx.fill(p, with: .color(wash))
                ctx.stroke(p, with: .color(color), style: strokeStyle)

            case .squarePen:
                let boxFill = Path(roundedRect: CGRect(x: 4, y: 4.5, width: 15.5, height: 15.5), cornerRadius: 3.6)
                ctx.fill(boxFill, with: .color(wash))
                var frame = Path()
                frame.move(to: CGPoint(x: 12, y: 4.5))
                frame.addLine(to: CGPoint(x: 7.6, y: 4.5))
                frame.addQuadCurve(to: CGPoint(x: 4, y: 8.1), control: CGPoint(x: 4, y: 4.5))
                frame.addLine(to: CGPoint(x: 4, y: 16.4))
                frame.addQuadCurve(to: CGPoint(x: 7.6, y: 20), control: CGPoint(x: 4, y: 20))
                frame.addLine(to: CGPoint(x: 15.9, y: 20))
                frame.addQuadCurve(to: CGPoint(x: 19.5, y: 16.4), control: CGPoint(x: 19.5, y: 20))
                frame.addLine(to: CGPoint(x: 19.5, y: 12))
                ctx.stroke(frame, with: .color(color), style: strokeStyle)
                var pen = Path()
                pen.move(to: CGPoint(x: 18.3, y: 3.7))
                pen.addLine(to: CGPoint(x: 21.3, y: 6.7))
                pen.addLine(to: CGPoint(x: 12.5, y: 15.5))
                pen.addLine(to: CGPoint(x: 8.7, y: 16.5))
                pen.addLine(to: CGPoint(x: 9.7, y: 12.7))
                pen.closeSubpath()
                ctx.fill(pen, with: .color(wash))
                ctx.stroke(pen, with: .color(color), style: strokeStyle)

            case .mic:
                let cap = Path(roundedRect: CGRect(x: 8.2, y: 3, width: 7.6, height: 11.5), cornerRadius: 3.8)
                ctx.fill(cap, with: .color(filled ? color : wash))
                ctx.stroke(cap, with: .color(color), style: strokeStyle)
                var stand = Path()
                stand.addArc(center: CGPoint(x: 12, y: 11.8), radius: 6.5, startAngle: .degrees(0), endAngle: .degrees(180), clockwise: false)
                stand.move(to: CGPoint(x: 12, y: 18.3)); stand.addLine(to: CGPoint(x: 12, y: 21))
                stand.move(to: CGPoint(x: 8.8, y: 21)); stand.addLine(to: CGPoint(x: 15.2, y: 21))
                ctx.stroke(stand, with: .color(color), style: strokeStyle)

            case .micOff:
                let cap = Path(roundedRect: CGRect(x: 8.2, y: 3, width: 7.6, height: 11.5), cornerRadius: 3.8)
                ctx.fill(cap, with: .color(wash))
                ctx.stroke(cap, with: .color(color), style: strokeStyle)
                var slash = Path()
                slash.move(to: CGPoint(x: 3.8, y: 3.8)); slash.addLine(to: CGPoint(x: 20.2, y: 20.2))
                ctx.stroke(slash, with: .color(color), style: strokeStyle)

            case .compass:
                let circle = Path(ellipseIn: CGRect(x: 3.25, y: 3.25, width: 17.5, height: 17.5))
                ctx.fill(circle, with: .color(wash))
                ctx.stroke(circle, with: .color(color), style: strokeStyle)
                var needle = Path()
                needle.move(to: CGPoint(x: 15.6, y: 8.4))
                needle.addLine(to: CGPoint(x: 13.5, y: 13.5))
                needle.addLine(to: CGPoint(x: 8.4, y: 15.6))
                needle.addLine(to: CGPoint(x: 10.5, y: 10.5))
                needle.closeSubpath()
                ctx.fill(needle, with: .color(color.opacity(0.28)))
                ctx.stroke(needle, with: .color(color), style: strokeStyle)

            case .layers:
                var top = Path()
                top.move(to: CGPoint(x: 12, y: 3.5))
                top.addLine(to: CGPoint(x: 20.5, y: 8))
                top.addLine(to: CGPoint(x: 12, y: 12.5))
                top.addLine(to: CGPoint(x: 3.5, y: 8))
                top.closeSubpath()
                ctx.fill(top, with: .color(wash))
                ctx.stroke(top, with: .color(color), style: strokeStyle)
                var rest = Path()
                rest.move(to: CGPoint(x: 3.5, y: 12.5)); rest.addLine(to: CGPoint(x: 12, y: 17)); rest.addLine(to: CGPoint(x: 20.5, y: 12.5))
                rest.move(to: CGPoint(x: 3.5, y: 16.5)); rest.addLine(to: CGPoint(x: 12, y: 21)); rest.addLine(to: CGPoint(x: 20.5, y: 16.5))
                ctx.stroke(rest, with: .color(color), style: strokeStyle)

            case .image:
                let box = Path(roundedRect: CGRect(x: 3.5, y: 3.5, width: 17, height: 17), cornerRadius: 4.8)
                ctx.fill(box, with: .color(wash))
                ctx.stroke(box, with: .color(color), style: strokeStyle)
                ctx.fill(Path(ellipseIn: CGRect(x: 7.6, y: 7.6, width: 3.2, height: 3.2)), with: .color(color))
                var hills = Path()
                hills.move(to: CGPoint(x: 4.8, y: 18.2))
                hills.addLine(to: CGPoint(x: 10.8, y: 12.2))
                hills.addLine(to: CGPoint(x: 14.0, y: 15.4))
                hills.addLine(to: CGPoint(x: 16.6, y: 12.8))
                hills.addLine(to: CGPoint(x: 20.2, y: 16.4))
                ctx.stroke(hills, with: .color(color), style: strokeStyle)
            }
        }
        .frame(width: size, height: size)
    }
}
