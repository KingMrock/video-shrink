Drop videos, pick where they are going, paste the smaller files in the chat. Video work stays on your computer.

**What's new in v1.1.0:**
- **Native Windows encoding with zero extra downloads:** Compatible H.264 MP4 clips shrink offline on Windows out of the box using D3D11 Media Foundation and a built-in Rust MP4 cleaner — no FFmpeg download needed until you pick GIF mode, AV1/HEVC/VP9, HDR tone-mapping, or non-MP4 inputs.
- **GIF mode:** Switch to the **GIF** tab for Discord 8 MB, 4 MB, 2 MB, or custom size-capped animated GIFs with two-pass custom palettes.
- **Sharper default quality & fairer benchmarks:** Powered by FFmpeg + GPU NVENC/AMF/QSV/VideoToolbox and SVT-AV1 (`libsvtav1`), with an upgraded resolution/FPS ladder, zero-copy CUDA path, automatic mono downmix when audio is already mono, and a 3-try GPU retry margin. Full reproducible **ByteCapBench** receipts (equal `0x0F` CPU mask, zero thread overrides) live in `benchmarks/`.
- **Cleaner workflow:** Compact **Options** summary bar, honest **Auto-copy** to clipboard, Discord 10 MB default, and a 100% local phone browser tool (`https://kingmrock.github.io/video-shrink/mobile/`) with zero uploads.
- **Privacy & provenance:** Strips GPS location (container tags and MP4 `loci` atoms), creation dates, and personal metadata from every output; standard WiX `.msi` + portable `.zip` on Windows; every release file includes `SHA256SUMS.txt` and GitHub Build Provenance Attestations (`gh attestation verify <file> -R KingMrock/video-shrink`).

Native Rust + Tauri v2 app using your system webview (no Electron, no bundled FFmpeg). For GIF mode, AV1/HEVC/VP9, macOS/Linux, or non-MP4 clips, it uses your existing FFmpeg and ffprobe or offers a one-time, SHA-256 verified GPLv3+ download (about 92 MB on Windows, 57–68 MB on macOS, or 65 MB on Linux). After setup, all video work runs offline.

| System | File |
|---|---|
| Windows 10 and 11, 64-bit | `VideoShrink-1.1.0-win-x64.msi` (standard WiX Windows Installer) |
| Windows, portable | `VideoShrink-1.1.0-win-x64.zip` (unzip the whole folder, open `VideoShrink.exe`) |
| Mac with an Apple chip | `VideoShrink-1.1.0-mac-arm64.dmg` |
| Mac with an Intel chip | `VideoShrink-1.1.0-mac-x64.dmg` |
| Linux, 64-bit | `VideoShrink-1.1.0-linux-x64.AppImage` |

The files are not signed with a paid certificate, so your system asks once before the first start. How to allow it: https://github.com/KingMrock/video-shrink#first-start

## Optional FFmpeg download

Each pinned engine is licensed under the GPL v3 or later. These links provide its exact source.

| Download | FFmpeg source | Build scripts, with every library version |
|---|---|---|
| Windows, Linux | [commit b19b76de55](https://github.com/FFmpeg/FFmpeg/archive/b19b76de5528db185d0887a931957afbb16d3194.tar.gz) | [FFmpeg-Builds, commit c749f2e653](https://github.com/FFmpeg-Builds/FFmpeg-Builds/tree/c749f2e6531ef8ff4b83c5babe7af739d5243aa6) |
| macOS | [9.1](https://ffmpeg.org/releases/ffmpeg-9.1.tar.bz2) | [Martin Riedl's build-script, commit 78d7b7d9ff](https://git.martin-riedl.de/ffmpeg/build-script/commit/78d7b7d9ff77fe8442c727636c0386a8a23b6adf) |

`THIRD_PARTY_NOTICES.txt`, inside every download, also lists the original program files, their checksums and the main libraries.
