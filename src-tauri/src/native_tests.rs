use crate::{
    encode::{encode, NeedsTools},
    mp4,
    plan::Options,
    process::Job,
    setup,
};
use anyhow::{ensure, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::Ordering,
    time::Instant,
};

const MARKERS: [&str; 5] = [
    "+48.8577",
    "Private title",
    "2026-07-14",
    "com.apple.quicktime.location",
    "Secret handler",
];

fn fixture(t: &setup::Tools, path: &Path, large: bool, hevc: bool) -> Result<()> {
    let mut c = setup::command(&t.ffmpeg);
    c.args([
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        if large {
            "testsrc2=s=1920x1080:r=30:d=6"
        } else {
            "testsrc2=s=640x360:r=30:d=2"
        },
        "-f",
        "lavfi",
        "-i",
        if large {
            "sine=d=6:r=48000"
        } else {
            "sine=d=2"
        },
        "-c:v",
        if hevc { "libx265" } else { "libx264" },
        "-preset",
        "ultrafast",
        "-crf",
        "13",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-metadata",
        "location=+48.8577+002.2950/",
        "-metadata",
        "title=Private title",
        "-metadata:s:v:0",
        "handler_name=Secret handler",
        "-metadata",
        "creation_time=2026-07-14T12:00:00Z",
    ]);
    if hevc {
        c.args(["-x265-params", "pools=2:log-level=error", "-tag:v", "hvc1"]);
    }
    if path.extension().unwrap() == "mp4" {
        c.args([
            "-movflags",
            "use_metadata_tags",
            "-metadata",
            "com.apple.quicktime.location.ISO6709=+48.8577+002.2950/",
        ]);
    }
    ensure!(c.arg(path).status()?.success(), "fixture failed");
    Ok(())
}

fn inspect(t: &setup::Tools, input: &Path, output: &Path, copy: bool) -> Result<()> {
    let i = t.probe(input, &Job::default())?;
    let o = t.probe(output, &Job::default())?;
    assert_eq!(o.codec, if copy { i.codec.as_str() } else { "h264" });
    assert_eq!(o.audio_codec, "aac");
    assert!(
        (i.duration - o.duration).abs() < 0.2,
        "duration {} vs {}",
        i.duration,
        o.duration
    );
    let bytes = fs::read(output)?;
    let tags = setup::command(&t.ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format_tags:stream_tags",
            "-of",
            "json",
        ])
        .arg(output)
        .output()?;
    assert!(tags.status.success());
    let tags = String::from_utf8_lossy(&tags.stdout);
    for marker in MARKERS {
        assert!(
            !tags.contains(marker) && !bytes.windows(marker.len()).any(|s| s == marker.as_bytes()),
            "Leaked {marker}"
        );
    }
    let find = |k: &[u8]| bytes.windows(4).position(|s| s == k).unwrap();
    assert!(find(b"moov") < find(b"mdat"));
    assert!(!tags.contains("creation_time"));
    assert!(setup::command(&t.ffmpeg)
        .args(["-v", "error", "-xerror", "-i"])
        .arg(output)
        .args(["-f", "null", "-"])
        .status()?
        .success());
    println!(
        "ffprobe + full decode: {} / {} {}x{} {:.3}s, {} bytes, zero location markers",
        o.codec, o.audio_codec, o.width, o.height, o.duration, o.bytes
    );
    Ok(())
}

fn windows_mf_usable() -> bool {
    #[cfg(windows)]
    {
        // Always require Media Foundation on local Windows desktops; on headless
        // Windows Server CI runners where Server-Media-Foundation is absent, skip
        // only the MF transcode assertions while keeping mp4::clean mandatory.
        if crate::mf::available() {
            return true;
        }
        if std::env::var_os("CI").is_some() {
            eprintln!("CI Windows runner lacks Media Foundation DLLs; skipping MF transcode test");
            return false;
        }
        true
    }
    #[cfg(not(windows))]
    {
        false
    }
}

