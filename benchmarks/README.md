# ByteCapBench

**ByteCapBench** compares video encoders under a **10,000,000-byte (10 MB)** limit, Discord's free limit until August 2026. The tests cover MP4, MKV, MOV and WebM, with audio enabled.

## What changed in v1.1.1

The [before and after measurements](AB_TABLE.md) compare the earlier encoder with the v1.1.1 development build on the same seven clips. All 28 files fit the limit and kept an audio track. These are single runs on a shared PC.

- **Screen recording (WebM, H.264).** A second pass restored 1080p60 from 720p60. VMAF rose from 79.916 to 98.133. Total encoding time increased from 6.15 seconds to 25.16 seconds in this test.
- **H.265 on NVIDIA.** Temporal adaptive quantization alone improved mean VMAF on all seven clips. The 4K Charge MP4 went from 87.585 to 91.464. The MKV version went from 87.605 to 91.452.
- **Other H.264 clips.** All six scores stayed the same, including the high-motion MOV.

The A/B table uses the corrected scores for both builds. The columns marked `Hist` use the earlier scoring method. When an HD source lacks a color matrix, the updated fair runner labels both inputs BT.709 before scaling for VMAF. It leaves tagged sources alone. This changes scoring only.

## Discord's 20 MB limit

The example on the website comes from this test. The v1.1.1 app shrank three of the clips to fit **20,000,000 bytes**, using H.264 on an NVIDIA RTX 3080 Ti. Each copy kept its sound and lost its location data.

| Clip | Original | Copy | Resolution | Time | Attempts |
|---|---:|---:|---:|---:|---:|
| Charge, 4K | 121,892,618 bytes | 18,289,769 bytes | 2580 x 1080 | 11.6 s | 1 |
| WING IT! | 36,992,016 bytes | 19,335,272 bytes | 1920 x 1080 | 14.2 s | 2 |
| Tears of Steel | 275,773,999 bytes | 16,060,856 bytes | 1920 x 800 | 10.0 s | 1 |

These are single runs on a busy, shared PC limited to four processor threads, so times will vary. Picture quality was not scored in this test. Everything below uses the 10 MB limit.

## Archived comparison

The following tables and chart retain the original scores. The historical label “v1.1” refers to the pinned development build at `a801bdd` with file version **2.0.0**. The full comparison across tools predates the scoring correction and the current download. Avoid comparing those numbers directly with the new A/B scores.

Every tool is run under **identical Windows kernel CPU affinity (`0x0F`, 4 logical cores)** via a nested Job Object, with **zero per-tool thread overrides** across all 69 launches and **12,200 full-reference `libvmaf v0.6.1` samples** scored on the native source display grid.

- [Full 62-cell fair report](FAIR_BENCHMARK_REPORT.md) with command arguments, hashes, cap checks, GPS checks and average CPU load.
- **Honest Day-0 Windows native (`mf.rs` / `mp4.rs`) audit (separate from CUDA):** [NATIVE_FALLBACK_AUDIT.md](NATIVE_FALLBACK_AUDIT.md)
- **Pareto frontier chart (4 public MP4s + 4-format honest strip):** [BYTECAPBENCH_PARETO_X.png](BYTECAPBENCH_PARETO_X.png)
- **1:1 zoomed crop strip (Charge 4K dark action, `t=18.9 s`):** [charge_4k_dark_crop.png](charge_4k_dark_crop.png)
- **Reproducible runner scripts:** [run_bytecapbench_fair.py](run_bytecapbench_fair.py), [fair_windows.py](fair_windows.py), [fair_report.py](fair_report.py)

## Part A: 4 Public CC-BY MP4s (`10,000,000` B Cap, `0x0F` 4-Core Affinity)

