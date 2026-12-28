//! Narrow, non-fragmented ISO BMFF path. Rebuild only playback boxes. Never
//! blindly copy a second track, a data reference, padding, or an unknown atom.
use crate::{plan::Info, process::Job};
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

type Id = [u8; 4];
const UNSUPPORTED: &str = "This MP4 layout needs FFmpeg";
const MAX_MOOV: u64 = 32 << 20;
fn read<const N: usize>(data: &[u8], at: usize) -> Result<[u8; N]> {
    Ok(data.get(at..at + N).context(UNSUPPORTED)?.try_into()?)
}
fn u32_at(data: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(read(data, at)?))
}
fn number(data: &[u8], at: usize, wide: bool) -> Result<u64> {
    Ok(if wide {
        u64::from_be_bytes(read(data, at)?)
    } else {
        u32_at(data, at)? as u64
    })
}
fn header(bytes: &[u8], left: u64) -> Result<(Id, u64, usize)> {
    let (size, head) = match u32_at(bytes, 0)? {
        0 => (left, 8),
        1 => (number(bytes, 8, true)?, 16),
        n => (n as u64, 8),
    };
    ensure!((head as u64..=left).contains(&size), UNSUPPORTED);
    Ok((read(bytes, 4)?, size, head))
}
fn discard(id: &Id) -> bool {
    matches!(
        id,
        b"udta"
            | b"meta"
            | b"uuid"
            | b"free"
            | b"skip"
            | b"wide"
            | b"ilst"
            | b"XMP_"
            | b"\xa9xyz"
            | b"loci"
    )
}
struct Boxes<'a>(Vec<(Id, &'a [u8])>);
impl<'a> Boxes<'a> {
    fn parse(mut buf: &'a [u8], allowed: &[&Id]) -> Result<Self> {
        let mut out = vec![];
        while !buf.is_empty() {
            let (id, size, head) = header(buf, buf.len() as u64)?;
            let (atom, rest) = buf.split_at(size as usize);
            buf = rest;
            if discard(&id) {
                continue;
            }
            ensure!(allowed.contains(&&id) && out.len() < 64, UNSUPPORTED);
            ensure!(
                &id == b"trak" || !out.iter().any(|(k, _)| *k == id),
                UNSUPPORTED
            );
            out.push((id, &atom[head..]));
        }
        Ok(Self(out))
    }
    fn find(&self, id: &Id) -> Option<&'a [u8]> {
        self.0.iter().find(|(k, _)| k == id).map(|p| p.1)
    }
    fn get(&self, id: &Id) -> Result<&'a [u8]> {
        self.find(id).context(UNSUPPORTED)
    }
}
fn begin(out: &mut Vec<u8>, id: &Id) -> usize {
    let pos = out.len();
    out.extend([0; 4]);
    out.extend(id);
    pos
}
fn finish(out: &mut [u8], pos: usize) {
    let len = (out.len() - pos) as u32;
    out[pos..pos + 4].copy_from_slice(&len.to_be_bytes());
}
fn atom(out: &mut Vec<u8>, id: &Id, body: &[u8]) {
    let pos = begin(out, id);
    out.extend(body);
    finish(out, pos);
}
fn dated_header(out: &mut Vec<u8>, id: &Id, body: &[u8]) -> Result<f64> {
    let wide = *body.first().context(UNSUPPORTED)? == 1;
    let skip = if wide { 8 } else { 0 };
    let len = match id {
        b"mvhd" => 100,
        b"mdhd" => 24,
        _ => 84,
    };
    ensure!(
        body[0] <= 1 && body.len() == len + skip + skip / 2,
        UNSUPPORTED
    );
    let mut clean = body.to_vec();
    clean[4..12 + skip].fill(0);
    atom(out, id, &clean);
    if id == b"tkhd" {
        return Ok(0.);
    }
    let scale = u32_at(body, 12 + skip)?;
    let duration = number(body, 16 + skip, wide)?;
    ensure!(duration > 0 && scale > 0, UNSUPPORTED);
    Ok(duration as f64 / scale as f64)
}
fn description(out: &mut Vec<u8>, data: &[u8], video: bool, info: &mut Info) -> Result<()> {
    ensure!(u32_at(data, 4)? == 1, UNSUPPORTED);
    let entries = Boxes::parse(&data[8..], &[b"avc1", b"hvc1", b"hev1", b"mp4a"])?;
    let [(id, sample)] = entries.0.as_slice() else {
        bail!(UNSUPPORTED)
    };
    ensure!(
        read::<2>(sample, 6)? == [0, 1] && video == (id != b"mp4a"),
        UNSUPPORTED
    );
    let sd = begin(out, b"stsd");
    out.extend(&data[..8]);
    let entry = begin(out, id);
    if video {
        let mut head = read::<78>(sample, 0)?;
        head[42..74].fill(0); // QuickTime compressor name
        info.width = u16::from_be_bytes(read(&head, 24)?) as u32;
        info.height = u16::from_be_bytes(read(&head, 26)?) as u32;
        ensure!(info.width > 0 && info.height > 0, UNSUPPORTED);
        out.extend(head);
        let children = Boxes::parse(
            &sample[78..],
            &[b"avcC", b"hvcC", b"colr", b"pasp", b"btrt", b"fiel"],
        )?;
        let h264 = id == b"avc1";
        let cfg = if h264 { b"avcC" } else { b"hvcC" };
        let config = children.get(cfg)?;
        // Restrict the fast path to ordinary SDR 4:2:0 profiles.
        ensure!(config.first() == Some(&1), UNSUPPORTED);
        if h264 {
            ensure!(
                config.len() >= 7 && matches!(config[1], 66 | 77 | 88 | 100),
                UNSUPPORTED
            );
        } else {
            ensure!(
                config.len() >= 23
                    && config[16] & 3 == 1
                    && config[17] & 7 == 0
                    && config[18] & 7 == 0,
                UNSUPPORTED
            );
        }
        info.codec = if h264 { "h264" } else { "hevc" }.into();
        info.pix_fmt = "yuv420p".into();
        atom(out, cfg, config);
        if let Some(c) = children.find(b"colr") {
            ensure!(
                matches!(&read::<4>(c, 0)?, b"nclx" | b"nclc") && matches!(c.len(), 10 | 11),
                UNSUPPORTED
            );
            ensure!(
                !matches!(u16::from_be_bytes(read(c, 6)?), 16 | 18)
                    && u16::from_be_bytes(read(c, 4)?) != 9,
                UNSUPPORTED
            );
            info.full_range = c.len() == 11 && c[10] & 128 != 0;
            atom(out, b"colr", c);
        }
        if let Some(p) = children.find(b"pasp") {
            ensure!(p.len() == 8 && u32_at(p, 0)? == u32_at(p, 4)?, UNSUPPORTED);
        }
        if let Some(f) = children.find(b"fiel") {
            ensure!(f.len() == 2 && f[0] == 1, UNSUPPORTED);
        }
    } else {
        // QuickTime stores the AAC descriptor in a version-1 'wave' wrapper.
        let mut head = read::<28>(sample, 0)?;
        let skip = match u16::from_be_bytes(read(&head, 8)?) {
            0 => 28,
            1 => 44,
            _ => bail!(UNSUPPORTED),
        };
        head[8..16].fill(0);
        head[20..24].fill(0);
        out.extend(head);
        let children = Boxes::parse(
            sample.get(skip..).context(UNSUPPORTED)?,
            &[b"esds", b"wave", b"btrt", b"chan"],
        )?;
        let esds = if let Some(w) = children.find(b"wave") {
            Boxes::parse(w, &[b"frma", b"mp4a", b"esds", &[0; 4]])?.get(b"esds")?
        } else {
            children.get(b"esds")?
        };
        ensure!(
            (12..=256).contains(&esds.len()) && esds[4] == 3,
            UNSUPPORTED
        );
        atom(out, b"esds", esds);
        info.audio_codec = "aac".into();
    }
    finish(out, entry);
    finish(out, sd);
    Ok(())
}
fn table(data: &[u8], stride: usize) -> Result<usize> {
    let count = u32_at(data, 4)? as usize;
    ensure!(count > 0 && data.len() == 8 + count * stride, UNSUPPORTED);
    Ok(count)
}

