//! Windows-only, synchronous on the existing blocking job thread. MF objects
//! live entirely in this apartment and are dropped before MFShutdown.
use crate::{
    encode::Progress,
    plan::{Info, Options, Plan},
    process::Job,
};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};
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
    idx: u32,
    p: &Plan,
    dxgi: bool,
) -> Result<(IMFMediaType, IMFAttributes)> {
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
    Ok((output, params))
}
unsafe fn audio(reader: &IMFSourceReader, idx: u32, p: &Plan) -> Result<IMFMediaType> {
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
    Ok(output)
}

// MFCreateSinkWriterFromMediaSink leaves shutdown to the caller. Declare
// these guards before the writer so even setup errors release it first.
struct Mp4Sink(IMFMediaSink);
impl Drop for Mp4Sink {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Shutdown();
        }
    }
}
struct OutputFile(IMFByteStream);
impl Drop for OutputFile {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Close();
        }
    }
}

struct Stream {
    source: u32,
    sink: u32,
    video: bool,
    end: f64,
    done: bool,
    format: IMFMediaType,
    output: IMFMediaType,
    params: Option<IMFAttributes>,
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
    let device = hardware.then(|| manager()).transpose()?;
    let mut reader_attrs = None;
    let mut writer_attrs = None;
    MFCreateAttributes(&mut reader_attrs, 3)?;
    MFCreateAttributes(&mut writer_attrs, 2)?;
    let reader_attrs = reader_attrs.context("No source reader attributes")?;
    let writer_attrs = writer_attrs.context("No sink writer attributes")?;
    if let Some((_, dxgi)) = &device {
        reader_attrs.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, dxgi)?;
        writer_attrs.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, dxgi)?;
    } else {
        reader_attrs.SetUINT32(&MF_SOURCE_READER_DISABLE_DXVA, 1)?;
    }
    for attrs in [&reader_attrs, &writer_attrs] {
        attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hardware as u32)?;
    }
    reader_attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
    let reader = MFCreateSourceReaderFromURL(&HSTRING::from(i.file.as_os_str()), &reader_attrs)
        .context("Open source")?;
    reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;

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
        let (output, params) = if is_video {
            let (output, params) = video(&reader, idx, p, hardware)?;
            (output, Some(params))
        } else {
            (audio(&reader, idx, p)?, None)
        };
        streams.push(Stream {
            source: idx,
            sink: 0,
            video: is_video,
            end: 0.,
            done: false,
            format: reader.GetCurrentMediaType(idx)?,
            output,
            params,
        });
    }
    ensure!(
        streams.iter().filter(|s| s.video).count() == 1
            && streams.len() == 1 + usize::from(p.audio_bps > 0.),
        "Missing media streams"
    );
    // Keep writer throttling enabled and finalize in place. The Rust cleaner
    // moves moov only after the Windows file handle has been closed.
    let file = OutputFile(MFCreateFile(
        MF_ACCESSMODE_READWRITE,
        MF_OPENMODE_FAIL_IF_EXIST,
        MF_FILEFLAGS_NONE,
        &HSTRING::from(path.as_os_str()),
    )?);
    let media = Mp4Sink(
        MFCreateMPEG4MediaSink(
            &file.0,
            streams.iter().find(|s| s.video).map(|s| &s.output),
            streams.iter().find(|s| !s.video).map(|s| &s.output),
        )
        .context("Create MP4")?,
    );
    // Locals drop in reverse creation order. Release both endpoints before
    // shutting down the sink and closing the file, with DXGI still alive.
    let reader = reader;
    let writer = MFCreateSinkWriterFromMediaSink(&media.0, &writer_attrs)?;
    ensure!(
        media.0.GetStreamSinkCount()? as usize == streams.len(),
        "Missing MP4 stream"
    );
    for idx in 0..streams.len() as u32 {
        let major = media
            .0
            .GetStreamSinkByIndex(idx)?
            .GetMediaTypeHandler()?
            .GetMajorType()?;
        let s = streams
            .iter_mut()
            .find(|s| s.video == (major == MFMediaType_Video))
            .context("Unexpected MP4 stream")?;
        s.sink = idx;
        writer
            .SetInputMediaType(idx, &s.format, s.params.as_ref())
            .context("Configure MP4 encoder")?;
    }
    job.check()?;
    writer.BeginWriting().context("Start encoding")?;
    let confirmed = hardware
        && streams
            .iter()
            .any(|s| s.video && hardware_encoder(&writer, s.sink));
    let result = pump(
        &reader,
        &writer,
        &mut streams,
        p,
        job,
        attempt,
        progress,
        began,
        #[cfg(test)]
        hardware,
    );
    // End input even on cancellation. Flush discards pending samples and
    // can leave Finalize blocked on the Windows software H.264 transform.
    // Let synchronous Finalize drain the submitted frames instead. Never
    // call the reader again after a possible MF_SOURCE_READERF_ERROR.
    #[cfg(test)]
    crate::native_tests::finalizing();
    let finished = writer.Finalize();
    #[cfg(test)]
    crate::native_tests::finalized();
    result?; // A cancelled file is never eligible for publication.
    finished.context("Finish MP4")?;
    Ok(confirmed)
}

