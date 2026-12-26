use crate::{
    plan::{plan, reclaim_mono, sharper, Info, Options, Plan, LADDER},
    process::Job,
    setup::{command, Tools},
    video::{self, Hardware},
};
use anyhow::{bail, ensure, Context, Result};
use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};
use tempfile::{TempDir, TempPath};

#[derive(Debug)]
pub struct NeedsTools;
impl std::fmt::Display for NeedsTools {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("This video or setting needs FFmpeg. Choose Download, then try again.")
    }
}
impl std::error::Error for NeedsTools {}

#[derive(Serialize, Debug)]
pub struct Output {
    pub file: PathBuf,
    pub bytes: u64,
    pub plan: Plan,
}
#[derive(Serialize, Clone, Copy, Debug)]
pub struct Progress {
    pub fraction: f64,
    pub attempt: u32,
    pub speed: Option<f64>,
    pub left: Option<f64>,
}
const CLEAN: [&str; 10] = [
    "-map_metadata",
    "-1",
    "-map_metadata:s",
    "-1",
    "-map_chapters",
    "-1",
    "-sn",
    "-dn",
    "-fps_mode",
    "vfr",
];

fn workspace(dir: &Path) -> Result<TempDir> {
    Ok(tempfile::Builder::new()
        .prefix(".video-shrink-")
        .tempdir_in(dir)?)
}
fn publish(partial: &Path, dir: &Path, i: &Info, p: Plan, job: &Job) -> Result<Output> {
    let bytes = fs::metadata(partial)?.len();
    ensure!(
        bytes > 0 && (p.max_bytes == 0 || bytes <= p.max_bytes),
        "Unexpected output size"
    );
    let stem = i
        .file
        .file_stem()
        .context("Missing file name")?
        .to_string_lossy();
    let tag = if p.copy {
        "clean".to_string()
    } else if p.target_bytes > 0 {
        format!("{}MB", (p.target_bytes as f64 / 1e5).round() / 10.)
    } else {
        format!("{}p", p.dim.short())
    };
    let mut pending = TempPath::try_from_path(partial)?;
    for n in 1.. {
        job.check()?;
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let file = dir.join(format!("{stem} ({tag}{suffix}).{}", p.container));
        match pending.persist_noclobber(&file) {
            Ok(()) => {
                return Ok(Output {
                    file,
                    bytes,
                    plan: p,
                })
            }
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => pending = e.path,
            Err(e) => return Err(e.error.into()),
        }
    }
    unreachable!()
}
fn source(c: &mut Command, i: &Info, p: &Plan) {
    if p.trimmed {
        c.args(["-ss", &p.start.to_string(), "-t", &p.duration.to_string()]);
    }
    c.args(["-protocol_whitelist", "file,pipe", "-i"])
        .arg(&i.file);
}
fn maps(c: &mut Command, i: &Info, p: &Plan, kept: bool) {
    c.arg("-map").arg(if kept {
        "0:v".into()
    } else {
        format!("0:{}", i.video_index)
    });
    if let Some(idx) = i.audio_index.filter(|_| p.audio_bps > 0.) {
        c.arg("-map").arg(if kept {
            "0:a".into()
        } else {
            format!("0:{idx}")
        });
        if !p.copy {
            c.args([
                "-c:a",
                if p.container == "webm" {
                    "libopus"
                } else {
                    "aac"
                },
                "-b:a",
                &(p.audio_bps as u64).to_string(),
                "-ac",
                if p.mono_audio || p.audio_bps < 48000. {
                    "1"
                } else {
                    "2"
                },
                "-ar",
                "48000",
            ]);
        }
    } else {
        c.arg("-an");
    }
}
fn finish(c: &mut Command, p: &Plan, partial: &Path) {
    if matches!(p.container, "mp4" | "mov") {
        if p.codec == "h265" {
            c.args(["-tag:v", "hvc1"]);
        }
        c.args(["-movflags", "+faststart"]);
    }
    c.arg(partial);
}
fn worth_keeping(i: &Info, p: &Plan, work: &Path) -> bool {
    let shrink = i.dim().pixels() * i.fps / (p.dim.pixels() * p.fps);
    let worst = p.dim.pixels() * p.fps * p.duration * 1.5 / 8.;
    (i.hdr || shrink >= 2.) && fs2::available_space(work).unwrap_or_default() as f64 > 2. * worst
}

