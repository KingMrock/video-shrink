use crate::{
    encode::{encode, replace_if_fits},
    plan::{plan, sharper, Dim, Info, Options},
    probe,
    process::Job,
    setup::{self, command},
    video,
};
use anyhow::Result;
use serde_json::json;
use std::{fs, path::Path, process::Command};

fn game() -> Info {
    Info {
        width: 1920,
        height: 1080,
        fps: 60.,
        duration: 20.,
        bytes: 101_656_553,
        video_bps: 40e6,
        codec: "h264".into(),
        pix_fmt: "yuv420p".into(),
        audio_index: Some(1),
        audio_codec: "aac".into(),
        audio_bps: 160e3,
        matrix: "bt709".into(),
        ..Default::default()
    }
}
#[test]
fn size_budget() {
    let p = plan(&game(), &Options::default());
    assert_eq!(
        p.dim,
        Dim {
            width: 1920,
            height: 1080
        }
    );
    assert_eq!(p.fps, 60.);
    assert_eq!(p.audio_bps, 128_000.);
    assert_eq!(p.overhead, 32200.);
    assert_eq!(p.video_bps, 3_799_120.);
    assert_eq!(p.estimate, 9_850_000.);
}
#[test]
fn discord_limit_is_used_but_never_exceeded() {
    let o = Options {
        target_bytes: Some(20_000_000.),
        ..Default::default()
    };
    let p = plan(&game(), &o);
    assert_eq!(p.max_bytes, 20_000_000);
    assert_eq!((p.dim.short(), p.fps), (1080, 60.));
    assert!(p.estimate > 19_000_000. && p.estimate < 20_000_000.);
}
#[test]
fn fps_and_audio() {
    let mut o = Options {
        target_bytes: Some(2_000_000.),
        ..Default::default()
    };
    let p = plan(&game(), &o);
    assert_eq!(p.fps, 30.);
    assert!(p.audio_bps > 48e3 && p.audio_bps < 128e3);
    o.fps = "source".into();
    o.audio = "none".into();
    let p = plan(&game(), &o);
    assert_eq!(p.fps, 60.);
    assert_eq!(p.audio_bps, 0.);
    o.target_bytes = Some(300_000.);
    o.audio = "auto".into();
    assert_eq!(plan(&game(), &o).audio_bps, 24_000.);
}
#[test]
fn no_upscale_even_dimensions() {
    let i = Info {
        width: 719,
        height: 1279,
        ..game()
    };
    assert_eq!(
        i.size(1440),
        Dim {
            width: 720,
            height: 1280
        }
    );
    assert_eq!(
        i.size(360),
        Dim {
            width: 360,
            height: 640
        }
    );
}
#[test]
fn quality_and_codec_math() {
    let mut o = Options {
        mode: "quality".into(),
        quality: "high".into(),
        fps: "30".into(),
        codec: "h265".into(),
        container: "webm".into(),
        ..Default::default()
    };
    let p = plan(&game(), &o);
    assert_eq!(p.container, "mp4");
    assert!((p.video_bps - 4.5e6 * 0.65 * 1.4).abs() < 0.01);
    o.codec = "vp9".into();
    o.quality = "low".into();
    let p = plan(&game(), &o);
    assert_eq!(p.container, "webm");
    assert!((p.video_bps - 4.5e6 * 0.68 * 0.55).abs() < 0.01);
    let i = Info {
        codec: "hevc".into(),
        video_bps: 1e6,
        ..game()
    };
    o.fps = "source".into();
    o.codec = "av1".into();
    o.quality = "medium".into();
    assert!((plan(&i, &o).video_bps - 0.7e6 * 0.55 / 0.65).abs() < 0.01);
}
#[test]
fn trim_and_impossible_limits() {
    let mut o = Options {
        start: Some(15.),
        end: Some(10.),
        ..Default::default()
    };
    assert!(!plan(&game(), &o).error.is_empty());
    o.end = Some(60.);
    let p = plan(&game(), &o);
    assert!(p.trimmed);
    assert_eq!(p.duration, 5.);
    o.target_bytes = Some(1000.);
    assert!(!plan(&game(), &o).error.is_empty());
}
#[test]
fn only_unmodified_compatible_videos_copy() {
    let i = Info {
        bytes: 7_000_000,
        ..game()
    };
    let o = Options::default();
    assert!(plan(&i, &o).copy);
    assert_eq!(plan(&i, &o).max_bytes, 10_000_000);
    for changed in [
        Options {
            audio: "none".into(),
            ..o.clone()
        },
        Options {
            fps: "30".into(),
            ..o.clone()
        },
        Options {
            start: Some(1.),
            ..o.clone()
        },
        Options {
            codec: "h265".into(),
            ..o.clone()
        },
    ] {
        let p = plan(&i, &changed);
        assert!(!p.copy);
        assert_eq!(p.max_bytes, i.bytes)
    }
    for changed in [
        Info {
            hdr: true,
            ..i.clone()
        },
        Info {
            audio_codec: "vorbis".into(),
            ..i.clone()
        },
        Info {
            pix_fmt: "yuv444p".into(),
            ..i
        },
    ] {
        assert!(!plan(&changed, &o).copy)
    }
}
#[test]
fn rotation_hdr_and_mirrored_inputs() {
    let data = json!({"format":{"duration":"10"},"streams":[{"codec_type":"video","index":0,"disposition":{"attached_pic":1}},
 {"codec_type":"video","index":1,"width":1440,"height":1080,"sample_aspect_ratio":"4:3","avg_frame_rate":"0/0","r_frame_rate":"30000/1001",
 "codec_name":"hevc","pix_fmt":"yuv420p10le","color_transfer":"smpte2084","side_data_list":[{"rotation":-90,"displaymatrix":"000: -1 0 0\n001: 0 1 0"}]}]});
    let i = probe::parse(Path::new("clip.mov"), 20_000_000, &data).unwrap();
    assert_eq!(i.video_index, 1);
    assert_eq!(
        i.dim(),
        Dim {
            width: 1080,
            height: 1920
        }
    );
    assert!(i.mirrored && i.hdr && !video::cuda_fits(&i));
    assert_eq!(i.turn, 90);
    assert!((i.fps - 29.97).abs() < 0.001);
    let p = plan(&i, &Options::default());
    let f = video::filters(&i, &p, false, false);
    assert!(f.contains("tonemap=hable") && f.contains("colorspace=bt709"));
}
#[test]
fn hardware_order_and_filters() {
    let kinds = |os| {
        video::candidates(os)
            .iter()
            .map(|h| (h.kind, h.extra))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds("windows"),
        vec![
            ("nvenc", true),
            ("nvenc", false),
            ("qsv", false),
            ("amf", false)
        ]
    );
    assert_eq!(kinds("linux").last(), Some(&("vaapi", false)));
    assert_eq!(kinds("macos"), vec![("videotoolbox", false)]);
    let f = video::filters(&game(), &plan(&game(), &Options::default()), true, false);
    assert!(f.contains("scale_cuda") && !f.contains("hwdownload") && !f.contains("setparams"));
    let mut c = Command::new("ffmpeg");
    video::candidates("windows")[0].args(&mut c, "h264", 1e6, true, 12.0);
    let argv = c
        .get_args()
        .map(|s| s.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    for pair in [
        "-preset p5",
        "-tune hq",
        "-multipass fullres",
        "-rc-lookahead 32",
        "-bf 3",
        "-b_ref_mode middle",
        "-maxrate 1450000",
        "-bufsize 1500000",
    ] {
        assert!(argv.contains(pair), "missing {pair} in {argv}")
    }
    assert!(!argv.contains("-spatial-aq"));
    let mut c_short = Command::new("ffmpeg");
    video::candidates("windows")[0].args(&mut c_short, "h264", 1e6, true, 2.0);
    let argv_short = c_short
        .get_args()
        .map(|s| s.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(argv_short.contains("-maxrate 1200000") && argv_short.contains("-bufsize 500000"));
    let mut c2 = Command::new("ffmpeg");
    video::candidates("windows")[0].args(&mut c2, "h265", 1e6, true, 12.0);
    let argv2 = c2
        .get_args()
        .map(|s| s.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    for pair in ["-temporal-aq 1", "-rc-lookahead 32", "-bufsize 740000"] {
        assert!(argv2.contains(pair), "missing {pair} in {argv2}")
    }
    assert!(!argv2.contains("-spatial-aq") && !argv2.contains("-aq-strength"));
    let mut c3 = Command::new("ffmpeg");
    video::candidates("windows")[1].args(&mut c3, "h265", 1e6, true, 12.0);
    let argv3 = c3
        .get_args()
        .map(|s| s.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(argv3.contains("-spatial-aq 1") && !argv3.contains("-temporal-aq"));
    // High-bitrate extreme 1080p60 clip (2s, 1 MB cap) steps down to 720p60 instead of starving.
    let noisy = Info {
        duration: 2.0,
        bytes: 73_988_614,
        video_bps: 295e6,
        ..game()
    };
    let np = plan(
        &noisy,
        &Options {
            target_bytes: Some(1_000_000.),
            ..Default::default()
        },
    );
    assert_eq!(
        np.dim,
        Dim {
            width: 1280,
            height: 720
        }
    );
    assert_eq!(np.fps, 60.);
}
#[test]
fn cpu_encoders() {
    for (codec, encoder) in [
        ("h264", "libx264"),
        ("h265", "libx265"),
        ("vp9", "libvpx-vp9"),
        ("av1", "libsvtav1"),
    ] {
        let mut c = Command::new("ffmpeg");
        video::cpu(&mut c, codec, 1e6, 2);
        assert!(c.get_args().any(|a| a == encoder));
    }
    assert!(video::is_single_pass("av1"));
    assert!(!video::is_single_pass("h264"));
}
#[test]
fn mono_reclaim_transfers_saved_bits_to_video() {
    let i = game();
    let mut p = plan(&i, &Options::default());
    let before_v = p.video_bps;
    let before_a = p.audio_bps;
    assert_eq!(before_a, 128_000.);
    crate::plan::reclaim_mono(&i, &mut p);
    assert!(p.mono_audio);
    assert_eq!(p.audio_bps, 64_000.);
    assert_eq!(p.video_bps, before_v + 64_000.);
}
/// 30 s of 1080p60 screen recording at 8.2 Mb/s.
fn screen() -> Info {
    Info {
        duration: 30.,
        bytes: 31_429_265,
        video_bps: 8.24e6,
        codec: "vp9".into(),
        audio_codec: "opus".into(),
        audio_bps: 128e3,
        ..game()
    }
}
#[test]
fn unused_limit_restores_resolution_and_frame_rate() {
    let i = screen();
    let mut o = Options {
        gpu: true,
        ..Default::default()
    };
    let mut p = plan(&i, &o);
    assert_eq!(p.dim.short(), 720);
    crate::plan::reclaim_mono(&i, &mut p);
    let n = sharper(&i, &o, &p, 5_242_074).unwrap();
    assert_eq!((n.dim, n.fps), (i.dim(), 60.));
    assert!(n.mono_audio && n.estimate <= p.max_bytes as f64);
    // A clip that used its budget keeps the original decision.
    assert!(sharper(&i, &o, &p, 6_500_000).is_none());
    assert!(sharper(&i, &o, &p, 9_100_000).is_none());
    // Nothing to restore at full size.
    assert!(sharper(&i, &o, &n, 4_575_122).is_none());
    // Explicit choices win.
    o.res = "720".into();
    let fixed = plan(&i, &o);
    assert!(sharper(&i, &o, &fixed, 3_000_000).is_none());
    o.res = "auto".into();
    // A long recording first drops to half the frames, then gets them back.
    let long = Info {
        duration: 240.,
        bytes: 250_000_000,
        ..i
    };
    let p = plan(&long, &o);
    assert_eq!(p.fps, 30.);
    let n = sharper(&long, &o, &p, 3_000_000).unwrap();
    assert!(n.fps == 60. && n.dim.short() >= p.dim.short());
}
#[test]
fn second_pass_keeps_the_first_file_unless_it_fits() -> Result<()> {
    let d = tempfile::tempdir()?;
    let f = d.path().join("video.mp4");
    let write = |n: usize| {
        fs::write(&f, vec![1u8; n])?;
        Ok(n as u64)
    };
    fs::write(&f, b"first")?;
    assert!(!replace_if_fits(&f, 10, || write(11))?);
    assert_eq!(fs::read(&f)?, b"first");
    // Failure with and without a partly written file.
    assert!(!replace_if_fits(&f, 10, || {
        write(3)?;
        anyhow::bail!("encoder died")
    })?);
    assert_eq!(fs::read(&f)?, b"first");
    assert!(!replace_if_fits(&f, 10, || anyhow::bail!("never started"))?);
    assert_eq!(fs::read(&f)?, b"first");
    assert!(replace_if_fits(&f, 10, || write(10))?);
    assert_eq!(fs::read(&f)?, vec![1u8; 10]);
    Ok(())
}
#[test]
fn restored_plan_never_shrinks_and_never_exceeds_the_limit() {
    let o = Options::default();
    for secs in [8., 20., 45., 90., 300.] {
        for rate in [2e6, 8e6, 40e6] {
            for side in [(1920, 1080), (3840, 2160), (1080, 1920)] {
                let i = Info {
                    width: side.0,
                    height: side.1,
                    duration: secs,
                    video_bps: rate,
                    bytes: (rate * secs / 8.) as u64 + 1_000_000,
                    ..game()
                };
                let p = plan(&i, &o);
                if p.copy || !p.error.is_empty() {
                    continue;
                }
                for share in [0.05, 0.2, 0.4, 0.6, 0.64] {
                    if let Some(n) = sharper(&i, &o, &p, (p.max_bytes as f64 * share) as u64) {
                        assert!(n.dim.pixels() >= p.dim.pixels() && n.fps >= p.fps);
                        assert!(n.dim != p.dim || n.fps > p.fps);
                        assert!(n.estimate <= n.max_bytes as f64);
                    }
                }
            }
        }
    }
}
fn fixture() -> Result<(tempfile::TempDir, setup::Tools, Info)> {
    let t = setup::resolve(None).expect("Provide ffmpeg and ffprobe on PATH or in bin/");
    let d = tempfile::tempdir()?;
    let f = d.path().join("clip.mp4");
    assert!(command(&t.ffmpeg)
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=30:d=2,noise=alls=8:allf=t",
            "-f",
            "lavfi",
            "-i",
            "sine=d=2",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "12",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-metadata",
            "title=Private title"
        ])
        .arg(&f)
        .status()?
        .success());
    let i = t.probe(&f, &Job::default())?;
    Ok((d, t, i))
}
#[test]
fn failure_cancel_success_and_racing_collision() -> Result<()> {
    let (d, t, i) = fixture()?;
    let o = Options {
        copy: false,
        ..Default::default()
    };
    let planted = d.path().join("clip (10MB).partial.mp4");
    let output = d.path().join("clip (10MB).mp4");
    fs::write(&planted, b"keep me")?;
    let clean = || {
        assert_eq!(fs::read(&planted).unwrap(), b"keep me");
        assert!(!fs::read_dir(d.path()).unwrap().flatten().any(|f| f
            .file_name()
            .to_string_lossy()
            .starts_with(".video-shrink-")));
    };
    let gone = Info {
        file: d.path().join("gone.mp4"),
        ..i.clone()
    };
    assert!(encode(&t, &gone, &o, d.path(), &Job::default(), None, |_| {}).is_err());
    clean();
    let job = Job::default();
    let err = encode(&t, &i, &o, d.path(), &job, None, |_| job.cancel()).unwrap_err();
    assert_eq!(err.to_string(), "Cancelled");
    clean();
    let result = encode(&t, &i, &o, d.path(), &Job::default(), None, |_| {
        if !output.exists() {
            fs::write(&output, b"mine").unwrap()
        }
    })?;
    assert_eq!(fs::read(&output)?, b"mine");
    assert_eq!(result.file, d.path().join("clip (10MB 2).mp4"));
    clean();
    Ok(())
}
#[test]
fn remux_exact_limit_and_one_byte_over() -> Result<()> {
    let (d, t, mut i) = fixture()?;
    let run = |i: &Info, limit| {
        encode(
            &t,
            i,
            &Options {
                target_bytes: Some(limit as f64),
                ..Default::default()
            },
            d.path(),
            &Job::default(),
            None,
            |_| {},
        )
    };
    let baseline = run(&i, 10_000_000)?;
    assert!(baseline.plan.copy);
    assert!(!fs::read(&baseline.file)?
        .windows(13)
        .any(|s| s == b"Private title"));
    // Simulate a source growing after probing. FFmpeg actually writes the measured baseline bytes.
    i.bytes = baseline.bytes;
    let exact = run(&i, i.bytes)?;
    assert!(exact.plan.copy && exact.bytes == baseline.bytes);
    i.bytes -= 1;
    assert!(
        plan(
            &i,
            &Options {
                target_bytes: Some(i.bytes as f64),
                ..Default::default()
            }
        )
        .copy
    );
    let smaller = run(&i, i.bytes)?;
    assert!(!smaller.plan.copy && smaller.bytes <= i.bytes);
    assert_eq!(fs::metadata(smaller.file)?.len(), smaller.bytes);
    Ok(())
}
#[test]
fn bench_requires_opt_in_to_replace_an_existing_file() -> Result<()> {
    let (dir, _, source) = fixture()?;
    let dest = dir.path().join("existing.mp4");
    fs::write(&dest, b"keep")?;
    let mut args = vec![
        source.file.into_os_string(),
        dest.clone().into_os_string(),
        "10000000".into(),
    ];
    let result = crate::smoke::bench(&args);
    assert_eq!(fs::read(&dest)?.len(), 4);
    assert!(result.unwrap_err().to_string().contains("--overwrite"));
    args.push("--overwrite".into());
    args[2] = "1".into();
    assert!(crate::smoke::bench(&args).is_err());
    assert_eq!(fs::read(&dest)?, b"keep");
    args[2] = "10000000".into();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Deny replacement only at the final rename, after a valid conversion.
        let _lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&dest)?;
        let error = crate::smoke::bench(&args).unwrap_err();
        assert!(error.to_string().contains("save benchmark output"));
        assert_eq!(fs::read(&dest)?, b"keep");
    }
    let result = crate::smoke::bench(&args)?;
    assert_eq!(result["bytes"], fs::metadata(dest)?.len());
    Ok(())
}
#[test]
fn failed_driver_falls_back_to_real_two_pass_cpu() -> Result<()> {
    let (d, t, i) = fixture()?;
    let unavailable = video::Hardware {
        kind: "unavailable",
        label: "Missing",
        extra: false,
    };
    let o = Options {
        copy: false,
        gpu: true,
        ..Default::default()
    };
    let out = encode(
        &t,
        &i,
        &o,
        d.path(),
        &Job::default(),
        Some(unavailable),
        |_| {},
    )?;
    assert!(!out.plan.copy && out.plan.gpu.is_none() && out.bytes <= i.bytes);
    assert_eq!(t.probe(&out.file, &Job::default())?.codec, "h264");
    Ok(())
}
#[test]
fn no_private_paths_in_public_files() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let output = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-cz", "--others", "--exclude-standard"])
        .output()?;
    assert!(output.status.success());
    let path = dirs::home_dir()
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
        .to_lowercase();
    let mut checked = 0;
    for name in output.stdout.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let name = std::str::from_utf8(name)?;
        let file = root.join(name);
        if !file.is_file() {
            continue;
        }
        let data = String::from_utf8_lossy(&fs::read(file)?)
            .to_lowercase()
            .replace('\\', "/")
            .replace("//", "/");
        assert!(
            !data.contains(&path) && !data.contains(&["pc", "custom"].join("_")),
            "{name}"
        );
        checked += 1;
    }
    assert!(checked >= 20);
    Ok(())
}
#[test]
fn gif_plan_and_limits() {
    let mut o = Options {
        mode: "gif".into(),
        target_bytes: Some(8_000_000.),
        ..Default::default()
    };
    let p = plan(&game(), &o);
    assert_eq!(p.codec, "gif");
    assert_eq!(p.container, "gif");
    assert_eq!(p.containers, &["gif"]);
    assert_eq!(p.audio_bps, 0.);
    assert!(!p.copy);
    assert!(p.fps <= 15. && p.fps >= 10.);
    assert!(p.dim.short() <= 720);
    o.target_bytes = Some(0.);
    assert!(!plan(&game(), &o).error.is_empty());
    let long = Info {
        duration: 45.,
        ..game()
    };
    o.target_bytes = Some(8_000_000.);
    assert!(!plan(&long, &o).warning.is_empty());
}
#[test]
fn gif_encode_respects_hard_byte_cap() -> Result<()> {
    let (d, t, i) = fixture()?;
    let o = Options {
        mode: "gif".into(),
        target_bytes: Some(350_000.),
        ..Default::default()
    };
    let out = encode(&t, &i, &o, d.path(), &Job::default(), None, |_| {})?;
    assert_eq!(out.plan.codec, "gif");
    assert_eq!(out.file.extension().and_then(|s| s.to_str()), Some("gif"));
    assert!(out.bytes > 0 && out.bytes <= 350_000);
    let raw = fs::read(&out.file)?;
    assert_eq!(raw.len() as u64, out.bytes);
    assert!(raw.starts_with(b"GIF89a"));
    assert!(!raw.windows(13).any(|s| s == b"Private title"));
    Ok(())
}
#[test]
fn ipc_shapes_match_renderer() {
    for req in [
        json!({"op":"ready"}),
        json!({"op":"copyFiles","arg":[1]}),
        json!({"op":"start","arg":{"ids":[1],"opts":{"targetBytes":1234567.5,"start":null,"end":null}}}),
    ] {
        serde_json::from_value::<crate::batch::Request>(req).unwrap();
    }
}
