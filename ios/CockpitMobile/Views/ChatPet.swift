import SwiftUI
import UIKit

/// A paired device receives only artwork. Pointer and touch locations stay on the device.
final class PetPointer: ObservableObject {
    static let space = "assistant-chat"
    @Published private(set) var look = 4
    var center: CGPoint?

    func follow(_ position: CGPoint?) {
        guard let position, let center else {
            if look != 4 { look = 4 }
            return
        }
        let dx = position.x - center.x
        let dy = position.y - center.y
        let threshold = max(6, max(abs(dx), abs(dy)) * 0.4)
        func axis(_ distance: CGFloat) -> Int {
            distance < -threshold ? 0 : (distance > threshold ? 2 : 1)
        }
        let next = axis(dx) + 3 * axis(dy)
        if next != look { look = next }
    }
}

struct PetHeading: View {
    let name: String
    let thread: ChatThread
    let compact: Bool
    @ObservedObject var pointer: PetPointer
    @Binding var playingThread: String?
    @Environment(\.scenePhase) private var phase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var touched = false
    @State private var blink = false
    @State private var frames: [UIImage] = []

    private var animating: Bool { !reduceMotion && phase == .active && frames.count == 10 }
    private var side: CGFloat { compact ? 44 : 60 }

    var body: some View {
        Button {
            touched = true
            if !reduceMotion {
                playingThread = playingThread == thread.id ? nil : thread.id
            }
        } label: {
            Group {
                if let image = portrait {
                    Image(uiImage: image).interpolation(image.size.width == 48 ? .none : .high)
                        .resizable().scaledToFit()
                } else {
                    Image(systemName: "sparkle").font(.title)
                }
            }
            .frame(width: side, height: side)
            .contentShape(Rectangle())
            .offset(y: touched && !reduceMotion ? -4 : 0)
            .overlay(alignment: .topTrailing) {
                if touched { Image(systemName: "heart.fill").foregroundColor(.pink) }
            }
            .animation(reduceMotion ? nil : .spring(response: 0.32), value: touched)
            .background {
                GeometryReader { geo in
                    let bounds = geo.frame(in: .named(PetPointer.space))
                    let center = CGPoint(x: bounds.midX, y: bounds.midY)
                    Color.clear
                        .onAppear { pointer.center = center }
                        .onChange(of: center) { pointer.center = $0 }
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(uiText("Pet \(name)", "Acariciar a \(name)"))
        .accessibilityHint(reduceMotion ? "" : (playingThread == thread.id
            ? uiText("Tap to stop playing", "Toca para detener el juego") : uiText("Tap to play around the edges of the chat", "Toca para jugar por los bordes del chat")))
        .simultaneousGesture(
            DragGesture(minimumDistance: 4, coordinateSpace: .named(PetPointer.space))
                .onChanged { if animating { pointer.follow($0.location) } }
                .onEnded { _ in pointer.follow(nil) }
        )
        .task(id: touched) {
            guard touched else { return }
            try? await Task.sleep(nanoseconds: 950_000_000)
            if !Task.isCancelled { touched = false }
        }
        .task(id: thread.assistantGaze) {
            frames = Self.decodeFrames(thread.assistantGaze)
        }
        .task(id: animating) {
            blink = false
            guard animating else { return }
            while !Task.isCancelled {
                do {
                    try await Task.sleep(nanoseconds: 3_300_000_000)
                    blink = true
                    try await Task.sleep(nanoseconds: 110_000_000)
                    blink = false
                } catch { return }
            }
        }
    }

    private static let fallbackPortraitCache: NSCache<NSString, UIImage> = {
        let c = NSCache<NSString, UIImage>()
        c.countLimit = 16
        return c
    }()

    private var portrait: UIImage? {
        if frames.count == 10 {
            return frames[animating ? (blink ? 9 : pointer.look) : 4]
        }
        // Older hosts supply just the full body.
        guard let encoded = thread.assistantIcon ?? thread.assistantHead else { return nil }
        let key = encoded as NSString
        if let cached = Self.fallbackPortraitCache.object(forKey: key) { return cached }
        guard let data = Data(base64Encoded: encoded), let img = UIImage(data: data) else { return nil }
        Self.fallbackPortraitCache.setObject(img, forKey: key)
        return img
    }

    private static func decodeFrames(_ encoded: String?) -> [UIImage] {
        guard let encoded, let data = Data(base64Encoded: encoded),
              let sheet = UIImage(data: data)?.cgImage else { return [] }
        let side = sheet.width / 5
        guard side > 0, side <= 128, side * 5 == sheet.width, side * 2 == sheet.height else { return [] }
        return (0..<10).compactMap { i in
            let rect = CGRect(x: i % 5 * side, y: i / 5 * side, width: side, height: side)
            guard let frame = sheet.cropping(to: rect) else { return nil }
            return UIImage(cgImage: frame)
        }
    }
}

/// Keep optional roaming play inside the conversation.
struct ChatPet: View {
    let image: UIImage
    let strideSheet: String?
    @State private var strideFrames: [UIImage] = []
    @State private var step = 0
    @Environment(\.scenePhase) private var phase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var pet = PetMotion()
    private let side: CGFloat = 48

    var body: some View {
        GeometryReader { proxy in
            let width = max(0, proxy.size.width - side)
            let height = max(0, proxy.size.height - side)
            if width > 0, height > 0, phase == .active, !reduceMotion {
                let frame = strideFrames.count == 4 && pet.state != .air ? strideFrames[step] : image
                Image(uiImage: frame).interpolation(frame.size.width == 48 ? .none : .high).resizable()
                    .frame(width: side, height: side)
                    .scaleEffect(x: pet.direction < 0 ? -1 : 1, y: 1)
                    .task(id: strideSheet) {
                        strideFrames = []
                        guard let value = strideSheet, let data = Data(base64Encoded: value),
                              let atlas = UIImage(data: data)?.cgImage,
                              atlas.width == 4 * atlas.height, atlas.height <= 256 else { return }
                        let h = atlas.height
                        strideFrames = (0..<4).compactMap { i in
                            atlas.cropping(to: CGRect(x: i * h, y: 0, width: h, height: h)).map { UIImage(cgImage: $0) }
                        }
                    }
                    .rotationEffect(pet.angle)
                    .offset(x: pet.x, y: pet.y)
                    .accessibilityHidden(true)
                    .task(id: proxy.size) {
                        pet = PetMotion(x: width * 0.75)
                        var last = ProcessInfo.processInfo.systemUptime
                        while !Task.isCancelled {
                            let frameNs: UInt64 = ProcessInfo.processInfo.isLowPowerModeEnabled
                                ? 66_666_667
                                : 33_333_333
                            do { try await Task.sleep(nanoseconds: frameNs) }
                            catch { return }
                            let now = ProcessInfo.processInfo.systemUptime
                            step = Int(now * 8) % 4
                            let elapsed = min(now - last, 0.15)
                            pet.advance(width, height, CGFloat(elapsed))
                            last = now
                        }
                    }
            }
        }
        .clipped()
    }
}

private struct PetMotion {
    enum State {
        case air, floor, wall, ceiling
    }
    var x: CGFloat
    var y: CGFloat = 0
    var speed: CGFloat = 0
    var direction: CGFloat = -1
    var release: CGFloat = 0
    var state: State = .air

    init(x: CGFloat = 0) { self.x = x }

    var angle: Angle {
        switch state {
        case .wall: return .degrees(x == 0 ? 90 : -90)
        case .ceiling: return .degrees(180)
        default: return .zero
        }
    }

    mutating func advance(_ width: CGFloat, _ height: CGFloat, _ dt: CGFloat) {
        switch state {
        case .air:
            y += (speed + 550 * dt) * dt
            speed += 1100 * dt
            if y >= height {
                y = height
                if speed > 160 { speed *= -0.26 }
                else { state = .floor }
            }
        case .floor:
            x += direction * 92 * dt
            if x <= 0 || x >= width {
                x = min(width, max(0, x))
                direction = x == 0 ? 1 : -1
                release = Int.random(in: 0..<4) == 0 ? height * .random(in: 0.2...0.65) : 0
                state = .wall
            }
        case .wall:
            y = max(0, y - 115 * dt)
            if y == 0 {
                release = width * .random(in: 0.12...0.92)
                state = .ceiling
            } else if y <= release {
                speed = 0
                state = .air
            }
        case .ceiling:
            x = min(width, max(0, x + direction * 98 * dt))
            release -= 98 * dt
            if release <= 0 || x == 0 || x == width {
                speed = 0
                state = .air
            }
        }
    }
}
