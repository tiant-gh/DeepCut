// SPDX-License-Identifier: MIT OR Apache-2.0
import AVKit
import SwiftUI
import UniformTypeIdentifiers

/// AVFoundation asks for the byte ranges it needs, including after scrubbing.
/// Serialize loading-request callbacks on the same queue used for cancellation.
final class HomeLoader: NSObject, AVAssetResourceLoaderDelegate {
    let home: Home
    let film: Film
    private var jobs: [ObjectIdentifier: Task<Void, Never>] = [:]

    init(_ home: Home, _ film: Film) { self.home = home; self.film = film }

    func resourceLoader(_ loader: AVAssetResourceLoader,
                        shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest) -> Bool {
        let key = ObjectIdentifier(request)
        let info = request.contentInformationRequest
        info?.contentType = UTType(filenameExtension: film.ext)?.identifier ?? UTType.mpeg4Movie.identifier
        info?.contentLength = film.bytes
        info?.isByteRangeAccessSupported = true
        guard let data = request.dataRequest else { request.finishLoading(); return true }
        jobs[key] = Task { @MainActor [weak self, home, film] in
            defer { self?.jobs[key] = nil }
            do {
                let start = data.requestedOffset
                guard start >= 0, start <= film.bytes, data.requestedLength >= 0 else { throw HomeError.invalid }
                let count = data.requestsAllDataToEndOfResource ? film.bytes - start :
                    min(Int64(data.requestedLength), film.bytes - start)
                var offset = max(start, data.currentOffset)
                while offset < start + count {
                    try Task.checkCancellation()
                    let length = min(Home.chunk, Int(start + count - offset))
                    let packet = try await home.request(.read(film.id, offset: offset, length: length))
                    guard !Task.isCancelled, !request.isCancelled else { return }
                    guard !packet.isEmpty, packet.count <= length else { throw HomeError.invalid }
                    data.respond(with: packet)
                    offset += Int64(packet.count)
                }
                if !request.isCancelled { request.finishLoading() }
            } catch {
                if !request.isCancelled && !Task.isCancelled { request.finishLoading(with: error) }
            }
        }
        return true
    }

    func resourceLoader(_ loader: AVAssetResourceLoader, didCancel request: AVAssetResourceLoadingRequest) {
        jobs.removeValue(forKey: ObjectIdentifier(request))?.cancel()
    }

    func stop() {
        jobs.values.forEach { $0.cancel() }
        jobs.removeAll()
    }
}

struct Showing: Identifiable {
    let id = UUID()
    let film: Film
    let file: URL?
    let home: Home?
}

struct Cinema: UIViewControllerRepresentable {
    let showing: Showing
    let save: (Double, Double) -> Void
    let fail: () -> Void

    final class Coordinator {
        let player = AVPlayer()
        var loader: HomeLoader?
        var clock: Any?
        var observer: NSKeyValueObservation?
        var failure: NSObjectProtocol?
        var stopped = false
        var save: (Double, Double) -> Void
        init(save: @escaping (Double, Double) -> Void) { self.save = save }
        func mark() {
            let position = player.currentTime().seconds
            guard let duration = player.currentItem?.duration.seconds, duration.isFinite, duration > 0,
                  position.isFinite, position > 0 else { return }
            save(min(position, duration), duration)
        }
        func stop() {
            guard !stopped else { return }
            stopped = true
            mark()
            player.pause()
            if let clock { player.removeTimeObserver(clock) }
            if let failure { NotificationCenter.default.removeObserver(failure) }
            observer?.invalidate()
            player.replaceCurrentItem(with: nil)
            loader?.stop()
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator(save: save) }
    func makeUIViewController(context: Context) -> AVPlayerViewController {
        let controller = AVPlayerViewController()
        let session = context.coordinator
        let player = session.player
        let film = showing.film
        let asset: AVURLAsset
        if let file = showing.file {
            asset = AVURLAsset(url: file)
        } else if let home = showing.home {
            let loader = HomeLoader(home, film)
            session.loader = loader
            asset = AVURLAsset(url: URL(string: "deepcut://movie/\(film.id).\(film.ext)")!)
            asset.resourceLoader.setDelegate(loader, queue: .main)
        } else {
            DispatchQueue.main.async { fail() }
            return controller
        }
        let sound = AVAudioSession.sharedInstance()
        try? sound.setCategory(.playback, mode: .moviePlayback)
        try? sound.setActive(true)
        let item = AVPlayerItem(asset: asset)
        session.observer = item.observe(\.status, options: [.new]) { [weak session] item, _ in
            guard item.status == .failed else { return }
            DispatchQueue.main.async { if session?.stopped == false { fail() } }
        }
        session.failure = NotificationCenter.default.addObserver(forName: AVPlayerItem.failedToPlayToEndTimeNotification,
            object: item, queue: .main) { [weak session] _ in if session?.stopped == false { fail() } }
        controller.player = player
        #if os(iOS)
        controller.allowsPictureInPicturePlayback = true
        controller.canStartPictureInPictureAutomaticallyFromInline = true
        #endif
        player.replaceCurrentItem(with: item)
        if film.resume > 0 { player.seek(to: CMTime(seconds: film.resume, preferredTimescale: 600)) }
        session.clock = player.addPeriodicTimeObserver(forInterval: CMTime(seconds: 12, preferredTimescale: 1),
            queue: .main) { [weak session] _ in session?.mark() }
        player.play()
        return controller
    }

    func updateUIViewController(_ controller: AVPlayerViewController, context: Context) {}
    static func dismantleUIViewController(_ controller: AVPlayerViewController, coordinator: Coordinator) {
        coordinator.stop()
        controller.player = nil
    }
}