/// Fast (<80ms) stereo side-energy check. Returns true only when the audio is
/// effectively mono/dual-mono across the entire sampled span (overall side
/// energy < 0.5% AND no active 256-sample block has > 1.5% side energy).
fn is_mono_safe(tools: &Tools, i: &Info, p: &Plan) -> bool {
    let Some(idx) = i.audio_index else {
        return false;
    };
    if p.audio_bps <= 64e3 || p.max_bytes == 0 {
        return false;
    }
    let mut c = command(&tools.ffmpeg);
    c.args(["-hide_banner", "-nostdin", "-v", "error"]);
    if p.trimmed {
        c.args(["-ss", &p.start.to_string()]);
    }
    c.args([
        "-t",
        &p.duration.min(45.).to_string(),
        "-protocol_whitelist",
        "file,pipe",
        "-i",
    ])
    .arg(&i.file)
    .args([
        "-map",
        &format!("0:{idx}"),
        "-vn",
        "-ac",
        "2",
        "-ar",
        "8000",
        "-f",
        "f32le",
        "pipe:1",
    ])
    .stdin(Stdio::null())
    .stderr(Stdio::null());
    let Ok(out) = c.output() else {
        return false;
    };
    if !out.status.success() || out.stdout.len() < 8 * 256 {
        return false;
    }
    let frames = out.stdout.len() / 8;
    let mut total_energy = 0.0_f64;
    let mut total_side = 0.0_f64;
    let mut block_e = 0.0_f64;
    let mut block_s = 0.0_f64;
    for (n, chunk) in out.stdout.chunks_exact(8).enumerate() {
        let l = f32::from_le_bytes(chunk[0..4].try_into().unwrap()) as f64;
        let r = f32::from_le_bytes(chunk[4..8].try_into().unwrap()) as f64;
        let e = 0.5 * (l * l + r * r);
        let s = 0.25 * (l - r) * (l - r);
        total_energy += e;
        total_side += s;
        block_e += e;
        block_s += s;
        if (n + 1) % 256 == 0 {
            // Veto if any active block has noticeable stereo separation.
            if block_e > 256. * 1e-4 && block_s / block_e > 0.015 {
                return false;
            }
            block_e = 0.0;
            block_s = 0.0;
        }
    }
    if frames == 0 || total_energy < 1e-10 {
        return true;
    }
    (total_side / total_energy) < 0.005
}

