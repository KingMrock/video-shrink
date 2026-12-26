# Native Windows Fallback (`mf.rs`) & Pure-Rust Copy (`mp4.rs`) Audit

**Honest Day-0 Status (Windows x64, RTX 3080 Ti, `10,000,000`-byte cap, separate from the FFmpeg/CUDA path).**

Video Shrink drives **FFmpeg** (`NVENC` / `SVT-AV1` / `x264` / `x265`) via our Rust planner and zero-copy CUDA pipeline for full format, codec, and GIF support. Separately, it includes:
1. A **pure-Rust MP4/MOV clean-copy writer (`mp4.rs`)** that strips GPS/camera metadata and relocates `moov` in milliseconds when a compatible file already fits under the limit.
2. A **limited Day-0 Windows Media Foundation (`mf.rs`) offline fallback** for compatible SDR H.264 MP4s before FFmpeg is downloaded.

## Measured Day-0 Results (`VideoShrink.exe --bench --native --gpu`)

| Input | Path Taken | Wall Time | Tries | Output Bytes | Cap | Mean VMAF | p10 VMAF | GPS Stripped |
|---|---|---:|---:|---:|---|---:|---:|---|
| `charge_4k_dark.mp4` (`121.9 MB`) | Windows HW MFT | 18.89 s (med 20.25 s) | 4 | 9,529,625 | PASS | 86.08 | 76.79 | PASS |
| `tos_liveaction_1080p.mp4` (`275.8 MB`) | Windows HW MFT | 22.45 s (med 8.32 s) | 2 | 9,808,794 | PASS | 97.03 | 91.78 | PASS |
| `wingit_1080p.mp4` (`37.0 MB`) | Windows HW MFT | 12.07 s (med 9.20 s) | 2 | 9,613,921 | PASS | 89.08 | 81.09 | PASS |
| `bbb_1080p60.mp4` (`31.4 MB`, edit-list 60 fps) | Native refused (`NeedsTools`) | 160.36 s | — | — | **FAIL** | — | — | — |
| `code_ui_1080p60.mp4` (`4.49 MB`, under cap) | Pure-Rust copy (`mp4.rs`) | 0.069 s (CLI) / 9.1 ms core | 1 | 4,491,610 | PASS | 98.33 (SSIM 1.000) | 97.43 | PASS |
| `wingit_10s.mov` (`5.57 MB`, `qt  ` brand, under cap) | Pure-Rust copy (`mp4.rs`) | 0.066 s (CLI) | 1 | 5,574,104 | PASS | 99.29 (SSIM 1.000) | 97.82 | PASS |

## Honest Limits & Why FFmpeg Remains Essential
- **3 of 4 over-cap MP4s succeeded via HW MFT**, all under the 10 MB cap with GPS removed, but **all three scored below the FFmpeg/CUDA path** (`-2.87` VMAF on `Charge`, `-0.41` on `Tears`, `-8.18` on `WING IT!`) and needed 2 to 4 attempts.
- **Edit-list 60 fps failure:** `bbb_1080p60.mp4` (3.18 s MP4 edit-list offset) failed duration validation in `mf.rs` and returned `NeedsTools`, prompting the one-time SHA-256 verified FFmpeg setup.
- **A/V sync observation:** Waveform cross-correlation detected `+63 ms` (`Charge`) and `+70 ms` (`WING IT!`) added video start lag on the `mf.rs` path (`0 ms` on FFmpeg/CUDA). Tracked as a follow-up regression fix.
- **Scope boundary:** `mf.rs` only handles whole-clip SDR H.264 MP4s (AAC 1 to 2 ch at 44.1/48 kHz). Trimming, GIF mode, MKV/WebM, HDR, HEVC/AV1/VP9 encoding, and non-AAC audio all route cleanly to the SHA-256 verified GPLv3+ FFmpeg engine.