struct Movie {
    info: Info,
    simple_edits: bool,
    audio_priming: f64,
    prefix: Vec<u8>,
    chunks: Vec<(u64, u64)>,
    offsets: Vec<(usize, usize)>,
    start: u64,
    length: u64,
}

impl Movie {
    // All samples must belong to local AV chunks. In particular we cannot
    // preserve a whole mdat after dropping a timed GPS track or hidden padding.
    fn samples(&mut self, boxes: &Boxes, video: bool, duration: f64) -> Result<()> {
        let out = &mut self.prefix;
        let pos = begin(out, b"stbl");
        description(out, boxes.get(b"stsd")?, video, &mut self.info)?;
        let sizes = boxes.get(b"stsz")?;
        let fixed = u32_at(sizes, 4)? as u64;
        let count = u32_at(sizes, 8)? as usize;
        ensure!(
            count > 0 && sizes.len() == 12 + if fixed == 0 { count * 4 } else { 0 },
            UNSUPPORTED
        );
        let times = boxes.get(b"stts")?;
        table(times, 8)?;
        let frames = times[8..]
            .chunks_exact(8)
            .try_fold(0u64, |acc, row| -> Result<_> {
                ensure!(u32_at(row, 4)? != 0, UNSUPPORTED);
                Ok(acc + u32_at(row, 0)? as u64)
            })?;
        ensure!(frames == count as u64, UNSUPPORTED);
        atom(out, b"stts", times);
        for (id, width) in [(b"ctts", 8), (b"stss", 4)] {
            if let Some(t) = boxes.find(id) {
                table(t, width)?;
                atom(out, id, t);
            }
        }
        let sc = boxes.get(b"stsc")?;
        let runs = table(sc, 12)?;
        atom(out, b"stsc", sc);
        atom(out, b"stsz", sizes);
        let (id, stride) = match (boxes.find(b"stco"), boxes.find(b"co64")) {
            (Some(_), None) => (b"stco", 4),
            (None, Some(_)) => (b"co64", 8),
            _ => bail!(UNSUPPORTED),
        };
        let offsets = boxes.get(id)?;
        let n = table(offsets, stride)?;
        ensure!(n <= 1_000_000 && u32_at(sc, 8)? == 1, UNSUPPORTED);
        let first = out.len() + 16;
        atom(out, id, offsets);
        self.offsets.push((first, stride));
        let (mut run, mut sample, mut total) = (0, 0usize, 0u64);
        for chunk in 1..=n {
            if run + 1 < runs && u32_at(sc, 8 + (run + 1) * 12)? as usize == chunk {
                run += 1;
            }
            let samples = u32_at(sc, 12 + run * 12)? as usize;
            ensure!(
                samples > 0 && sample + samples <= count && u32_at(sc, 16 + run * 12)? == 1,
                UNSUPPORTED
            );
            let mut size = fixed * samples as u64;
            if fixed == 0 {
                for s in sample..sample + samples {
                    size += u32_at(sizes, 12 + 4 * s)? as u64;
                }
            }
            ensure!(size > 0, UNSUPPORTED);
            sample += samples;
            let offset = number(offsets, 8 + (chunk - 1) * stride, stride == 8)?;
            self.chunks.push((offset, size));
            total += size;
        }
        ensure!(sample == count && run + 1 == runs, UNSUPPORTED);
        let bps = total as f64 * 8. / duration;
        if video {
            self.info.video_bps = bps;
            self.info.fps = count as f64 / duration;
            ensure!((0.1..=500.).contains(&self.info.fps), UNSUPPORTED);
        } else {
            self.info.audio_bps = bps;
        }
        finish(out, pos);
        Ok(())
    }

