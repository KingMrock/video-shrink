# Video Shrink v2.0 — Master Real-Footage Audio-ON Head-to-Head Shootout

Generated: 2026-12-26 15:00:56 CET · Host: Windows RTX 3080 Ti · Threads capped at 3

## Methodology & Zero-BS Disclosure
- **100% real, full-resolution, audio-ON footage** (zero synthetic test patterns).
- Every source input had a harmless GPS coordinate tag (`+48.8577+002.2950/`) injected via lossless stream copy before running all tools so privacy stripping is measured simultaneously.
- **Scoring:** Native source resolution Lanczos display grid (`libvmaf v0.6.1` Mean & worst-10% `p10-VMAF`, plus whole-frame `SSIM All`). Downscaling pays its real perceptual cost.
- **Binary vs CLI disclosure:**
  - **Video Shrink v2.0 (H.264 default)**: Actual binary (`VideoShrink.exe --bench --gpu --codec h264`, out-of-the-box desktop default)
  - **Video Shrink v2.0 (GPU H.265)**: Actual binary (`VideoShrink.exe --bench --gpu --codec h265`, explicit option)
  - **Video Shrink v2.0 (CPU AV1)**: Actual binary (`VideoShrink.exe --bench --codec av1`, SVT-AV1 p6 explicit option)
  - **Video Shrink v2.0 (CPU H.264)**: Actual binary (`VideoShrink.exe --bench --codec h264`, 2-pass x264)
  - **Video Shrink v1.0.1 (GPU)**: Actual v1.0.1 binary (`v1-run.exe gpu`)
  - **HandBrake 1.12.0 (Social 10MB)**: Actual `HandBrakeCLI.exe 1.12.0` official Social 10 MB preset
  - **HandBrake 1.12.0 (Manual 2-pass)**: Actual `HandBrakeCLI.exe 1.12.0` 2-pass x264 slow matched bitrate
  - **Stock FFmpeg (2-pass x264)**: Actual `ffmpeg.exe` standard 2-pass `libx264 -preset medium`
  - **CompressO 4.3.0 (CPU)**: Actual official binary (`compresso-cli.exe 4.3.0`, installer SHA-256 `BD5DE864...`, `--hardware-acceleration=0`)
  - **CompressO 4.3.0 (GPU)**: Actual official binary (`compresso-cli.exe 4.3.0`, installer SHA-256 `BD5DE864...`, `--hardware-acceleration=1`)
  - **VidCord v7.9 CPU (CLI recipe)**: Source-verified CLI reconstruction (`cyroz1/vidcord@v7.9`, GUI-only app `vidcord_7.9.0_x64-setup.exe` SHA-256 `ED8AC427...`)
  - **VidCord v7.9 GPU (CLI recipe)**: Source-verified CLI reconstruction (`cyroz1/vidcord@v7.9`, GUI-only app `vidcord_7.9.0_x64-setup.exe` SHA-256 `ED8AC427...`)

## Public CC-BY Sources & Reproducibility

| Clip | Attribution | Slice | Resolution & FPS | Input MB | Cap MB | Slice SHA-256 |
|---|---|---|---|---:|---:|---|
| `charge_4k_dark` | Charge — Blender Studio (2022), CC-BY 4.0 | `-ss 95 -t 45 (3840x1608@24, H.264 CRF 14 + AAC 192k)` | `3840x1608@24.0` | 121.89 | 10.0 | `84618c207dd63339...` |
| `bbb_1080p60` | Big Buck Bunny — Blender Foundation, CC-BY 3.0 | `-ss 240 -t 60 (1920x1080@60, lossless video copy + AAC 192k)` | `1920x1080@60.0` | 31.36 | 10.0 | `dae112fb57d159be...` |
| `tos_liveaction_1080p` | Tears of Steel — Blender Foundation, CC-BY 3.0 | `full 39.9s clip (1920x800@24, lossless copy)` | `1920x800@24.0` | 275.77 | 10.0 | `ef613d849af045b4...` |
| `wingit_1080p` | WING IT! — Blender Studio (2023), CC-BY 4.0 | `-ss 60 -t 45 (1920x1080@24, H.264 CRF 14 + AAC 192k)` | `1920x1080@24.0` | 36.99 | 10.0 | `73b19f4d445991d8...` |
| `code_ui_1080p60` | KingMrock/video-shrink (MIT) + Tears of Steel CC-BY audio | `30s 1920x1080@60 deterministic Rust IDE/terminal render` | `1920x1080@60.0` | 4.49 | 5.0 | `765d3f0641942f35...` |

