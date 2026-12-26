Drop videos, pick where they are going, paste the smaller files in the chat. Video work stays on your computer.

**What's new in v1.0.1:**
- **Switched Windows installer to standard WiX `.msi`** (replacing the unsigned NSIS stub that triggered Windows Defender's `!ml` heuristic false positive).
- **Added GitHub Build Provenance Attestations** (`actions/attest-build-provenance`) for every release file — verify any download cryptographically with `gh attestation verify <file> -R KingMrock/video-shrink`.

Native Rust + Tauri v2 app using your system webview (no Electron, no bundled FFmpeg). It uses your existing FFmpeg and ffprobe or offers a one-time, SHA-256 verified GPLv3+ download (about 92 MB on Windows, 57–68 MB on macOS, or 65 MB on Linux). After setup, all video work runs offline.

| System | File |
|---|---|
| Windows 10 and 11, 64-bit | `win-x64.msi` (standard WiX Windows Installer) |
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
