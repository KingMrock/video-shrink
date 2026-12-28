# ByteCapBench · Equal application thread defaults at 10,000,000 bytes

**Historical results.** The Video Shrink rows measure the archived Windows executable from `a801bdd` with file version **2.0.0**. Its SHA-256 is `d78daebf0a85950a8158545fc5ddc0f34f7b2a963ed69a0a10b13069f6a5ae6e`. The separate 1.0.1 rows use a command-line adapter. These results predate the current download.

**Stock FFmpeg NVENC was faster than Video Shrink GPU H.264 on 6/7 matched inputs. It took 40.9255476 s in total versus 68.5850755 s. It fit 6/7 files and retained GPS on 7/7.**

**Across the four MP4s, CompressO GPU and Video Shrink H.264 were nearly tied on mean VMAF (91.394840 versus 91.386682).** Video Shrink H.265 averaged 91.485694. Total GPU times were 22.5905396 s for stock FFmpeg, 45.6317863 s for Video Shrink H.264, 52.4298167 s for H.265 and 102.920444 s for CompressO.

**CompressO GPU led the three non-MP4 inputs on mean VMAF at 91.929985.** Video Shrink H.264 scored 83.890954 and H.265 scored 89.529738. On the UI WebM alone, stock two-pass FFmpeg scored 98.322281 and CompressO GPU scored 97.566501.

**HandBrake Social scored zero on all 300 UI WebM samples.** Its automatic crop shifted the comparison grid. Treat that score and HandBrake’s three-clip average with caution.

**Among the CPU modes on all four MP4s, HandBrake Social was fastest at 153.2573502 s. VS CPU AV1 had the highest mean VMAF at 94.659083.**

Video Shrink CPU H.264 took 208.6142627 s and averaged 91.380494 VMAF. HandBrake Social averaged 88.380023. Both fit all 4 MP4s and removed GPS.

**FFmpeg NVENC missed the cap on WING IT! by 1,130,248 bytes.** Its 11,130,248-byte result remains in the tables.

**62 outputs scored from 62 attempts.** 61 met the cap. 18 retained the GPS marker. 62 contained an audio stream. All timed launches used the same Windows CPU mask, `0x0F`, on NVIDIA GeForce RTX 3080 Ti, 621.01.

[Compare speed, VMAF and cap compliance by input set](evidence/compare.html)

## Exact Commands Verified

Checked **69 launches** across the recorded cells. **Zero application thread overrides**. Live checks covered 728 process records. Every sampled mask matched `0x0F`. A nested Windows Job Object applied the mask before startup. The table uses executable names and placeholders for paths and calculated rates. See the [published records](evidence/results.json) for the argument lists and timings.

| Mode | Launch template |
|---|---|
| VS GPU H.264 | `VideoShrink.exe --bench {INPUT} {OUTPUT} 10000000 --codec h264 --gpu` |
| VS GPU H.265 | `VideoShrink.exe --bench {INPUT} {OUTPUT} 10000000 --codec h265 --gpu` |
| VS CPU H.264 | `VideoShrink.exe --bench {INPUT} {OUTPUT} 10000000 --codec h264` |
| VS CPU AV1 | `VideoShrink.exe --bench {INPUT} {OUTPUT} 10000000 --codec av1` |
| VS 1.0.1 GPU adapter | `v1-run.exe ffmpeg.exe ffprobe.exe {INPUT} 10000000 {OUTPUT} gpu` |
| CompressO GPU | `compresso-cli.exe {INPUT} --contract={CONTRACT} --output={OUTPUT} --hardware-acceleration=1 --reach-target-sizes-without-acceleration=0 --skip-larger-outputs=0 --json` |
| CompressO CPU | `compresso-cli.exe {INPUT} --contract={CONTRACT} --output={OUTPUT} --hardware-acceleration=0 --reach-target-sizes-without-acceleration=1 --skip-larger-outputs=0 --json` |
| HandBrake Social | `HandBrakeCLI.exe -i {INPUT} -o {OUTPUT} -Z "Social 10 MB 1 Minute 540p60"` |
| HandBrake manual | `HandBrakeCLI.exe -i {INPUT} -o {OUTPUT} -f av_mp4 --optimize --disable-hw-decoding --crop-mode none -e x264 --encoder-preset slow --encoder-profile high --multi-pass -b {HB_KBPS} -E av_aac -B 160 --mixdown stereo --no-comb-detect --no-decomb --no-deinterlace` |
| FFmpeg x264 2-pass | `ffmpeg.exe -hide_banner -nostdin -y -v error -i {INPUT} -map 0:v:0 -c:v libx264 -preset medium -b:v {FF_KBPS}k -passlogfile ff2p -pass 1 -an -f null NUL`<br>`ffmpeg.exe -hide_banner -nostdin -y -v error -i {INPUT} -map 0:v:0 -c:v libx264 -preset medium -b:v {FF_KBPS}k -passlogfile ff2p -pass 2 -map 0:a:0? -c:a aac -b:a 128k -movflags +faststart {OUTPUT}` |
| FFmpeg NVENC | `ffmpeg.exe -hide_banner -nostdin -y -v error -hwaccel cuda -i {INPUT} -map 0:v:0 -c:v h264_nvenc -b:v {FF_KBPS}k -map 0:a:0? -c:a aac -b:a 128k -movflags +faststart {OUTPUT}` |

`INPUT` is the same existing file for every tool on a clip. `OUTPUT` is a fresh MP4. CompressO 4.3.0 received this one-shot contract with metadata stripping enabled.

```json
{"version": 1, "mediaType": "video", "settings": {"compression": {"mode": "targetSize", "targetSizeMB": 10.0}, "metadata": {"mode": "strip"}}}
```

Both FFmpeg modes use `floor((80,000 / duration_s − 128) × 0.96)` kb/s for video. HandBrake manual uses `floor((80,000 / duration_s − 160) × 0.95)` kb/s. Duration is rounded to milliseconds as in the earlier run. HandBrake Social uses its built-in target. Application thread settings were left at defaults. Codec, hardware and target choices remain explicit. Stock FFmpeg has no metadata removal option in either recipe.

## What was measured

