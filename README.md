# Video Shrink

Makes videos small enough to send. Drop them in, pick where they are going, press Shrink,
then paste the finished files straight into the chat.

![Video Shrink: Drop. Shrink. Paste. 101.7 MB to 9.83 MB in 3.3 s](docs/img/launch-card.png)

## Download (no coding needed)

**Video Shrink v1.1.2** keeps stereo after quiet openings and checks for Windows timing problems before encoding. See the [release notes](build/RELEASE_NOTES.md).

**[Open the download page (auto-detects your computer)](https://kingmrock.github.io/video-shrink/)**, or grab your file directly below:

| Your computer | Direct download | How to open it |
|---|---|---|
| **Windows** | **[Download for Windows (.msi)](https://github.com/KingMrock/video-shrink/releases/download/v1.1.2/VideoShrink-1.1.2-win-x64.msi)** | Standard WiX `.msi` installer (replaced NSIS in v1.0.1 to avoid unsigned NSIS false positives). First time only if SmartScreen asks: *More info* → *Run anyway*. |
| Windows (portable .zip) | [Download the .zip](https://github.com/KingMrock/video-shrink/releases/download/v1.1.2/VideoShrink-1.1.2-win-x64.zip) | Nothing to install: unzip the whole folder, double-click `VideoShrink.exe`. |
| Mac (M1 / M2 / M3 / M4) | [Download for Apple Silicon (.dmg)](https://github.com/KingMrock/video-shrink/releases/download/v1.1.2/VideoShrink-1.1.2-mac-arm64.dmg) | Open the `.dmg`, drag Video Shrink to Applications. First time only: *System Settings → Privacy & Security → Open Anyway*. |
| Mac (Intel) | [Download for Intel Mac (.dmg)](https://github.com/KingMrock/video-shrink/releases/download/v1.1.2/VideoShrink-1.1.2-mac-x64.dmg) | Same as above. |
| Linux | [Download for Linux (.AppImage)](https://github.com/KingMrock/video-shrink/releases/download/v1.1.2/VideoShrink-1.1.2-linux-x64.AppImage) | Right-click → *Allow executing as program* (or `chmod +x`), then double-click. |

**Verify the build came untouched from this public repo:** every release file is built on GitHub Actions and signed with [GitHub Build Provenance Attestation](https://docs.github.com/en/actions/security-for-github-actions/using-artifact-attestations):
```sh
gh attestation verify VideoShrink-1.1.2-win-x64.msi -R KingMrock/video-shrink
```

**One-time setup.** Windows can shrink compatible H.264 MP4 files with its built-in encoder.
For other jobs, Video Shrink looks for FFmpeg and ffprobe beside the app, in its cache,
then on your PATH or in Homebrew. If needed, choose **Download** to get the pinned GPLv3+ engine.
It is about 92 MB on Windows, 57 MB on Apple Silicon, 68 MB on Intel Macs or 65 MB on Linux.
Video Shrink verifies SHA-256 before extraction and checks both programs. After setup, all video work
runs offline. Windows may also need WebView2 if it is missing.

All files and `SHA256SUMS.txt` are on the [Latest Release page](https://github.com/KingMrock/video-shrink/releases/latest).

![Three finished videos, each with its size before and after](docs/img/ui-done.png)

- **It stays under the limit.** The bitrate is worked out from the size you pick, the finished file is weighed,
  and it is made again, smaller, if it is over.
- **Copy file (or Auto-copy)** puts the video itself on the clipboard, so Ctrl+V in Discord or WhatsApp attaches it.
- **GIF mode.** Switch to the GIF tab for 8 MB Discord, 4 MB, 2 MB, or custom size-capped animated GIFs using 2-pass custom palettes.
- **Already small enough?** If the clean copy fits your limit, Video Shrink copies compatible H.264 video without encoding it again. Changing the container to MP4 may add a few kilobytes.
- **Sharp before smooth.** A 60 fps clip becomes 30 fps when the limit is tight. Pick 60 under *Options* to
  keep it.
- **Several at once.** Drop ten clips and they are done one after another. You can add more while it works.
- **Offline and private.** Nothing is uploaded. The new file has no GPS position and none of the other tags
  phones write. The original is never changed.
- **Works on your phone too.** Open the [mobile browser tool](https://kingmrock.github.io/video-shrink/mobile/) on iPhone or Android: your video never leaves your device (100% local, zero uploads, even offline).
- **Uses the graphics chip** when there is one (NVIDIA, AMD, Intel, Apple), and the processor when there is not.
- HDR phone clips become normal colours, so they do not look grey in a chat.

Under **Options**: trim, resolution, frame rate, H.264, H.265, SVT-AV1 or VP9, file type, remove sound, GPU toggle, and Auto-copy to clipboard.

## Size limits

| Button | Size | Why |
|---|---|---|
| Discord | 20 MB | [Free upload limit since August 2026](https://support.discord.com/hc/en-us/articles/25444343291031-File-Attachments-FAQ) |
| Discord Nitro Basic | 50 MB | Paid Nitro Basic limit |
| WhatsApp | 64 MB | [WhatsApp's limit for videos](https://faq.whatsapp.com/823886715479103/) |
| WhatsApp, light | 16 MB | Quick to send on mobile data |
| Messenger | 25 MB | The long-standing limit; newer reports say more |
| Email | 18 MB | Mail adds about a third to attachments, so this is what fits in a 25 MB message |

1 MB counts as 1,000,000 bytes, so a file that fits here also fits a limit counted in MiB.

## First start

The downloads are not signed with a paid certificate, so your system asks once:

- **Windows:** open the `.msi` installer (installs system-wide via WiX), then *More info*, *Run anyway*. Prefer no install or no admin rights? Use the portable `.zip` and double-click `VideoShrink.exe`. To remove the MSI: *Settings, Apps, Installed apps*.
- **macOS:** open it once, close the warning, then *System Settings, Privacy & Security, Open Anyway*.
- **Linux:** `chmod +x` the AppImage, then open it. Copying files needs `wl-clipboard` or `xclip`.

`SHA256SUMS.txt` on the release page has the checksum of every file.

The Windows engine was tested locally. The release workflow checks each native bundle on its own OS.

## Speed

| Generated test clip | Limit | With an RTX 3080 Ti | Processor only |
|---|---|---|---|
| 1080p, 60 fps, 20 s, 102 MB | 10 MB | 4 s | 15 s (6 threads) |
| 1080p upright phone clip, 20 s, 43 MB | 10 MB | 4 s | 41 s (2 threads) |
| 4K HDR phone clip, 10 s, 57 MB | 10 MB | 27 s | 111 s (2 threads) |

These are the original launch measurements. The last two CPU runs used two threads on a busy PC.
In a fresh Windows Rust run the 101,656,553-byte game clip reached 9,832,717 bytes in 3.33 s
on NVIDIA and 9,801,579 bytes in 14.94 s on six CPU threads. Both kept 720p60 and removed the
test GPS, date and title. Your time depends on the clip and hardware.

## Build it yourself

Install [Rust](https://rustup.rs/) and the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/).
The Rust CLI is enough to build the app. Node is optional for the website tests and benchmark fixture.

```sh
cargo install tauri-cli --version 2.13.1 --locked
cargo tauri dev
# With ffmpeg and ffprobe on PATH or in bin/
cargo test --locked --manifest-path src-tauri/Cargo.toml
# Also exercise a real download into a disposable folder
cargo test --locked --manifest-path src-tauri/Cargo.toml --features verify-download
```

Build on the target system. Use `cargo tauri build --bundles dmg` on macOS and
`cargo tauri build --bundles appimage` on Linux. For Windows, run these PowerShell commands
from the repository root. They keep local paths out of the release and use Python 3.11
to package the installer, portable ZIP and checksums in `dist/`.

```powershell
$env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=/user" + [char]31 + "--remap-path-prefix=$PWD=/video-shrink"
cargo tauri build --bundles msi -- --locked
py -3.11 build/package-windows.py
```

The release workflow checks all four builds. A manual run builds artifacts only. A matching version tag publishes them.

For command-line measurements, use `VideoShrink --bench INPUT OUTPUT TARGET_BYTES`. Choose a new output path or add `--overwrite` to replace an existing file after a successful conversion.

Run `VideoShrink --smoke` with FFmpeg on PATH to check the embedded UI files and run a real CPU encode
without opening a window. Run `node test/bench.js` or `node test/bench.js --gpu` after a release build
to reproduce the generated 1080p60 benchmark. The GPU check fails if software fallback was needed.

The engine, planner, queue and native integration are in `src-tauri/src/`. The frontend lives in
`src/`. See [the pinned engines](build/ffmpeg.json) and [third-party notices](THIRD_PARTY_NOTICES.txt)
for exact downloads, source and build scripts.

## Licence

Video Shrink is [MIT licensed](LICENSE). The optional FFmpeg downloads use GPL v3 or later.
