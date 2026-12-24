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

## Set up update signing once

Run `npm --prefix ui run tauri -- signer generate -w <absolute-path-outside-the-repo>` on a trusted machine. Choose a password. Back up the key and password securely: installed apps trust this public key, so losing the private key requires a manual upgrade. Never commit either private value.

In **Settings → Secrets and variables → Actions** on GitHub, create:

- **Variable** `TAURI_SIGNING_PUBLIC_KEY`: the contents of the generated `.pub` file, not its path.
- **Secret** `TAURI_SIGNING_PRIVATE_KEY`: the contents of the private key file.
- **Secret** `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the password entered when generating the key.

Only the public value is compiled into the app. Without it, local builds report that updates are unavailable and make no update requests. Only the tagged draft job uses the private key. Protect release tags and restrict who can change the workflow and signing configuration. The updater signature does not replace Windows publisher signing or Apple notarization.

## Publishing a release

1. Update the version in `Cargo.toml` and `ui/package.json`, refresh both lockfiles, review third-party notices and film credits, and update the changelog and README download links.
2. **Actions → DeepCut installers → Run workflow** builds one or both platforms for testing. A tag matching the app version, such as `v0.4.1`, builds both and stages a draft release. The first release used the unprefixed tag `0.4.0`.
3. The Windows job runs setup in a fresh profile, checks the helper and looks for a responsive window. The Mac job checks both architectures, ad hoc signing and the disk image. Test opening the packaged app on each platform and check the version. Document signing and any known limitations in the notes.
4. The draft job signs the final NSIS `.exe` and universal `.app.tar.gz` using `tauri signer sign --app-version <version>`. The archive contains the same signed `DeepCut.app` as the DMG. `node scripts/release-manifest.mjs release-assets <tag>` expects both installers, the app archive, both adjacent `.sig` files and the FFmpeg source. It generates `install.json`, `latest.json` (with embedded signatures) and `SHA256SUMS.txt`. Re-sign and regenerate if assets change.
5. Review the draft and digests, then publish as the latest stable release. Check `https://github.com/tiant-gh/DeepCut/releases/latest/download/latest.json` signed out. On a previous updater-enabled install of each platform, check **Settings → About**, install, and verify the new version after restart. Users of 0.4.0 must install an updater-enabled build manually once.
