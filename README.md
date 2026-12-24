# DeepCut

DeepCut is a free, open-source movie and TV player for Mac and Windows. Open a torrent, press **Play**, and start watching as soon as enough of the video has arrived. The download continues in the background while DeepCut is open. Come back tomorrow and the same poster takes you right back to where you stopped.

[**Download for Mac**](https://github.com/tiant-gh/DeepCut/releases/download/v0.5.0/DeepCut-0.5.0-macOS-universal.dmg) · [**Download for Windows**](https://github.com/tiant-gh/DeepCut/releases/download/v0.5.0/DeepCut-0.5.0-Windows-x64-Setup.exe) · [All releases](https://github.com/tiant-gh/DeepCut/releases) · [Install with an agent](INSTALL.md#installing-with-an-agent)

![DeepCut Library with Tears of Steel ready to resume and five posters showing offline and downloading titles](docs/images/library.jpg)

## Installation

Choose one installer. You don’t need a GitHub account, a separate torrent client, or any developer tools.

| Computer | Download DeepCut 0.5.0 | What to do |
| --- | --- | --- |
| Mac · macOS 12 or later · Apple silicon or Intel | [Mac disk image](https://github.com/tiant-gh/DeepCut/releases/download/v0.5.0/DeepCut-0.5.0-macOS-universal.dmg) | Open the image, drag **DeepCut** to **Applications**, eject the image, then open DeepCut from Applications. |
| Windows 10 or 11 · x64 | [Windows setup](https://github.com/tiant-gh/DeepCut/releases/download/v0.5.0/DeepCut-0.5.0-Windows-x64-Setup.exe) | Run setup, then open **DeepCut** from Start. Stay online in case setup needs to install Microsoft WebView2. |

**First launch:** macOS may block the app because it’s ad hoc signed and not notarized. Windows may warn about an unknown publisher because the installer is unsigned. [Check your download or get help opening the app](INSTALL.md).

**iPhone, iPad, or Apple TV?** The [Apple client guide](apple/README.md) explains how to build and sign the development apps in Xcode and pair them with a Mac. They aren’t available on the App Store or TestFlight.

## Watch your first film

1. Open **Discovery**. Try *Sintel*, a short film from the Blender Foundation, in **Open Films & Classics**. You can also paste a magnet link into search or drop a `.torrent` file onto the window.
2. Choose **Play** to watch now or the download arrow to save for later. If there are several versions, compare the audio language, picture quality, file size, and number of people sharing each one.
3. Open **Library** to resume watching. A ring shows the download and turns into a checkmark when the title is available offline. The horizontal bar shows how much you’ve watched. For a series, select the poster to choose a season and episode.

| Find a version that fits | See how much is left |
| --- | --- |
| [![Discovery comparing three sample releases of Sintel](docs/images/search.jpg)](docs/images/search.jpg) | [![Sintel download details with Resume and Pause Download controls](docs/images/details.jpg)](docs/images/details.jpg) |

DeepCut looks for English subtitles automatically. Open **CC** in the player to choose a different language, adjust timing, or change the text size and background. On a Mac, select **AirPlay** to watch a finished download on a compatible TV. The meter beside Settings shows active transfers and data usage.

**Where your files go.** Downloads, history, and preferences stay on this computer. Choose a folder in **Settings → Storage**. Deleting a download from DeepCut also removes its saved files. [Read the user guide](README-DEEPCUT.md) for storage, subtitle sync, sharing, and privacy controls.

**What goes online.** Discovery, searches, covers, and online subtitles use external services. Builds with [in-app updates](INSTALL.md#updating-and-removing-the-app) check GitHub Releases at startup and download an update only when you approve it. Availability depends on those services and on peers. BitTorrent peers can see your IP address and receive pieces while you download. Sharing stops after completion by default. Only download and share media you have permission to use.

## Credits and license

DeepCut is an independent project by [tiant-gh](https://github.com/tiant-gh), built on [**TorrentPlayer 0.3.3**](https://github.com/torrentplayer/torrentplayer/releases/tag/v0.3.3). Thank you to the TorrentPlayer contributors for the torrent engine, playback pipeline, and desktop app that made this project possible. DeepCut adds a poster library, Discovery, TV episode browsing, and subtitle matching and timing.

The source is available under your choice of [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE). DeepCut uses Rust, Tauri, and Svelte. The separate FFmpeg playback helper is LGPL licensed; its matching source is included with each release. See [third-party notices](THIRD_PARTY_NOTICES.md).

Screenshots show the DeepCut interface with sample search results and transfer data. *Tears of Steel*, *Sintel*, and *Big Buck Bunny* © Blender Foundation, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Classic posters are from Wikimedia Commons. [Full film and artwork credits](FILM-CREDITS.md).

## Building from source

For contributors: [build instructions](docs/release.md#building-locally) · [installer workflow](.github/workflows/installers.yml) · [changelog](CHANGELOG.md) · [report a problem](https://github.com/tiant-gh/DeepCut/issues).
