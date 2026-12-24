# Building and releasing DeepCut

To install the app, use the [download guide](../INSTALL.md). This page is for contributors. Design notes elsewhere in this folder describe the original [TorrentPlayer 0.3.3](https://github.com/torrentplayer/torrentplayer/tree/v0.3.3) codebase and may differ from DeepCut.

## Building locally

Use Node.js 22, npm, rustup (the toolchain is pinned in `rust-toolchain.toml`), and the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/). Run from the project root. The helper build downloads and checks the pinned FFmpeg source.

```sh
npm ci --prefix ui
npm --prefix ui run check
npm --prefix ui test
```

**Mac:** Install the Xcode command line tools. On Apple silicon run the following; on Intel substitute `x86_64-apple-darwin`.

```sh
bash scripts/build-ffmpeg.sh aarch64-apple-darwin src-tauri/binaries
npm --prefix ui run tauri -- build --bundles app --config src-tauri/tauri.sidecar.conf.json -- --locked
```

For a universal disk image, build the native app on Apple silicon first. Then:

```sh
rustup target add x86_64-apple-darwin
bash scripts/build-ffmpeg.sh x86_64-apple-darwin src-tauri/binaries
npm --prefix ui run tauri -- build --target x86_64-apple-darwin --bundles app --config src-tauri/tauri.sidecar.conf.json -- --locked
bash scripts/package-mac.sh
```

**Windows x64:** Use the Rust MSVC toolchain with Visual Studio C++ build tools and the Windows SDK. In Git Bash, make MinGW GCC and `mingw32-make` available for FFmpeg. Use the [workflow](../.github/workflows/installers.yml) for the runner’s exact paths and temporary directory setup.

```sh
MAKE=mingw32-make bash scripts/build-ffmpeg.sh x86_64-pc-windows-msvc src-tauri/binaries
npm --prefix ui run tauri -- build --bundles nsis --config src-tauri/tauri.sidecar.conf.json -- --locked
```

Look in `target/release/bundle`. Run `cargo test -p torrentplayer-app --locked` after building the frontend. The Windows smoke test installs an app; use it only on a disposable test machine.

## Publishing a release

1. Update the version in `Cargo.toml` and `ui/package.json`, refresh both lockfiles, review third-party notices and film credits, and update the changelog and README download links.
2. **Actions → DeepCut installers → Run workflow** builds one or both platforms for testing. A tag matching the app version, such as `v0.4.1`, builds both and stages a draft release. The first release used the unprefixed tag `0.4.0`.
3. The Windows job runs setup in a fresh profile, checks the helper and looks for a responsive window. The Mac job checks both architectures, ad hoc signing and the disk image. Test opening the packaged app on each platform and check the version. Document signing and any known limitations in the notes.
4. The draft job runs `node scripts/release-manifest.mjs release-assets <tag>` with both installers and the matching FFmpeg source assembled in one folder. It generates `install.json` and `SHA256SUMS.txt`. If an asset changes, regenerate both. Compare the uploaded digests, review the draft, then publish and check the latest release and its download links when signed out.
