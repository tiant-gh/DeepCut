// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI
import UniformTypeIdentifiers

enum PersonalPage: Hashable { case search }

private struct Response: Decodable {
    struct Result: Decodable { let title: String; let subtitle: String; let link: String }
    struct File: Decodable { let index: Int; let name: String; let bytes: Int64 }
    let results: [Result]?
    let files: [File]?
    let hash: String?
    let url: URL?
}

private enum Engine {
    private static let queue = DispatchQueue(label: "app.deepcut.personal", qos: .userInitiated)
    static func run(_ action: String, _ fields: [String: Any] = [:]) async throws -> Response {
        var request = fields
        request["action"] = action
        let input = String(decoding: try JSONSerialization.data(withJSONObject: request), as: UTF8.self)
        return try await withCheckedThrowingContinuation { continuation in
            queue.async {
                guard let raw = input.withCString({ deepcut_call($0) }) else {
                    continuation.resume(throwing: HomeError.unavailable)
                    return
                }
                defer { deepcut_free(raw) }
                do {
                    let bytes = Data(bytes: raw, count: strlen(raw))
                    continuation.resume(returning: try JSONDecoder().decode(Response.self, from: bytes))
                } catch { continuation.resume(throwing: error) }
            }
        }
    }
}

struct PersonalSearch: View {
    @EnvironmentObject private var library: Library
    @State private var query = ""
    @State private var results: [Response.Result] = []
    @State private var files: [Response.File] = []
    @State private var hash = ""
    @State private var importing = false
    @State private var status: String?
    @State private var working = false
    @State private var ticket = UUID()
    @State private var playing = false

    var body: some View {
        List {
            Section {
                TextField("Title, magnet or torrent URL", text: $query, axis: .vertical)
                    .lineLimit(1...3).autocorrectionDisabled().textInputAutocapitalization(.never)
                    .submitLabel(.search).onSubmit(submit)
                HStack {
                    Button("Search or Open", action: submit).disabled(working || query.isEmpty)
                    Spacer()
                    Button("Import .torrent") { importing = true }.disabled(working)
                }.buttonStyle(.borderless)
            }
            if working { ProgressView().frame(maxWidth: .infinity) }
            if let message = status ?? library.message { Text(message).foregroundStyle(.secondary) }
            if !files.isEmpty {
                Section("Select a video") {
                    ForEach(files, id: \.index) { file in
                        Button {
                            request("play", ["index": file.index], file: file)
                        } label: {
                            Label {
                                Text(file.name).lineLimit(3)
                                Text(ByteCountFormatter.string(fromByteCount: file.bytes, countStyle: .file))
                                    .font(.caption).foregroundStyle(.secondary)
                            } icon: { Image(systemName: "play.circle") }
                        }.disabled(working)
                    }
                    Button("Stop", role: .destructive, action: stop)
                }
            }
            if !results.isEmpty {
                Section("Results") {
                    ForEach(Array(results.enumerated()), id: \.offset) { _, item in
                        Button { open(["link": item.link]) } label: {
                            VStack(alignment: .leading, spacing: 6) {
                                Text(item.title).font(.headline).lineLimit(3)
                                Text(item.subtitle).font(.subheadline).foregroundStyle(.secondary)
                            }
                        }.disabled(working)
                    }
                }
            }
        }
        .navigationTitle("Discover")
        .fileImporter(isPresented: $importing, allowedContentTypes: [UTType(filenameExtension: "torrent") ?? .data]) { result in
            do {
                let url = try result.get()
                let access = url.startAccessingSecurityScopedResource()
                defer { if access { url.stopAccessingSecurityScopedResource() } }
                guard url.pathExtension.lowercased() == "torrent",
                      let size = try url.resourceValues(forKeys: [.fileSizeKey]).fileSize,
                      (1...8_388_608).contains(size) else { throw HomeError.invalid }
                open(["torrent": try Data(contentsOf: url).base64EncodedString()])
            } catch { status = "Choose a .torrent file smaller than 8 MB." }
        }
        .onChange(of: library.showing?.id) { _, next in if next == nil && playing { stop() } }
        .onDisappear { if !playing { stop() } }
    }

    private func submit() {
        let text = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, !working else { return }
        if ["magnet", "https", "http"].contains(URL(string: text)?.scheme?.lowercased() ?? "") {
            open(["link": text])
        } else {
            if !files.isEmpty { stop() }
            request("search", ["text": text])
        }
    }

    private func open(_ source: [String: String]) {
        var requestFields = source
        requestFields["root"] = URL.cachesDirectory.appendingPathComponent("Playback", isDirectory: true).path
        files = []
        request("open", requestFields)
    }

    private func request(_ action: String, _ fields: [String: Any], file: Response.File? = nil) {
        let current = UUID()
        ticket = current
        working = true
        status = nil
        library.message = nil
        Task {
            defer { if current == ticket { working = false } }
            do {
                let reply = try await Engine.run(action, fields)
                guard current == ticket else { return }
                if let rows = reply.results {
                    results = rows
                    if rows.isEmpty { status = "No matches. Try a different title." }
                } else if let videos = reply.files, let id = reply.hash {
                    files = videos.sorted { $0.bytes > $1.bytes }
                    hash = id
                } else if let file, let url = reply.url, url.host == "127.0.0.1" || url.host == "localhost" || url.host == "[::1]" {
                    let name = URL(fileURLWithPath: file.name)
                    let film = Film(id: Film.digest(hash + ":" + String(file.index)),
                        title: name.deletingPathExtension().lastPathComponent, ext: name.pathExtension.lowercased(), bytes: file.bytes)
                    playing = true
                    library.showing = Showing(film: film, file: url, home: nil)
                } else { throw HomeError.invalid }
            } catch {
                if current == ticket {
                    status = action == "search" ? "Search is unavailable. Try a link or file." :
                        "Couldn’t open this video. Check for peers and a compatible MP4, MOV or M4V file."
                }
            }
        }
    }

    private func stop() {
        ticket = UUID()
        playing = false
        working = false
        files = []
        Task { _ = try? await Engine.run("stop") }
    }
}
