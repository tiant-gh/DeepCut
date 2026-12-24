# DeepCut

A personal movie and TV library for Windows and macOS. Browse Discovery, open a magnet link or torrent, and play while downloading. Completed files stay on your device. DeepCut groups shows by season, finds subtitles, and keeps your playback position.

## Installation

[Download the latest release](https://github.com/tiant-gh/DeepCut/releases/latest) while signed in to an account with repository access. Choose an installer under **Assets**, not the source archive.

| Computer | File | Install |
| --- | --- | --- |
| Windows 11 or Windows 10 x64 | `DeepCut-…-Windows-x64-Setup.exe` | Run setup and launch DeepCut from Start. Setup may need internet access to install Microsoft Edge WebView2. |
| Mac with Apple silicon or Intel, macOS 12+ | `DeepCut-…-macOS-universal.dmg` | Open the disk image, drag DeepCut into Applications, eject the image, then open the app from Applications. |

These are personal builds. The Windows executable has no publisher certificate. The Mac app is ad hoc signed and not notarized. Your system may warn about or block the first launch. If you trust the download and macOS asks for confirmation, see [Apple’s instructions](https://support.apple.com/102445). To check a download against `SHA256SUMS.txt`, use `Get-FileHash <file>` in PowerShell or `shasum -a 256 <file>` in Terminal.

[Read the user guide](README-DEEPCUT.md) for playback, subtitle timing, storage, and privacy settings. Your library and downloads are local to each computer. Peers can receive pieces while you download; sharing stops after completion by default. Use media you have permission to share.

## Building

Install Node.js 22+, Rust via rustup (see `rust-toolchain.toml`), and the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/). The [installer workflow](.github/workflows/installers.yml) contains the full commands, including the Windows MSVC/MinGW setup and the two Mac architectures.

From the project root, run `npm ci --prefix ui`. For a native Apple silicon build, run:

```sh
bash scripts/build-ffmpeg.sh aarch64-apple-darwin src-tauri/binaries
npm --prefix ui run tauri -- build --bundles app --config src-tauri/tauri.sidecar.conf.json -- --locked
```

On an Intel Mac, substitute `x86_64-apple-darwin`. On Windows x64 use Git Bash with MinGW on PATH, set `MAKE=mingw32-make` for the helper build, substitute `x86_64-pc-windows-msvc`, and use `--bundles nsis`. The Windows app itself uses Rust MSVC. Output is under `target/release/bundle`.

Run **Actions → DeepCut installers → Run workflow** for test builds. A matching version tag such as `v0.4.0` builds both installers and prepares a draft release with checksums and the matching FFmpeg source.

## Credits

Based on [TorrentPlayer 0.3.3](https://github.com/torrentplayer/torrentplayer). Source code is available under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). See [third-party notices](THIRD_PARTY_NOTICES.md) and [artwork credits](FILM-CREDITS.md). The separate FFmpeg helper is built from verified LGPL source by [this script](scripts/build-ffmpeg.sh). Technical notes inherited from TorrentPlayer describe the upstream project; use the workflow and guide above for DeepCut.
