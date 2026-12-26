use crate::{
    plan::{Info, Plan},
    process::Job,
    setup::{command, Tools},
};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{process::Command, time::Duration};

const TAG: &str = "setparams=range=tv:color_primaries=bt709:color_trc=bt709:colorspace=bt709";
pub fn cuda_fits(i: &Info) -> bool {
    !i.interlaced
        && !i.full_range
        && !i.mirrored
        && i.turn % 90 == 0
        && (i.hdr || i.matrix == "bt709")
        && match i.codec.as_str() {
            "h264" => i.pix_fmt == "yuv420p",
            "hevc" | "vp9" | "av1" => matches!(i.pix_fmt.as_str(), "yuv420p" | "yuv420p10le"),
            _ => false,
        }
}
pub fn filters(i: &Info, p: &Plan, cuda: bool, vaapi: bool) -> String {
    let mut f: Vec<String> = Vec::new();
    if i.interlaced {
        f.push("yadif=deint=interlaced".into())
    }
    if p.fps < i.fps - 0.01 {
        f.push(format!("fps={}", p.fps))
    }
    let (mut w, mut h) = (p.dim.width, p.dim.height);
    if cuda {
        if i.turn % 180 != 0 {
            std::mem::swap(&mut w, &mut h)
        }
        let deep = if i.hdr { "p010le" } else { "nv12" };
        f.push(format!(
            "scale_cuda=w={w}:h={h}:interp_algo=lanczos:format={deep},setsar=1"
        ));
        if i.turn != 0 || i.hdr {
            f.push(format!("hwdownload,format={deep}"));
            if i.turn != 0 {
                f.push(
                    match i.turn {
                        90 => "transpose=clock",
                        180 => "hflip,vflip",
                        _ => "transpose=cclock",
                    }
                    .into(),
                )
            }
        }
    } else {
        let mut scale = format!("scale={w}:{h}:flags=lanczos");
        if !i.hdr {
            if !i.matrix.is_empty() {
                scale.push_str(&format!(":in_color_matrix={}", i.matrix))
            }
            scale.push_str(":out_color_matrix=bt709:out_range=tv");
        }
        f.push(scale);
        f.push("setsar=1".into());
    }
    if i.hdr {
        f.push(format!("zscale=tin={}:pin=bt2020:min=bt2020nc:rin=tv:t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv",i.transfer))
    }
    if !cuda || i.turn != 0 || i.hdr {
        f.push("format=yuv420p".into())
    }
    f.push(TAG.into());
    if vaapi {
        f.push("format=nv12,hwupload".into())
    }
    f.join(",")
}
pub fn gif_filters(i: &Info, p: &Plan) -> String {
    let mut f: Vec<String> = Vec::new();
    if i.interlaced {
        f.push("yadif=deint=interlaced".into())
    }
    f.push(format!("fps={}", p.fps));
    let (w, h) = (p.dim.width, p.dim.height);
    let mut scale = format!("scale={w}:{h}:flags=lanczos");
    if !i.hdr {
        if !i.matrix.is_empty() {
            scale.push_str(&format!(":in_color_matrix={}", i.matrix))
        }
        scale.push_str(":out_color_matrix=bt709:out_range=tv");
    }
    f.push(scale);
    f.push("setsar=1".into());
    if i.hdr {
        f.push(format!("zscale=tin={}:pin=bt2020:min=bt2020nc:rin=tv:t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv", i.transfer))
    }
    f.join(",")
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
pub struct Hardware {
    pub kind: &'static str,
    pub label: &'static str,
    pub extra: bool,
}
pub fn candidates(os: &str) -> Vec<Hardware> {
    let h = |kind, label, extra| Hardware { kind, label, extra };
    let nv = [h("nvenc", "NVIDIA", true), h("nvenc", "NVIDIA", false)];
    match os {
        "windows" => vec![
            nv[0],
            nv[1],
            h("qsv", "Intel", false),
            h("amf", "AMD", false),
        ],
        "macos" => vec![h("videotoolbox", "Apple", false)],
        "linux" => vec![nv[0], nv[1], h("vaapi", "VAAPI", false)],
        _ => vec![],
    }
}
impl Hardware {
    pub fn input(self, c: &mut Command) -> Result<()> {
        if self.kind == "vaapi" {
            let node = std::fs::read_dir("/dev/dri")?
                .flatten()
                .map(|f| f.path())
                .filter(|p| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .starts_with("renderD")
                })
                .min()
                .context("No VAAPI device")?;
            c.arg("-vaapi_device").arg(node);
        }
        Ok(())
    }
    pub fn args(self, c: &mut Command, codec: &str, b: f64) {
        let family = if codec == "h265" { "hevc" } else { "h264" };
        c.args([
            "-c:v",
            &format!("{family}_{}", self.kind),
            "-b:v",
            &(b as u64).to_string(),
        ]);
        match self.kind {
            "nvenc" => {
                c.args([
                    "-preset",
                    "p5",
                    "-rc",
                    "vbr",
                    "-multipass",
                    "fullres",
                    "-spatial-aq",
                    "1",
                ]);
                if self.extra {
                    c.args(["-temporal-aq", "1", "-rc-lookahead", "32"]);
                }
            }
            "qsv" => {
                c.args(["-preset", "slow"]);
            }
            "amf" => {
                c.args([
                    "-usage",
                    "transcoding",
                    "-quality",
                    "quality",
                    "-rc",
                    "vbr_peak",
                ]);
            }
            "videotoolbox" => {
                c.args(["-profile:v", "main", "-realtime", "0"]);
                return;
            }
            _ => {}
        };
        cap(c, b, 1.5);
    }
    fn test(self, tools: &Tools, codec: &str, job: &Job) -> Result<()> {
        let mut c = command(&tools.ffmpeg);
        c.args(["-hide_banner", "-nostdin", "-v", "error"]);
        self.input(&mut c)?;
        c.args([
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=30:d=0.4",
            "-vf",
            if self.kind == "vaapi" {
                "format=yuv420p,format=nv12,hwupload"
            } else {
                "format=yuv420p"
            },
        ]);
        self.args(&mut c, codec, 1e6);
        job.run(
            c.args(["-f", "null", "-"]),
            Some(Duration::from_secs(15)),
            |_| {},
        )?;
        Ok(())
    }
}
pub fn detect(tools: &Tools, codec: &str, job: &Job) -> Option<Hardware> {
    if !matches!(codec, "h264" | "h265") {
        return None;
    }
    candidates(std::env::consts::OS)
        .into_iter()
        .find(|h| !job.cancelled() && h.test(tools, codec, job).is_ok())
}
fn cap(c: &mut Command, b: f64, factor: f64) {
    c.args([
        "-maxrate",
        &((b * factor) as u64).to_string(),
        "-bufsize",
        &((b * 2.) as u64).to_string(),
    ]);
}
pub fn cpu(c: &mut Command, codec: &str, b: f64, pass: u8) {
    let rate = (b as u64).to_string();
    match codec {
        "h265" => {
            c.args([
                "-c:v",
                "libx265",
                "-preset",
                "medium",
                "-b:v",
                &rate,
                "-x265-params",
                &format!("pass={pass}:stats=x265.log:log-level=error"),
            ]);
            return;
        }
        "av1" => {
            c.args([
                "-c:v",
                "libaom-av1",
                "-cpu-used",
                "6",
                "-row-mt",
                "1",
                "-tiles",
                "2x2",
            ]);
        }
        "vp9" => {
            c.args([
                "-c:v",
                "libvpx-vp9",
                "-deadline",
                "good",
                "-cpu-used",
                "3",
                "-row-mt",
                "1",
                "-tile-columns",
                "2",
            ]);
        }
        _ => {
            c.args([
                "-c:v",
                "libx264",
                "-preset",
                "faster",
                "-profile:v",
                "high",
                "-aq-mode",
                "3",
                "-aq-strength",
                "0.9",
            ]);
            cap(c, b, 1.35);
        }
    }
    c.args([
        "-b:v",
        &rate,
        "-pass",
        &pass.to_string(),
        "-passlogfile",
        "pass",
    ]);
}