- ffmpeg version n9.1-7-gb19b76de55-20261130. HandBrakeCLI 1.12.0. CompressO 4.3.0.
- The v1 comparison uses the archived `v1-run.exe` command-line adapter. Its encoder modules match tag `v1.0.1` (`ef29144`). The desktop release has no bench entry point.
- The archived MP4 names and hashes identify the public slices. Bunny and WING IT! differ in size from the estimates in the brief. The MOV is a shorter HEVC transcode. The WebM is an existing deterministic code render with Opus audio. All seven files exceed the cap.
- One application at a time under `rs run --priority high --cpu 4 --gpu 2G --ram 5G`. The GPU group rotates the starting command across inputs. All tools inherited the same private profile and staged dependencies. The supervisor set OMP, MKL, OpenBLAS and NumExpr thread variables to 4. The CompressO app logged `cpuThreads=None` for 11 jobs. Its logged internal commands were checked separately.
- Wall time runs from launch through exit, including internal startup, probing, retries and both FFmpeg passes. Independent probes and scoring are outside those intervals. CPU percentages measure the whole host via GetSystemTimes. Before covers about 550 ms and during uses about 400 ms samples including the benchmark itself. Other workloads can use the same CPUs.
- Each produced MP4 was checked with ffprobe and a byte scan for the seeded GPS coordinate. The GPS test checks stream and container tags and independently decodes the binary 16.16 coordinates in MP4 `loci` atoms. Presence of audio verifies a stream only.
- VMAF uses `vmaf_v0.6.1` on the original display grid, Lanczos scaling, YUV420p, relative start timestamps, 4 samples/s on longer clips and 10 samples/s on the 30 s WebM. The p10 column is the linearly interpolated tenth percentile. Each group average gives each clip equal weight. The per-clip mean and p10 use the saved frame scores without prior rounding.

| Input | Bytes | Seconds | Picture, fps | Streams | SHA-256 |
|---|---:|---:|---|---|---|
| `charge_4k_dark.mp4` | 121,892,618 | 45.0 | 3840×1608 24/1 | h264 + aac | `84618c207dd633392023c5334a54fa153e6ffba811feefa7b2a91c4777732a31` |
| `bbb_1080p60.mp4` | 31,356,673 | 60.033333 | 1920×1080 60/1 | h264 + aac | `dae112fb57d159bea287d31b2588019926de00bf87b605588a494b1ef16048e2` |
| `tos_liveaction_1080p.mp4` | 275,773,999 | 39.916667 | 1920×800 24/1 | h264 + aac | `ef613d849af045b409b37b5943a07007da58f786225d22a6964762e4348ebd5f` |
| `wingit_1080p.mp4` | 36,992,016 | 45.0 | 1920×1080 24/1 | h264 + aac | `73b19f4d445991d8adbe9ee348c78182c5ebc70b71ae5bee324255fd02572f3d` |
| `charge_4k_dark.mkv` | 121,886,771 | 45.034 | 3840×1608 24/1 | h264 + aac | `8fea8d98f058ad6438172bed3bc5df2a1d2f455c4d7584d87efc9d30ea02165a` |
| `bbb_1080p60.mov` | 81,617,368 | 40.0 | 1920×1080 60/1 | hevc + aac | `6409931f38d7e0e52cf4d1a2542b312d20df5425effb7db3f10977e8161bf811` |
| `code_ui_1080p60.webm` | 31,429,265 | 30.0 | 1920×1080 60/1 | vp9 + opus | `47552794cbbe06df2a30358cebeb0adda08e20538641b08c1e717569a5ff31f8` |