// The parent alone can prepare fixtures and independently probe/decode the
// results. The actual engine runs in a fresh test process with an empty PATH.
#[test]
fn offline_engine() -> Result<()> {
    let run_mf = windows_mf_usable();
    if let Some(dir) = std::env::var_os("SHRINK_OFFLINE_CHILD").map(PathBuf::from) {
        assert_eq!(std::env::var_os("PATH").unwrap_or_default(), "");
        for (name, copy, codec) in [
            ("clip.mp4", true, "h264"),
            ("phone.mov", true, "h265"),
            ("large.mp4", false, "h264"),
        ] {
            if !copy && !run_mf {
                continue;
            }
            let file = dir.join(name);
            let start = Instant::now();
            let i = mp4::probe(&file)?;
            let target = if copy {
                i.bytes
            } else if i.duration > 10. {
                10_000_000
            } else {
                1_500_000
            };
            assert!(copy || i.bytes > target);
            let o = Options {
                target_bytes: Some(target as f64),
                codec: codec.into(),
                gpu: true,
                ..Default::default()
            };
            let mut steps = 0;
            let mut tries = 0;
            let out = encode(None, &i, &o, &dir, &Job::default(), None, |p| {
                if p.fraction > 0. && p.fraction < 1. {
                    steps += 1;
                }
                tries = p.attempt;
            })?;
            let elapsed = start.elapsed();
            assert_eq!(out.plan.copy, copy);
            assert!(copy || steps > 1);
            assert!(
                out.bytes > 0 && out.bytes <= target && out.bytes == fs::metadata(&out.file)?.len()
            );
            assert_eq!(setup::COMMANDS.load(Ordering::Relaxed), 0);
            println!("PATH empty, commands=0, {name}, {} -> {} <= {target}, {:.2} ms, attempts={tries}, intermediate progress={steps}",i.bytes,out.bytes,elapsed.as_secs_f64()*1000.);
            fs::rename(out.file, dir.join(format!("result-{name}.mp4")))?;
            if !copy {
                let cancel = Job::default();
                let err = encode(None, &i, &o, &dir, &cancel, None, |p| {
                    if p.fraction > 0.05 {
                        cancel.cancel()
                    }
                })
                .unwrap_err();
                assert_eq!(err.to_string(), "Cancelled");
                assert!(!fs::read_dir(&dir)?.flatten().any(|e| e
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".video-shrink-")));
            }
        }
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let t = setup::resolve(None).expect("fixture tools");
    let mut files = vec!["clip.mp4", "phone.mov"];
    if run_mf {
        files.push("large.mp4");
    }
    for name in &files {
        let input = dir.path().join(name);
        fixture(&t, &input, *name == "large.mp4", *name == "phone.mov")?;
        assert!(fs::read(input)?.windows(8).any(|s| s == b"+48.8577"));
    }
    let status = Command::new(std::env::current_exe()?)
        .args(["--exact", "native_tests::offline_engine", "--nocapture"])
        .env("SHRINK_OFFLINE_CHILD", dir.path())
        .env("PATH", "")
        .current_dir(dir.path())
        .status()?;
    assert!(status.success(), "offline child exited with {status}");
    for name in files {
        inspect(
            &t,
            &dir.path().join(name),
            &dir.path().join(format!("result-{name}.mp4")),
            name != "large.mp4",
        )?;
    }
    Ok(())
}