## Aggregate Summary Across All Public Clips

| Method | Fits Cap | Mean VMAF | p10-VMAF | SSIM | Avg Fill % | Total Time (s) | GPS Leaks |
|---|---:|---:|---:|---:|---:|---:|---:|
| Video Shrink v2.0 (H.264 default) | 5/5 | 92.77 | 88.12 | 0.9843 | 91.1% | 54.7 | 0 |
| Video Shrink v2.0 (GPU H.265) | 5/5 | 90.58 | 83.71 | 0.9843 | 81.4% | 74.8 | 0 |
| Video Shrink v2.0 (CPU AV1) | 5/5 | 94.32 | 90.07 | 0.9896 | 68.0% | 673.8 | 0 |
| Video Shrink v2.0 (CPU H.264) | 5/5 | 92.63 | 88.82 | 0.9858 | 96.0% | 301.5 | 0 |
| Video Shrink v1.0.1 (GPU) | 5/5 | 89.79 | 83.90 | 0.9830 | 91.5% | 64.8 | 0 |
| HandBrake 1.12.0 (Social 10MB) | 5/5 | 70.67 | 64.95 | 0.9588 | 79.5% | 219.5 | 0 |
| HandBrake 1.12.0 (Manual 2-pass) | 4/5 | 87.19 | 82.30 | 0.9837 | 101.1% | 990.5 | 5 |
| Stock FFmpeg (2-pass x264) | 4/5 | 88.76 | 83.81 | 0.9842 | 101.0% | 364.9 | 5 |
| CompressO 4.3.0 (CPU) | 5/5 | 87.52 | 80.31 | 0.9822 | 64.1% | 746.2 | 0 |
| CompressO 4.3.0 (GPU) | 5/5 | 92.63 | 86.98 | 0.9833 | 80.3% | 204.5 | 0 |
| VidCord v7.9 CPU (CLI recipe) | 5/5 | 85.25 | 74.56 | 0.9803 | 87.0% | 302.9 | 5 |
| VidCord v7.9 GPU (CLI recipe) | 5/5 | 89.48 | 80.74 | 0.9792 | 88.1% | 95.7 | 5 |

## Aggregate Summary — Strictly Above-Cap Clips Only (4/5 clips, zero stream-copy)

| Method | Fits Cap | Mean VMAF | p10-VMAF | SSIM | Avg Fill % | Total Time (s) | GPS Leaks |
|---|---:|---:|---:|---:|---:|---:|---:|
| Video Shrink v2.0 (H.264 default) | 4/4 | 91.39 | 85.79 | 0.9804 | 91.5% | 53.7 | 0 |
| Video Shrink v2.0 (GPU H.265) | 4/4 | 91.49 | 86.40 | 0.9824 | 91.5% | 66.4 | 0 |
| Video Shrink v2.0 (CPU AV1) | 4/4 | 94.74 | 89.92 | 0.9877 | 78.3% | 613.3 | 0 |
| Video Shrink v2.0 (CPU H.264) | 4/4 | 91.21 | 86.67 | 0.9822 | 97.5% | 301.0 | 0 |
| Video Shrink v1.0.1 (GPU) | 4/4 | 87.65 | 80.52 | 0.9787 | 91.9% | 63.9 | 0 |
| HandBrake 1.12.0 (Social 10MB) | 4/4 | 88.34 | 81.19 | 0.9802 | 76.2% | 196.7 | 0 |
| HandBrake 1.12.0 (Manual 2-pass) | 4/4 | 85.79 | 80.19 | 0.9802 | 95.6% | 928.1 | 4 |
| Stock FFmpeg (2-pass x264) | 4/4 | 86.37 | 80.42 | 0.9803 | 97.3% | 331.5 | 4 |
| CompressO 4.3.0 (CPU) | 4/4 | 85.67 | 77.17 | 0.9789 | 71.1% | 673.6 | 0 |
| CompressO 4.3.0 (GPU) | 4/4 | 91.39 | 84.60 | 0.9795 | 88.3% | 180.1 | 0 |
| VidCord v7.9 CPU (CLI recipe) | 4/4 | 82.69 | 69.87 | 0.9762 | 94.1% | 257.6 | 4 |
| VidCord v7.9 GPU (CLI recipe) | 4/4 | 87.84 | 77.80 | 0.9750 | 94.3% | 84.1 | 4 |

