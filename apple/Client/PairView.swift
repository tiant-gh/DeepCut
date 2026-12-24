// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI
#if os(iOS)
import VisionKit
import AVFoundation
#endif

struct PairView: View {
    @EnvironmentObject private var library: Library
    @Environment(\.dismiss) private var dismiss
    @State private var code = ""
    @State private var scanning = false
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 22) {
            Text("Connect to Mac").font(.largeTitle.bold())
            Text("Open DeepCut Home on your Mac and start sharing. Enter the code shown there.")
                .foregroundStyle(.secondary)
            TextField("Pairing code", text: $code)
                #if os(iOS)
                .textInputAutocapitalization(.characters)
                .autocorrectionDisabled()
                #endif
                .font(.body.monospaced())
                .onSubmit(connect)
                #if os(iOS)
                .textFieldStyle(.roundedBorder)
                .keyboardType(.asciiCapable)
                #endif
            if let problem = error ?? library.message { Text(problem).font(.callout) }
            if library.busy { ProgressView("Connecting…") }
            else {
                Button("Connect", action: connect).buttonStyle(.borderedProminent).tint(.white).foregroundStyle(.black)
                #if os(iOS)
                if DataScannerViewController.isSupported {
                    Button {
                        Task {
                            if await AVCaptureDevice.requestAccess(for: .video), DataScannerViewController.isAvailable {
                                scanning = true
                            } else { error = "Allow camera access in Settings, or enter the code manually." }
                        }
                    } label: { Label("Scan QR Code", systemImage: "qrcode.viewfinder") }
                }
                #endif
                if library.home != nil {
                    Button("Forget Mac", role: .destructive) {
                        library.forget()
                        dismiss()
                    }
                }
            }
            Spacer()
        }
        .padding().frame(maxWidth: 820)
        #if os(iOS)
        .sheet(isPresented: $scanning) {
            NavigationStack {
                CodeScanner { result in
                    guard scanning, Home.parse(result) != nil else { return }
                    code = result
                    scanning = false
                    connect()
                }
                .navigationTitle("Scan DeepCut Home")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { Button("Cancel") { scanning = false } }
            }
        }
        #endif
    }

    private func connect() {
        guard !library.busy else { return }
        guard let home = Home.parse(code) else { error = "Enter all 20 characters of the code."; return }
        error = nil
        Task { if await library.refresh(pairing: home) { dismiss() } }
    }
}

#if os(iOS)
private struct CodeScanner: UIViewControllerRepresentable {
    let found: (String) -> Void
    final class Reader: NSObject, DataScannerViewControllerDelegate {
        let found: (String) -> Void
        init(found: @escaping (String) -> Void) { self.found = found }
        func dataScanner(_ dataScanner: DataScannerViewController, didAdd addedItems: [RecognizedItem],
                         allItems: [RecognizedItem]) {
            for item in addedItems {
                if case let .barcode(code) = item, let string = code.payloadStringValue { found(string) }
            }
        }
    }
    func makeCoordinator() -> Reader { Reader(found: found) }
    func makeUIViewController(context: Context) -> DataScannerViewController {
        let scanner = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])])
        scanner.delegate = context.coordinator
        try? scanner.startScanning()
        return scanner
    }
    func updateUIViewController(_ controller: DataScannerViewController, context: Context) {}
    static func dismantleUIViewController(_ controller: DataScannerViewController, coordinator: Reader) {
        controller.stopScanning()
    }
}
#endif
