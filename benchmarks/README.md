# Reproducing the Video Shrink v2.0 Benchmarks

Every number on the [Video Shrink v2.0 landing page](https://kingmrock.github.io/video-shrink/#benchmarks) comes from **100% public, real, audio-ON footage** scored at full native source resolution with `libvmaf v0.6.1` and `SSIM All`.

- **Full measured tables & per-clip breakdowns:** [MASTER_SHOOTOUT_REPORT.md](MASTER_SHOOTOUT_REPORT.md)
- **Pareto frontier (4 strictly above-cap clips):** [PARETO_FRONTIER_4CLIPS.png](PARETO_FRONTIER_4CLIPS.png)
- **Pareto frontier (all 5 clips):** [PARETO_FRONTIER_X.png](PARETO_FRONTIER_X.png)
- **1:1 zoomed crop comparison (Charge 4K):** [charge_4k_dark_crop.png](charge_4k_dark_crop.png)

## Public CC-BY Sources & Exact Slices

See [public_manifest.json](public_manifest.json) for machine-readable URLs, timestamps, and cap bytes.

| Clip | Source & Licence | Slice | Resolution & FPS | Input MB | Cap MB | Slice SHA-256 |
|---|---|---|---|---:|---:|---|
| `charge_4k_dark` | [Charge — Blender Studio (2022), CC-BY 4.0](https://upload.wikimedia.org/wikipedia/commons/7/7a/Charge_-_Blender_Open_Movie-full_movie.webm) | `-ss 95 -t 45` | `3840×1608 @ 24` | 121.89 | 10.0 | `84618c207dd63339...` |
| `bbb_1080p60` | [Big Buck Bunny — Blender Foundation, CC-BY 3.0](https://download.blender.org/demo/movies/BBB/bbb_sunflower_1080p_60fps_normal.mp4.zip) | `-ss 240 -t 60` | `1920×1080 @ 60` | 31.36 | 10.0 | `dae112fb57d159be...` |
| `tos_liveaction_1080p` | [Tears of Steel — Blender Foundation, CC-BY 3.0](https://download.blender.org/demo/movies/tears-of-steel_teaser.mp4.zip) | Full `39.9 s` | `1920×800 @ 24` | 275.77 | 10.0 | `ef613d849af045b4...` |
| `wingit_1080p` | [WING IT! — Blender Studio (2023), CC-BY 4.0](https://upload.wikimedia.org/wikipedia/commons/3/38/WING_IT%21_-_Blender_Open_Movie-full_movie.webm) | `-ss 60 -t 45` | `1920×1080 @ 24` | 36.99 | 10.0 | `73b19f4d445991d8...` |
| `code_ui_1080p60` | Deterministic Rust IDE/terminal render (`make_code_ui_clip.py`, MIT) + Tears of Steel CC-BY audio | `30 s` | `1920×1080 @ 60` | 4.49 | 5.0 | `765d3f0641942f35...` |

The 4 strictly above-cap clips (`charge_4k_dark`, `bbb_1080p60`, `tos_liveaction_1080p`, `wingit_1080p`) are reported separately from the 5th clip (`code_ui_1080p60`, already under its 5 MB cap) so lossless stream-copy never inflates compression averages.

## How to Re-Run Locally

### Prerequisites
- Windows x64 with an NVIDIA GPU (or CPU-only subset), Python 3.11 (`Pillow`), Rust/Cargo, and FFmpeg 9.x compiled with `libvmaf` (`v0.6.1`), `ssim`, `libsvtav1`, and NVENC.
- Official comparison binaries placed on `PATH` or passed to `v2_master_shootout.py`:
  - `VideoShrink.exe` (built from this repo: `cargo build --release --locked --manifest-path src-tauri/Cargo.toml`)
  - Official [HandBrakeCLI 1.12.0](https://github.com/HandBrake/HandBrake/releases/tag/1.12.0)
  - Official [CompressO 4.3.0](https://github.com/codeforreal1/compressO/releases/tag/v4.3.0) (`compresso-cli.exe`)
  - `VidCord v7.9` is GUI-only; its encoder flags are reconstructed verbatim from [cyroz1/vidcord@v7.9](https://github.com/cyroz1/vidcord/tree/v7.9).

### Steps
1. Download the four Blender CC-BY sources listed in [public_manifest.json](public_manifest.json) into `benchmarks/sources/` (and unzip the `.zip` archives).
2. Generate the deterministic 5th clip:
   ```powershell
   py -3.11 benchmarks/make_code_ui_clip.py --out benchmarks/sources/code_ui_1080p60.mp4 --audio benchmarks/sources/tears-of-steel_teaser.mp4
   ```
3. Run the shootout harness against your compiled `VideoShrink.exe`:
   ```powershell
   py -3.11 benchmarks/v2_master_shootout.py --manifest benchmarks/public_manifest.json --out benchmarks/work
   ```

Every input has a synthetic test GPS tag (`+48.8577+002.2950/`) injected via lossless remux before encoding so privacy stripping is audited objectively alongside VMAF, p10-VMAF, SSIM, byte-cap compliance, and wall-clock time.