## Charge (4K Dark Cyberpunk Action, 45s -> 10 MB Discord) (`dark_4k_action`)
Source: `3840x1608 @ 24.0 fps`, `45.0 s`, `121.89 MB` (`2ch aac`) → **Hard Cap: `10.00 MB`**

| Method | Res | Codec | Size (MB) | Cap | VMAF | p10 | SSIM | Time (s) | GPS |
|---|---|---|---:|:---:|---:|---:|---:|---:|---:|
| Video Shrink v2.0 (H.264 default) | 720p | h264 | 9.11 | PASS | 88.94 | 83.70 | 0.9896 | 11.01 | 0 |
| Video Shrink v2.0 (GPU H.265) | 1080p | hevc | 9.08 | PASS | 87.58 | 81.78 | 0.9894 | 14.37 | 0 |
| Video Shrink v2.0 (CPU AV1) | 1080p | av1 | 7.42 | PASS | 92.73 | 85.26 | 0.9922 | 229.88 | 0 |
| Video Shrink v2.0 (CPU H.264) | 720p | h264 | 9.77 | PASS | 87.11 | 82.06 | 0.9887 | 62.66 | 0 |
| Video Shrink v1.0.1 (GPU) | 720p | h264 | 9.41 | PASS | 82.70 | 75.04 | 0.9876 | 7.74 | 0 |
| HandBrake 1.12.0 (Social 10MB) | 540p | h264 | 7.19 | PASS | 80.56 | 72.09 | 0.9866 | 51.05 | 0 |
| HandBrake 1.12.0 (Manual 2-pass) | 1608p | h264 | 9.46 | PASS | 67.87 | 59.14 | 0.9807 | 283.88 | 1 |
| Stock FFmpeg (2-pass x264) | 1608p | h264 | 9.79 | PASS | 67.85 | 58.41 | 0.9806 | 137.04 | 1 |
| CompressO 4.3.0 (CPU) | 1440p | h264 | 8.63 | PASS | 73.79 | 62.36 | 0.9834 | 307.81 | 0 |
| CompressO 4.3.0 (GPU) | 1080p | h264 | 8.59 | PASS | 86.95 | 77.45 | 0.9878 | 91.17 | 0 |
| VidCord v7.9 CPU (CLI recipe) | 1608p | h264 | 9.52 | PASS | 63.53 | 41.04 | 0.9770 | 130.65 | 1 |
| VidCord v7.9 GPU (CLI recipe) | 1608p | h264 | 9.54 | PASS | 79.06 | 63.63 | 0.9822 | 39.09 | 1 |

1:1 Crop Strip (`t=18.9s`, box `[1944, 680, 280, 200]`): `charge_4k_dark_crop.png`

## Big Buck Bunny Sunflower (1080p60 High-Motion, 60s -> 10 MB Discord) (`high_motion_60fps`)
Source: `1920x1080 @ 60.0 fps`, `60.033 s`, `31.36 MB` (`2ch aac`) → **Hard Cap: `10.00 MB`**

| Method | Res | Codec | Size (MB) | Cap | VMAF | p10 | SSIM | Time (s) | GPS |
|---|---|---|---:|:---:|---:|---:|---:|---:|---:|
| Video Shrink v2.0 (H.264 default) | 900p | h264 | 9.73 | PASS | 81.90 | 71.72 | 0.9566 | 16.03 | 0 |
| Video Shrink v2.0 (GPU H.265) | 1080p | hevc | 9.76 | PASS | 84.00 | 77.48 | 0.9629 | 31.06 | 0 |
| Video Shrink v2.0 (CPU AV1) | 1080p | av1 | 9.53 | PASS | 90.85 | 86.37 | 0.9797 | 223.66 | 0 |
| Video Shrink v2.0 (CPU H.264) | 900p | h264 | 9.99 | PASS | 83.73 | 77.96 | 0.9650 | 131.21 | 0 |
| Video Shrink v1.0.1 (GPU) | 1080p | h264 | 9.34 | PASS | 75.68 | 63.05 | 0.9535 | 11.05 | 0 |
| HandBrake 1.12.0 (Social 10MB) | 540p | h264 | 9.74 | PASS | 84.27 | 75.34 | 0.9633 | 78.08 | 0 |
| HandBrake 1.12.0 (Manual 2-pass) | 1080p | h264 | 9.73 | PASS | 82.02 | 76.01 | 0.9642 | 350.20 | 1 |
| Stock FFmpeg (2-pass x264) | 1080p | h264 | 9.86 | PASS | 85.11 | 79.34 | 0.9649 | 103.44 | 1 |
| CompressO 4.3.0 (CPU) | 1080p | h264 | 9.45 | PASS | 85.34 | 76.59 | 0.9660 | 190.67 | 0 |
| CompressO 4.3.0 (GPU) | 720p | h264 | 9.82 | PASS | 84.56 | 74.66 | 0.9561 | 43.05 | 0 |
| VidCord v7.9 CPU (CLI recipe) | 1080p | h264 | 9.26 | PASS | 78.52 | 64.00 | 0.9556 | 66.06 | 1 |
| VidCord v7.9 GPU (CLI recipe) | 1080p | h264 | 9.42 | PASS | 77.17 | 58.59 | 0.9419 | 18.35 | 1 |