#[cfg(windows)]
thread_local! {
    static FINALIZING: std::cell::Cell<Option<std::sync::mpsc::Sender<()>>> = const { std::cell::Cell::new(None) };
    static FINALIZED: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

#[cfg(windows)]
pub fn finalizing() {
    if let Some(tx) = FINALIZING.take() {
        tx.send(()).unwrap();
    }
}

#[cfg(windows)]
pub fn finalized() {
    FINALIZED.set(Some(Instant::now()));
}

// Each run completes a normal encode, cancels a second encode and exits.
// Run in a fresh process so that shutdown crashes cannot hide in later tests.
// With offline_engine's six-second large.mp4, select "attempt1" through
// "attempt4" to cancel at 5% of that attempt while a second encode is busy.
// Set SHRINK_STRESS_REPEAT=12 to catch shutdown races across conversions.
#[cfg(windows)]
#[test]
#[ignore = "Windows stress test. Set SHRINK_STRESS_INPUT and SHRINK_STRESS_CANCEL (start, middle, end, finalize)."]
fn windows_encode_and_cancel() -> Result<()> {
    let src = PathBuf::from(std::env::var("SHRINK_STRESS_INPUT")?);
    let stage = std::env::var("SHRINK_STRESS_CANCEL")?;
    let attempt = stage
        .strip_prefix("attempt")
        .map(str::parse::<u32>)
        .transpose()?;
    let gpu = std::env::var_os("SHRINK_STRESS_GPU").is_some();
    let dir = tempfile::tempdir()?;
    let i = mp4::probe(&src)?;
    let o = Options {
        gpu,
        copy: false,
        res: if attempt.is_some() { "auto" } else { "360" }.into(),
        target_bytes: Some(if attempt.is_some() {
            1_500_000.
        } else {
            300_000.
        }),
        ..Default::default()
    };
    let out = encode(None, &i, &o, dir.path(), &Job::default(), None, |_| {})?;
    eprintln!("normal {:?} {} bytes", out.plan.native_backend, out.bytes);
    assert_eq!(out.plan.gpu.is_some(), gpu);
    assert!(!out.plan.copy && out.bytes > 0 && out.bytes <= out.plan.target_bytes);
    assert!(mp4::probe(&out.file)?.duration > 0.);
    fs::remove_file(out.file)?;

    let threshold = match stage.as_str() {
        "start" => 0.,
        "middle" => 0.5,
        "end" => 0.95,
        "finalize" => 2.,
        _ if matches!(attempt, Some(1..=4)) => 0.05,
        _ => anyhow::bail!("Unknown cancel stage"),
    };
    let repeats = std::env::var("SHRINK_STRESS_REPEAT").map_or(Ok(1), |value| {
        value.parse::<std::num::NonZeroU32>().map(u32::from)
    })?;
    for n in 1..=repeats {
        eprintln!("cancelling at {stage} ({n}/{repeats})");
        let job = Job::default();
        std::thread::scope(|scope| -> Result<()> {
            let worker = (stage == "finalize").then(|| {
                let (tx, rx) = std::sync::mpsc::channel();
                FINALIZING.set(Some(tx));
                let cancel = &job;
                scope.spawn(move || {
                    rx.recv().ok()?;
                    cancel.cancel();
                    Some(Instant::now())
                })
            });
            let result = encode(None, &i, &o, dir.path(), &job, None, |p| {
                if attempt.map_or(p.fraction >= threshold, |n| {
                    p.attempt == n && p.fraction > threshold && p.fraction < 1.
                }) {
                    job.cancel();
                }
            });
            FINALIZING.take();
            assert_eq!(result.unwrap_err().to_string(), "Cancelled");
            if let Some(worker) = worker {
                assert!(worker.join().unwrap().unwrap() <= FINALIZED.get().unwrap());
            }
            Ok(())
        })?;
        assert_eq!(fs::read_dir(dir.path())?.count(), 0, "leftover files");
    }
    Ok(())
}

#[test]
fn fallback_and_no_overwrite() -> Result<()> {
    let d = tempfile::tempdir()?;
    let t = setup::resolve(None).expect("fixture tools");
    let f = d.path().join("clip.mp4");
    fixture(&t, &f, false, false)?;
    let i = mp4::probe(&f)?;
    let other = d.path().join("clip (clean).mp4");
    fs::write(&other, b"mine")?;
    let job = Job::default();
    let out = encode(None, &i, &Options::default(), d.path(), &job, None, |_| {})?;
    assert_eq!(fs::read(other)?, b"mine");
    assert!(out.file.ends_with("clip (clean 2).mp4"));
    for opts in [
        Options {
            start: Some(0.001),
            ..Default::default()
        },
        Options {
            codec: "av1".into(),
            ..Default::default()
        },
    ] {
        assert!(encode(None, &i, &opts, d.path(), &job, None, |_| {})
            .unwrap_err()
            .is::<NeedsTools>());
    }
    let mut b = fs::read(&f)?;
    b.extend(b"\0\0\0\x08zzzz");
    fs::write(&f, b)?;
    assert!(mp4::probe(&f).is_err());
    assert!(
        encode(None, &i, &Options::default(), d.path(), &job, None, |_| {})
            .unwrap_err()
            .is::<NeedsTools>()
    );
    let out = encode(&t, &i, &Options::default(), d.path(), &job, None, |_| {})?;
    assert!(out.plan.copy);
    assert_eq!(t.probe(&out.file, &job)?.codec, "h264");
    Ok(())
}

#[test]
fn malformed_media_is_never_published() -> Result<()> {
    let d = tempfile::tempdir()?;
    let t = setup::resolve(None).expect("fixture tools");
    let f = d.path().join("clip.mp4");
    fixture(&t, &f, false, false)?;
    let info = mp4::probe(&f)?;
    let bytes = fs::read(&f)?;
    let chunks = bytes.windows(4).rposition(|b| b == b"stco").unwrap();
    let mut broken = bytes.clone();
    broken[chunks + 12..chunks + 16].copy_from_slice(&u32::MAX.to_be_bytes());
    let mut fragmented = bytes.clone();
    fragmented.extend(b"\0\0\0\x08moof");
    for bad in [
        broken,
        fragmented,
        bytes[..bytes.len() - 1].to_vec(),
        b"\0\0\0\x01moov".to_vec(),
    ] {
        fs::write(&f, bad)?;
        assert!(mp4::probe(&f).is_err());
        assert!(encode(
            None,
            &info,
            &Options::default(),
            d.path(),
            &Job::default(),
            None,
            |_| {}
        )
        .is_err());
        assert_eq!(fs::read_dir(d.path())?.count(), 1);
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn timeline_edits_require_tools_before_windows_encodes_a_frame() -> Result<()> {
    let d = tempfile::tempdir()?;
    let t = setup::resolve(None).expect("fixture tools");
    let f = d.path().join("edited.mp4");
    fixture(&t, &f, false, false)?;
    let mut bytes = fs::read(&f)?;
    // The last track is audio. This trim cannot be treated as AAC priming.
    let edit = bytes.windows(4).rposition(|b| b == b"elst").unwrap();
    assert_eq!(bytes[edit + 4], 0);
    // Set a one-second audio trim at the fixture's 44.1 kHz time base.
    bytes[edit + 16..edit + 20].copy_from_slice(&44100u32.to_be_bytes());
    fs::write(&f, bytes)?;
    let i = mp4::probe(&f)?;
    // Cleaning without a transcode must still preserve the original timeline.
    let copy = encode(
        None,
        &i,
        &Options::default(),
        d.path(),
        &Job::default(),
        None,
        |_| {},
    )?;
    assert!(copy.plan.copy);
    let o = Options {
        target_bytes: Some(300_000.),
        ..Default::default()
    };
    let job = Job::default();
    let result = encode(None, &i, &o, d.path(), &job, None, |_| job.cancel());
    assert!(!job.cancelled(), "the Windows encoder started");
    assert!(result.unwrap_err().is::<NeedsTools>());
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_drains_audio_after_video_ends() -> Result<()> {
    if !windows_mf_usable() {
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let t = setup::resolve(None).expect("fixture tools");
    let src = dir.path().join("tail.mp4");
    // At 30 fps and 48 kHz, the last decoded AAC sample can still be
    // pending when Windows reports end of video. Delivery order can vary.
    let status = setup::command(&t.ffmpeg)
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=320x180:r=30:d=2",
        ])
        .args(["-f", "lavfi", "-i", "sine=d=2:r=48000"])
        .args([
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "14",
            "-pix_fmt",
            "yuv420p",
        ])
        .args([
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-ac",
            "2",
            "-movflags",
            "+faststart",
        ])
        .arg(&src)
        .status()?;
    ensure!(status.success(), "fixture failed");
    let i = mp4::probe(&src)?;
    let o = Options {
        copy: false,
        target_bytes: Some(200_000.),
        ..Default::default()
    };
    for _ in 0..6 {
        let mut last = (0, 0.);
        let mut restarted = false;
        let out = encode(None, &i, &o, dir.path(), &Job::default(), None, |p| {
            restarted |= p.attempt == last.0 && p.fraction < last.1;
            last = (p.attempt, p.fraction);
        })?;
        assert!(!restarted, "Windows repeated the same attempt");
        assert!(!out.plan.copy && out.bytes <= 200_000);
        let made = mp4::probe(&out.file)?;
        assert!(made.audio_index.is_some() && (made.duration - i.duration).abs() < 0.1);
        fs::remove_file(out.file)?;
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_retries_an_oversized_first_attempt() -> Result<()> {
    if !windows_mf_usable() {
        return Ok(());
    }
    let d = tempfile::tempdir()?;
    let t = setup::resolve(None).expect("fixture tools");
    let f = d.path().join("large.mp4");
    fixture(&t, &f, true, false)?;
    let i = mp4::probe(&f)?;
    let o = Options {
        target_bytes: Some(1_500_000.),
        ..Default::default()
    };
    let mut plan = crate::plan::plan(&i, &o);
    // Deliberately overshoot the first request to exercise real disk feedback.
    plan.video_bps *= 2.;
    let out = d.path().join("output.mp4");
    let mut last = 0;
    crate::mf::transcode(&i, &o, &mut plan, &out, &Job::default(), &mut |p| {
        last = p.attempt
    })?;
    assert!(last > 1);
    assert!(fs::metadata(&out)?.len() <= plan.max_bytes);
    inspect(&t, &f, &out, false)
}
