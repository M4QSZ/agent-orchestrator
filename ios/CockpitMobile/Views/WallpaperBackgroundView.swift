import SwiftUI
import UIKit
import AVFoundation
import ImageIO
import UniformTypeIdentifiers

enum WallpaperMediaKind: Equatable {
    case image
    case gif
    case video
}

struct WallpaperVideoTransferable: Transferable {
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(contentType: .movie) { movie in
            SentTransferredFile(movie.url)
        } importing: { received in
            let ext = received.file.pathExtension.isEmpty ? "mp4" : received.file.pathExtension
            let tmp = FileManager.default.temporaryDirectory
                .appendingPathComponent("cockpit_wp_pick_\(UUID().uuidString).\(ext)")
            try FileManager.default.copyItem(at: received.file, to: tmp)
            return Self(url: tmp)
        }
    }
}

struct WallpaperBackgroundView: View {
    let kind: WallpaperMediaKind
    let url: URL?
    let fallbackImage: UIImage?

    var body: some View {
        switch kind {
        case .video:
            if let url {
                LoopingVideoBackgroundView(url: url)
            } else if let img = fallbackImage {
                Image(uiImage: img).resizable().scaledToFill()
            }
        case .gif:
            if let url {
                AnimatedGIFBackgroundView(url: url, fallback: fallbackImage)
            } else if let img = fallbackImage {
                Image(uiImage: img).resizable().scaledToFill()
            }
        case .image:
            if let img = fallbackImage {
                Image(uiImage: img).resizable().scaledToFill()
            }
        }
    }
}

private struct AnimatedGIFBackgroundView: UIViewRepresentable {
    let url: URL
    let fallback: UIImage?

    func makeUIView(context: Context) -> UIImageView {
        let iv = UIImageView()
        iv.contentMode = .scaleAspectFill
        iv.clipsToBounds = true
        iv.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        iv.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        return iv
    }

    func updateUIView(_ uiView: UIImageView, context: Context) {
        if context.coordinator.loadedURL == url { return }
        context.coordinator.loadedURL = url
        uiView.image = Self.decodeAnimatedGIF(at: url) ?? fallback
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    final class Coordinator {
        var loadedURL: URL?
    }

    private static func decodeAnimatedGIF(at url: URL) -> UIImage? {
        guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        let count = min(CGImageSourceGetCount(src), 180)
        guard count > 1 else {
            return CGImageSourceCreateImageAtIndex(src, 0, nil).map { UIImage(cgImage: $0) }
        }
        var images: [UIImage] = []
        images.reserveCapacity(count)
        var totalDuration: Double = 0
        for i in 0..<count {
            guard let cg = CGImageSourceCreateImageAtIndex(src, i, nil) else { continue }
            images.append(UIImage(cgImage: cg))
            totalDuration += frameDelay(source: src, index: i)
        }
        guard !images.isEmpty else { return nil }
        return UIImage.animatedImage(with: images, duration: max(0.2, totalDuration))
    }

    private static func frameDelay(source: CGImageSource, index: Int) -> Double {
        guard let props = CGImageSourceCopyPropertiesAtIndex(source, index, nil) as? [CFString: Any],
              let gif = props[kCGImagePropertyGIFDictionary] as? [CFString: Any] else {
            return 0.1
        }
        let unclamped = gif[kCGImagePropertyGIFUnclampedDelayTime] as? Double
        let clamped = gif[kCGImagePropertyGIFDelayTime] as? Double
        let val = unclamped ?? clamped ?? 0.1
        return val < 0.02 ? 0.1 : val
    }
}

private struct LoopingVideoBackgroundView: UIViewRepresentable {
    let url: URL

    func makeUIView(context: Context) -> PlayerLayerView {
        let view = PlayerLayerView()
        view.configure(url: url)
        return view
    }

    func updateUIView(_ uiView: PlayerLayerView, context: Context) {
        uiView.configure(url: url)
    }

    static func dismantleUIView(_ uiView: PlayerLayerView, coordinator: ()) {
        uiView.teardown()
    }

    final class PlayerLayerView: UIView {
        override class var layerClass: AnyClass { AVPlayerLayer.self }
        private var playerLayer: AVPlayerLayer { layer as! AVPlayerLayer }
        private var queuePlayer: AVQueuePlayer?
        private var looper: AVPlayerLooper?
        private var currentURL: URL?
        private var activeObserver: NSObjectProtocol?

        func configure(url: URL) {
            if currentURL == url, queuePlayer != nil {
                queuePlayer?.play()
                return
            }
            teardown()
            currentURL = url

            let item = AVPlayerItem(url: url)
            let player = AVQueuePlayer(playerItem: item)
            player.isMuted = true
            player.actionAtItemEnd = .none
            player.automaticallyWaitsToMinimizeStalling = false
            player.preventsDisplaySleepDuringVideoPlayback = false

            let looper = AVPlayerLooper(player: player, templateItem: item)
            playerLayer.player = player
            playerLayer.videoGravity = .resizeAspectFill

            self.queuePlayer = player
            self.looper = looper
            player.play()

            activeObserver = NotificationCenter.default.addObserver(
                forName: UIApplication.didBecomeActiveNotification,
                object: nil,
                queue: .main
            ) { [weak player] _ in
                player?.play()
            }
        }

        func teardown() {
            if let obs = activeObserver {
                NotificationCenter.default.removeObserver(obs)
                activeObserver = nil
            }
            queuePlayer?.pause()
            playerLayer.player = nil
            looper = nil
            queuePlayer = nil
            currentURL = nil
        }

        deinit {
            teardown()
        }
    }
}
