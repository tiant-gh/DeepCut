// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI
import Security
import AVFoundation

private enum Pairing {
    static let key: [String: Any] = [kSecClass as String: kSecClassGenericPassword,
        kSecAttrService as String: Bundle.main.bundleIdentifier ?? "DeepCut",
        kSecAttrAccount as String: "home"]
    static func read() -> Home? {
        var query = key
        query[kSecReturnData as String] = true
        var result: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess,
              let bytes = result as? Data else { return nil }
        return Home.parse(String(decoding: bytes, as: UTF8.self))
    }
    static func store(_ home: Home?) throws {
        let code = SecItemDelete(key as CFDictionary)
        guard code == errSecSuccess || code == errSecItemNotFound else { throw HomeError.invalid }
        guard let home else { return }
        var record = key
        record[kSecValueData as String] = Data(home.code.utf8)
        record[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        guard SecItemAdd(record as CFDictionary, nil) == errSecSuccess else { throw HomeError.invalid }
    }
}

@MainActor
final class Library: ObservableObject {
    @Published private(set) var home = Pairing.read()
    @Published var films: [Film] = []
    @Published var showing: Showing?
    @Published var message: String?
    @Published var busy = false
    @Published var downloads: [String: Double] = [:]
    @Published var local: Set<String> = []
    private var jobs: [String: Task<Void, Never>] = [:]
    private var refreshID = UUID()
    private var sharedIDs = Set<String>()
    private var saves: [String: Task<Void, Never>] = [:]

    static func valid(_ film: Film) -> Bool {
        film.id.count == 32 && film.id.allSatisfy { $0.isASCII && $0.isHexDigit }
            && Film.formats.contains(film.ext) && film.bytes > 0
    }

    #if os(iOS)
    static var folder: URL {
        URL.applicationSupportDirectory.appendingPathComponent("Movies", isDirectory: true)
    }
    static func file(_ film: Film) -> URL {
        folder.appendingPathComponent(film.id).appendingPathExtension(film.ext)
    }
    static func record(_ film: Film) throws {
        try JSONEncoder().encode(film).write(to: folder.appendingPathComponent(film.id + ".json"), options: .atomic)
    }
    init() {
        var dir = Self.folder
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? dir.setResourceValues(values)
        let entries = (try? FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil)) ?? []
        for entry in entries {
            if entry.pathExtension == "part" { try? FileManager.default.removeItem(at: entry); continue }
            guard entry.pathExtension == "json", let bytes = try? Data(contentsOf: entry),
                  let film = try? JSONDecoder().decode(Film.self, from: bytes), Self.valid(film),
                  entry.lastPathComponent == film.id + ".json",
                  FileManager.default.fileExists(atPath: Self.file(film).path) else { continue }
            local.insert(film.id)
            films.append(film)
        }
        films.sort { $0.updated > $1.updated }
    }
    func save(_ film: Film, importing url: URL? = nil) {
        guard jobs[film.id] == nil, !local.contains(film.id), Self.valid(film) else { return }
        downloads[film.id] = 0
        jobs[film.id] = Task { [home] in
            let part = Self.folder.appendingPathComponent(film.id + ".part")
            let access = url?.startAccessingSecurityScopedResource() == true
            defer {
                if access { url?.stopAccessingSecurityScopedResource() }
                try? FileManager.default.removeItem(at: part)
                downloads[film.id] = nil
                jobs[film.id] = nil
            }
            do {
                let input = try url.map { try FileHandle(forReadingFrom: $0) }
                defer { try? input?.close() }
                guard FileManager.default.createFile(atPath: part.path, contents: nil) else { throw CocoaError(.fileWriteUnknown) }
                let output = try FileHandle(forWritingTo: part)
                defer { try? output.close() }
                var offset: Int64 = 0
                while offset < film.bytes {
                    try Task.checkCancellation()
                    let length = min(Home.chunk, Int(film.bytes - offset))
                    let chunk: Data
                    if let input {
                        chunk = try await Task.detached { try input.read(upToCount: length) ?? Data() }.value
                    } else if let home {
                        chunk = try await home.request(.read(film.id, offset: offset, length: length))
                    } else { throw HomeError.unavailable }
                    guard !chunk.isEmpty, chunk.count <= length else { throw HomeError.invalid }
                    try Task.checkCancellation()
                    try output.write(contentsOf: chunk)
                    offset += Int64(chunk.count)
                    downloads[film.id] = Double(offset) / Double(film.bytes)
                }
                try output.close()
                let updated = films.first { $0.id == film.id } ?? film
                try Self.record(updated)
                try FileManager.default.moveItem(at: part, to: Self.file(film))
                local.insert(film.id)
                if !films.contains(where: { $0.id == film.id }) { films.insert(updated, at: 0) }
            } catch { if !Task.isCancelled { message = "Couldn’t save this video. Check the connection and free space." } }
        }
    }
    func cancel(_ film: Film) { jobs[film.id]?.cancel() }
    func remove(_ film: Film) {
        do {
            try FileManager.default.removeItem(at: Self.file(film))
            try? FileManager.default.removeItem(at: Self.folder.appendingPathComponent(film.id + ".json"))
            local.remove(film.id)
            films.removeAll { $0.id == film.id }
            Task { await refresh() }
        } catch { message = error.localizedDescription }
    }
    func loadFile(_ url: URL) {
        let access = url.startAccessingSecurityScopedResource()
        defer { if access { url.stopAccessingSecurityScopedResource() } }
        guard Film.formats.contains(url.pathExtension.lowercased()),
              let size = try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize, size > 0 else {
            message = "Choose a QuickTime-compatible MP4, MOV or M4V video."; return
        }
        let film = Film(id: Film.digest(UUID().uuidString), title: url.deletingPathExtension().lastPathComponent,
                        ext: url.pathExtension.lowercased(), bytes: Int64(size))
        save(film, importing: url)
    }
    #endif