All four sources exceed 10 MB (`Charge` 4K `121.9 MB`, `Big Buck Bunny` 1080p60 `31.4 MB`, `Tears of Steel` 1080p `275.8 MB`, `WING IT!` 1080p `37.0 MB`). Both total/median wall time and mean/median VMAF (Netflix's 0 to 100 sharpness score) are reported side by side.

| Method | Fits Cap | Total Time | Median Clip | Mean VMAF | Median VMAF | Mean p10 | GPS Tags |
|---|---:|---:|---:|---:|---:|---:|---|
| **Video Shrink v1.1 (GPU H.264 default)** | **4/4** | **45.6 s** | **11.7 s** | **91.39** | **93.10** | **85.79** | Removed |
| **Video Shrink v1.1 (GPU H.265)** | **4/4** | **52.4 s** | **9.2 s** | **91.49** | **92.30** | **86.40** | Removed |
| **Video Shrink v1.1 (CPU H.264)** | **4/4** | 208.6 s | 50.0 s | 91.38 | 92.08 | 87.13 | Removed |
| **Video Shrink v1.1 (CPU AV1)** | **4/4** | 334.9 s | 73.6 s | **94.66** | **94.94** | **89.73** | Removed |
| Video Shrink v1.0.1 (GPU adapter) | 4/4 | 50.7 s | 7.6 s | 87.66 | 89.33 | 80.55 | Removed |
| CompressO 4.3.0 (GPU, official binary) | 4/4 | 102.9 s | 24.8 s | 91.39 | 91.86 | 84.60 | Removed |
| HandBrake 1.12.0 (Social 10 MB) | 4/4 | 153.3 s | 31.3 s | 88.38 | 89.31 | 81.24 | Removed |
| Stock FFmpeg (2-pass x264) | 4/4 | 258.6 s | 68.6 s | 86.69 | 90.79 | 81.01 | Kept |
| CompressO 4.3.0 (CPU, official binary) | 4/4 | 338.1 s | 75.3 s | 85.64 | 87.97 | 77.09 | Removed |
| HandBrake 1.12.0 (Manual 2-pass) | 4/4 | 374.0 s | 89.1 s | 85.75 | 89.21 | 80.01 | Kept |
| Stock FFmpeg NVENC (1-pass) | **3/4 (FAIL)** | 22.6 s | 5.3 s | 88.73 | 89.61 | 80.39 | Kept |

- **Stock FFmpeg NVENC caveat:** Finished fastest (`22.6 s`), but **missed the 10 MB cap on `WING IT!` (`11,130,248` B, +1.13 MB over)**, dropped `-11.57` VMAF below Video Shrink on `Charge` 4K (`77.38` vs `88.94`), and kept GPS metadata on `4/4` clips.
- **CPU AV1 milestone:** Video Shrink `CPU AV1` (`SVT-AV1`) delivered the highest sharpness (`94.66` VMAF, `89.73` p10) in `334.9 s`, finishing faster than both `CompressO CPU` (`338.1 s`, `85.64` VMAF) and `HandBrake Manual` (`374.0 s`, `85.75` VMAF).

## Part B: Multi-Format Suite (`MKV · MOV · WebM`, Honest Breakdown)

| Input | VS v1.1 GPU H.264 | VS v1.1 GPU H.265 | CompressO 4.3 GPU | HandBrake Social | Stock FFmpeg NVENC |
|---|---|---|---|---|---|
| `charge_4k_dark.mkv` (`121.9 MB`, 4K) | **5.4 s · 88.94 VMAF** (`8.7×` faster) | 7.4 s · 87.60 VMAF | 46.6 s · 86.95 VMAF | 42.4 s · 80.55 VMAF | 7.7 s · 77.38 VMAF (GPS kept) |
| `bbb_1080p60.mov` (`81.6 MB`, HEVC MOV) | 12.3 s · 87.91 VMAF (`1.8×` faster) | 10.3 s · 89.02 VMAF | **21.8 s · 91.27 VMAF** | 37.0 s · 84.49 VMAF | 5.9 s · 89.09 VMAF (GPS kept) |
| `code_ui_1080p60.webm` (`31.4 MB`, VP9/Opus) | 5.3 s · 74.83 VMAF (`2.8×` faster) | 7.8 s · 91.96 VMAF | **14.6 s · 97.57 VMAF** | 12.6 s · 0.00* (auto-crop shift) | 4.7 s · 98.02 VMAF (GPS kept) |

In this v1.1 run, alternatives scored higher than the default H.264 encoder on the WebM and MOV clips. The A/B table above shows how each changed in v1.1.1.

## Public Sources & Exact Inputs

See [public_manifest.json](public_manifest.json) for URLs, licences, and slice commands.

| Clip | Source & Licence | Resolution & FPS | Input Bytes | SHA-256 (prefix) |
|---|---|---|---:|---|
| `charge_4k_dark.mp4` | [Charge, Blender Studio (2022), CC-BY 4.0](https://upload.wikimedia.org/wikipedia/commons/7/7a/Charge_-_Blender_Open_Movie-full_movie.webm) | `3840×1608 @ 24` | 121,892,618 | `84618c207dd63339` |
| `bbb_1080p60.mp4` | [Big Buck Bunny, Blender Foundation, CC-BY 3.0](https://download.blender.org/demo/movies/BBB/bbb_sunflower_1080p_60fps_normal.mp4.zip) | `1920×1080 @ 60` | 31,356,673 | `dae112fb57d159be` |
| `tos_liveaction_1080p.mp4` | [Tears of Steel, Blender Foundation, CC-BY 3.0](https://download.blender.org/demo/movies/tears-of-steel_teaser.mp4.zip) | `1920×800 @ 24` | 275,773,999 | `ef613d849af045b4` |
| `wingit_1080p.mp4` | [WING IT!, Blender Studio (2023), CC-BY 4.0](https://upload.wikimedia.org/wikipedia/commons/3/38/WING_IT%21_-_Blender_Open_Movie-full_movie.webm) | `1920×1080 @ 24` | 36,992,016 | `73b19f4d445991d8` |
| `charge_4k_dark.mkv` | Lossless MKV remux of `charge_4k_dark.mp4` | `3840×1608 @ 24` | 121,886,771 | `8fea8d98f058ad64` |
| `bbb_1080p60.mov` | 40 s HEVC MOV transcode of `bbb_1080p60` | `1920×1080 @ 60` | 81,617,368 | `6409931f38d7e0e5` |
| `code_ui_1080p60.webm` | Deterministic Rust IDE/terminal render ([make_code_ui_clip.py](make_code_ui_clip.py), MIT) + CC-BY audio | `1920×1080 @ 60` | 31,429,265 | `47552794cbbe06df` |

## Reproduce the earlier comparison locally

The runner requires the archived inputs, tool binaries and session records. The public checkout contains the scripts and report, with the original v1.1 tool hashes still enforced. Use `--verify` with the archived session files. A fresh run uses the updated scoring method.

1. Install Python 3.11 x64, FFmpeg 9.x (with `libvmaf v0.6.1`, `libsvtav1`, NVENC), and the official comparison binaries (`VideoShrink.exe`, `HandBrakeCLI 1.12.0`, `compresso-cli.exe 4.3.0`).
2. Prepare the seven public clips above (each seeded with the harmless synthetic GPS tag `+48.8577+002.2950/` via stream copy so privacy stripping is measured simultaneously).
3. Run the kernel-symmetric harness (`0x0F` Windows Job Object affinity, zero per-tool thread flags):
   ```powershell
   py -3.11 -B benchmarks/run_bytecapbench_fair.py --verify
   py -3.11 -B benchmarks/run_bytecapbench_fair.py --fresh
   ```

## Beat Our Row on ByteCapBench

Think your tool, encoder recipe, or preset can beat our row under the exact same rules? Open a PR against `benchmarks/`:
1. **Strict byte cap:** Every output must be `<= 10,000,000` bytes (`4/4` MP4s and/or `3/3` multi-format clips). Oversize rows stay visible and are marked `FAIL`.
2. **Equal OS affinity, zero thread throttling:** Run all compared tools under the same OS CPU mask with default application thread settings and print every exact command line.
3. **Full-resolution audio-ON scoring:** Keep an audio stream, score at native source resolution with `libvmaf v0.6.1` (`Lanczos`, `yuv420p`), and report both mean and `p10` VMAF plus GPS tag stripping.
4. **Reproducible binary:** Name the exact public release version and SHA-256 (or exact CLI command for open recipes). We will merge verified improvements and highlight anyone who moves the Pareto frontier.
