// SPDX-License-Identifier: MIT OR Apache-2.0
import SwiftUI
import AVKit
import UniformTypeIdentifiers
#if os(iOS)
import LocalAuthentication
#endif

@main
struct DeepCutApp: App {
    @StateObject private var library = Library()
    @Environment(\.scenePhase) private var phase
    #if os(iOS)
    @AppStorage("lock") private var lock = false
    @State private var verified = false
    @State private var unlocking = false
    #endif

    var body: some Scene {
        WindowGroup {
            Group {
                #if os(iOS)
                if lock && !verified {
                    Button { unlock() } label: { Label("Unlock DeepCut", systemImage: "lock.fill") }
                        .buttonStyle(.borderedProminent)
                } else {
                    CollectionView()
                }
                #else
                CollectionView()
                #endif
            }
            .environmentObject(library)
            .preferredColorScheme(.dark)
            .tint(.white)
            .onChange(of: phase) { _, next in
                #if os(iOS)
                if next == .background && lock && library.showing == nil { verified = false }
                #endif
                if next == .active && library.showing == nil && !library.busy {
                    #if os(iOS)
                    guard !lock || verified else { return }
                    #endif
                    Task { await library.refresh() }
                }
            }
        }
    }

    #if os(iOS)
    private func unlock() {
        guard !unlocking else { return }
        unlocking = true
        Task {
            defer { unlocking = false }
            verified = (try? await LAContext().evaluatePolicy(.deviceOwnerAuthentication,
                localizedReason: "Unlock your DeepCut library")) == true
        }
    }
    #endif
}

struct CollectionView: View {
    @EnvironmentObject private var library: Library
    @State private var connecting = false
    @State private var query = ""
    #if os(iOS)
    @State private var importing = false
    @AppStorage("lock") private var lock = false
    private let tileWidth: CGFloat = 156
    #else
    private let tileWidth: CGFloat = 370
    #endif

