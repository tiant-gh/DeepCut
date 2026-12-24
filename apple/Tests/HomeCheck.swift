// SPDX-License-Identifier: MIT OR Apache-2.0
import Foundation
import Network

@main
struct HomeCheck {
    @MainActor static func main() async throws {
        let home = Home.generate()
        precondition(Home.parse(home.display.lowercased()) == home)
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        let file = root.appendingPathComponent("Shared.mp4")
        let bytes = Data((0...255).map(UInt8.init))
        try bytes.write(to: file)
        try bytes.write(to: root.appendingPathComponent("Not shared.mp4"))
        let link = root.appendingPathComponent("Link.mp4")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: file)
        let shelf = Shelf(files: [file, link])
        let server = try HomeServer(home: home, shelf: shelf, files: [], loopback: true)
        defer { server.stop() }
        server.listener.start(queue: .main)
        for _ in 0..<100 where (server.listener.port?.rawValue ?? 0) == 0 { try await Task.sleep(nanoseconds: 20_000_000) }
        guard let port = server.listener.port else { throw HomeError.unavailable }
        let endpoint = NWEndpoint.hostPort(host: "127.0.0.1", port: port)
        func list() async throws -> [Film] {
            try JSONDecoder().decode([Film].self, from: await home.request(.library, to: endpoint))
        }
        let films = try await list()
        precondition(films.count == 1 && films[0].title == "Shared")
        let id = films[0].id
        let part = try await home.request(.read(id, offset: 90, length: 73), to: endpoint)
        precondition(part == bytes[90..<163])
        _ = try await home.request(.progress(id, seconds: 12, duration: 100), to: endpoint)
        defer { UserDefaults.standard.removeObject(forKey: id) }
        let resumed = try await list()
        precondition(resumed[0].resume == 12)
        for invalid in [HomeRequest.read(id, offset: -1, length: 1),
                        .read(id, offset: 0, length: Int.max),
                        .read("Not shared.mp4", offset: 0, length: 1)] {
            do { _ = try await home.request(invalid, to: endpoint); fatalError("unexpected data") }
            catch HomeError.noFile { }
        }
        do { _ = try await Home.generate().request(.library, to: endpoint); fatalError("incorrect key accepted") }
        catch { }
        print("Passed: pairing, selection, byte ranges, progress, access boundaries.")
    }
}
