//! Windows-only, synchronous on the existing blocking job thread. MF objects
//! live entirely in this apartment and are dropped before MFShutdown.
use crate::{
    encode::Progress,
    plan::{Info, Options, Plan},
    process::Job,
};
use anyhow::{ensure, Context, Result};
use std::{fs, path::Path, sync::OnceLock, time::Instant};
use windows::{
    core::{w, Interface, GUID, HSTRING},
    Win32::{
        Graphics::{Direct3D::D3D_DRIVER_TYPE_HARDWARE, Direct3D11::*, Dxgi::IDXGIAdapter},
        Media::MediaFoundation::*,
        System::{
            Com::*,
            LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
        },
    },
};

struct Apartment;
// Keep the device alive through sink finalization. MF may call into the
// immediate context from several worker threads in the same process.
unsafe fn manager() -> Result<(ID3D11Device, IMFDXGIDeviceManager)> {
    let mut device = None;
    D3D11CreateDevice(
        None::<&IDXGIAdapter>,
        D3D_DRIVER_TYPE_HARDWARE,
        Default::default(),
        D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        None,
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        None,
    )?;
    let device = device.context("No D3D11 device")?;
    let _ = device
        .cast::<ID3D11Multithread>()?
        .SetMultithreadProtected(true);
    let mut reset = 0;
    let mut dxgi = None;
    MFCreateDXGIDeviceManager(&mut reset, &mut dxgi)?;
    let dxgi = dxgi.context("No DXGI manager")?;
    dxgi.ResetDevice(&device, reset)?;
    Ok((device, dxgi))
}
unsafe fn hardware_encoder(writer: &IMFSinkWriter, sink: u32) -> bool {
    let Ok(ex) = writer.cast::<IMFSinkWriterEx>() else {
        return false;
    };
    for j in 0..16 {
        let mut transform = None;
        let mut kind = GUID::default();
        if ex
            .GetTransformForStream(sink, j, Some(&mut kind), &mut transform)
            .is_err()
        {
            break;
        }
        if kind == MFT_CATEGORY_VIDEO_ENCODER
            && transform
                .and_then(|m| m.GetAttributes().ok())
                .is_some_and(|a| {
                    a.GetStringLength(&MFT_ENUM_HARDWARE_URL_Attribute)
                        .unwrap_or(0)
                        > 0
                })
        {
            return true;
        }
    }
    false
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
struct Media;
impl Drop for Media {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

fn pair(a: u32, b: u32) -> u64 {
    ((a as u64) << 32) | b as u64
}
unsafe fn media_type(major: &GUID, format: &GUID) -> Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
    t.SetGUID(&MF_MT_SUBTYPE, format)?;
    Ok(t)
}
unsafe fn video_type(format: &GUID, p: &Plan, rate: u64) -> Result<IMFMediaType> {
    let t = media_type(&MFMediaType_Video, format)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, pair(p.dim.width, p.dim.height))?;
    t.SetUINT64(&MF_MT_FRAME_RATE, rate)?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    Ok(t)
}

