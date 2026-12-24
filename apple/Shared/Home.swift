// SPDX-License-Identifier: MIT OR Apache-2.0
import CryptoKit
import Foundation
import Network
import Security

struct Film: Identifiable, Codable, Hashable {
    let id: String
    let title: String
    let ext: String
    let bytes: Int64
    var position: Double = 0
    var duration: Double = 0
    var updated: Date = .distantPast
    var resume: Double { position >= 5 && (duration == 0 || duration - position > 10) ? position : 0 }
    var size: String { ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file) }
    var label: String { "\(ext.uppercased())  ·  \(size)" }
    static let formats = ["mp4", "m4v", "mov"]
    static func digest(_ input: String) -> String {
        SHA256.hash(data: Data(input.utf8)).prefix(16).map { String(format: "%02x", $0) }.joined()
    }
}

enum HomeRequest: Codable {
    case library, cover(String)
    case read(String, offset: Int64, length: Int)
    case progress(String, seconds: Double, duration: Double)
}

enum HomeError: LocalizedError {
    case unavailable, invalid, noFile
    var errorDescription: String? {
        switch self {
        case .unavailable: return "Can’t reach DeepCut Home. Check the code, Wi-Fi and Local Network access."
        case .invalid: return "This library needs a newer version of DeepCut."
        case .noFile: return "This video is no longer available. Refresh your library."
        }
    }
}

struct Home: Equatable {
    static let service = "_deepcut._tcp"
    static let chunk = 2 * 1024 * 1024
    static let alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
    static func generate() -> Home {
        var random = SystemRandomNumberGenerator()
        let letters = Array(alphabet)
        return Home(code: String((0..<20).map { _ in letters[Int.random(in: letters.indices, using: &random)] }))
    }
    static func parse(_ raw: String) -> Home? {
        let code = raw.uppercased().filter { !$0.isWhitespace && $0 != "-" }
        guard code.count == 20, code.allSatisfy({ alphabet.contains($0) }) else { return nil }
        return Home(code: code)
    }
    let code: String
    var name: String { "DeepCut-" + Film.digest("host:" + code).prefix(12) }
    var endpoint: NWEndpoint { .service(name: name, type: Self.service, domain: "local.", interface: nil) }
    var display: String { stride(from: 0, to: 20, by: 4).map { String(code.dropFirst($0).prefix(4)) }.joined(separator: "-") }

    // Network.framework authenticates both peers before any library data is exchanged.
    var parameters: NWParameters {
        let tls = NWProtocolTLS.Options()
        let security = tls.securityProtocolOptions
        let key = Data(SHA256.hash(data: Data(("DeepCut Home v1:" + code).utf8)))
        // A second pairing to the same endpoint must perform a fresh handshake.
        sec_protocol_options_set_tls_tickets_enabled(security, false)
        sec_protocol_options_set_tls_resumption_enabled(security, false)
        let identity = Data(name.utf8)
        sec_protocol_options_add_pre_shared_key(security,
            key.withUnsafeBytes { DispatchData(bytes: $0) } as __DispatchData,
            identity.withUnsafeBytes { DispatchData(bytes: $0) } as __DispatchData)
        sec_protocol_options_append_tls_ciphersuite(security, tls_ciphersuite_t(rawValue: 0x00A8)!)
        let tcp = NWProtocolTCP.Options()
        tcp.connectionTimeout = 8
        let options = NWParameters(tls: tls, tcp: tcp)
        return options
    }

    func request(_ message: HomeRequest, to peer: NWEndpoint? = nil) async throws -> Data {
        let settings = parameters
        if peer != nil { settings.requiredInterfaceType = .loopback }
        let connection = NWConnection(to: peer ?? endpoint, using: settings)
        return try await withTaskCancellationHandler {
            connection.begin()
            defer { connection.cancel() }
            do {
                try await connection.writeFrame(JSONEncoder().encode(message))
                let data = try await connection.readFrame(limit: Self.chunk)
                guard !data.isEmpty else { throw HomeError.noFile }
                return data
            } catch let error as HomeError { throw error }
            catch { throw HomeError.unavailable }
        } onCancel: { connection.cancel() }
    }
}

extension NWConnection {
    func begin() {
        start(queue: .global(qos: .userInitiated))
        DispatchQueue.global().asyncAfter(deadline: .now() + 20) { [weak self] in self?.cancel() }
    }

    private func readExactly(_ count: Int) async throws -> Data {
        try await withCheckedThrowingContinuation { continuation in
            receive(minimumIncompleteLength: count, maximumLength: count) { data, _, _, error in
                if let data, data.count == count { continuation.resume(returning: data) }
                else { continuation.resume(throwing: error ?? HomeError.unavailable as Error) }
            }
        }
    }

    func readFrame(limit: Int) async throws -> Data {
        let length = try await readExactly(4).reduce(0) { $0 * 256 + Int($1) }
        guard length <= limit else { throw HomeError.invalid }
        return length > 0 ? try await readExactly(length) : Data()
    }

    func writeFrame(_ content: Data) async throws {
        guard content.count <= Home.chunk else { throw HomeError.invalid }
        var count = UInt32(content.count).bigEndian
        var packet = Data(bytes: &count, count: 4)
        packet.append(content)
        try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
            send(content: packet, completion: .contentProcessed { error in
                if let error { continuation.resume(throwing: error) }
                else { continuation.resume() }
            })
        }
    }
}