1:1 Crop Strip (`t=25.21s`, box `[192, 548, 280, 200]`): `bbb_1080p60_crop.png`

## Tears of Steel (Live-Action Faces & VFX, 40s, 263 MB -> 10 MB Discord) (`live_action_faces`)
Source: `1920x800 @ 24.0 fps`, `39.917 s`, `275.77 MB` (`2ch aac`) → **Hard Cap: `10.00 MB`**

| Method | Res | Codec | Size (MB) | Cap | VMAF | p10 | SSIM | Time (s) | GPS |
|---|---|---|---:|:---:|---:|---:|---:|---:|---:|
| Video Shrink v2.0 (H.264 default) | 800p | h264 | 8.22 | PASS | 97.44 | 93.94 | 0.9837 | 6.32 | 0 |
| Video Shrink v2.0 (GPU H.265) | 800p | hevc | 8.23 | PASS | 97.02 | 92.68 | 0.9842 | 4.74 | 0 |
| Video Shrink v2.0 (CPU AV1) | 800p | av1 | 6.53 | PASS | 97.37 | 93.11 | 0.9849 | 60.07 | 0 |
| Video Shrink v2.0 (CPU H.264) | 800p | h264 | 9.67 | PASS | 97.41 | 94.01 | 0.9832 | 59.08 | 0 |
| Video Shrink v1.0.1 (GPU) | 720p | h264 | 8.34 | PASS | 96.31 | 92.26 | 0.9825 | 8.53 | 0 |
| HandBrake 1.12.0 (Social 10MB) | 540p | h264 | 6.36 | PASS | 94.26 | 87.88 | 0.9807 | 37.97 | 0 |
| HandBrake 1.12.0 (Manual 2-pass) | 800p | h264 | 9.39 | PASS | 96.86 | 93.06 | 0.9835 | 137.14 | 1 |
| Stock FFmpeg (2-pass x264) | 800p | h264 | 9.56 | PASS | 96.39 | 92.05 | 0.9834 | 46.40 | 1 |
| CompressO 4.3.0 (CPU) | 800p | h264 | 3.75 | PASS | 90.77 | 82.35 | 0.9767 | 78.07 | 0 |
| CompressO 4.3.0 (GPU) | 800p | h264 | 7.31 | PASS | 96.77 | 92.69 | 0.9828 | 19.47 | 0 |
| VidCord v7.9 CPU (CLI recipe) | 800p | h264 | 9.57 | PASS | 95.85 | 91.19 | 0.9825 | 37.88 | 1 |
| VidCord v7.9 GPU (CLI recipe) | 800p | h264 | 9.24 | PASS | 98.04 | 95.56 | 0.9845 | 20.34 | 1 |

1:1 Crop Strip (`t=16.77s`, box `[712, 480, 280, 200]`): `tos_liveaction_1080p_crop.png`

## WING IT! (Stylized 3D Action, 45s -> 10 MB Discord) (`stylized_3d_action`)
Source: `1920x1080 @ 24.0 fps`, `45.0 s`, `36.99 MB` (`2ch aac`) → **Hard Cap: `10.00 MB`**