    fn track(&mut self, data: &[u8], index: u64) -> Result<()> {
        let tr = Boxes::parse(data, &[b"tkhd", b"edts", b"mdia"])?;
        let md = Boxes::parse(tr.get(b"mdia")?, &[b"mdhd", b"hdlr", b"minf"])?;
        let handler = md.get(b"hdlr")?;
        let video = match &read::<4>(handler, 8)? {
            b"vide" if self.info.codec.is_empty() => {
                self.info.video_index = index;
                true
            }
            b"soun" if self.info.audio_index.is_none() => {
                self.info.audio_index = Some(index);
                false
            }
            _ => bail!(UNSUPPORTED),
        };
        let out = &mut self.prefix;
        let trak = begin(out, b"trak");
        let tk = tr.get(b"tkhd")?;
        dated_header(out, b"tkhd", tk)?;
        if video {
            let at = if tk[0] == 1 { 52 } else { 40 };
            let (a, b, c, d) = (
                u32_at(tk, at)? as i32,
                u32_at(tk, at + 4)? as i32,
                u32_at(tk, at + 12)? as i32,
                u32_at(tk, at + 16)? as i32,
            );
            self.info.turn = match (a, b, c, d) {
                (65536, 0, 0, 65536) => 0,
                (0, 65536, -65536, 0) => 90,
                (-65536, 0, 0, -65536) => 180,
                (0, -65536, 65536, 0) => 270,
                _ => bail!(UNSUPPORTED),
            };
        }
        let mut media_start = 0;
        if let Some(ed) = tr.find(b"edts") {
            let elst = Boxes::parse(ed, &[b"elst"])?.get(b"elst")?;
            let wide = elst.first() == Some(&1);
            let count = table(elst, if wide { 20 } else { 12 })?;
            // Copies preserve the whole list. Media Foundation can ignore it,
            // so only transcode a single unit-rate edit with no hidden frames.
            self.simple_edits &=
                elst[0] <= 1 && count == 1 && u32_at(elst, if wide { 24 } else { 16 })? == 0x10000;
            media_start = number(elst, if wide { 16 } else { 12 }, wide)?;
            let edit = begin(out, b"edts");
            atom(out, b"elst", elst);
            finish(out, edit);
        }
        let mdia = begin(out, b"mdia");
        let duration = dated_header(out, b"mdhd", md.get(b"mdhd")?)?;
        let mut h = [0; 25];
        h[8..12].copy_from_slice(&handler[8..12]);
        atom(out, b"hdlr", &h);
        let minf = begin(out, b"minf");
        let mi = Boxes::parse(
            md.get(b"minf")?,
            &[b"vmhd", b"smhd", b"dinf", b"stbl", b"hdlr"],
        )?;
        let kind = if video { b"vmhd" } else { b"smhd" };
        let mh = mi.get(kind)?;
        ensure!(mh.len() == if video { 12 } else { 8 }, UNSUPPORTED);
        atom(out, kind, mh);
        let dref = Boxes::parse(mi.get(b"dinf")?, &[b"dref"])?.get(b"dref")?;
        ensure!(
            dref == b"\0\0\0\0\0\0\0\x01\0\0\0\x0curl \0\0\0\x01",
            UNSUPPORTED
        );
        let dinf = begin(out, b"dinf");
        atom(out, b"dref", dref);
        finish(out, dinf);
        let stbl = Boxes::parse(
            mi.get(b"stbl")?,
            &[
                b"stsd", b"stts", b"stss", b"ctts", b"stsc", b"stsz", b"stco", b"co64", b"sgpd",
                b"sbgp", b"sdtp",
            ],
        )?;
        self.samples(&stbl, video, duration)?;
        let header = md.get(b"mdhd")?;
        let scale = u32_at(header, if header[0] == 1 { 20 } else { 12 })? as f64;
        if video {
            // The first composition time can be nonzero for reordered frames.
            // It must map to movie time zero. Larger edits skip real content.
            let first = match stbl.find(b"ctts") {
                Some(ctts) => u32_at(ctts, 12)? as u64,
                None => 0,
            };
            self.info.native_video_start = first.checked_sub(media_start).map(|t| t as f64 / scale);
            self.simple_edits &=
                first as f64 / scale <= 0.5 && duration <= self.info.duration + 1. / self.info.fps;
        } else {
            self.audio_priming = media_start as f64 / scale;
            self.simple_edits &= media_start <= 1024;
        }
        for p in [minf, mdia, trak] {
            finish(&mut self.prefix, p);
        }
        Ok(())
    }

