use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const LADDER: [u32; 9] = [2160, 1440, 1080, 900, 720, 540, 480, 360, 240];
pub const GIF_LADDER: [u32; 8] = [720, 640, 540, 480, 360, 270, 240, 180];
const FILL: f64 = 0.985;
const MIN_VIDEO: f64 = 50_000.;
const HALVE_FPS_BELOW: f64 = 0.032;
const GIF_BYTES_PER_PIXEL_FRAME: f64 = 0.16;
/// A finished encode below this share of the limit could not spend its bitrate.
const UNDERFILLED: f64 = 0.65;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub file: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub codec: String,
    pub video_index: u64,
    pub video_bps: f64,
    pub audio_index: Option<u64>,
    #[serde(skip)]
    pub single_channel: bool,
    #[serde(skip)]
    pub native_video_start: Option<f64>,
    pub audio_bps: f64,
    pub hdr: bool,
    pub transfer: String,
    pub pix_fmt: String,
    pub matrix: String,
    pub audio_codec: String,
    pub full_range: bool,
    pub turn: i32,
    pub mirrored: bool,
    pub interlaced: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    pub mode: String,
    pub target_bytes: Option<f64>,
    pub res: String,
    pub fps: String,
    pub codec: String,
    pub container: String,
    pub audio: String,
    pub gpu: bool,
    pub quality: String,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub copy: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mode: "size".into(),
            target_bytes: Some(10_000_000.),
            res: "auto".into(),
            fps: "auto".into(),
            codec: "h264".into(),
            container: "mp4".into(),
            audio: "auto".into(),
            gpu: false,
            quality: "medium".into(),
            start: None,
            end: None,
            copy: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq)]