struct Run<'a> {
    tools: &'a Tools,
    job: &'a Job,
    work: &'a Path,
    partial: PathBuf,
    i: &'a Info,
    progress: &'a mut dyn FnMut(Progress),
    attempt: u32,
    began: Instant,
    first_done: bool,
    kept: bool,
}
impl Run<'_> {
    fn base(&self) -> Command {
        let mut c = command(&self.tools.ffmpeg);
        c.current_dir(self.work).args([
            "-hide_banner",
            "-y",
            "-nostdin",
            "-v",
            "error",
            "-nostats",
            "-progress",
            "pipe:1",
        ]);
        c
    }
    fn execute(&mut self, c: &mut Command, p: &Plan, from: f64, to: f64) -> Result<u64> {
        let mut time = None;
        let mut speed = None;
        self.job.run(c, None, |line| {
            if let Some(t) = line.strip_prefix("out_time_us=") {
                time = t.parse::<f64>().ok()
            }
            if let Some(s) = line.strip_prefix("speed=") {
                speed = s.trim().trim_end_matches('x').parse::<f64>().ok()
            }
            if line.starts_with("progress=") {
                if let Some(us) = time.take() {
                    let fraction = from + (to - from) * (us / 1e6 / p.duration).clamp(0., 1.);
                    let spent = self.began.elapsed().as_secs_f64();
                    (self.progress)(Progress {
                        fraction,
                        attempt: self.attempt,
                        speed,
                        left: (fraction > 0.04 && spent > 1.5)
                            .then(|| spent / fraction * (1. - fraction)),
                    })
                }
            }
        })?;
        if to < 1. {
            return Ok(0);
        }
        let bytes = fs::metadata(&self.partial)?.len();
        ensure!(bytes > 0, "Video engine returned an empty file");
        Ok(bytes)
    }
    fn gif(&mut self, p: &Plan) -> Result<u64> {
        let vf = video::gif_filters(self.i, p);
        let mut p1 = self.base();
        source(&mut p1, self.i, p);
        p1.args([
            "-map",
            &format!("0:{}", self.i.video_index),
            "-an",
            "-vf",
            &format!("{vf},palettegen=stats_mode=diff"),
            "-map_metadata",
            "-1",
            "-update",
            "1",
            "palette.png",
        ]);
        self.execute(&mut p1, p, 0., 0.45)?;
        let mut p2 = self.base();
        source(&mut p2, self.i, p);
        p2.args([
            "-i",
            "palette.png",
            "-filter_complex",
            &format!(
                "[0:{}]{vf}[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle",
                self.i.video_index
            ),
            "-loop",
            "0",
            "-an",
            "-map_metadata",
            "-1",
            "-map_metadata:s",
            "-1",
            "-map_chapters",
            "-1",
            "-sn",
            "-dn",
        ])
        .arg(&self.partial);
        self.execute(&mut p2, p, 0.45, 1.)
    }
    fn remux(&mut self, p: &Plan) -> Result<u64> {
        let mut c = self.base();
        source(&mut c, self.i, p);
        maps(&mut c, self.i, p, false);
        c.args(["-c", "copy"]).args(CLEAN);
        finish(&mut c, p, &self.partial);
        self.execute(&mut c, p, 0., 1.)
    }
    fn hardware(&mut self, p: &Plan, h: Hardware, cuda: bool, b: f64) -> Result<u64> {
        let mut c = self.base();
        if cuda {
            c.args([
                "-hwaccel",
                "cuda",
                "-hwaccel_output_format",
                "cuda",
                "-display_rotation",
                "0",
            ]);
        } else {
            h.input(&mut c)?
        }
        source(&mut c, self.i, p);
        maps(&mut c, self.i, p, false);
        c.arg("-vf")
            .arg(video::filters(self.i, p, cuda, h.kind == "vaapi"))
            .args(CLEAN);
        if video::cuda_resident(self.i, cuda) {
            c.args(video::COLOR_OUT);
        }
        h.args(&mut c, p.codec, b, p.max_bytes > 0, p.duration);
        finish(&mut c, p, &self.partial);
        let bytes = self.execute(&mut c, p, 0., 1.)?;
        let made = self.tools.probe(&self.partial, self.job)?;
        ensure!(
            (made.duration - p.duration).abs() <= (p.duration * 0.03).max(1.),
            "Incomplete hardware encode"
        );
        Ok(bytes)
    }
    fn cpu(&mut self, p: &Plan, b: f64) -> Result<u64> {
        let i = self.i;
        let vf = video::filters(i, p, false, false);
        if video::is_single_pass(p.codec) {
            let mut c = self.base();
            source(&mut c, i, p);
            maps(&mut c, i, p, false);
            c.arg("-vf").arg(vf).args(CLEAN);
            video::cpu(&mut c, p.codec, b, 1);
            finish(&mut c, p, &self.partial);
            return self.execute(&mut c, p, 0., 1.);
        }
        let mut from = 0.;
        if !self.first_done {
            self.kept = worth_keeping(i, p, self.work);
            let mut c = self.base();
            source(&mut c, i, p);
            if self.kept {
                c.args([
                    "-filter_complex",
                    &format!("[0:{}]{vf},split=2[a][b]", i.video_index),
                    "-map",
                    "[a]",
                ]);
                from = 0.5;
            } else {
                c.args(["-map", &format!("0:{}", i.video_index), "-vf", &vf]);
                from = 0.35;
            }
            c.arg("-an").args(CLEAN);
            video::cpu(&mut c, p.codec, b, 1);
            c.args(["-f", "null", "-"]);
            if self.kept {
                c.args(["-map", "[b]"]);
                if let Some(idx) = i.audio_index.filter(|_| p.audio_bps > 0.) {
                    c.args([
                        "-map",
                        &format!("0:{idx}"),
                        "-c:a",
                        "pcm_s16le",
                        "-ac",
                        if p.mono_audio || p.audio_bps < 48000. {
                            "1"
                        } else {
                            "2"
                        },
                        "-ar",
                        "48000",
                    ]);
                } else {
                    c.arg("-an");
                }
                c.args(CLEAN).args([
                    "-c:v",
                    "libx264",
                    "-preset",
                    "ultrafast",
                    "-crf",
                    "8",
                    "-f",
                    "nut",
                    "small.nut",
                ]);
            }
            self.execute(&mut c, p, 0., from)?;
            self.first_done = true;
        }
        let mut c = self.base();
        if self.kept {
            c.args(["-i", "small.nut"]);
        } else {
            source(&mut c, i, p)
        }
        maps(&mut c, i, p, self.kept);
        if !self.kept {
            c.arg("-vf").arg(vf);
        }
        c.args(CLEAN);
        video::cpu(&mut c, p.codec, b, 2);
        finish(&mut c, p, &self.partial);
        self.execute(&mut c, p, from, 1.)
    }
}