    fn parse(input: &mut File, path: &Path) -> Result<Self> {
        let bytes = input.metadata()?.len();
        let mut pos = 0;
        let mut ftyp = false;
        let mut moov = None;
        let mut mdat = None;
        for _ in 0..1024 {
            if pos == bytes {
                break;
            }
            input.seek(SeekFrom::Start(pos))?;
            let mut h = [0; 16];
            input.read_exact(&mut h[..8])?;
            if u32_at(&h, 0)? == 1 {
                input.read_exact(&mut h[8..])?;
            }
            let (id, size, head) = header(&h, bytes - pos)?;
            let len = size - head as u64;
            match &id {
                b"ftyp" if !ftyp && len >= 8 => ftyp = true,
                b"mdat" if mdat.is_none() && len > 0 => mdat = Some((pos + head as u64, len)),
                b"moov" if moov.is_none() && len <= MAX_MOOV => {
                    let mut buf = vec![0; len as usize];
                    input.read_exact(&mut buf)?;
                    moov = Some(buf);
                }
                id if discard(id) => {}
                _ => bail!(UNSUPPORTED),
            }
            pos += size;
        }
        ensure!(pos == bytes && ftyp, UNSUPPORTED);
        let (start, length) = mdat.context(UNSUPPORTED)?;
        let boxes = Boxes::parse(moov.as_deref().context(UNSUPPORTED)?, &[b"mvhd", b"trak"])?;
        let mut movie = Self {
            info: Info {
                file: path.to_owned(),
                name: path
                    .file_name()
                    .context(UNSUPPORTED)?
                    .to_string_lossy()
                    .into(),
                bytes,
                ..Default::default()
            },
            simple_edits: true,
            audio_priming: 0.,
            prefix: vec![],
            chunks: vec![],
            offsets: vec![],
            start,
            length,
        };
        atom(&mut movie.prefix, b"ftyp", b"isom\0\0\x02\0isomiso2mp41");
        let moov = begin(&mut movie.prefix, b"moov");
        movie.info.duration = dated_header(&mut movie.prefix, b"mvhd", boxes.get(b"mvhd")?)?;
        for (i, (_, tr)) in boxes.0.iter().filter(|(k, _)| k == b"trak").enumerate() {
            movie.track(tr, i as u64)?;
        }
        ensure!(!movie.info.codec.is_empty(), UNSUPPORTED);
        // The Windows AAC decoder can expose encoder priming. Reject it if
        // more than one frame of delay is possible, regardless of track order.
        if !movie.simple_edits || movie.audio_priming * movie.info.fps > 1. {
            movie.info.native_video_start = None;
        }
        if movie.info.turn % 180 != 0 {
            std::mem::swap(&mut movie.info.width, &mut movie.info.height);
        }
        finish(&mut movie.prefix, moov);
        movie.chunks.sort_unstable();
        // The Windows MP4 sink reserves eight bytes for a possible extended
        // mdat header. Drop this prefix instead of copying non-sample bytes.
        if length > 8 && movie.chunks.first().is_some_and(|c| c.0 == start + 8) {
            movie.start += 8;
            movie.length -= 8;
        }
        let start = movie.start;
        let length = movie.length;
        let mut next = start;
        for &(offset, len) in &movie.chunks {
            ensure!(offset == next, UNSUPPORTED);
            next = next.checked_add(len).context(UNSUPPORTED)?;
        }
        ensure!(next == start + length, UNSUPPORTED);
        let out = &mut movie.prefix;
        if let Ok(n) = u32::try_from(length + 8) {
            out.extend(n.to_be_bytes());
            out.extend(b"mdat");
        } else {
            out.extend(b"\0\0\0\x01mdat");
            out.extend((length + 16).to_be_bytes());
        }
        for &(first, stride) in &movie.offsets {
            for j in 0..u32_at(out, first - 4)? as usize {
                let at = first + j * stride;
                let new = (number(out, at, stride == 8)? - start) + out.len() as u64;
                if stride == 8 {
                    out[at..at + 8].copy_from_slice(&new.to_be_bytes());
                } else {
                    out[at..at + 4].copy_from_slice(&u32::try_from(new)?.to_be_bytes());
                }
            }
        }
        Ok(movie)
    }
}

