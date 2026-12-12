import SwiftUI
import UIKit

/// Paired clients receive one transparent frame. Keep play inside the conversation.
struct ChatPet: View {
    let image: UIImage
    @Environment(\.scenePhase) private var phase
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var pet = PetMotion()
    private let side: CGFloat = 48

    var body: some View {
        GeometryReader { proxy in
            let width = max(0, proxy.size.width - side)
            let height = max(0, proxy.size.height - side)
            if width > 0, height > 0, phase == .active, !reduceMotion {
                Image(uiImage: image).interpolation(.none).resizable()
                    .frame(width: side, height: side)
                    .rotationEffect(pet.angle)
                    .offset(x: pet.x, y: pet.y)
                    .accessibilityHidden(true)
                    .task(id: proxy.size) {
                        pet = PetMotion(x: width * 0.75)
                        var last = ProcessInfo.processInfo.systemUptime
                        while !Task.isCancelled {
                            do { try await Task.sleep(nanoseconds: 25_000_000) }
                            catch { return }
                            let now = ProcessInfo.processInfo.systemUptime
                            let elapsed = min(now - last, 0.15)
                            let steps = max(1, Int(ceil(elapsed * 60)))
                            for _ in 0..<steps {
                                pet.advance(width, height, CGFloat(elapsed) / CGFloat(steps))
                            }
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