    private var results: [Film] {
        library.films.filter { query.isEmpty || $0.title.localizedCaseInsensitiveContains(query) }
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    HStack {
                        (Text("Deep") + Text("Cut").italic()).font(.largeTitle.bold()).tracking(-1)
                        Spacer()
                        if library.busy { ProgressView() }
                        controls
                    }
                    if let message = library.message {
                        Button { library.message = nil } label: {
                            Label(message, systemImage: "xmark.circle").font(.callout).multilineTextAlignment(.leading)
                        }
                    }
                    if library.films.isEmpty {
                        welcome
                    } else {
                        if query.isEmpty, let film = library.films.first(where: { $0.resume > 0 }) {
                            Button { library.play(film) } label: {
                                Artwork(film: film, wide: true)
                                    .overlay(alignment: .bottomLeading) {
                                        VStack(alignment: .leading, spacing: 6) {
                                            Text("Continue Watching").font(.subheadline.weight(.medium)).opacity(0.8)
                                            Label(film.title, systemImage: "play.fill").font(.title2.bold()).lineLimit(2)
                                        }.padding()
                                    }
                            }.movieStyle()
                        }
                        Text("Library").font(.title2.bold())
                        if results.isEmpty { Text("No matching videos.").foregroundStyle(.secondary) }
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: tileWidth), spacing: 22)], alignment: .leading, spacing: 30) {
                            ForEach(results) { film in
                                NavigationLink(value: film.id) {
                                    VStack(alignment: .leading, spacing: 9) {
                                        Artwork(film: film)
                                        Text(film.title).font(.headline).lineLimit(1)
                                        HStack(spacing: 6) {
                                            Text(film.label)
                                        }.font(.caption).foregroundStyle(.secondary)
                                    }
                                }.movieStyle()
                            }
                        }
                    }
                }.padding().frame(maxWidth: 1800)
            }
            .navigationDestination(for: String.self) { id in FilmDetails(id: id) }
            .navigationDestination(isPresented: $connecting) { PairView() }
            #if os(iOS)
            .searchable(text: $query, prompt: "Filter library")
            .refreshable { await library.refresh() }
            .fileImporter(isPresented: $importing, allowedContentTypes: [.movie], allowsMultipleSelection: true) { result in
                do { for url in try result.get() { library.loadFile(url) } }
                catch { library.message = error.localizedDescription }
            }
            #endif
            #if PERSONAL
            .navigationDestination(for: PersonalPage.self) { _ in PersonalSearch() }
            #endif
        }
        .task { if !library.busy { await library.refresh() } }
        .fullScreenCover(item: $library.showing) { showing in
            Cinema(showing: showing, save: { seconds, duration in
                library.mark(showing.film.id, seconds: seconds, duration: duration)
            }, fail: {
                library.showing = nil
                library.message = "This video couldn’t play. Check the format and connection."
            }).ignoresSafeArea()
        }
    }

    @ViewBuilder private var controls: some View {
        #if os(iOS)
        #if PERSONAL
        NavigationLink(value: PersonalPage.search) {
            Image(systemName: "magnifyingglass").padding(8).accessibilityLabel("Discover")
        }
        #endif
        Menu {
            Button { importing = true } label: { Label("Import Video", systemImage: "plus") }
            Button { connecting = true } label: { Label("Connect to Mac", systemImage: "desktopcomputer") }
            Toggle("Require Device Unlock", isOn: $lock)
            if library.home != nil {
                Button("Forget Mac", role: .destructive) { library.forget() }
            }
        } label: {
            Image(systemName: "ellipsis.circle").font(.title2).padding(8)
        }.accessibilityLabel("Library options")
        #else
        if library.home != nil {
            Button("Refresh") { Task { await library.refresh() } }.disabled(library.busy)
            Button("My Mac") { connecting = true }
        }
        #endif
    }

    private var welcome: some View {
        VStack(spacing: 20) {
            Image(systemName: "rectangle.stack.fill").font(.system(size: 48)).foregroundStyle(.secondary)
            Text(library.home == nil ? "Your movies, here." : "No videos available").font(.title.bold())
            Text(library.home == nil ? "Choose videos in DeepCut Home on your Mac, then connect on the same Wi-Fi." :
                    "Check that DeepCut Home is sharing videos on your Mac.")
                .foregroundStyle(.secondary).multilineTextAlignment(.center)
            Button(library.home == nil ? "Connect to Mac" : "Reconnect") { connecting = true }
                .buttonStyle(.borderedProminent).tint(.white).foregroundStyle(.black)
            #if os(iOS)
            Button("Import from Files") { importing = true }
            #if PERSONAL
            NavigationLink("Discover", value: PersonalPage.search)
            #endif
            #endif
        }.frame(maxWidth: .infinity).padding(.vertical, 78)
    }
}

private extension View {
    @ViewBuilder func movieStyle() -> some View {
        #if os(tvOS)
        buttonStyle(.card)
        #else
        buttonStyle(.plain)
        #endif
    }
}

struct FilmDetails: View {
    let id: String
    @EnvironmentObject private var library: Library
    @Environment(\.dismiss) private var dismiss
    @State private var confirm = false

    var body: some View {
        ScrollView {
            if let film = library.films.first(where: { $0.id == id }) {
                VStack(alignment: .leading, spacing: 20) {
                    Artwork(film: film, wide: true)
                    Text(film.title).font(.largeTitle.bold())
                    Text(film.label).foregroundStyle(.secondary)
                    Button { library.play(film) } label: {
                        Label(film.resume > 0 ? "Resume" : "Play", systemImage: "play.fill")
                            .font(.headline).frame(maxWidth: .infinity).padding(.vertical, 6)
                    }.buttonStyle(.borderedProminent).tint(.white).foregroundStyle(.black)
                    #if os(iOS)
                    if let progress = library.downloads[id] {
                        Label("Downloading \(Int(progress * 100))%", systemImage: "arrow.down.circle")
                            .monospacedDigit()
                        Button("Cancel Download") { library.cancel(film) }
                    } else if library.local.contains(id) {
                        Button("Remove Download", role: .destructive) { confirm = true }
                            .confirmationDialog("Remove this video from this device?", isPresented: $confirm) {
                                Button("Remove Download", role: .destructive) {
                                    library.remove(film)
                                    dismiss()
                                }
                            }
                    } else {
                        Button { library.save(film) } label: {
                            Label("Save Offline", systemImage: "arrow.down.circle")
                        }
                    }
                    #endif
                    if let message = library.message { Text(message).foregroundStyle(.secondary) }
                }.padding().frame(maxWidth: 1060)
            } else {
                Text("This video is no longer in your library.").padding()
            }
        }
    }
}