pub struct Dim {
    pub width: u32,
    pub height: u32,
}
impl Dim {
    pub fn short(self) -> u32 {
        self.width.min(self.height)
    }
    pub fn pixels(self) -> f64 {
        self.width as f64 * self.height as f64
    }
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub codec: &'static str,
    pub container: &'static str,
    pub containers: &'static [&'static str],
    pub fps: f64,
    pub start: f64,
    pub duration: f64,
    pub trimmed: bool,
    pub overhead: f64,
    pub warning: &'static str,
    pub error: &'static str,
    pub target_bytes: u64,
    pub fits_already: bool,
    pub copy: bool,
    pub dim: Dim,
    pub max_bytes: u64,
    pub estimate: f64,
    pub look: &'static str,
    pub video_bps: f64,
    pub audio_bps: f64,
    pub gpu: Option<&'static str>,
    pub cuda: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_backend: Option<&'static str>,
    pub mono_audio: bool,
}
impl Info {
    pub fn dim(&self) -> Dim {
        Dim {
            width: self.width,
            height: self.height,
        }
    }
    pub fn size(&self, side: u32) -> Dim {
        let k = (side as f64 / self.dim().short() as f64).min(1.);
        let even = |v: u32| ((v as f64 * k / 2.).round() * 2.).max(2.) as u32;
        Dim {
            width: even(self.width),
            height: even(self.height),
        }
    }
    fn source_scale(&self, dim: Dim, fps: f64, codec: &str) -> f64 {
        self.video_bps
            * (dim.pixels() / self.dim().pixels()).powf(0.75)
            * (fps / self.fps).powf(0.6)
            * eff(codec)
            / eff(&self.codec)
    }
    fn comfort(&self, dim: Dim, fps: f64, codec: &str) -> f64 {
        let typical = 4.5e6
            * (dim.pixels() / (1920. * 1080.)).powf(0.75)
            * (fps / 30.).powf(0.6)
            * eff(codec);
        typical.min(0.7 * self.source_scale(dim, fps, codec))
    }
    fn compatible(&self, o: &Options, codec: &str) -> bool {
        (codec == "h264" && self.codec == "h264" || codec == "h265" && self.codec == "hevc")
            && o.audio != "none"
            && matches!(o.res.as_str(), "auto" | "source")
            && o.fps.parse::<f64>().unwrap_or_default() <= 0.
            && matches!(o.container.as_str(), "mp4" | "")
            && matches!(self.pix_fmt.as_str(), "yuv420p" | "yuvj420p")
            && !self.hdr
            && matches!(
                self.audio_codec.as_str(),
                "" | "aac" | "mp3" | "ac3" | "eac3" | "opus"
            )
    }
}
fn eff(codec: &str) -> f64 {
    match codec {
        "h265" | "hevc" => 0.65,
        "av1" => 0.55,
        "vp9" => 0.68,
        _ => 1.,
    }
}
pub fn plan(i: &Info, o: &Options) -> Plan {
    plan_for(i, o, 1.)
}
/// Plans again after a downscaled encode left much of the limit unused, which means the
/// clip is far simpler than its pixel count suggests (screen recordings, slides). Returns
/// a plan only when the measured bitrate leaves room for more pixels or more frames.
pub fn sharper(i: &Info, o: &Options, p: &Plan, bytes: u64) -> Option<Plan> {
    if p.max_bytes == 0 || p.copy || bytes as f64 >= UNDERFILLED * p.max_bytes as f64 {
        return None;
    }
    let fixed = p.audio_bps * p.duration / 8. + p.overhead;
    let spent = (bytes as f64 - fixed).max(1.) * 8. / p.duration;
    let need = (spent / i.comfort(p.dim, p.fps, p.codec)).min(1.);
    let mut n = plan_for(i, o, need);
    if p.mono_audio {
        reclaim_mono(i, &mut n);
    }
    let gains = n.dim.pixels() > p.dim.pixels() || n.fps > p.fps + 0.01;
    let loses = n.dim.pixels() < p.dim.pixels() || n.fps < p.fps - 0.01;
    (n.error.is_empty() && !n.copy && gains && !loses).then_some(n)
}
/// `need` scales the typical bitrate for a size and frame rate to this clip's measured one.
fn plan_for(i: &Info, o: &Options, need: f64) -> Plan {
    let is_gif = o.mode == "gif";
    let (codec, containers): (&'static str, &'static [&'static str]) = if is_gif {
        ("gif", &["gif"])
    } else {
        match o.codec.as_str() {
            "h265" => ("h265", &["mp4", "mov", "mkv"]),
            "av1" => ("av1", &["mp4", "webm", "mkv"]),
            "vp9" => ("vp9", &["webm", "mp4", "mkv"]),
            _ => ("h264", &["mp4", "mov", "mkv"]),
        }
    };
    let container = containers
        .iter()
        .copied()
        .find(|&c| c == o.container)
        .unwrap_or(containers[0]);
    let short = i.dim().short();
    let side = o.res.parse().ok().filter(|v| *v > 0).unwrap_or(short);
    let has_audio = !is_gif && i.audio_index.is_some() && o.audio != "none";
    let audio = |budget: f64| {
        if has_audio {
            (0.09 * budget)
                .clamp(48e3, 128e3)
                .min(0.15 * budget)
                .min(i.audio_bps)
                .max(24e3)
        } else {
            0.
        }
    };
    let start = o.start.unwrap_or_default().max(0.);
    let duration = o
        .end
        .filter(|t| *t != 0.)
        .unwrap_or(i.duration)
        .min(i.duration)
        - start;
    let fps = o
        .fps
        .parse()
        .ok()
        .filter(|n| *n > 0.)
        .unwrap_or(i.fps)
        .min(i.fps);
    let overhead = |rate: f64| 6000. + duration * (rate * 14. + if has_audio { 470. } else { 0. });
    let mut p = Plan {
        codec,
        container,
        containers,
        fps,
        start,
        duration,
        trimmed: duration < i.duration - 0.01,
        overhead: if is_gif { 0. } else { overhead(fps) },
        dim: i.size(side),
        ..Default::default()
    };
    if duration < 0.1 {
        p.error = "The end of the clip must come after its start.";
        return p;
    }
    if is_gif {
        p.target_bytes = o.target_bytes.unwrap_or_default() as u64;
        if p.target_bytes == 0 {
            p.error = "Enter a target size.";
            return p;
        }
        p.max_bytes = p.target_bytes;
        let bytes_per_sec = p.max_bytes as f64 / duration;
        if o.fps == "auto" {
            let ideal: f64 = if bytes_per_sec >= 600_000. {
                15.
            } else if bytes_per_sec >= 250_000. {
                12.
            } else {
                10.
            };
            p.fps = ideal.min(i.fps);
        } else {
            p.fps = p.fps.min(30.);
        }
        let gif_est = |d: Dim, rate: f64| d.pixels() * rate * duration * GIF_BYTES_PER_PIXEL_FRAME;
        if o.res == "auto" {
            let mut chosen = i.size(GIF_LADDER[GIF_LADDER.len() - 1].min(short));
            for s in GIF_LADDER.into_iter().filter(|&s| s <= short) {
                let cand = i.size(s);
                if gif_est(cand, p.fps) <= p.max_bytes as f64 * 0.92 {
                    chosen = cand;
                    break;
                }
            }
            if short < GIF_LADDER[GIF_LADDER.len() - 1] {
                chosen = i.dim();
            }
            p.dim = chosen;
        }
        p.estimate = gif_est(p.dim, p.fps).min(p.max_bytes as f64 * 0.96);
        p.look = if p.dim.short() >= 480 {
            "good"
        } else if p.dim.short() >= 360 {
            "ok"
        } else if p.dim.short() >= 240 {
            "soft"
        } else {
            "blocky"
        };
        if duration > 30. {
            p.warning = "Long GIFs need lower resolution. Trim under Options for sharper results.";
        }
        return p;
    }
    if o.mode == "size" {
        p.target_bytes = o.target_bytes.unwrap_or_default() as u64;
        if p.target_bytes == 0 {
            p.error = "Enter a target size.";
            return p;
        }
        p.fits_already = !p.trimmed && i.bytes <= p.target_bytes;
        if p.fits_already
            && start == 0.
            && duration == i.duration
            && o.copy
            && i.compatible(o, codec)
        {
            return Plan {
                copy: true,
                dim: i.dim(),
                // Changing containers can add a little overhead. Keep the
                // original packets whenever the clean file fits the cap.
                max_bytes: p.target_bytes,
                estimate: i.bytes as f64,
                look: "good",
                video_bps: i.video_bps,
                audio_bps: i.audio_bps,
                ..p
            };
        }
        p.max_bytes = p.target_bytes.min(i.bytes);
        let fit = |rate: f64| {
            let budget = (p.max_bytes as f64 * FILL - overhead(rate)) * 8. / duration;
            let a = audio(budget);
            let room = budget - a;
            let mut dim = i.size(side);
            if o.res == "auto" {
                for s in std::iter::once(short).chain(LADDER.into_iter().filter(|&s| s < short)) {
                    dim = i.size(s);
                    let floor = if s > 1080 {
                        0.85
                    } else if s > 720 && rate >= 48. {
                        if i.source_scale(dim, rate, codec) > 60e6 {
                            0.75
                        } else {
                            0.55
                        }
                    } else {
                        0.44
                    };
                    if i.comfort(dim, rate, codec) * need * floor <= room {
                        break;
                    }
                }
            }
            (dim, a, room)
        };
        let (mut dim, mut a, mut room) = fit(fps);
        if o.res == "auto"
            && o.fps == "auto"
            && i.fps >= 50.
            && (dim.short() < 540.min(short)
                || (dim.short() < 720.min(short)
                    && room / (dim.pixels() * fps * eff(codec)) < HALVE_FPS_BELOW * need))
        {
            p.fps = i.fps / 2.;
            (dim, a, room) = fit(p.fps);
        }
        if room < MIN_VIDEO {
            p.error = if p.fits_already {
                "This video is already under the limit and cannot go much smaller."
            } else {
                "This video is too long for that size. Pick a bigger target or a shorter clip."
            };
            return p;
        }
        p.dim = dim;
        p.audio_bps = a;
        p.overhead = overhead(p.fps);
        p.video_bps = room.min(i.source_scale(dim, p.fps, codec).max(MIN_VIDEO));
    } else {
        let quality = match o.quality.as_str() {
            "high" => 1.4,
            "low" => 0.55,
            _ => 1.,
        };
        p.video_bps = MIN_VIDEO.max(i.comfort(p.dim, fps, codec) * quality);
        p.audio_bps = audio(if o.quality == "low" { 700e3 } else { 2e6 });
    }
    p.estimate = (p.video_bps + p.audio_bps) * duration / 8. + p.overhead;
    let ratio = p.video_bps / i.comfort(p.dim, p.fps, codec);
    p.look = if ratio >= 0.9 {
        "good"
    } else if ratio >= 0.55 {
        "ok"
    } else if ratio >= 0.3 {
        "soft"
    } else {
        "blocky"
    };
    if !p.fits_already && p.estimate >= i.bytes as f64 {
        p.warning = "This would not make the file smaller. Lower the resolution or quality."
    }
    p
}
pub fn reclaim_mono(i: &Info, p: &mut Plan) {
    p.mono_audio = p.audio_bps > 0.;
    if p.audio_bps <= 64e3 || p.max_bytes == 0 || p.duration <= 0. {
        return;
    }
    let mono_rate = if p.video_bps + p.audio_bps < 500e3 {
        48e3
    } else {
        64e3
    };
    let saved = (p.audio_bps - mono_rate).max(0.);
    if saved > 0. {
        p.audio_bps = mono_rate;
        p.video_bps = (p.video_bps + saved)
            .min(i.source_scale(p.dim, p.fps, p.codec).max(MIN_VIDEO));
        p.estimate = (p.video_bps + p.audio_bps) * p.duration / 8. + p.overhead;
    }
}
