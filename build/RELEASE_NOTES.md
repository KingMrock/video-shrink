Drop videos, pick where they are going, paste the smaller files in the chat. Video work stays on your computer.

The new Rust and Tauri v2 app uses your system webview. The Windows installer is 1.3 MB, down
from 152.3 MB. It includes no Electron or FFmpeg. It uses your existing FFmpeg and ffprobe or
offers a one-time, SHA-256 verified GPLv3+ download (about 92 MB on Windows, 57–68 MB on macOS
or 65 MB on Linux). Windows may need WebView2 if missing. After setup the app works offline.

The original 102 MB launch test took 4 s on GPU and 15 s on CPU to get under 10 MB.

| System | File |
|---|---|
| Windows 10 and 11, 64-bit | `win-x64-setup.exe` (double-click: it installs and opens) |
| Windows, portable | `win-x64.zip` (unzip the whole folder, open `VideoShrink.exe`) |
| Mac with an Apple chip | `mac-arm64.dmg` |
| Mac with an Intel chip | `mac-x64.dmg` |
| Linux, 64-bit | `linux-x64.AppImage` |

The files are not signed with a paid certificate, so your system asks once before the first start. How to allow
it: https://github.com/KingMrock/video-shrink#first-start

## Optional FFmpeg download

Each pinned engine is licensed under the GPL v3 or later. These links provide its exact source.

| Download | FFmpeg source | Build scripts, with every library version |
|---|---|---|
| Windows, Linux | [commit b19b76de55](https://github.com/FFmpeg/FFmpeg/archive/b19b76de5528db185d0887a931957afbb16d3194.tar.gz) | [FFmpeg-Builds, commit c749f2e653](https://github.com/FFmpeg-Builds/FFmpeg-Builds/tree/c749f2e6531ef8ff4b83c5babe7af739d5243aa6) |
| macOS | [9.1](https://ffmpeg.org/releases/ffmpeg-9.1.tar.bz2) | [Martin Riedl's build-script, commit 78d7b7d9ff](https://git.martin-riedl.de/ffmpeg/build-script/commit/78d7b7d9ff77fe8442c727636c0386a8a23b6adf) |

`THIRD_PARTY_NOTICES.txt`, inside every download, also lists the original program files, their checksums and the
main libraries.
