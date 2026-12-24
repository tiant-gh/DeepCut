// SPDX-License-Identifier: MIT OR Apache-2.0
import AppKit
import AVFoundation
import Network

/// Only regular files explicitly selected on this Mac can be addressed. A client
/// sends an opaque media ID, never a path. Handles stay open for the share's lifetime.
actor Shelf {
    private struct Entry {
        let handle: FileHandle
        var film: Film
        var cover: Data?
    }
    private var entries = [String: Entry]()
    private let defaults: UserDefaults

    init(files: [URL], defaults: UserDefaults = .standard) {
        self.defaults = defaults
        var items: [String: Entry] = [:]
        for url in files.prefix(500) {
            let ext = url.pathExtension.lowercased()
            guard Film.formats.contains(ext),
                  let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey, .contentModificationDateKey]),
                  values.isRegularFile == true, values.isSymbolicLink != true,
                  let size = values.fileSize, size > 0, let file = try? FileHandle(forReadingFrom: url)
            else { continue }
            let id = Film.digest("\(url.path):\(size):\(values.contentModificationDate?.timeIntervalSince1970 ?? 0)")
            let title = url.deletingPathExtension().lastPathComponent.replacingOccurrences(of: ".", with: " ")
            var film = Film(id: id, title: title, ext: ext, bytes: Int64(size))
            if let data = defaults.data(forKey: id), let mark = try? JSONDecoder().decode(Film.self, from: data) {
                film.position = mark.position
                film.duration = mark.duration
                film.updated = mark.updated
            }
            items[id] = Entry(handle: file, film: film)
        }
        entries = items
    }

    func prepareCover(_ url: URL) async {
        guard let values = try? url.resourceValues(forKeys: [.fileSizeKey, .contentModificationDateKey]),
              let size = values.fileSize else { return }
        let id = Film.digest("\(url.path):\(size):\(values.contentModificationDate?.timeIntervalSince1970 ?? 0)")
        guard entries[id] != nil else { return }
        let generator = AVAssetImageGenerator(asset: AVURLAsset(url: url))
        generator.appliesPreferredTrackTransform = true
        generator.maximumSize = CGSize(width: 960, height: 640)
        let frame = try? await generator.image(at: CMTime(seconds: 8, preferredTimescale: 600))
        var image = frame?.image
        if image == nil { image = try? await generator.image(at: .zero).image }
        if let image {
            entries[id]?.cover = NSBitmapImageRep(cgImage: image).representation(using: .jpeg, properties: [.compressionFactor: 0.8])
        }
    }

    func answer(_ request: HomeRequest) throws -> Data {
        switch request {
        case .library:
            return try JSONEncoder().encode(entries.values.map(\.film).sorted {
                $0.title.localizedStandardCompare($1.title) == .orderedAscending
            })
        case let .cover(id): return entries[id]?.cover ?? Data()
        case let .read(id, offset, length):
            guard let item = entries[id], length > 0, length <= Home.chunk,
                  offset >= 0, offset < item.film.bytes else { throw HomeError.noFile }
            try item.handle.seek(toOffset: UInt64(offset))
            return try item.handle.read(upToCount: min(length, Int(item.film.bytes - offset))) ?? Data()
        case let .progress(id, seconds, duration):
            guard var item = entries[id], seconds.isFinite, duration.isFinite,
                  duration > 0, seconds >= 0, seconds <= duration else { throw HomeError.invalid }
            item.film.position = seconds
            item.film.duration = duration
            item.film.updated = Date()
            entries[id] = item
            defaults.set(try JSONEncoder().encode(item.film), forKey: id)
            return Data([1])
        }
    }
}

@MainActor
final class HomeServer {
    let listener: NWListener
    private var clients = [UUID: NWConnection]()
    private var covers: Task<Void, Never>?

    init(home: Home, shelf: Shelf, files: [URL], loopback: Bool = false) throws {
        let parameters = home.parameters
        parameters.acceptLocalOnly = true
        if loopback { parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any) }
        listener = try NWListener(using: parameters)
        if !loopback { listener.service = NWListener.Service(name: home.name, type: Home.service) }
        listener.newConnectionHandler = { [weak self] peer in
            Task { @MainActor in
                guard let self, self.clients.count < 32 else { peer.cancel(); return }
                let id = UUID()
                self.clients[id] = peer
                defer { peer.cancel(); self.clients[id] = nil }
                peer.begin()
                do {
                    let packet = try await peer.readFrame(limit: 4096)
                    let request = try JSONDecoder().decode(HomeRequest.self, from: packet)
                    let response = (try? await shelf.answer(request)) ?? Data()
                    try await peer.writeFrame(response)
                } catch { return }
            }
        }
        covers = Task {
            for url in files.prefix(500) {
                if Task.isCancelled { break }
                await shelf.prepareCover(url)
            }
        }
    }

    func stop() {
        listener.cancel()
        covers?.cancel()
        clients.values.forEach { $0.cancel() }
    }
}