unsafe fn video(
    reader: &IMFSourceReader,
    writer: &IMFSinkWriter,
    idx: u32,
    p: &Plan,
    dxgi: bool,
) -> Result<u32> {
    let native = reader.GetNativeMediaType(idx, 0)?;
    let subtype = native.GetGUID(&MF_MT_SUBTYPE)?;
    ensure!(
        subtype == MFVideoFormat_H264 || subtype == MFVideoFormat_HEVC,
        "Unsupported codec"
    );
    ensure!(
        !matches!(
            native
                .GetUINT32(&MF_MT_TRANSFER_FUNCTION)
                .unwrap_or_default(),
            15 | 16
        ) && native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or_default() == 0,
        "HDR or rotated source"
    );
    let source = native.GetUINT64(&MF_MT_FRAME_RATE)?;
    let (n, d) = ((source >> 32) as u32, source as u32);
    ensure!(n > 0 && d > 0, "No native frame rate");
    let fps = n as f64 / d as f64;
    let rate = if (fps - p.fps).abs() < 0.01 {
        source
    } else if (fps / 2. - p.fps).abs() < 0.01 {
        pair(n, d.checked_mul(2).context("Invalid frame rate")?)
    } else {
        pair((p.fps * 1000.).round() as u32, 1000)
    };
    let decoded = video_type(&MFVideoFormat_NV12, p, rate)?;
    reader
        .SetCurrentMediaType(idx, None, &decoded)
        .context("NV12 decoder or scaler")?;
    let actual = reader.GetCurrentMediaType(idx)?;
    ensure!(
        actual.GetUINT64(&MF_MT_FRAME_SIZE)? == pair(p.dim.width, p.dim.height),
        "Video scaler declined"
    );
    let output = video_type(&MFVideoFormat_H264, p, rate)?;
    output.SetUINT32(&MF_MT_AVG_BITRATE, p.video_bps as u32)?;
    output.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32)?;
    let sink = writer.AddStream(&output)?;
    let mut params = None;
    MFCreateAttributes(&mut params, 2)?;
    let params = params.context("No encoder parameters")?;
    params.SetUINT32(
        &CODECAPI_AVEncCommonRateControlMode,
        if dxgi {
            eAVEncCommonRateControlMode_PeakConstrainedVBR
        } else {
            eAVEncCommonRateControlMode_CBR
        }
        .0 as u32,
    )?;
    if dxgi {
        params.SetUINT32(&CODECAPI_AVEncCommonMaxBitRate, (p.video_bps * 1.5) as u32)?;
        params.SetUINT32(&CODECAPI_AVEncCommonQualityVsSpeed, 70)?;
    }
    params.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, p.video_bps as u32)?;
    writer
        .SetInputMediaType(sink, &actual, &params)
        .context("H.264 encoder")?;
    Ok(sink)
}
unsafe fn audio(
    reader: &IMFSourceReader,
    writer: &IMFSinkWriter,
    idx: u32,
    p: &Plan,
) -> Result<u32> {
    let native = reader.GetNativeMediaType(idx, 0)?;
    ensure!(
        native.GetGUID(&MF_MT_SUBTYPE)? == MFAudioFormat_AAC,
        "Unsupported audio"
    );
    let pcm = media_type(&MFMediaType_Audio, &MFAudioFormat_PCM)?;
    pcm.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    reader
        .SetCurrentMediaType(idx, None, &pcm)
        .context("PCM decoder")?;
    let actual = reader.GetCurrentMediaType(idx)?;
    let channels = actual.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
    let rate = actual.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
    ensure!(
        matches!(channels, 1 | 2) && matches!(rate, 44100 | 48000),
        "Unsupported sample format"
    );
    let output = media_type(&MFMediaType_Audio, &MFAudioFormat_AAC)?;
    output.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    output.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
    output.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels)?;
    output.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, p.audio_bps as u32 / 8)?;
    output.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
    let sink = writer.AddStream(&output)?;
    writer
        .SetInputMediaType(sink, &actual, None)
        .context("AAC encoder")?;
    Ok(sink)
}

struct Stream {
    source: u32,
    sink: u32,
    video: bool,
    end: f64,
    done: bool,
    format: IMFMediaType,
}

unsafe fn compatible(before: &IMFMediaType, after: &IMFMediaType, video: bool) -> Result<bool> {
    if before.GetGUID(&MF_MT_SUBTYPE)? != after.GetGUID(&MF_MT_SUBTYPE)? {
        return Ok(false);
    }
    if video {
        return Ok(
            before.GetUINT64(&MF_MT_FRAME_SIZE)? == after.GetUINT64(&MF_MT_FRAME_SIZE)?
                && before.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok()
                    == after.GetUINT32(&MF_MT_DEFAULT_STRIDE).ok()
                && !matches!(
                    after
                        .GetUINT32(&MF_MT_TRANSFER_FUNCTION)
                        .unwrap_or_default(),
                    15 | 16
                ),
        );
    }
    for key in [
        MF_MT_AUDIO_BITS_PER_SAMPLE,
        MF_MT_AUDIO_NUM_CHANNELS,
        MF_MT_AUDIO_SAMPLES_PER_SECOND,
    ] {
        if before.GetUINT32(&key)? != after.GetUINT32(&key)? {
            return Ok(false);
        }
    }
    Ok(true)
}

