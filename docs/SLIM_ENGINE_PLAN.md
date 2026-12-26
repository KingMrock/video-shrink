# Slim engine plan (v1.2)

**Status: untested blueprint.** Nobody has compiled this configuration yet. Sizes are
estimates until a build is measured.

## Goal

Replace the 92 MB FFmpeg download on Windows x64 with a shared build that holds only
what the app calls. The estimate is 16–30 MB zipped and 45–75 MB installed.

The full download stays available for inputs the slim build cannot read.

## What the app calls

| Feature | Components |
|---|---|
| Read | MP4/MOV, MKV/WebM, AVI, MPEG-TS and GIF files |
| GPU path | NVDEC, `scale_cuda`, `hwdownload`, NVENC, QSV, AMF |
| CPU path | `scale`, x264, x265, SVT-AV1, libvpx-vp9, NUT and PCM for the kept first pass |
| Rotation, HDR, interlace | `transpose`, `hflip`, `vflip`, `zscale`, `tonemap`, `yadif` |
| GIF | `palettegen`, `paletteuse`, PNG, `image2` |
| Mono check | `pcm_f32le`, `aresample` |
| Thumbnails | MJPEG, `image2pipe` |
| GPU detection | `lavfi`, `testsrc2`, null output |

## Configure

Use the same source commit as `build/ffmpeg.json`. Build x264, x265 (8-bit and 10-bit),
SVT-AV1, libvpx, dav1d, Opus, zimg, oneVPL, the AMF headers and ffnvcodec first.

```sh
./configure \
  --arch=x86_64 --target-os=mingw32 --cross-prefix=x86_64-w64-mingw32- \
  --pkg-config=pkg-config --pkg-config-flags=--static \
  --enable-shared --disable-static --enable-gpl --enable-version3 \
  --disable-everything --disable-autodetect --disable-doc --disable-debug \
  --disable-ffplay --disable-network \
  --extra-cflags="-ffunction-sections -fdata-sections" --extra-ldflags="-Wl,--gc-sections" \
  --enable-zlib \
  --enable-ffnvcodec --enable-cuda-llvm --enable-nvdec --enable-nvenc --enable-amf --enable-libvpl \
  --enable-libx264 --enable-libx265 --enable-libsvtav1 --enable-libvpx \
  --enable-libdav1d --enable-libopus --enable-libzimg \
  --enable-protocol=file,pipe \
  --enable-indev=lavfi \
  --enable-demuxer=mov,matroska,avi,mpegts,gif,nut,image2,png_pipe,aac,mp3 \
  --enable-muxer=mp4,mov,matroska,webm,gif,nut,null,image2,image2pipe,pcm_f32le \
  --enable-parser=h264,hevc,vp8,vp9,av1,aac,aac_latm,ac3,mpegaudio,opus,mpeg4video,png,mjpeg \
  --enable-bsf=h264_mp4toannexb,hevc_mp4toannexb,vp9_superframe,vp9_superframe_split,av1_frame_merge,aac_adtstoasc,extract_extradata,null \
  --enable-decoder=h264,hevc,vp8,vp9,av1,libdav1d,mpeg4,mpeg2video,prores,mjpeg,png,gif,rawvideo,wrapped_avframe \
  --enable-decoder=aac,aac_latm,mp3,ac3,eac3,opus,vorbis,flac,alac,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_f32le \
  --enable-hwaccel=h264_nvdec,hevc_nvdec,vp9_nvdec,av1_nvdec \
  --enable-encoder=h264_nvenc,hevc_nvenc,h264_qsv,hevc_qsv,h264_amf,hevc_amf \
  --enable-encoder=libx264,libx265,libsvtav1,libvpx_vp9,aac,libopus,gif,png,mjpeg,pcm_s16le,pcm_f32le,wrapped_avframe \
  --enable-filter=scale,scale_cuda,hwdownload,hwupload,format,aformat,setsar,setparams,fps,split,null,anull \
  --enable-filter=transpose,hflip,vflip,yadif,zscale,tonemap,aresample,trim,atrim,testsrc2,palettegen,paletteuse
```

## Rules

- Keep `--enable-gpl` and `--enable-version3`. The app's engine check requires both.
- Never add `--enable-nonfree`. It would block distribution, and the check rejects it.
- Keep libvmaf in the benchmark tools, not in this build.
- Publish the matching source, patches, build scripts and license notices with the files.

## Accept it when

1. The zipped download is measured at 30 MB or less.
2. `cargo test --locked` passes with only the slim engine on `PATH`.
3. All seven benchmark clips decode to the same frames as the full engine, and each GPU
   output has the same video packets.
4. Rotated, HDR, interlaced, GIF, VP9 and AV1 jobs finish on a clean Windows machine.
5. An unsupported input offers the full download instead of failing.

NVIDIA, AMD and Intel paths each need a run on real hardware. CI runners cannot cover them.

## Checked so far

Decoder, encoder, muxer, demuxer, filter and bitstream filter names were compared with the
pinned engine's own lists. Parser and hwaccel names were not, and the pinned engine has no
`configure` script to try. Expect to adjust the list on the first build.
