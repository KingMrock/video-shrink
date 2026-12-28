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
    let out = encode(Some(&tools), &i, &opts, dir.path(), &job, hw, |p| {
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

/// Headless CLI benchmark runner exercising the exact desktop probe+plan+encode path.
/// Usage: VideoShrink --bench <input> <output> <target_bytes> [--gpu] [--codec h264|h265|av1] [--mode size|gif] [--native] [--overwrite]
pub fn bench(args: &[OsString]) -> Result<Value> {
    let mut positional = Vec::new();
    let mut gpu = false;
    let mut native = false;
    let mut overwrite = false;
    let mut codec = "h264".to_string();
    let mut mode = "size".to_string();
    let mut idx = 0;
    while idx < args.len() {
        let a = args[idx].to_string_lossy();
        match a.as_ref() {
            "--gpu" => gpu = true,
            "--native" => native = true,
            "--overwrite" => overwrite = true,
            "--codec" => {
                idx += 1;
                codec = args
                    .get(idx)
                    .context("Missing value for --codec")?
                    .to_string_lossy()
                    .into_owned();
            }
            "--mode" => {
                idx += 1;
                mode = args
                    .get(idx)
                    .context("Missing value for --mode")?
                    .to_string_lossy()
                    .into_owned();
            }
            _ => positional.push(args[idx].clone()),
        }
        idx += 1;
    }
    ensure!(
        positional.len() == 3,
        "Usage: --bench <input> <output> <target_bytes> [--gpu] [--codec h264|h265|av1] [--mode size|gif] [--native] [--overwrite]"
    );
    let source = PathBuf::from(&positional[0]);
    let dest = PathBuf::from(&positional[1]);
    ensure!(
        source != dest
            && fs::canonicalize(&source).ok()
                != fs::canonicalize(&dest).ok().filter(|_| dest.exists()),
        "Output path must differ from input path"
    );
    ensure!(
        overwrite || !dest.try_exists()?,
        "Output already exists. Use --overwrite to replace it."
    );
    let target: u64 = positional[2]
        .to_string_lossy()
        .parse()
        .context("Invalid target_bytes")?;
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    fs::create_dir_all(parent)?;
    let dir = tempfile::tempdir_in(parent)?;
    let job = Job::default();
    let began = Instant::now();
    let tools = if native {
        None
    } else {
        Some(setup::resolve(None).context("No usable FFmpeg and ffprobe pair")?)
    };
    let info = match &tools {
        Some(t) => t.probe(&source, &job)?,
        None => crate::mp4::probe(&source)?,
    };
    let opts = Options {
        mode,
        target_bytes: Some(target as f64),
        codec: codec.clone(),
        gpu,
        ..Default::default()
    };
    let hw = if gpu {
        tools
            .as_ref()
            .and_then(|t| video::detect(t, &codec, &job))
    } else {
        None
    };
    let mut tries = 1;
    let out = encode(tools.as_ref(), &info, &opts, dir.path(), &job, hw, |p| {
        tries = p.attempt;
    })?;
    // The staging directory is on the destination volume. Commit once, even
    // if a different process created the destination during the encode.
    let pending = tempfile::TempPath::try_from_path(out.file)?;
    if overwrite {
        pending.persist(&dest)
    } else {
        pending.persist_noclobber(&dest)
    }
    .map_err(|e| e.error)
    .context("Could not save benchmark output")?;
    let seconds = began.elapsed().as_secs_f64();
    Ok(json!({
        "source": info.bytes,
        "bytes": out.bytes,
        "seconds": seconds,
        "codec": out.plan.codec,
        "gpu": out.plan.gpu,
        "cuda": out.plan.cuda,
        "native_backend": out.plan.native_backend,
        "mono_audio": out.plan.mono_audio,
        "audio_bps": out.plan.audio_bps,
        "video_bps": out.plan.video_bps,
        "dimension": out.plan.dim,
        "fps": out.plan.fps,
        "tries": tries,
        "copy": out.plan.copy,
    }))
}