unsafe fn attempt(
    i: &Info,
    p: &Plan,
    path: &Path,
    hardware: bool,
    job: &Job,
    attempt: u32,
    progress: &mut dyn FnMut(Progress),
) -> Result<bool> {
    let began = Instant::now();
    let mut attrs = None;
    MFCreateAttributes(&mut attrs, 4)?;
    let attrs = attrs.context("No MF attributes")?;
    let device = hardware.then(|| manager()).transpose()?;
    if let Some((_, dxgi)) = &device {
        // The reader and sink keys share one GUID and one device.
        attrs.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, dxgi)?;
    } else {
        attrs.SetUINT32(&MF_SOURCE_READER_DISABLE_DXVA, 1)?;
    }
    attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hardware as u32)?;
    attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
    let reader = MFCreateSourceReaderFromURL(&HSTRING::from(i.file.as_os_str()), &attrs)
        .context("Open source")?;
    reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
    // Keep SinkWriter throttling enabled so the read loop respects encoder
    // backpressure instead of queuing unbounded raw NV12 frames in RAM.
    // Let the sink finalize in place. Some Windows builds corrupt chunk
    // offsets with MF_MPEG4SINK_MOOV_BEFORE_MDAT on short clips.
    let url = HSTRING::from(path.as_os_str());
    let stream = MFCreateFile(
        MF_ACCESSMODE_READWRITE,
        MF_OPENMODE_FAIL_IF_EXIST,
        MF_FILEFLAGS_NONE,
        &url,
    )?;
    let writer = MFCreateSinkWriterFromURL(&url, &stream, &attrs).context("Create MP4")?;

    // Stream indices in MF need not match the order of tracks in the file.
    let mut streams = Vec::new();
    for idx in 0..if i.audio_index.is_some() { 2 } else { 1 } {
        let major = reader
            .GetNativeMediaType(idx, 0)?
            .GetGUID(&MF_MT_MAJOR_TYPE)?;
        let is_video = major == MFMediaType_Video;
        if !is_video && (major != MFMediaType_Audio || p.audio_bps == 0.) {
            continue;
        }
        reader.SetStreamSelection(idx, true)?;
        let sink = if is_video {
            video(&reader, &writer, idx, p, hardware)?
        } else {
            audio(&reader, &writer, idx, p)?
        };
        streams.push(Stream {
            source: idx,
            sink,
            video: is_video,
            end: 0.,
            done: false,
            format: reader.GetCurrentMediaType(idx)?,
        });
    }
    ensure!(
        streams.iter().filter(|s| s.video).count() == 1
            && streams.len() == 1 + usize::from(p.audio_bps > 0.),
        "Missing media streams"
    );
    job.check()?;
    writer.BeginWriting().context("Start encoding")?;
    let confirmed = hardware
        && streams
            .iter()
            .any(|s| s.video && hardware_encoder(&writer, s.sink));
    let mut last = -1.;
    let mut empty = 0;
    while streams.iter().any(|s| !s.done) {
        job.check()?;
        let (mut idx, mut flags, mut time, mut sample) = (0, 0, 0, None);
        reader
            .ReadSample(
                MF_SOURCE_READER_ANY_STREAM.0 as u32,
                0,
                Some(&mut idx),
                Some(&mut flags),
                Some(&mut time),
                Some(&mut sample),
            )
            .context("Read sample")?;
        let invalid = MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_NATIVEMEDIATYPECHANGED.0;
        ensure!(
            flags & invalid as u32 == 0,
            "Unexpected MF format change ({flags})"
        );
        let s = streams
            .iter_mut()
            .find(|s| s.source == idx)
            .context("Unexpected stream")?;
        // Decoders can refine colour attributes after reading the first frame.
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
            ensure!(
                compatible(&s.format, &reader.GetCurrentMediaType(idx)?, s.video)?,
                "Decoder changed stream {idx} format"
            );
        }
        if let Some(sample) = sample {
            empty = 0;
            let duration = sample.GetSampleDuration().unwrap_or(0);
            s.end = s.end.max(time.saturating_add(duration) as f64 / 1e7);
            job.check()?;
            writer
                .WriteSample(s.sink, &sample)
                .context("Write sample")?;
            if s.video {
                let fraction = (s.end / p.duration).clamp(0., 0.999);
                if fraction >= last + 0.01 {
                    last = fraction;
                    let elapsed = began.elapsed().as_secs_f64();
                    progress(Progress {
                        fraction,
                        attempt,
                        speed: Some(s.end / elapsed.max(0.001)),
                        left: (fraction > 0.04 && elapsed > 1.5)
                            .then(|| elapsed / fraction * (1. - fraction)),
                    });
                }
            }
        } else {
            empty += 1;
            ensure!(empty < 100, "No media samples");
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            s.done = true;
            reader.SetStreamSelection(idx, false)?;
        }
    }
    job.check()?;
    for s in &streams {
        ensure!(
            s.end > 0.
                && (!s.video || (s.end - p.duration).abs() < 0.25_f64.max(p.duration * 0.03)),
            "Incomplete media stream ({:.3}s)",
            s.end
        );
    }
    writer.Finalize().context("Finish MP4")?;
    Ok(confirmed)
}

pub fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    // SAFETY: pin the system DLLs before the first delay-loaded call.
    *AVAILABLE.get_or_init(|| unsafe {
        [w!("mfplat.dll"), w!("mfreadwrite.dll")]
            .into_iter()
            .all(|dll| LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32).is_ok())
    })
}

