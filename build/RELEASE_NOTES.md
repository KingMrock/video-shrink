## What's new in v1.1.1

- **Discord is now 20 MB.** Discord raised its free upload limit from 10 MB in August 2026. The Discord button uses the new limit in the app and the phone tool, so your videos can keep more detail. For 10 MB, choose *Custom*. The *Medium* button had the same size, so it is gone.
- **Sharper screen recordings.** When a reduced-resolution GPU encode uses less than 65% of the limit, Video Shrink can try a higher resolution. The extra pass takes longer. If it fails or exceeds the limit, the first copy is still available.
- **Better H.265 quality on supported NVIDIA cards.** The encoder now adjusts quality across frames using temporal adaptive quantization alone.
- **Windows recovery.** If the built-in software encoder fails before producing a usable file, Video Shrink clears the partial file and tries once more.
- **Video previews are back on Windows.** With FFmpeg installed, the first MP4 files you added showed the app icon instead of a picture from the video.
- **Simpler downloads.** The [download page](https://kingmrock.github.io/video-shrink/) picks a file for your computer or opens the phone tool.

### What we measured

In our 10 MB tests, the H.264 screen recording went from 720p to 1080p. Its picture quality score rose from 79.92 VMAF to 98.13 VMAF. <!-- claim clip=webm subject=h264_before --> <!-- claim clip=webm subject=h264_after -->
H.265 scores improved on all seven clips. The 4K Charge MP4 went from 87.59 VMAF to 91.46 VMAF. <!-- claim clip=charge subject=h265_before --> <!-- claim clip=charge subject=h265_after -->

See the [before and after measurements](https://github.com/KingMrock/video-shrink/blob/v1.1.1/benchmarks/AB_TABLE.md). Both builds were scored with the same correction for missing color tags.

## Downloads

Windows can shrink compatible H.264 MP4 files with its built-in encoder. Other desktop jobs use FFmpeg and ffprobe. If needed, Video Shrink offers a one-time download and checks its SHA-256. After setup, video processing works offline.

| System | File |
|---|---|
| Windows 10 and 11, 64-bit | `VideoShrink-1.1.1-win-x64.msi` (standard WiX Windows Installer) |
| Windows, portable | `VideoShrink-1.1.1-win-x64.zip` (unzip the whole folder, open `VideoShrink.exe`) |
| Mac with an Apple chip | `VideoShrink-1.1.1-mac-arm64.dmg` |
| Mac with an Intel chip | `VideoShrink-1.1.1-mac-x64.dmg` |
| Linux, 64-bit | `VideoShrink-1.1.1-linux-x64.AppImage` |

The installers are unsigned, so your system may ask before opening them. See the [first-start instructions](https://github.com/KingMrock/video-shrink#first-start) and compare your download with `SHA256SUMS.txt` on the release page.

## Optional FFmpeg download

Each pinned engine is licensed under the GPL v3 or later. These links provide its exact source.

| Download | FFmpeg source | Build scripts, with every library version |
|---|---|---|
| Windows, Linux | [commit b19b76de55](https://github.com/FFmpeg/FFmpeg/archive/b19b76de5528db185d0887a931957afbb16d3194.tar.gz) | [FFmpeg-Builds, commit c749f2e653](https://github.com/FFmpeg-Builds/FFmpeg-Builds/tree/c749f2e6531ef8ff4b83c5babe7af739d5243aa6) |
| macOS | [9.1](https://ffmpeg.org/releases/ffmpeg-9.1.tar.bz2) | [Martin Riedl's build-script, commit 78d7b7d9ff](https://git.martin-riedl.de/ffmpeg/build-script/commit/78d7b7d9ff77fe8442c727636c0386a8a23b6adf) |

`THIRD_PARTY_NOTICES.txt`, inside every download, also lists the original program files, their checksums and the main libraries.