fn open(path: &Path) -> Result<File> {
    ensure!(
        path.is_file()
            && matches!(
                path.extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .as_str(),
                "mp4" | "mov" | "m4v"
            ),
        UNSUPPORTED
    );
    let mut options = OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1); // FILE_SHARE_READ only while a read-only mapping is live.
    }
    Ok(options.read(true).open(path)?)
}
pub fn probe(path: &Path) -> Result<Info> {
    let path = std::path::absolute(path)?;
    Ok(Movie::parse(&mut open(&path)?, &path)?.info)
}
pub fn clean(i: &Info, dest: &Path, max: u64, job: &Job) -> Result<u64> {
    job.check()?;
    let mut file = open(&i.file)?;
    let movie = Movie::parse(&mut file, &i.file)?;
    ensure!(
        movie.info.codec == i.codec && movie.info.audio_index == i.audio_index,
        UNSUPPORTED
    );
    let bytes = movie.prefix.len() as u64 + movie.length;
    ensure!(bytes <= max, "Clean copy exceeds limit");
    let mut output = File::create_new(dest)?;
    output.write_all(&movie.prefix)?;
    transfer(&mut file, &mut output, &movie, job)?;
    ensure!(output.metadata()?.len() == bytes, "Incomplete media copy");
    Ok(bytes)
}