    func forget() {
        refreshID = UUID()
        busy = false
        jobs.values.forEach { $0.cancel() }
        saves.values.forEach { $0.cancel() }
        home = nil
        sharedIDs.removeAll()
        films.removeAll { !local.contains($0.id) }
        do { try Pairing.store(nil) } catch { message = "Couldn’t clear the saved code." }
    }

    @discardableResult
    func refresh(pairing: Home? = nil) async -> Bool {
        guard let source = pairing ?? home else { return false }
        let id = UUID()
        refreshID = id
        busy = true
        defer { if refreshID == id { busy = false } }
        do {
            let data = try await source.request(.library)
            let remote = try JSONDecoder().decode([Film].self, from: data)
            guard !Task.isCancelled, refreshID == id else { return false }
            guard remote.count <= 500, remote.allSatisfy(Self.valid), Set(remote.map(\.id)).count == remote.count else { throw HomeError.invalid }
            if let pairing {
                try Pairing.store(pairing)
                if pairing != home {
                    jobs.values.forEach { $0.cancel() }
                    saves.values.forEach { $0.cancel() }
                }
                home = pairing
            }
            sharedIDs = Set(remote.map(\.id))
            var byID = Dictionary(uniqueKeysWithValues: remote.map { ($0.id, $0) })
            for film in films {
                if let newer = byID[film.id], newer.updated >= film.updated { continue }
                if local.contains(film.id) || byID[film.id] != nil { byID[film.id] = film }
            }
            films = byID.values.sorted { $0.updated == $1.updated ? $0.title.localizedStandardCompare($1.title) == .orderedAscending : $0.updated > $1.updated }
            message = nil
            return true
        } catch {
            if !Task.isCancelled && refreshID == id { message = HomeError.unavailable.localizedDescription }
            return false
        }
    }

    func play(_ film: Film) {
        var url: URL?
        #if os(iOS)
        if local.contains(film.id) { url = Self.file(film) }
        #endif
        showing = Showing(film: film, file: url, home: home)
    }

    func mark(_ id: String, seconds: Double, duration: Double) {
        guard let i = films.firstIndex(where: { $0.id == id }) else { return }
        films[i].position = seconds
        films[i].duration = duration
        films[i].updated = Date()
        #if os(iOS)
        if local.contains(id) { try? Self.record(films[i]) }
        #endif
        if let home, sharedIDs.contains(id) {
            saves[id]?.cancel()
            saves[id] = Task { _ = try? await home.request(.progress(id, seconds: seconds, duration: duration)) }
        }
    }
}