struct Artwork: View {
    let film: Film
    var wide = false
    @EnvironmentObject private var library: Library
    @State private var image: UIImage?
    private static let cache = NSCache<NSString, UIImage>()

    var body: some View {
        Color(white: 0.115).aspectRatio(wide ? 1.98 : 1.5, contentMode: .fit)
            .overlay {
                if let image {
                    GeometryReader { geo in
                        Image(uiImage: image).resizable().scaledToFill()
                            .frame(width: geo.size.width, height: geo.size.height).clipped()
                    }
                } else {
                    Image(systemName: "film").font(.largeTitle).opacity(0.4)
                }
            }
            .overlay {
                if wide { LinearGradient(colors: [.clear, .black.opacity(0.88)], startPoint: .center, endPoint: .bottom) }
            }
            #if os(iOS)
            .overlay(alignment: .topTrailing) {
                if let progress = library.downloads[film.id] {
                    HStack(spacing: 5) {
                        ZStack {
                            Circle().stroke(.white.opacity(0.32), lineWidth: 2)
                            Circle().trim(from: 0, to: progress).stroke(.white, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                                .rotationEffect(.degrees(-90))
                        }.frame(width: 17, height: 17)
                        Text("\(Int(progress * 100))%").font(.caption.bold()).monospacedDigit()
                    }
                    .padding(7).background(.black.opacity(0.72), in: Capsule()).padding(8)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel("Download progress: \(Int(progress * 100)) percent")
                } else if library.local.contains(film.id) {
                    Image(systemName: "checkmark").font(.system(size: 13, weight: .bold))
                        .frame(width: 28, height: 28).background(.black.opacity(0.72), in: Circle())
                        .padding(8).accessibilityLabel("Available offline")
                }
            }
            #endif
            .overlay(alignment: .bottom) {
                if film.resume > 0 && film.duration > 0 {
                    ProgressView(value: min(film.resume / film.duration, 1)).tint(.white)
                        .accessibilityLabel("Watched")
                }
            }
            .clipShape(RoundedRectangle(cornerRadius: wide ? 20 : 12, style: .continuous))
            .task(id: film.id) {
                image = Self.cache.object(forKey: film.id as NSString)
                guard image == nil else { return }
                var loaded: UIImage?
                #if os(iOS)
                if library.local.contains(film.id) {
                    let generator = AVAssetImageGenerator(asset: AVURLAsset(url: Library.file(film)))
                    generator.appliesPreferredTrackTransform = true
                    generator.maximumSize = CGSize(width: 960, height: 640)
                    if let frame = try? await generator.image(at: CMTime(seconds: 2, preferredTimescale: 600)) {
                        loaded = UIImage(cgImage: frame.image)
                    }
                } else {
                    loaded = await remoteCover()
                }
                #else
                loaded = await remoteCover()
                #endif
                if !Task.isCancelled, let loaded {
                    Self.cache.countLimit = 48
                    Self.cache.setObject(loaded, forKey: film.id as NSString)
                    image = loaded
                }
            }
    }

    private func remoteCover() async -> UIImage? {
        guard let home = library.home else { return nil }
        for attempt in 0..<3 {
            if attempt > 0 { try? await Task.sleep(for: .seconds(2)) }
            guard !Task.isCancelled else { return nil }
            if let bytes = try? await home.request(.cover(film.id)) { return UIImage(data: bytes) }
        }
        return nil
    }
}
