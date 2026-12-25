use crate::{encode::encode, plan::Options, process::Job, setup, video};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{ffi::OsString, fs, path::PathBuf, time::Instant};

pub fn run(args: &[OsString]) -> Result<Value> {
    let gpu = args.iter().any(|a| a == "--gpu");
    let tools = setup::resolve(None).context("No usable FFmpeg and ffprobe pair")?;
    let dir = tempfile::tempdir()?;
    let clip = args.iter().find(|a| *a != "--gpu").map(PathBuf::from);
    let bench = clip.is_some();
    let source = clip.unwrap_or_else(|| dir.path().join("clip.mp4"));
    if !bench {
        let status = setup::command(&tools.ffmpeg)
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
                "-movflags",
                "use_metadata_tags",
                "-metadata",
                "com.apple.quicktime.location.ISO6709=+48.8577+002.2950/",
                "-metadata",
                "title=Private title",
            ])
            .arg(&source)
            .status()?;
        ensure!(status.success(), "Could not create fixture");
    }
    let markers = ["+48.8577", "Private title", "2026-07-14"];
    let leaks = |file: &std::path::Path| -> Result<usize> {
        let bytes = fs::read(file)?;
        Ok(markers
            .iter()
            .filter(|s| bytes.windows(s.len()).any(|x| x == s.as_bytes()))
            .count())
    };
    let job = Job::default();
    let i = tools.probe(&source, &job)?;
    ensure!(leaks(&source)? >= 2, "Missing test metadata");
    let target = if bench { 10_000_000 } else { i.bytes / 2 };
    let opts = Options {
        target_bytes: Some(target as f64),
        gpu,
        ..Default::default()
    };
    let hw = if gpu {
        video::detect(&tools, "h264", &job)
    } else {
        None
    };
    let mut steps = 0;
    let mut tries = 0;
    let began = Instant::now();
    let out = encode(&tools, &i, &opts, dir.path(), &job, hw, |p| {
        steps += 1;
        tries = p.attempt;
    })?;
    let seconds = began.elapsed().as_secs_f64();
    let made = tools.probe(&out.file, &job)?;
    let leaked = leaks(&out.file)?;
    let row = json!({"source":i.bytes,"bytes":made.bytes,"seconds":seconds,"gpu":out.plan.gpu,"cuda":out.plan.cuda,
 "dimension":out.plan.dim,"fps":made.fps,"progress":steps,"tries":tries,"leaks":leaked});
    ensure!(
        !out.plan.copy
            && made.bytes < target
            && steps > 0
            && leaked == 0
            && (made.duration - i.duration).abs() < 0.2
            && (!gpu || out.plan.gpu.is_some()),
        "Smoke failed: {row}"
    );
    Ok(row)
}
