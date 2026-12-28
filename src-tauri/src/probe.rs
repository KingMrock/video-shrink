use crate::{
    plan::Info,
    process::Job,
    setup::{command, Tools},
};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::{fs, path::Path, time::Duration};
fn num(v: &Value) -> f64 {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|x| x.is_finite())
        .unwrap_or_default()
}
fn ratio(v: &Value) -> Option<f64> {
    let (a, b) = v.as_str()?.split_once([':', '/'])?;
    let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
    (a > 0. && b > 0. && (a / b).is_finite()).then_some(a / b)
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
pub fn parse(path: &Path, bytes: u64, data: &Value) -> Result<Info> {
    let streams = data["streams"].as_array().context("No video streams")?;
    let v = streams
        .iter()
        .find(|s| s["codec_type"] == "video" && num(&s["disposition"]["attached_pic"]) == 0.)
        .context("This file has no video in it.")?;
    let a = streams.iter().find(|s| s["codec_type"] == "audio");
    let mut duration = num(&data["format"]["duration"]);
    if duration <= 0. {
        duration = num(&v["duration"])
    }
    ensure!(duration > 0., "The video length could not be read.");
    let display = v["side_data_list"]
        .as_array()
        .and_then(|list| list.iter().find(|d| d.get("rotation").is_some()))
        .unwrap_or(&Value::Null);
    let rotation = num(&display["rotation"]).round() as i32;
    let matrix_rows: Vec<(f64, f64)> = text(&display["displaymatrix"])
        .lines()
        .filter_map(|s| {
            let mut row = s.split_once(':')?.1.split_whitespace();
            Some((row.next()?.parse().ok()?, row.next()?.parse().ok()?))
        })
        .collect();
    let mirrored = matches!(&matrix_rows[..],[(a,b),(c,d),..] if a*d-b*c<0.);
    let mut width =
        (num(&v["width"]) * ratio(&v["sample_aspect_ratio"]).unwrap_or(1.)).round() as u32;
    let mut height = num(&v["height"]) as u32;
    ensure!(width > 0 && height > 0, "Invalid video dimensions");
    if rotation.rem_euclid(180) == 90 {
        std::mem::swap(&mut width, &mut height)
    }
    let total = bytes as f64 * 8. / duration;
    let audio_bps = a
        .map(|s| {
            let b = num(&s["bit_rate"]);
            if b > 0. {
                b
            } else {
                128e3_f64.min(total / 4.)
            }
        })
        .unwrap_or_default();
    let bps = num(&v["bit_rate"]);
    let pix = text(&v["pix_fmt"]);
    let matrix = if [
        "gbr", "rgb", "bgr", "pal", "x2rgb", "argb", "abgr", "0rgb", "0bgr",
    ]
    .iter()
    .any(|s| pix.starts_with(s))
    {
        ""
    } else {
        match text(&v["color_space"]) {
            "smpte170m" | "bt470bg" => "bt601",
            "bt2020nc" => "bt2020",
            known @ ("bt709" | "fcc" | "smpte240m") => known,
            _ if num(&v["width"]) >= 1280. || height > 576 => "bt709",
            _ => "bt601",
        }
    };
    let transfer = text(&v["color_transfer"]);
    Ok(Info {
        file: path.into(),
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
        bytes,
        duration,
        width,
        height,
        fps: ratio(&v["avg_frame_rate"])
            .or_else(|| ratio(&v["r_frame_rate"]))
            .unwrap_or(30.),
        codec: text(&v["codec_name"]).into(),
        video_index: v["index"].as_u64().unwrap_or_default(),
        video_bps: 1000_f64.max(if bps > 0. { bps } else { total - audio_bps }),
        audio_index: a.and_then(|s| s["index"].as_u64()),
        single_channel: a.is_some_and(|s| s["channels"].as_u64() == Some(1)),
        native_video_start: None,
        audio_bps,
        hdr: matches!(transfer, "smpte2084" | "arib-std-b67"),
        transfer: transfer.into(),
        pix_fmt: pix.into(),
        matrix: matrix.into(),
        audio_codec: a.map(|s| text(&s["codec_name"])).unwrap_or_default().into(),
        full_range: v["color_range"] == "pc" || pix.starts_with("yuvj"),
        turn: (-rotation.rem_euclid(360)).rem_euclid(360),
        mirrored,
        interlaced: matches!(text(&v["field_order"]), "tt" | "bb" | "tb" | "bt"),
    })
}
impl Tools {
    pub fn probe(&self, path: &Path, job: &Job) -> Result<Info> {
        let path = std::path::absolute(path)?;
        ensure!(path.is_file(), "Choose a local video file.");
        let data = job
            .run(
                command(&self.ffprobe)
                    .args([
                        "-v",
                        "error",
                        "-protocol_whitelist",
                        "file,pipe",
                        "-show_format",
                        "-show_streams",
                        "-of",
                        "json",
                    ])
                    .arg(&path),
                Some(Duration::from_secs(60)),
                |_| {},
            )
            .context("This file could not be read as a video.")?;
        parse(
            &path,
            fs::metadata(&path)?.len(),
            &serde_json::from_slice(&data)?,
        )
    }
    pub fn thumbnail(&self, i: &Info, job: &Job) -> Result<String> {
        let jpeg = job.run(
            command(&self.ffmpeg)
                .args([
                    "-v",
                    "error",
                    "-ss",
                    &(i.duration * 0.15).to_string(),
                    "-protocol_whitelist",
                    "file,pipe",
                    "-i",
                ])
                .arg(&i.file)
                .args([
                    "-map",
                    &format!("0:{}", i.video_index),
                    "-frames:v",
                    "1",
                    "-vf",
                    "scale=240:-2",
                    "-f",
                    "image2pipe",
                    "-c:v",
                    "mjpeg",
                    "-",
                ]),
            Some(Duration::from_secs(30)),
            |_| {},
        )?;
        Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)))
    }
}