pub fn transcode(
    i: &Info,
    o: &Options,
    p: &mut Plan,
    path: &Path,
    job: &Job,
    progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    ensure!(
        o.mode == "size"
            && !p.trimmed
            && o.start.unwrap_or_default() == 0.
            && p.duration == i.duration
            && o.codec == "h264"
            && p.container == "mp4"
            && matches!(o.container.as_str(), "" | "mp4")
            && !i.hdr
            && !i.interlaced
            && !i.mirrored
            && i.turn == 0
            && !i.full_range
            && matches!(i.codec.as_str(), "h264" | "hevc")
            && i.pix_fmt == "yuv420p",
        "Unsupported native plan"
    );
    // Reserve the actual AAC rate, even when the planner prefers less than
    // the minimum supported by the Windows AAC encoder.
    if p.audio_bps > 0. {
        let rate = if p.audio_bps >= 128000. {
            128000.
        } else {
            96000.
        };
        p.video_bps -= rate - p.audio_bps;
        p.audio_bps = rate;
    }
    ensure!(p.video_bps >= 50000., "Insufficient room for Windows AAC");
    ensure!(available(), "Media Foundation unavailable");
    // SAFETY: DLLs are pinned by `available()`. All interfaces and their
    // backing strings stay on this blocking worker.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Apartment;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let _mf = Media;
        let raw = path.with_file_name("windows.mp4");
        let mut hardware = o.gpu;
        let mut best = None;
        let mut previous: Option<(f64, f64)> = None;
        let mut selected = None;
        let mut attempts = 0;
        for n in 1..=4 {
            attempts = n;
            job.check()?;
            let result = match attempt(i, p, &raw, hardware, job, n, progress) {
                Err(_) if hardware && best.is_none() => {
                    job.check()?;
                    if raw.exists() {
                        fs::remove_file(&raw)?;
                    }
                    hardware = false;
                    previous = None;
                    attempt(i, p, &raw, false, job, n, progress)
                }
                result => result,
            };
            job.check()?;
            // Keep the validated candidate if a later refinement fails.
            if result.is_err() && best.is_some() {
                break;
            }
            let confirmed = result?;
            p.gpu = confirmed.then_some("Hardware MFT");
            p.native_backend = Some(if confirmed {
                "DXGI hardware MFT"
            } else if hardware {
                "DXGI (encoder unconfirmed)"
            } else {
                "Media Foundation software"
            });
            job.check()?;
            let bytes = fs::metadata(&raw)?.len();
            #[cfg(test)]
            eprintln!(
                "Windows attempt {n} @ {} bps produced {bytes} bytes",
                p.video_bps
            );
            ensure!(bytes > 0, "Empty MP4");
            if bytes <= p.max_bytes && best.is_none_or(|size| bytes > size) {
                // Recheck the muxer's actual tracks and duration, strip its
                // timestamps and udta, and relocate moov with the Rust writer.
                let made = crate::mp4::probe(&raw).context("Validate Windows MP4")?;
                ensure!(
                    made.codec == "h264"
                        && made.dim() == p.dim
                        && made.audio_index.is_some() == (p.audio_bps > 0.)
                        && (made.duration - p.duration).abs() < 0.25_f64.max(p.duration * 0.03),
                    "Incomplete Windows encode"
                );
                if best.is_some() {
                    fs::remove_file(path)?;
                }
                best = Some(crate::mp4::clean(&made, path, p.max_bytes, job)?);
                selected = Some(p.clone());
            }
            fs::remove_file(&raw)?;
            if best.is_some_and(|s| s as f64 >= p.max_bytes as f64 * 0.96) || n == 4 {
                break;
            }
            let target = p.max_bytes as f64 * 0.98;
            let rate = p.video_bps;
            let size = bytes as f64;
            let fixed = p.overhead + p.audio_bps * p.duration / 8.;
            let slope = previous
                .and_then(|(b, s)| {
                    let d = (size - s) / (rate - b);
                    (d.is_finite() && d > 0.).then_some(d)
                })
                .unwrap_or_else(|| (size - fixed).max(1.) / rate);
            let mut next = (rate + (target - size) / slope)
                .clamp(rate * 0.15, rate * 1.5)
                .clamp(20000., u32::MAX as f64 / 2.);
            if bytes > p.max_bytes {
                // Force a decisive step down so coarse hardware MFT QP buckets
                // never stall 0.3% above the hard byte cap across retries.
                let cap_step = if previous.is_some_and(|(_, prev_s)| prev_s > p.max_bytes as f64) {
                    0.85
                } else {
                    0.92
                };
                next = next.min(rate * cap_step).max(20000.);
            }
            if (next - rate).abs() < 100.
                || previous.is_some_and(|(_, s)| best.is_some() && (s - size).abs() < size * 0.001)
            {
                break;
            }
            previous = Some((rate, size));
            p.video_bps = next;
        }
        if let Some(win) = selected {
            *p = win;
            progress(Progress {
                fraction: 1.,
                attempt: attempts,
                speed: None,
                left: Some(0.),
            });
            return Ok(());
        }
    }
    anyhow::bail!("Windows encoder exceeded the size limit")
}