unsafe fn pump(
    reader: &IMFSourceReader,
    writer: &IMFSinkWriter,
    streams: &mut [Stream],
    p: &Plan,
    job: &Job,
    attempt: u32,
    progress: &mut dyn FnMut(Progress),
    began: Instant,
    #[cfg(test)] hardware: bool,
) -> Result<()> {
    let mut last = -1.;
    let mut video_origin = None;
    let mut empty = 0;
    let mut request = MF_SOURCE_READER_ANY_STREAM.0 as u32;
    while streams.iter().any(|s| !s.done) {
        job.check()?;
        let (mut idx, mut flags, mut time, mut sample) = (0, 0, 0, None);
        reader
            .ReadSample(
                request,
                0,
                Some(&mut idx),
                Some(&mut flags),
                Some(&mut time),
                Some(&mut sample),
            )
            .inspect_err(|_err| {
                // In a failing offline test retain the first HRESULT, even if
                // hardware fallback or a later attempt replaces the error.
                #[cfg(test)]
                eprintln!(
                    "ReadSample {_err:?} hardware={hardware} attempt={attempt} \
                     video={:?} audio={:?}",
                    streams.iter().find(|s| s.video).map(|s| (s.end, s.done)),
                    streams.iter().find(|s| !s.video).map(|s| (s.end, s.done))
                );
            })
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
            // The MP4 check proves that the first displayed frame belongs at
            // zero. The reader can still report its pre-edit composition time.
            // Remove that origin once and retain the actual frame intervals.
            if s.video {
                let origin = *video_origin.get_or_insert(time);
                time = time.checked_sub(origin).context("Invalid video time")?;
                sample.SetSampleTime(time)?;
            }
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
            // Changing the selection here can make the next ReadSample fail
            // with E_FAIL while the last AAC sample is still pending. Leave
            // the reader configured and drain the remaining stream directly.
            if let Some(remaining) = streams.iter().find(|s| !s.done) {
                request = remaining.source;
            }
        }
    }
    job.check()?;
    for s in streams {
        ensure!(
            s.end > 0.
                && (!s.video || (s.end - p.duration).abs() < 0.25_f64.max(p.duration * 0.03)),
            "Incomplete media stream ({:.3}s)",
            s.end
        );
    }
    Ok(())
}

// A headless software MFT can still be tearing down when the next writer starts.
// Retry the same bitrate once, including after falling back from hardware.
fn with_fallback(
    raw: &Path,
    job: &Job,
    hardware: &mut bool,
    has_best: bool,
    mut run: impl FnMut(bool) -> Result<bool>,
) -> Result<bool> {
    let mut retried = false;
    loop {
        job.check()?;
        match run(*hardware) {
            Err(_) if !has_best && !retried => {
                job.check()?;
                match fs::remove_file(raw) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                    _ => {}
                }
                if *hardware {
                    *hardware = false;
                } else {
                    retried = true;
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            result => return result,
        }
    }
}

pub fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    // SAFETY: pin the system DLLs before the first delay-loaded call.
    *AVAILABLE.get_or_init(|| unsafe {
        [w!("mfplat.dll"), w!("mfreadwrite.dll"), w!("mf.dll")]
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
        i.native_video_start == Some(0.),
        "MP4 timeline needs FFmpeg"
    );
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
            let was_hardware = hardware;
            let result = with_fallback(&raw, job, &mut hardware, best.is_some(), |hw| {
                attempt(i, p, &raw, hw, job, n, progress)
            });
            if was_hardware && !hardware {
                previous = None;
            }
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
                // The software H.264 transform may add one frame of reorder
                // delay at the sink. Bound it on the source timeline, even
                // when the requested output frame rate is lower.
                ensure!(
                    made.native_video_start.is_some_and(|t| t <= 1. / i.fps),
                    "Windows changed the video start time"
                );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_retries_once_with_a_fresh_file_even_after_hardware_failure() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let raw = dir.path().join("windows.mp4");
        for start_hw in [false, true] {
            let mut hardware = start_hw;
            let mut calls = Vec::new();
            let mut failed_at = None;
            let result = with_fallback(&raw, &Job::default(), &mut hardware, false, |hw| {
                calls.push(hw);
                assert!(!raw.exists());
                if let Some(start) = failed_at {
                    assert!(Instant::now().duration_since(start) >= Duration::from_millis(50));
                    return Ok(false);
                }
                fs::write(&raw, b"partial")?;
                if !hw {
                    failed_at = Some(Instant::now());
                }
                anyhow::bail!("transient encoder error")
            })?;
            assert!(!result && !hardware);
            assert_eq!(
                calls,
                if start_hw {
                    vec![true, false, false]
                } else {
                    vec![false, false]
                }
            );
        }
        Ok(())
    }

    #[test]
    fn failed_refinement_and_cancellation_do_not_restart_the_encoder() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let raw = dir.path().join("windows.mp4");
        for (has_best, cancel, expected) in [(true, false, 1), (false, true, 1), (false, false, 2)]
        {
            let job = Job::default();
            let mut hardware = false;
            let mut calls = 0;
            let error = with_fallback(&raw, &job, &mut hardware, has_best, |_| {
                calls += 1;
                if cancel {
                    job.cancel();
                }
                anyhow::bail!("failure {calls}")
            })
            .unwrap_err();
            assert_eq!(calls, expected);
            assert_eq!(
                error.to_string(),
                if cancel {
                    "Cancelled".into()
                } else {
                    format!("failure {expected}")
                }
            );
        }
        Ok(())
    }
}
