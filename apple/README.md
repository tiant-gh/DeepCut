# DeepCut for iPhone, iPad and Apple TV

Watch a video from Files on your phone, or choose movies on your Mac and play them on another screen. A ring on a movie shows the download. A check means the movie is on the device. The line along the bottom is how far you've watched.

These are development builds for iOS/iPadOS 17+ and tvOS 17+. They aren't signed for distribution or published on the App Store or TestFlight.

| Xcode scheme | What it does |
| --- | --- |
| **DeepCut** | Import compatible movies from Files, stream from your Mac, save offline, and optionally lock the library with device authentication. |
| **DeepCutPersonal** | All of the above, plus on-device search, magnets, torrent URLs and .torrent files using the Rust engine. |
| **DeepCutTV** | Browse and play videos shared from your Mac using the Apple TV remote. No torrent engine or offline storage on the TV. |

## Install on your device

1. Use a Mac with full Xcode and the platform for your device installed. The project was built with Xcode 26.3. Open **apple/DeepCut.xcodeproj**. The general iOS and TV apps have no Rust build step.
2. For **DeepCutPersonal**, first follow the engine step below unless the project already has the matching device library.
3. Choose your scheme in the Xcode toolbar. In the project navigator, select **DeepCut**, then the matching target under **Targets → Signing & Capabilities**. Select your own Apple development team, keep automatic signing enabled and set a unique bundle identifier for that target.
4. Connect your iPhone or iPad, or pair your Apple TV through Xcode's **Devices and Simulators** window. Select the device as the run destination and press **⌘R**. Complete any trust or Developer Mode prompts on the device.

The unsigned IPA files in the **Apple builds** workflow are build outputs. They need signing and provisioning before physical installation. For a quick preview without a device, run **DeepCut** in an iPhone simulator.

## Watch a movie

- On iPhone or iPad, choose **Import from Files**. This copies a video into the app. Removing the copy leaves the original alone.
- To watch from your Mac, run **DeepCut Home** on macOS 14 or later. Choose videos, then **Start Sharing**. On the same local network, open **Connect to Mac** on the other device. Scan the QR code on iOS or enter the code on Apple TV. Allow local network access when asked.
- Keep the Mac awake and the helper open. Only selected files are shared. Anyone with the current code on your network can read them and update progress. **Stop Sharing** revokes that code. Pair again after restarting the helper. Saved offline copies stay on the device.
- For **Personal**, open **Discover**, enter a title or link, or import a torrent file, then select a video. Playback uses a foreground cache and can upload pieces to peers while downloading. Closing the player stops that session. This is separate from the Mac download queue.

Use MP4, MOV or M4V files with video and audio that the device can play. This first version uses Apple's native player and embedded tracks. It doesn't include the desktop transcoder, subtitle search, or the complete desktop discovery catalog.

## Build from source

Run commands from the repository root. The Xcode project is included. XcodeGen is needed only to regenerate it after changing the project spec.

For **DeepCutPersonal** on a physical iPhone or iPad, use Rust with rustup:

```sh
rustup target add aarch64-apple-ios
cargo build --locked --release -p deepcut-apple --target aarch64-apple-ios
```

This creates `target/aarch64-apple-ios/release/libdeepcut_apple.a`. Alternatively, place the same commit's **device-engine** artifact there. For a Personal simulator build, replace the target in both commands with `aarch64-apple-ios-sim` on Apple silicon or `x86_64-apple-ios` on Intel.

To build the optional Mac helper, run `bash apple/build-home.sh` and unzip the result in `target/apple`. The helper is ad hoc signed. It does not replace your desktop app.

For CI or agents, run `bash apple/build-device.sh DeepCut`, substituting **DeepCutTV** or **DeepCutPersonal** as appropriate. The script writes unsigned device packages to `target/apple`. Build the Rust archive first for Personal. Keep signing credentials local to Xcode. The pairing integration test in `Tests/HomeCheck.swift` uses loopback and synthetic files.

DeepCut by [tiant-gh](https://github.com/tiant-gh/DeepCut) builds on [TorrentPlayer](https://github.com/torrentplayer/torrentplayer). The Personal edition uses its Rust torrent, search and streaming components. See the repository's MIT and Apache 2.0 licenses and credits.