// No packet copies or whole-file Vec. Map the source read-only and pass each
// view directly to the file writer. The destination is always a separate file.
#[cfg(windows)]
fn transfer(input: &mut File, output: &mut File, m: &Movie, job: &Job) -> Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Memory::*,
    };
    let size = usize::try_from(m.info.bytes)?;
    ensure!(size <= isize::MAX as usize, UNSUPPORTED);
    // SAFETY: the source denies writers and we checked every range against its
    // length. No slice escapes the view, which is unmapped even on cancellation.
    unsafe {
        let map = CreateFileMappingW(
            HANDLE(input.as_raw_handle()),
            None,
            PAGE_READONLY,
            0,
            0,
            None,
        )?;
        let view = MapViewOfFile(map, FILE_MAP_READ, 0, 0, 0);
        let _ = CloseHandle(map);
        ensure!(!view.Value.is_null(), "Cannot map video");
        let bytes = std::slice::from_raw_parts(view.Value.cast::<u8>(), size);
        let result = bytes[m.start as usize..(m.start + m.length) as usize]
            .chunks(4 << 20)
            .try_for_each(|chunk| -> Result<()> {
                job.check()?;
                output.write_all(chunk)?;
                Ok(())
            });
        let _ = UnmapViewOfFile(view);
        result
    }
}
#[cfg(not(windows))]
fn transfer(input: &mut File, output: &mut File, m: &Movie, job: &Job) -> Result<()> {
    input.seek(SeekFrom::Start(m.start))?;
    let mut left = m.length;
    while left > 0 {
        job.check()?;
        let n = std::io::copy(&mut input.take(left.min(4 << 20)), output)?;
        ensure!(n > 0, "Incomplete video");
        left -= n;
    }
    Ok(())
}