- [Charge](https://upload.wikimedia.org/wikipedia/commons/7/7a/Charge_-_Blender_Open_Movie-full_movie.webm) · Charge — Blender Studio (2022), CC-BY 4.0 · -ss 95 -t 45 (3840x1608@24, H.264 CRF 14 + AAC 192k)
- [Bunny](https://download.blender.org/demo/movies/BBB/bbb_sunflower_1080p_60fps_normal.mp4.zip) · Big Buck Bunny — Blender Foundation, CC-BY 3.0 · -ss 240 -t 60 (1920x1080@60, lossless video copy + AAC 192k)
- [Tears](https://download.blender.org/demo/movies/tears-of-steel_teaser.mp4.zip) · Tears of Steel — Blender Foundation, CC-BY 3.0 · full 39.9s clip (1920x800@24, lossless copy)
- [WING IT!](https://upload.wikimedia.org/wikipedia/commons/3/38/WING_IT%21_-_Blender_Open_Movie-full_movie.webm) · WING IT! — Blender Studio (2023), CC-BY 4.0 · -ss 60 -t 45 (1920x1080@24, H.264 CRF 14 + AAC 192k)
- [UI WebM](https://github.com/KingMrock/video-shrink) · KingMrock/video-shrink (MIT) + Tears of Steel CC-BY audio · 30s 1920x1080@60 deterministic Rust IDE/terminal render
- The MOV uses the first 40 seconds of the Bunny excerpt. The MKV remuxes Charge. The UI WebM has a 10 MB cap here, overriding the 5 MB target in the source MP4 manifest.

## Part A · Public MP4s

Group totals include every scored output, including any oversize files. Compare totals only for identical input sets.

| Method | Scored | In cap | Wall s | Mean VMAF | Mean p10 | GPS removed | Audio |
|---|---:|---:|---:|---:|---:|---:|---:|
| VS GPU H.264 | 4/4 | 4 | 45.6317863 | 91.386682 | 85.789689 | 4 | 4 |
| VS GPU H.265 | 4/4 | 4 | 52.4298167 | 91.485694 | 86.403656 | 4 | 4 |
| VS CPU H.264 | 4/4 | 4 | 208.6142627 | 91.380494 | 87.133903 | 4 | 4 |
| VS CPU AV1 | 4/4 | 4 | 334.8648834 | 94.659083 | 89.730356 | 4 | 4 |
| VS 1.0.1 GPU adapter | 4/4 | 4 | 50.7155821 | 87.663662 | 80.549696 | 4 | 4 |
| CompressO GPU | 4/4 | 4 | 102.920444 | 91.394840 | 84.601730 | 4 | 4 |
| CompressO CPU | 4/4 | 4 | 338.1485496 | 85.635557 | 77.089426 | 4 | 4 |
| HandBrake Social | 4/4 | 4 | 153.2573502 | 88.380023 | 81.244788 | 4 | 4 |
| HandBrake manual | 4/4 | 4 | 374.0263574 | 85.749907 | 80.010965 | 0 | 4 |
| FFmpeg x264 2-pass | 4/4 | 4 | 258.5612466 | 86.685132 | 81.011686 | 0 | 4 |
| FFmpeg NVENC | 4/4 | 3 | 22.5905396 | 88.725493 | 80.392419 | 0 | 4 |

### Charge

| Mode | Wall s | Bytes | Cap | Mean VMAF | p10 | Samples | Video | Audio | GPS | CPU % before → during |
|---|---:|---:|---|---:|---:|---:|---|---|---|---:|
| [VS H.264](evidence/charge_4k_dark__vs_v2_gpu_h264/row.json) | 17.5164861 | 9,109,183 | Pass | 88.94429142777777 | 83.6958165 | 180 | h264 1720×720 24/1 | aac 2ch | Gone | 55.36 → 65.31 |
| [VS H.265](evidence/charge_4k_dark__vs_v2_gpu_hevc/row.json) | 7.7420729 | 9,080,075 | Pass | 87.58543641111112 | 81.7845985 | 180 | hevc 2580×1080 24/1 | aac 2ch | Gone | 34.47 → 50.11 |
| [VS CPU x264](evidence/charge_4k_dark__vs_v2_cpu_h264/row.json) | 53.2916168 | 9,753,793 | Pass | 87.35565764444445 | 82.9089775 | 180 | h264 1720×720 24/1 | aac 2ch | Gone | 37.26 → 67.65 |
| [VS CPU AV1](evidence/charge_4k_dark__vs_v2_cpu_av1/row.json) | 82.4232171 | 7,348,993 | Pass | 92.6866520611111 | 86.5008958 | 180 | av1 2580×1080 24/1 | aac 2ch | Gone | 42.07 → 49.67 |
| [v1 GPU](evidence/charge_4k_dark__vs_v1_gpu/row.json) | 5.3879863 | 9,411,971 | Pass | 82.70364199444445 | 75.03929000000001 | 180 | h264 1720×720 24/1 | aac 2ch | Gone | 62.94 → 59.04 |
| [CompressO GPU](evidence/charge_4k_dark__compresso_gpu/row.json) | 42.606718 | 8,593,905 | Pass | 86.95190596666667 | 77.4455327 | 180 | h264 2580×1080 24/1 | aac 2ch | Gone | 36.79 → 68.65 |
| [CompressO CPU](evidence/charge_4k_dark__compresso_cpu/row.json) | 154.0730713 | 8,626,496 | Pass | 73.80141175555556 | 62.8157633 | 180 | h264 3438×1440 24/1 | aac 2ch | Gone | 56.68 → 71.64 |
| [HB Social](evidence/charge_4k_dark__hb_social/row.json) | 36.5096001 | 7,200,948 | Pass | 80.53491742222222 | 72.2130128 | 180 | h264 960×540 24/1 | aac 2ch | Gone | 29.52 → 51.26 |
| [HB manual](evidence/charge_4k_dark__hb_manual/row.json) | 146.2584436 | 9,454,181 | Pass | 67.88998378333334 | 59.2237017 | 180 | h264 3840×1608 24/1 | aac 2ch | **Kept** | 42.87 → 55.63 |
| [FF x264](evidence/charge_4k_dark__ffmpeg_2pass/row.json) | 83.0892856 | 9,747,479 | Pass | 68.53967540000001 | 59.9892202 | 180 | h264 3840×1608 24/1 | aac 2ch | **Kept** | 27.02 → 50.26 |
| [FF NVENC](evidence/charge_4k_dark__ffmpeg_nvenc/row.json) | 7.4797083 | 8,402,859 | Pass | 77.37816832222222 | 64.4139911 | 180 | h264 3840×1608 24/1 | aac 2ch | **Kept** | 47.14 → 52.19 |

### Bunny

| Mode | Wall s | Bytes | Cap | Mean VMAF | p10 | Samples | Video | Audio | GPS | CPU % before → during |
|---|---:|---:|---|---:|---:|---:|---|---|---|---:|
| [VS H.264](evidence/bbb_1080p60__vs_v2_gpu_h264/row.json) | 13.5769371 | 9,728,011 | Pass | 81.90420635000001 | 71.722418 | 240 | h264 1600×900 60/1 | aac 2ch | Gone | 25.89 → 37.91 |
| [VS H.265](evidence/bbb_1080p60__vs_v2_gpu_hevc/row.json) | 29.7727518 | 9,761,271 | Pass | 84.0004272625 | 77.47814869999999 | 240 | hevc 1920×1080 60/1 | aac 2ch | Gone | 51.67 → 61.34 |
| [VS CPU x264](evidence/bbb_1080p60__vs_v2_cpu_h264/row.json) | 74.1683064 | 9,924,259 | Pass | 83.7354449375 | 78.2312956 | 240 | h264 1600×900 60/1 | aac 2ch | Gone | 20.45 → 54.28 |
| [VS CPU AV1](evidence/bbb_1080p60__vs_v2_cpu_av1/row.json) | 158.7548915 | 9,516,481 | Pass | 90.82798624583333 | 86.13055000000001 | 240 | av1 1920×1080 60/1 | aac 2ch | Gone | 62.50 → 64.25 |
| [v1 GPU](evidence/bbb_1080p60__vs_v1_gpu/row.json) | 9.8457758 | 9,342,940 | Pass | 75.68181603333333 | 63.0451842 | 240 | h264 1920×1080 30/1 | aac 2ch | Gone | 55.24 → 54.60 |
| [CompressO GPU](evidence/bbb_1080p60__compresso_gpu/row.json) | 32.4982928 | 9,816,126 | Pass | 84.56348821666667 | 74.66099899999999 | 240 | h264 1280×720 60/1 | aac 2ch | Gone | 74.29 → 70.12 |
| [CompressO CPU](evidence/bbb_1080p60__compresso_cpu/row.json) | 104.0443702 | 9,433,439 | Pass | 85.20274390833333 | 76.4678337 | 240 | h264 1920×1080 60/1 | aac 2ch | Gone | 65.16 → 50.52 |
| [HB Social](evidence/bbb_1080p60__hb_social/row.json) | 65.9967028 | 9,741,699 | Pass | 84.27619973333334 | 75.3771962 | 240 | h264 960×540 60/1 | aac 2ch | Gone | 42.23 → 69.12 |
| [HB manual](evidence/bbb_1080p60__hb_manual/row.json) | 112.9435667 | 9,729,537 | Pass | 82.00246945833332 | 75.7710762 | 240 | h264 1920×1080 324180000/5402401 | aac 2ch | **Kept** | 45.71 → 40.16 |
| [FF x264](evidence/bbb_1080p60__ffmpeg_2pass/row.json) | 89.3394934 | 9,875,714 | Pass | 85.31521755416667 | 79.67609060000001 | 240 | h264 1920×1080 60/1 | aac 2ch | **Kept** | 47.38 → 59.57 |
| [FF NVENC](evidence/bbb_1080p60__ffmpeg_nvenc/row.json) | 9.3781621 | 9,999,437 | Pass | 81.55421758333334 | 67.74921850000001 | 240 | h264 1920×1080 60/1 | aac 2ch | **Kept** | 37.73 → 54.62 |

### Tears

| Mode | Wall s | Bytes | Cap | Mean VMAF | p10 | Samples | Video | Audio | GPS | CPU % before → during |
|---|---:|---:|---|---:|---:|---:|---|---|---|---:|
| [VS H.264](evidence/tos_liveaction_1080p__vs_v2_gpu_h264/row.json) | 4.7385505 | 8,218,100 | Pass | 97.43715018125 | 93.9349867 | 160 | h264 1920×800 24/1 | aac 2ch | Gone | 19.76 → 36.25 |
| [VS H.265](evidence/tos_liveaction_1080p__vs_v2_gpu_hevc/row.json) | 4.1746137 | 8,231,865 | Pass | 97.0148472875 | 92.68000180000001 | 160 | hevc 1920×800 24/1 | aac 2ch | Gone | 24.17 → 36.24 |
| [VS CPU x264](evidence/tos_liveaction_1080p__vs_v2_cpu_h264/row.json) | 34.5378184 | 9,660,418 | Pass | 97.62477085 | 94.4957984 | 160 | h264 1920×800 24/1 | aac 2ch | Gone | 47.62 → 66.39 |
| [VS CPU AV1](evidence/tos_liveaction_1080p__vs_v2_cpu_av1/row.json) | 28.8751986 | 6,506,587 | Pass | 97.1841742 | 91.6619278 | 160 | av1 1920×800 24/1 | aac 2ch | Gone | 30.83 → 45.59 |
| [v1 GPU](evidence/tos_liveaction_1080p__vs_v1_gpu/row.json) | 4.0560045 | 8,335,613 | Pass | 96.3088317125 | 92.26274240000001 | 160 | h264 1728×720 24/1 | aac 2ch | Gone | 19.29 → 40.05 |
| [CompressO GPU](evidence/tos_liveaction_1080p__compresso_gpu/row.json) | 10.6275769 | 7,309,572 | Pass | 96.7697300375 | 92.6879607 | 160 | h264 1920×800 24/1 | aac 2ch | Gone | 63.29 → 48.36 |
| [CompressO CPU](evidence/tos_liveaction_1080p__compresso_cpu/row.json) | 33.3800285 | 3,808,975 | Pass | 90.745806875 | 82.2838719 | 160 | h264 1920×800 24/1 | aac 2ch | Gone | 28.42 → 49.80 |
| [HB Social](evidence/tos_liveaction_1080p__hb_social/row.json) | 26.0579456 | 6,362,794 | Pass | 94.3520127875 | 87.7813596 | 160 | h264 960×540 24/1 | aac 2ch | Gone | 43.33 → 70.95 |
| [HB manual](evidence/tos_liveaction_1080p__hb_manual/row.json) | 49.4805339 | 9,383,409 | Pass | 96.68915493749999 | 92.6405866 | 160 | h264 1920×800 24/1 | aac 2ch | **Kept** | 30.24 → 50.76 |
| [FF x264](evidence/tos_liveaction_1080p__ffmpeg_2pass/row.json) | 32.0818696 | 9,474,546 | Pass | 96.62253046250001 | 92.27579730000001 | 160 | h264 1920×800 24/1 | aac 2ch | **Kept** | 46.06 → 58.74 |
| [FF NVENC](evidence/tos_liveaction_1080p__ffmpeg_nvenc/row.json) | 2.673934 | 8,308,335 | Pass | 97.66885945 | 94.3205979 | 160 | h264 1920×800 24/1 | aac 2ch | **Kept** | 23.69 → 50.07 |

### WING IT!

| Mode | Wall s | Bytes | Cap | Mean VMAF | p10 | Samples | Video | Audio | GPS | CPU % before → during |
|---|---:|---:|---|---:|---:|---:|---|---|---|---:|
| [VS H.264](evidence/wingit_1080p__vs_v2_gpu_h264/row.json) | 9.7998126 | 9,528,087 | Pass | 97.26107818888887 | 93.805535 | 180 | h264 1600×900 24/1 | aac 2ch | Gone | 29.76 → 49.11 |
| [VS H.265](evidence/wingit_1080p__vs_v2_gpu_hevc/row.json) | 10.7403783 | 9,537,624 | Pass | 97.34206596666667 | 93.6718769 | 180 | hevc 1920×1080 24/1 | aac 2ch | Gone | 49.17 → 50.49 |
| [VS CPU x264](evidence/wingit_1080p__vs_v2_cpu_h264/row.json) | 46.6165211 | 9,799,949 | Pass | 96.80610135555555 | 92.89953870000001 | 180 | h264 1600×900 24/1 | aac 2ch | Gone | 63.10 → 78.47 |
| [VS CPU AV1](evidence/wingit_1080p__vs_v2_cpu_av1/row.json) | 64.8115762 | 7,614,711 | Pass | 97.93751838333333 | 94.62805100000001 | 180 | av1 1920×1080 24/1 | aac 2ch | Gone | 41.67 → 67.00 |
| [v1 GPU](evidence/wingit_1080p__vs_v1_gpu/row.json) | 31.4258155 | 9,797,242 | Pass | 95.9603578 | 91.85156810000001 | 180 | h264 1280×720 24/1 | aac 2ch | Gone | 52.98 → 59.77 |
| [CompressO GPU](evidence/wingit_1080p__compresso_gpu/row.json) | 17.1878563 | 9,598,971 | Pass | 97.29423573333334 | 93.612426 | 180 | h264 1920×1080 24/1 | aac 2ch | Gone | 38.57 → 70.52 |
| [CompressO CPU](evidence/wingit_1080p__compresso_cpu/row.json) | 46.6510796 | 6,594,000 | Pass | 92.79226581111111 | 86.7902344 | 180 | h264 1920×1080 24/1 | aac 2ch | Gone | 48.57 → 57.30 |
| [HB Social](evidence/wingit_1080p__hb_social/row.json) | 24.6931017 | 7,216,574 | Pass | 94.35696380555557 | 89.6075836 | 180 | h264 960×540 24/1 | aac 2ch | Gone | 36.79 → 57.72 |
| [HB manual](evidence/wingit_1080p__hb_manual/row.json) | 65.3438132 | 9,643,900 | Pass | 96.41802083888889 | 92.4084954 | 180 | h264 1920×1080 24/1 | aac 2ch | **Kept** | 18.92 → 56.30 |
| [FF x264](evidence/wingit_1080p__ffmpeg_2pass/row.json) | 54.050598 | 9,707,329 | Pass | 96.26310499444443 | 92.10563660000001 | 180 | h264 1920×1080 24/1 | aac 2ch | **Kept** | 44.17 → 77.74 |
| [FF NVENC](evidence/wingit_1080p__ffmpeg_nvenc/row.json) | 3.0587352 | 11,130,248 | **Over by 1,130,248 B** | 98.30072755555555 | 95.08586890000001 | 180 | h264 1920×1080 24/1 | aac 2ch | **Kept** | 53.10 → 52.38 |

## Part B · MKV, MOV and WebM

Group totals include every scored output, including any oversize files. Compare totals only for identical input sets.

| Method | Scored | In cap | Wall s | Mean VMAF | Mean p10 | GPS removed | Audio |
|---|---:|---:|---:|---:|---:|---:|---:|
| VS GPU H.264 | 3/3 | 3 | 22.9532892 | 83.890954 | 79.377294 | 3 | 3 |
| VS GPU H.265 | 3/3 | 3 | 25.4462346 | 89.529738 | 85.369077 | 3 | 3 |
| CompressO GPU | 3/3 | 3 | 83.0434203 | 91.929985 | 86.341934 | 3 | 3 |
| HandBrake Social | 3/3 | 3 | 92.0078753 | 55.014508 | 50.409289 | 3 | 3 |
| FFmpeg x264 2-pass | 3/3 | 3 | 172.0971476 | 86.354622 | 81.645662 | 0 | 3 |
| FFmpeg NVENC | 3/3 | 3 | 18.335008 | 88.162891 | 80.322981 | 0 | 3 |

### Charge MKV

| Mode | Wall s | Bytes | Cap | Mean VMAF | p10 | Samples | Video | Audio | GPS | CPU % before → during |
|---|---:|---:|---|---:|---:|---:|---|---|---|---:|
| [VS H.264](evidence/mkv__vs_v2_gpu_h264/row.json) | 5.3676038 | 9,104,235 | Pass | 88.93592045555556 | 83.6958165 | 180 | h264 1720×720 24/1 | aac 2ch | Gone | 58.80 → 45.63 |
| [VS H.265](evidence/mkv__vs_v2_gpu_hevc/row.json) | 7.3958014 | 9,064,557 | Pass | 87.60482203333333 | 81.6502607 | 180 | hevc 2580×1080 24/1 | aac 2ch | Gone | 25.95 → 21.51 |
| [CompressO GPU](evidence/mkv__compresso_gpu/row.json) | 46.5716844 | 8,596,040 | Pass | 86.9510932888889 | 77.4455327 | 180 | h264 2580×1080 24/1 | aac 2ch | Gone | 71.94 → 68.38 |
| [HB Social](evidence/mkv__hb_social/row.json) | 42.3965787 | 7,199,064 | Pass | 80.55398741666667 | 72.1038494 | 180 | h264 960×540 24/1 | aac 2ch | Gone | 42.50 → 61.44 |
| [FF x264](evidence/mkv__ffmpeg_2pass/row.json) | 94.4130709 | 9,744,176 | Pass | 68.38416724444444 | 59.9369322 | 180 | h264 3840×1608 24/1 | aac 2ch | **Kept** | 58.13 → 58.73 |
| [FF NVENC](evidence/mkv__ffmpeg_nvenc/row.json) | 7.7287638 | 8,402,908 | Pass | 77.37816832222222 | 64.4139911 | 180 | h264 3840×1608 24/1 | aac 2ch | **Kept** | 58.24 → 63.89 |

### Bunny MOV

| Mode | Wall s | Bytes | Cap | Mean VMAF | p10 | Samples | Video | Audio | GPS | CPU % before → during |
|---|---:|---:|---|---:|---:|---:|---|---|---|---:|
| [VS H.264](evidence/mov__vs_v2_gpu_h264/row.json) | 12.2839393 | 9,063,202 | Pass | 87.90758608125 | 81.214715 | 160 | h264 1280×720 60/1 | aac 2ch | Gone | 15.75 → 32.10 |
| [VS H.265](evidence/mov__vs_v2_gpu_hevc/row.json) | 10.2890141 | 9,501,380 | Pass | 89.01995759375 | 84.3235024 | 160 | hevc 1280×720 60/1 | aac 2ch | Gone | 40.60 → 30.67 |
| [CompressO GPU](evidence/mov__compresso_gpu/row.json) | 21.8241907 | 9,878,974 | Pass | 91.27236071875 | 85.10778950000001 | 160 | h264 1280×720 60/1 | aac 2ch | Gone | 12.49 → 41.42 |
| [HB Social](evidence/mov__hb_social/row.json) | 37.0183821 | 6,502,202 | Pass | 84.4895365375 | 79.12401899999999 | 160 | h264 960×540 60/1 | aac 2ch | Gone | 18.57 → 46.51 |
| [FF x264](evidence/mov__ffmpeg_2pass/row.json) | 56.8869991 | 9,728,607 | Pass | 92.35741900000001 | 87.5744876 | 160 | h264 1920×1080 60/1 | aac 2ch | **Kept** | 28.79 → 50.61 |
| [FF NVENC](evidence/mov__ffmpeg_nvenc/row.json) | 5.9140157 | 9,397,904 | Pass | 89.08638906249999 | 79.3361175 | 160 | h264 1920×1080 60/1 | aac 2ch | **Kept** | 10.74 → 26.73 |

### UI WebM

| Mode | Wall s | Bytes | Cap | Mean VMAF | p10 | Samples | Video | Audio | GPS | CPU % before → during |
|---|---:|---:|---|---:|---:|---:|---|---|---|---:|
| [VS H.264](evidence/webm__vs_v2_gpu_h264/row.json) | 5.3017461 | 5,242,074 | Pass | 74.82935403333333 | 73.2213494 | 300 | h264 1280×720 60/1 | aac 1ch | Gone | 46.90 → 33.89 |
| [VS H.265](evidence/webm__vs_v2_gpu_hevc/row.json) | 7.7614191 | 4,711,743 | Pass | 91.9644331 | 90.1334681 | 300 | hevc 1920×1080 60/1 | aac 1ch | Gone | 25.60 → 28.49 |
| [CompressO GPU](evidence/webm__compresso_gpu/row.json) | 14.6475452 | 2,406,982 | Pass | 97.56650134333333 | 96.4724812 | 300 | h264 1920×1080 60/1 | aac 2ch | Gone | 29.15 → 41.95 |
| [HB Social](evidence/webm__hb_social/row.json) | 12.5929145 | 4,622,690 | Pass | 0.0 | 0.0 | 300 | h264 960×540 60/1 | aac 2ch | Gone | 15.56 → 32.50 |
| [FF x264](evidence/webm__ffmpeg_2pass/row.json) | 20.7970776 | 8,563,700 | Pass | 98.32228063 | 97.4255654 | 300 | h264 1920×1080 60/1 | aac 2ch | **Kept** | 23.13 → 45.61 |
| [FF NVENC](evidence/webm__ffmpeg_nvenc/row.json) | 4.6922285 | 4,841,503 | Pass | 98.02411458333333 | 97.2188338 | 300 | h264 1920×1080 60/1 | aac 2ch | **Kept** | 17.06 → 33.00 |

## Results above the Video Shrink GPU H.264 default

These comparisons use Video Shrink GPU H.264 as the reference. Each is a single observation.

- **A · FFmpeg NVENC finished faster on Charge, Bunny, Tears, WING IT! (over cap) and scored higher on mean VMAF and p10 for Tears, WING IT! (over cap).**
- **A · CompressO GPU scored higher on mean VMAF for Bunny, WING IT! and scored higher on p10 for Bunny.**
- **A · CompressO CPU scored higher on mean VMAF and p10 for Bunny.**
- **A · HandBrake Social scored higher on mean VMAF and p10 for Bunny.**
- **A · HandBrake manual scored higher on mean VMAF and p10 for Bunny.**
- **A · FFmpeg x264 2-pass scored higher on mean VMAF and p10 for Bunny.**
- **A · VS 1.0.1 GPU adapter finished faster on Charge, Bunny, Tears.**
- **B · FFmpeg NVENC finished faster on Bunny MOV, UI WebM and scored higher on mean VMAF for Bunny MOV, UI WebM and scored higher on p10 for UI WebM.**
- **B · CompressO GPU scored higher on mean VMAF and p10 for Bunny MOV, UI WebM.**
- **B · FFmpeg x264 2-pass scored higher on mean VMAF and p10 for Bunny MOV, UI WebM.**

## Matched GPU and CPU comparisons

Each count gives the number of inputs on which the alternative beat the named Video Shrink mode. Only matched clips count. Speed and quality include files above the cap. The fit and GPS columns show how often the alternative met each condition.

| Part | VS mode | Alternative | Matches | VS s | Alternative s | Alternative faster | Higher mean | Higher p10 | Alternative fits | GPS removed |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A | VS H.264 | FF NVENC | 4 | 45.6317863 | 22.5905396 | 4 | 2 | 2 | 3 | 0 |
| A | VS H.264 | CompressO GPU | 4 | 45.6317863 | 102.920444 | 0 | 2 | 1 | 4 | 4 |
| A | VS H.264 | v1 GPU | 4 | 45.6317863 | 50.7155821 | 3 | 0 | 0 | 4 | 4 |
| A | VS H.265 | FF NVENC | 4 | 52.4298167 | 22.5905396 | 4 | 2 | 2 | 3 | 0 |
| A | VS H.265 | CompressO GPU | 4 | 52.4298167 | 102.920444 | 0 | 1 | 1 | 4 | 4 |
| A | VS H.265 | v1 GPU | 4 | 52.4298167 | 50.7155821 | 3 | 0 | 0 | 4 | 4 |
| A | VS CPU x264 | FF x264 | 4 | 208.6142627 | 258.5612466 | 1 | 1 | 1 | 4 | 0 |
| A | VS CPU x264 | CompressO CPU | 4 | 208.6142627 | 338.1485496 | 1 | 1 | 0 | 4 | 4 |
| A | VS CPU x264 | HB manual | 4 | 208.6142627 | 374.0263574 | 0 | 0 | 0 | 4 | 0 |
| A | VS CPU x264 | HB Social | 4 | 208.6142627 | 153.2573502 | 4 | 1 | 0 | 4 | 4 |
| A | VS CPU AV1 | FF x264 | 4 | 334.8648834 | 258.5612466 | 2 | 0 | 1 | 4 | 0 |
| A | VS CPU AV1 | CompressO CPU | 4 | 334.8648834 | 338.1485496 | 2 | 0 | 0 | 4 | 4 |
| A | VS CPU AV1 | HB manual | 4 | 334.8648834 | 374.0263574 | 1 | 0 | 1 | 4 | 0 |
| A | VS CPU AV1 | HB Social | 4 | 334.8648834 | 153.2573502 | 4 | 0 | 0 | 4 | 4 |
| B | VS H.264 | FF NVENC | 3 | 22.9532892 | 18.335008 | 2 | 2 | 1 | 3 | 0 |
| B | VS H.264 | CompressO GPU | 3 | 22.9532892 | 83.0434203 | 0 | 2 | 2 | 3 | 3 |
| B | VS H.265 | FF NVENC | 3 | 25.4462346 | 18.335008 | 2 | 2 | 1 | 3 | 0 |
| B | VS H.265 | CompressO GPU | 3 | 25.4462346 | 83.0434203 | 0 | 2 | 2 | 3 | 3 |

## Before and after

**These are observed changes between runs.** The previous runs lack matched host-load traces and the new run pins all tools to four logical CPUs. Several methods had no original application limit. Their timing changes show why the difference cannot be assigned solely to removing flags. The archived FFmpeg option preceded the input, so it constrained decoding. HandBrake manual constrained the x264 encoder. CompressO was given a maximum. An absent value in its new JSON receipt means the CLI did not report a thread selection.

The comparison uses identical input hashes and matching recipes after normalizing paths and removing the previous thread options. Each ratio divides old time by new time. Values above 1 indicate a faster rerun. Stock NVENC had no previous measurement.

| Part | Mode | Matched | Previous setting | Before s | After s | Δ s | Old / new |
|---|---|---:|---|---:|---:|---:|---:|
| A | VS GPU H.264 | 4 | no explicit limit | 53.711 | 45.6317863 | -8.0792137 | 1.1771× |
| A | VS GPU H.265 | 4 | no explicit limit | 66.386 | 52.4298167 | -13.9561833 | 1.2662× |
| A | VS CPU H.264 | 4 | no explicit limit | 301.029 | 208.6142627 | -92.4147373 | 1.4430× |
| A | VS CPU AV1 | 4 | no explicit limit | 613.334 | 334.8648834 | -278.4691166 | 1.8316× |
| A | VS 1.0.1 GPU adapter | 4 | no explicit limit | 63.931 | 50.7155821 | -13.2154179 | 1.2606× |
| A | CompressO GPU | 4 | CompressO maximum 3 | 180.067 | 102.9204440 | -77.1465560 | 1.7496× |
| A | CompressO CPU | 4 | CompressO maximum 3 | 673.578 | 338.1485496 | -335.4294504 | 1.9920× |
| A | HandBrake Social | 4 | no explicit limit | 196.708 | 153.2573502 | -43.4506498 | 1.2835× |
| A | HandBrake manual | 4 | x264 encoder 3 | 928.130 | 374.0263574 | -554.1036426 | 2.4815× |
| A | FFmpeg x264 2-pass | 4 | input decoder 3 | 331.535 | 258.5612466 | -72.9737534 | 1.2822× |
| B | VS GPU H.264 | 3 | no explicit limit | 41.650 | 22.9532892 | -18.6967108 | 1.8146× |
| B | VS GPU H.265 | 3 | no explicit limit | 29.557 | 25.4462346 | -4.1107654 | 1.1615× |
| B | CompressO GPU | 3 | CompressO maximum 2 | 163.356 | 83.0434203 | -80.3125797 | 1.9671× |
| B | HandBrake Social | 3 | no explicit limit | 203.522 | 92.0078753 | -111.5141247 | 2.2120× |
| B | FFmpeg x264 2-pass | 3 | input decoder 2 | 366.671 | 172.0971476 | -194.5738524 | 2.1306× |

### Individual timing changes

| Clip | Mode | Before s | After s | Δ s | Δ elapsed % | Old / new |
|---|---|---:|---:|---:|---:|---:|
| Charge | VS H.264 | 11.011 | 17.5164861 | +6.5054861 | +59.08% | 0.6286× |
| Charge | CompressO GPU | 91.174 | 42.606718 | -48.567282 | -53.27% | 2.1399× |
| Charge | VS H.265 | 14.367 | 7.7420729 | -6.6249271 | -46.11% | 1.8557× |
| Charge | v1 GPU | 7.742 | 5.3879863 | -2.3540137 | -30.41% | 1.4369× |
| Bunny | CompressO GPU | 43.048 | 32.4982928 | -10.5497072 | -24.51% | 1.3246× |
| Bunny | VS H.265 | 31.062 | 29.7727518 | -1.2892482 | -4.15% | 1.0433× |
| Bunny | v1 GPU | 11.049 | 9.8457758 | -1.2032242 | -10.89% | 1.1222× |
| Bunny | VS H.264 | 16.028 | 13.5769371 | -2.4510629 | -15.29% | 1.1805× |
| Tears | CompressO GPU | 19.472 | 10.6275769 | -8.8444231 | -45.42% | 1.8322× |
| Tears | VS H.265 | 4.743 | 4.1746137 | -0.5683863 | -11.98% | 1.1362× |
| Tears | v1 GPU | 8.534 | 4.0560045 | -4.4779955 | -52.47% | 2.1040× |
| Tears | VS H.264 | 6.32 | 4.7385505 | -1.5814495 | -25.02% | 1.3337× |
| WING IT! | VS H.265 | 16.214 | 10.7403783 | -5.4736217 | -33.76% | 1.5096× |
| WING IT! | v1 GPU | 36.606 | 31.4258155 | -5.1801845 | -14.15% | 1.1648× |
| WING IT! | VS H.264 | 20.352 | 9.7998126 | -10.5521874 | -51.85% | 2.0768× |
| WING IT! | CompressO GPU | 26.373 | 17.1878563 | -9.1851437 | -34.83% | 1.5344× |
| Charge MKV | VS H.264 | 21.304 | 5.3676038 | -15.9363962 | -74.80% | 3.9690× |
| Charge MKV | CompressO GPU | 80.298 | 46.5716844 | -33.7263156 | -42.00% | 1.7242× |
| Charge MKV | VS H.265 | 8.421 | 7.3958014 | -1.0251986 | -12.17% | 1.1386× |
| Bunny MOV | CompressO GPU | 61.159 | 21.8241907 | -39.3348093 | -64.32% | 2.8023× |
| Bunny MOV | VS H.265 | 11.711 | 10.2890141 | -1.4219859 | -12.14% | 1.1382× |
| Bunny MOV | VS H.264 | 13.649 | 12.2839393 | -1.3650607 | -10.00% | 1.1111× |
| UI WebM | CompressO GPU | 21.899 | 14.6475452 | -7.2514548 | -33.11% | 1.4951× |
| UI WebM | VS H.265 | 9.425 | 7.7614191 | -1.6635809 | -17.65% | 1.2143× |
| UI WebM | VS H.264 | 6.697 | 5.3017461 | -1.3952539 | -20.83% | 1.2632× |
| Charge | HB Social | 51.055 | 36.5096001 | -14.5453999 | -28.49% | 1.3984× |
| Charge | FF x264 | 137.042 | 83.0892856 | -53.9527144 | -39.37% | 1.6493× |
| Bunny | FF x264 | 103.445 | 89.3394934 | -14.1055066 | -13.64% | 1.1579× |
| Bunny | HB Social | 78.078 | 65.9967028 | -12.0812972 | -15.47% | 1.1831× |
| Tears | HB Social | 37.966 | 26.0579456 | -11.9080544 | -31.37% | 1.4570× |
| Tears | FF x264 | 46.397 | 32.0818696 | -14.3151304 | -30.85% | 1.4462× |
| WING IT! | FF x264 | 44.651 | 54.050598 | +9.399598 | +21.05% | 0.8261× |
| WING IT! | HB Social | 29.609 | 24.6931017 | -4.9158983 | -16.60% | 1.1991× |
| Charge MKV | HB Social | 71.657 | 42.3965787 | -29.2604213 | -40.83% | 1.6902× |
| Charge MKV | FF x264 | 182.864 | 94.4130709 | -88.4509291 | -48.37% | 1.9369× |
| Bunny MOV | FF x264 | 132.281 | 56.8869991 | -75.3940009 | -57.00% | 2.3253× |
| Bunny MOV | HB Social | 98.247 | 37.0183821 | -61.2286179 | -62.32% | 2.6540× |
| UI WebM | HB Social | 33.618 | 12.5929145 | -21.0250855 | -62.54% | 2.6696× |
| UI WebM | FF x264 | 51.526 | 20.7970776 | -30.7289224 | -59.64% | 2.4776× |
| Charge | VS CPU AV1 | 229.881 | 82.4232171 | -147.4577829 | -64.15% | 2.7890× |
| Tears | VS CPU AV1 | 60.07 | 28.8751986 | -31.1948014 | -51.93% | 2.0803× |
| Tears | CompressO CPU | 78.073 | 33.3800285 | -44.6929715 | -57.25% | 2.3389× |
| Tears | HB manual | 137.142 | 49.4805339 | -87.6614661 | -63.92% | 2.7716× |
| WING IT! | CompressO CPU | 97.026 | 46.6510796 | -50.3749204 | -51.92% | 2.0798× |
| WING IT! | HB manual | 156.913 | 65.3438132 | -91.5691868 | -58.36% | 2.4013× |
| Charge | CompressO CPU | 307.807 | 154.0730713 | -153.7339287 | -49.94% | 1.9978× |
| Charge | HB manual | 283.878 | 146.2584436 | -137.6195564 | -48.48% | 1.9409× |
| Bunny | CompressO CPU | 190.672 | 104.0443702 | -86.6276298 | -45.43% | 1.8326× |
| Bunny | HB manual | 350.197 | 112.9435667 | -237.2534333 | -67.75% | 3.1006× |
| Charge | VS CPU x264 | 62.656 | 53.2916168 | -9.3643832 | -14.95% | 1.1757× |
| Bunny | VS CPU x264 | 131.207 | 74.1683064 | -57.0386936 | -43.47% | 1.7690× |
| Tears | VS CPU x264 | 59.08 | 34.5378184 | -24.5421816 | -41.54% | 1.7106× |
| WING IT! | VS CPU x264 | 48.086 | 46.6165211 | -1.4694789 | -3.06% | 1.0315× |
| WING IT! | VS CPU AV1 | 99.718 | 64.8115762 | -34.9064238 | -35.01% | 1.5386× |
| Bunny | VS CPU AV1 | 223.665 | 158.7548915 | -64.9101085 | -29.02% | 1.4089× |

## Evidence and reproduction

### Published evidence

The [results](evidence/results.json) include all 62 rows, the original summaries, 55 historical comparisons and the archived file hashes. Each table links to the corresponding row. The interactive chart is unchanged. The two older study archives contain private run data, so their links have been removed. The public extract excludes videos, binaries, raw logs, per-frame scores and probe dumps.

The JSON files use UTF-8 and new indentation. We shortened input, output and command paths to filenames and removed source working paths. We replaced the session record with its SHA-256 map keyed by filename. We omitted the CompressO application logs, lease and environment references, start and finish timestamps, and raw program responses. For each launch we kept the argument list, exit code, elapsed nanoseconds and seconds, job CPU time, mean host CPU usage and process count. This omits the duplicate command string, working directory, process IDs and details, absolute clock readings, log filenames and individual CPU samples. All reported measurements retain their original values.

The commands below require the original private run directory, including its environment records. They cannot verify the public extract alone. Run from the original QA directory with Python 3.11 x64, the archived inputs, local application packages and the resource supervisor installed. The first command audits the saved files. The second runs the full 62-cell matrix in a new dated folder. Keep `fair_report.py` and `fair_windows.py` beside the runner.

```powershell
py -3.11 -B run_bytecapbench_fair.py --verify
py -3.11 -B run_bytecapbench_fair.py --fresh
```

## Output and measurement notes

- VS GPU H.265 on UI WebM changed the audio from 2 channels to 1.
- VS GPU H.264 on UI WebM changed the audio from 2 channels to 1.
- HandBrake Social on UI WebM reported crop 0/0/0/20. The full-reference comparison stretches the stored output to the source grid. This can penalize displaced text, so a low score alone cannot establish legibility.

## Facts worth keeping

- 62 independently probed and scored outputs. The audit counted 5,303 during-encode host CPU samples.
- Host utilization before launch ranged from 10.74% to 74.29%. During encoding the per-cell averages ranged from 21.51% to 78.47%.
- 55 historical pairs matched by input hash and normalized command.
- VMAF measures picture fidelity. The cap, audio presence, geometry and GPS checks are independent.
- From the v1 adapter to the pinned default, MP4 time changed from 50.7155821 s to 45.6317863 s. Mean VMAF changed by +3.723020 points.
- Charge is a useful timing check. The default took 17.5164861 s on the first MP4 and 5.3676038 s on the later MKV remux. Startup, cache state and concurrent load were not isolated.

## Could not check

- Single observations do not establish an isolated thread-setting effect or a repeatable speed ranking. This was a shared RTX desktop. Four logical processors here do not simulate a different laptop.
- The kernel limit covers descendants. Sampling can miss very short processes. The command audit covers harness launches and available CompressO command logs. Other options chosen internally by each application may be unobservable.
- The headless v1 adapter does not measure GUI startup. The media checks do not establish perceptual audio quality, sync or removal of every private tag.