| Method | Res | Codec | Size (MB) | Cap | VMAF | p10 | SSIM | Time (s) | GPS |
|---|---|---|---:|:---:|---:|---:|---:|---:|---:|
| Video Shrink v2.0 (H.264 default) | 900p | h264 | 9.53 | PASS | 97.26 | 93.81 | 0.9917 | 20.35 | 0 |
| Video Shrink v2.0 (GPU H.265) | 1080p | hevc | 9.54 | PASS | 97.34 | 93.67 | 0.9931 | 16.21 | 0 |
| Video Shrink v2.0 (CPU AV1) | 1080p | av1 | 7.83 | PASS | 98.02 | 94.94 | 0.9939 | 99.72 | 0 |
| Video Shrink v2.0 (CPU H.264) | 900p | h264 | 9.57 | PASS | 96.58 | 92.63 | 0.9918 | 48.09 | 0 |
| Video Shrink v1.0.1 (GPU) | 720p | h264 | 9.67 | PASS | 95.92 | 91.72 | 0.9913 | 36.61 | 0 |
| HandBrake 1.12.0 (Social 10MB) | 540p | h264 | 7.20 | PASS | 94.27 | 89.47 | 0.9903 | 29.61 | 0 |
| HandBrake 1.12.0 (Manual 2-pass) | 1080p | h264 | 9.64 | PASS | 96.43 | 92.54 | 0.9926 | 156.91 | 1 |
| Stock FFmpeg (2-pass x264) | 1080p | h264 | 9.72 | PASS | 96.12 | 91.89 | 0.9923 | 44.65 | 1 |
| CompressO 4.3.0 (CPU) | 1080p | h264 | 6.58 | PASS | 92.80 | 87.40 | 0.9893 | 97.03 | 0 |
| CompressO 4.3.0 (GPU) | 1080p | h264 | 9.60 | PASS | 97.29 | 93.61 | 0.9914 | 26.37 | 0 |
| VidCord v7.9 CPU (CLI recipe) | 1080p | h264 | 9.28 | PASS | 92.87 | 83.27 | 0.9898 | 23.03 | 1 |
| VidCord v7.9 GPU (CLI recipe) | 1080p | h264 | 9.54 | PASS | 97.07 | 93.39 | 0.9912 | 6.35 | 1 |

1:1 Crop Strip (`t=18.9s`, box `[512, 348, 280, 200]`): `wingit_1080p_crop.png`

## Rust IDE & Terminal Screen Recording (1080p60 + Dual-Mono Audio, 30s -> 5 MB Cap) (`dev_code_ui`)
Source: `1920x1080 @ 60.0 fps`, `30.0 s`, `4.49 MB` (`2ch aac`) → **Hard Cap: `5.00 MB`**

| Method | Res | Codec | Size (MB) | Cap | VMAF | p10 | SSIM | Time (s) | GPS |
|---|---|---|---:|:---:|---:|---:|---:|---:|---:|
| Video Shrink v2.0 (H.264 default) | 1080p | h264 | 4.49 | PASS | 98.33 | 97.43 | 1.0000 | 0.94 | 0 |
| Video Shrink v2.0 (GPU H.265) | 1080p | hevc | 2.05 | PASS | 86.96 | 72.95 | 0.9917 | 8.41 | 0 |
| Video Shrink v2.0 (CPU AV1) | 1080p | av1 | 1.34 | PASS | 92.62 | 90.65 | 0.9971 | 60.47 | 0 |
| Video Shrink v2.0 (CPU H.264) | 1080p | h264 | 4.49 | PASS | 98.33 | 97.43 | 1.0000 | 0.49 | 0 |
| Video Shrink v1.0.1 (GPU) | 1080p | h264 | 4.49 | PASS | 98.33 | 97.43 | 1.0000 | 0.91 | 0 |
| HandBrake 1.12.0 (Social 10MB) | 540p | h264 | 4.64 | PASS | 0.00 | 0.00 | 0.8731 | 22.75 | 0 |
| HandBrake 1.12.0 (Manual 2-pass) | 1080p | h264 | 6.15 | **OVER (+1.15MB)** | 92.77 | 90.75 | 0.9976 | 62.34 | 1 |
| Stock FFmpeg (2-pass x264) | 1080p | h264 | 5.79 | **OVER (+0.79MB)** | 98.30 | 97.37 | 0.9999 | 33.40 | 1 |
| CompressO 4.3.0 (CPU) | 1080p | h264 | 1.81 | PASS | 94.91 | 92.83 | 0.9957 | 72.58 | 0 |
| CompressO 4.3.0 (GPU) | 1080p | h264 | 2.41 | PASS | 97.57 | 96.47 | 0.9982 | 24.45 | 0 |
| VidCord v7.9 CPU (CLI recipe) | 1080p | h264 | 2.93 | PASS | 95.48 | 93.33 | 0.9965 | 45.26 | 1 |
| VidCord v7.9 GPU (CLI recipe) | 1080p | h264 | 3.17 | PASS | 96.04 | 92.53 | 0.9961 | 11.59 | 1 |

1:1 Crop Strip (`t=12.6s`, box `[1232, 108, 280, 200]`): `code_ui_1080p60_crop.png`