pub fn encode<'a>(
    tools: impl Into<Option<&'a Tools>>,
    i: &Info,
    o: &Options,
    dir: &Path,
    job: &Job,
    mut hw: Option<Hardware>,
    mut progress: impl FnMut(Progress),
) -> Result<Output> {
    job.check()?;
    let tools = tools.into();
    let mut p = plan(i, o);
    ensure!(p.error.is_empty(), "{}", p.error);
    let own = workspace(dir)?;
    let partial = own.path().join(format!("video.{}", p.container));
    if p.copy && p.container == "mp4" {
        match crate::mp4::clean(i, &partial, p.max_bytes, job) {
            Ok(_) => {
                progress(Progress {
                    fraction: 1.,
                    attempt: 1,
                    speed: None,
                    left: None,
                });
                return publish(&partial, dir, i, p, job);
            }
            Err(e) if tools.is_none() => {
                job.check()?;
                return Err(e.context(NeedsTools));
            }
            Err(_) => job.check()?,
        }
    }
    #[cfg(windows)]
    if tools.is_none() && !p.copy && p.codec != "gif" {
        if let Err(e) = crate::mf::transcode(i, o, &mut p, &partial, job, &mut progress) {
            job.check()?;
            return Err(e.context(NeedsTools));
        }
        return publish(&partial, dir, i, p, job);
    }
    let tools = tools.context(NeedsTools)?;
    let mut run = Run {
        tools,
        i,
        job,
        work: own.path(),
        partial,
        progress: &mut progress,
        attempt: 1,
        began: Instant::now(),
        first_done: false,
        kept: false,
    };
    if p.copy {
        let bytes = run.remux(&p)?;
        if bytes <= p.max_bytes {
            return publish(&run.partial, dir, i, p, job);
        }
        p = plan(
            i,
            &Options {
                copy: false,
                ..o.clone()
            },
        );
        ensure!(p.error.is_empty(), "{}", p.error);
    }
    if p.codec == "gif" {
        p.gpu = None;
        p.cuda = false;
        let min_short = 120.min(i.dim().short());
        loop {
            job.check()?;
            run.began = Instant::now();
            let bytes = run.gif(&p)?;
            if p.max_bytes == 0 || bytes <= p.max_bytes {
                return publish(&run.partial, dir, i, p, job);
            }
            run.attempt += 1;
            if run.attempt > 5 {
                bail!(
                    "Could not fit this GIF under {:.2} MB. Trim the clip or pick a larger limit.",
                    p.max_bytes as f64 / 1e6
                );
            }
            let ratio = (p.max_bytes as f64 / bytes as f64).sqrt() * 0.92;
            let current_short = p.dim.short();
            if o.fps == "auto" && current_short <= 320 && p.fps > 8.1 {
                p.fps = (p.fps * 0.78).max(8.).floor();
            }
            let next_short = ((current_short as f64 * ratio).floor() as u32)
                .min(current_short.saturating_sub(16))
                .max(min_short);
            if next_short == current_short && p.fps <= 8.1 {
                bail!(
                    "Could not fit this GIF under {:.2} MB. Trim the clip or pick a larger limit.",
                    p.max_bytes as f64 / 1e6
                );
            }
            p.dim = i.size(next_short);
        }
    }
    if is_mono_safe(tools, i, &p) {
        reclaim_mono(i, &mut p);
    }
    if !o.gpu {
        hw = None
    }
    let mut cuda = hw.is_some_and(|h| h.kind == "nvenc") && video::cuda_fits(i);
    let ask = p.video_bps
        * if matches!(p.codec, "vp9" | "av1") {
            0.96
        } else {
            1.
        };
    // Apply the NVENC VBV startup allowance directly to `b` so that if Attempt 1
    // overshoots, `smaller_rate()` always scales strictly DOWN from the actual
    // rate that overshot (never jumping back up on Attempt 2 for short clips).
    let startup = |ask: f64, p: &Plan| ask * 0.985 * p.duration / (p.duration + 0.65);
    let mut b = if hw.is_some() && p.max_bytes > 0 {
        startup(ask, &p)
    } else {
        ask
    };
    let mut misses = 0;
    loop {
        job.check()?;
        run.began = Instant::now();
        let bytes = if let Some(h) = hw {
            match run.hardware(&p, h, cuda, b) {
                Ok(n) => {
                    p.gpu = Some(h.label);
                    p.cuda = cuda;
                    n
                }
                Err(_) => {
                    job.check()?;
                    if cuda {
                        cuda = false
                    } else {
                        hw = None
                    }
                    continue;
                }
            }
        } else {
            p.gpu = None;
            p.cuda = false;
            run.cpu(&p, b)?
        };
        if p.max_bytes == 0 || bytes <= p.max_bytes {
            // A simple clip can leave most of the limit unused after a downscale. The GPU
            // makes one more pass at the size it can afford; the first file stays as backup.
            if let Some((h, mut n)) = hw.zip(sharper(i, o, &p, bytes)) {
                run.attempt += 1;
                run.began = Instant::now();
                let rate = startup(n.video_bps, &n);
                let partial = run.partial.clone();
                if replace_if_fits(&partial, n.max_bytes, || run.hardware(&n, h, cuda, rate))? {
                    n.gpu = p.gpu;
                    n.cuda = p.cuda;
                    p = n;
                }
                job.check()?;
            }
            return publish(&run.partial, dir, i, p, job);
        }
        run.attempt += 1;
        misses += 1;
        // Give GPU up to 3 attempts (fast ~3-10s retries) before falling back
        // to multi-pass CPU (which can take minutes for libx265 on long 60fps clips).
        if hw.is_some() && misses == 3 {
            hw = None;
            b = ask;
            misses = 0;
            continue;
        }
        if misses == 3 {
            if let Some(side) = LADDER
                .into_iter()
                .find(|&s| o.res == "auto" && s < p.dim.short())
            {
                p.dim = i.size(side);
                run.first_done = false;
                run.kept = false;
                b = ask;
                misses = 0;
                continue;
            }
            bail!(
                "Could not get under {:.2} MB. Try a lower resolution.",
                p.max_bytes as f64 / 1e6
            )
        }
        b = smaller_rate_with_margin(&p, bytes, b, hw.is_some());
    }
}
/// Runs `make`, which writes a new `file`. Keeps the result if it fits, otherwise puts the
/// original file back. Returns whether the new file was kept.
pub fn replace_if_fits(
    file: &Path,
    limit: u64,
    make: impl FnOnce() -> Result<u64>,
) -> Result<bool> {
    let backup = file.with_extension("backup");
    fs::rename(file, &backup)?;
    if make().is_ok_and(|bytes| bytes <= limit) {
        return Ok(true);
    }
    let _ = fs::remove_file(file);
    fs::rename(&backup, file)?;
    Ok(false)
}
pub fn smaller_rate(p: &Plan, bytes: u64, b: f64) -> f64 {
    smaller_rate_with_margin(p, bytes, b, false)
}
fn smaller_rate_with_margin(p: &Plan, bytes: u64, b: f64, gpu: bool) -> f64 {
    let fixed = p.audio_bps * p.duration / 8. + p.overhead;
    let share = (p.max_bytes as f64 - fixed) / (bytes as f64 - fixed).max(1.);
    // Single-pass GPU VBR varies by ~2-4% around target bitrate; use a 5% safety
    // margin on GPU retries so near-cap misses fit decisively on Attempt 2.
    let (mult, cap) = if gpu { (0.95, 0.94) } else { (0.98, 0.97) };
    (b * (share * mult).min(cap)).max(20e3)
}
pub fn output_dir(file: &Path) -> Result<PathBuf> {
    if let Some(parent) = file.parent() {
        if workspace(parent).is_ok() {
            return Ok(parent.into());
        }
    }
    let downloads =
        dirs::download_dir().context("Cannot write next to the video or find Downloads")?;
    fs::create_dir_all(&downloads)?;
    Ok(downloads)
}
