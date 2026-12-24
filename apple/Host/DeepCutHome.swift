// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI
import Network
import CoreImage.CIFilterBuiltins
import UniformTypeIdentifiers

@main
struct DeepCutHome: App {
    var body: some Scene {
        Window("DeepCut Home", id: "home") {
            SharingView().frame(width: 620, height: 420)
        }
        .windowResizability(.contentSize)
        .windowStyle(.hiddenTitleBar)
    }
}

struct SharingView: View {
    @State private var selection: [URL] = []
    @State private var server: HomeServer?
    @State private var home = Home.generate()
    @State private var ready = false
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 22) {
            HStack {
                (Text("Deep") + Text("Cut").italic()).font(.title.bold()).tracking(-1)
                Text("Home").font(.title).foregroundStyle(.secondary)
                Spacer()
                if server != nil {
                    Label(ready ? "Sharing" : "Starting…", systemImage: "dot.radiowaves.left.and.right")
                }
            }
            if ready {
                HStack(spacing: 30) {
                    if let qr = qrCode {
                        Image(nsImage: qr).interpolation(.none).resizable().frame(width: 158, height: 158)
                            .padding(18).background(.white, in: RoundedRectangle(cornerRadius: 18))
                            .accessibilityLabel("Pairing QR code")
                    }
                    VStack(alignment: .leading, spacing: 14) {
                        Text("Connect a device").font(.title2.bold())
                        Text("Scan in DeepCut on iPhone or iPad. On Apple TV, enter this code.")
                        Text(home.display).font(.system(size: 17, weight: .medium, design: .monospaced))
                            .textSelection(.enabled).minimumScaleFactor(0.75).lineLimit(1)
                        Text("Anyone with this code on your local network can play or save these videos. Keep this Mac awake.")
                            .foregroundStyle(.secondary)
                    }
                }.frame(maxHeight: .infinity)
            } else if selection.isEmpty {
                ContentUnavailableView("Watch on your other screens", systemImage: "tv.and.mediabox",
                    description: Text("Choose saved MP4, MOV or M4V files to share on your local network. You decide when sharing starts and stops."))
            } else {
                List(selection, id: \.self) { url in
                    Label(url.lastPathComponent, systemImage: "film").lineLimit(1)
                }.clipShape(RoundedRectangle(cornerRadius: 12))
            }
            if let error { Text(error).foregroundStyle(.red).lineLimit(2) }
            HStack {
                if server == nil {
                    Button(selection.isEmpty ? "Choose Videos…" : "Change Selection…", action: choose)
                }
                if !selection.isEmpty { Text("\(selection.count) selected").foregroundStyle(.secondary) }
                Spacer()
                if server == nil {
                    Button("Start Sharing", action: start).disabled(selection.isEmpty).keyboardShortcut(.defaultAction)
                } else {
                    Button("Stop Sharing", role: .destructive, action: stop)
                }
            }.controlSize(.large)
        }
        .padding(32)
        .onDisappear { stop() }
    }

    private var qrCode: NSImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(home.code.utf8)
        guard let output = filter.outputImage,
              let cg = CIContext().createCGImage(output, from: output.extent) else { return nil }
        return NSImage(cgImage: cg, size: output.extent.size)
    }

    private func choose() {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = false
        panel.allowedContentTypes = Film.formats.compactMap { UTType(filenameExtension: $0) }
        if panel.runModal() == .OK {
            selection = panel.urls.filter { Film.formats.contains($0.pathExtension.lowercased()) }
            error = nil
            if selection.count > 500 { selection = []; error = "Choose up to 500 videos." }
        }
    }

    private func start() {
        do {
            error = nil
            let instance = try HomeServer(home: home, shelf: Shelf(files: selection), files: selection)
            server = instance
            instance.listener.stateUpdateHandler = { [weak instance] state in
                Task { @MainActor in
                    guard let instance, server === instance else { return }
                    switch state {
                    case .ready: ready = true
                    case .failed:
                        stop()
                        error = "Can’t share on this network. Check Local Network access in System Settings."
                    default: break
                    }
                }
            }
            instance.listener.start(queue: .main)
        } catch { self.error = error.localizedDescription }
    }

    private func stop() {
        server?.listener.stateUpdateHandler = nil
        server?.stop()
        server = nil
        ready = false
        home = Home.generate()
    }
}
