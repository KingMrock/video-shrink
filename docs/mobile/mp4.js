// Plain (non-fragmented) ISO BMFF / QuickTime. Only the movie index is read up
// front. Samples point into the File, even when the camera placed moov last.
const ascii = s => Uint8Array.from(s, c => c.charCodeAt(0));
const typeAt = (v, p) => String.fromCharCode(...new Uint8Array(v.buffer, v.byteOffset + p, 4));
const u32 = (v, p) => v.getUint32(p);
const u64 = (v, p) => Number(v.getBigUint64(p));
const MAX_SAMPLES = 600000;
const invalid = 'This MP4 or MOV has a damaged or unsupported index. Try the desktop app.';

function check(value) {
  if (!value) throw new Error(invalid);
  return value;
}

function header(v, offset, end) {
  const size = u32(v, offset);
  const length = size === 1 ? u64(v, offset + 8) : size || end - offset;
  const start = offset + (size === 1 ? 16 : 8);
  check(length >= start - offset && length <= end - offset);
  return { type: typeAt(v, offset + 4), start, end: offset + length };
}

function children(v, start = 0) {
  const boxes = [];
  while (start + 8 <= v.byteLength) {
    const b = header(v, start, v.byteLength);
    const data = new DataView(v.buffer, v.byteOffset + b.start, b.end - b.start);
    boxes.push({ type: b.type, data });
    check(boxes.length <= 10000);
    start = b.end;
  }
  return boxes;
}

const find = (boxes, name) => boxes.find(b => b.type === name)?.data;
const get = (boxes, name) => check(find(boxes, name));
const bytes = v => new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
const timeScale = v => check(u32(v, v.getUint8(0) ? 20 : 12));

// Walk ES_Descriptor -> DecoderConfigDescriptor -> DecoderSpecificInfo.
// Rebuild the surrounding descriptors on export. No camera tags are inherited.
function audioConfig(v) {
  let pos = 4;
  function descriptor(id) {
    check(v.getUint8(pos++) === id);
    let len = 0, c;
    do {
      c = v.getUint8(pos++);
      len = len * 128 + (c & 127);
    } while (c & 128);
    check(pos + len <= v.byteLength);
    return len;
  }
  descriptor(3);
  pos += 2;
  const flags = v.getUint8(pos++);
  if (flags & 128) pos += 2;
  if (flags & 64) pos += 1 + v.getUint8(pos);
  if (flags & 32) pos += 2;
  descriptor(4);
  check(v.getUint8(pos) === 0x40);
  pos += 13;
  const size = descriptor(5);
  check(size >= 2 && size <= 64);
  return bytes(v).slice(pos, pos + size);
}

function sampleFormat(stsd, video) {
  check(u32(stsd, 4) === 1);
  const [{ type, data }] = children(stsd, 8);
  if (!video) {
    if (type !== 'mp4a') throw new Error('Only AAC sound can be kept. Turn on Mute or use the desktop app.');
    const version = data.getUint16(8);
    const fields = children(data, [28, 44, 64][version] ?? 28);
    const wave = find(fields, 'wave');
    const esds = wave ? get(children(wave), 'esds') : get(fields, 'esds');
    return { type, channels: data.getUint16(16), rate: data.getUint16(24), config: audioConfig(esds) };
  }
  if (!['avc1', 'hvc1', 'hev1'].includes(type)) {
    throw new Error('Choose an H.264 or HEVC video, or convert this clip with the desktop app.');
  }
  const fields = children(data, 78);
  const avc = type === 'avc1';
  const config = bytes(get(fields, avc ? 'avcC' : 'hvcC')).slice();
  check(config.length >= (avc ? 7 : 23));
  const hex = n => n.toString(16).padStart(2, '0');
  let codec;
  if (avc) {
    codec = 'avc1.' + Array.from(config.subarray(1, 4), hex).join('');
  } else {
    // RFC 6381 reverses the order of the compatibility flags.
    let flags = 0;
    for (let i = 0; i < 32; i++) flags += ((config[2 + (i >> 3)] >> (7 - i % 8)) & 1) * 2 ** i;
    const profile = ['', 'A', 'B', 'C'][config[1] >> 6] + (config[1] & 31);
    const constraints = Array.from(config.slice(6, 12), hex);
    while (constraints.at(-1) === '00') constraints.pop();
    codec = [type, profile, flags.toString(16), (config[1] & 32 ? 'H' : 'L') + config[12], ...constraints].join('.');
  }
  return { type, config, codec, width: check(data.getUint16(24)), height: check(data.getUint16(26)) };
}

function readSamples(table, ranges, video) {
  const sizes = get(table, 'stsz'), map = get(table, 'stsc');
  const offsets = find(table, 'co64'), chunks = offsets || get(table, 'stco');
  const fixed = u32(sizes, 4), count = u32(sizes, 8);
  check(count && count <= MAX_SAMPLES && u32(map, 4) && u32(map, 8) === 1);
  const samples = [];
  let row = 0;
  for (let i = 1; i <= u32(chunks, 4); i++) {
    if (row + 1 < u32(map, 4) && u32(map, 20 + row * 12) === i) row++;
    const n = u32(map, 12 + row * 12);
    check(n && n <= count - samples.length && u32(map, 16 + row * 12) === 1);
    let off = offsets ? u64(chunks, i * 8) : u32(chunks, 4 + i * 4);
    const start = off;
    for (let j = 0; j < n; j++) {
      const size = fixed || u32(sizes, 12 + samples.length * 4);
      check(size && size <= 64 * 1024 * 1024);
      samples.push({ off, size, duration: 0, cts: 0, key: true });
      off += size;
    }
    check(ranges.some(r => start >= r.start && off <= r.end));
  }
  check(samples.length === count);
  for (const field of ['stts', 'ctts']) {
    const v = find(table, field);
    if (!v && field === 'ctts') continue;
    check(v);
    let index = 0;
    for (let i = 0; i < u32(v, 4); i++) {
      const n = u32(v, 8 + i * 8), p = 12 + i * 8;
      const val = field === 'ctts' && v.getUint8(0) ? v.getInt32(p) : u32(v, p);
      check(index + n <= count);
      for (let j = 0; j < n; j++) samples[index++][field === 'stts' ? 'duration' : 'cts'] = val;
    }
    check(index === count);
  }
  const sync = find(table, 'stss');
  if (video && sync) {
    for (const s of samples) s.key = false;
    for (let i = 0; i < u32(sync, 4); i++) check(samples[u32(sync, 8 + i * 4) - 1]).key = true;
  }
  return samples;
}

function readTrack(trak, mdia, ranges, video, movieScale) {
  const scale = timeScale(get(mdia, 'mdhd'));
  const stbl = children(get(children(get(mdia, 'minf')), 'stbl'));
  const format = sampleFormat(get(stbl, 'stsd'), video);
  if (video) check(format.width && format.height);
  const samples = readSamples(stbl, ranges, video);
  const duration = check(samples.reduce((sum, s) => sum + s.duration, 0));
  let delay = 0, start = 0, seconds = duration / scale;
  const edts = find(trak, 'edts');
  const edits = edts && find(children(edts), 'elst');
  if (edits && u32(edits, 4)) {
    const wide = edits.getUint8(0);
    const n = u32(edits, 4);
    const pos = i => 8 + i * (wide ? 20 : 12);
    const length = i => (wide ? u64(edits, pos(i)) : u32(edits, pos(i))) / movieScale;
    const media = i => wide ? Number(edits.getBigInt64(pos(i) + 8)) : edits.getInt32(pos(i) + 4);
    const first = media(0) === -1 ? 1 : 0;
    if (n !== first + 1 || media(first) < 0 || u32(edits, pos(first) + (wide ? 16 : 8)) !== 65536) {
      throw new Error('This movie has multiple edits or speed changes. Export a flat clip first.');
    }
    if (first) delay = length(0);
    start = media(first);
    seconds = length(first) || seconds;
  }
  check(Number.isFinite(seconds) && seconds > 0 && seconds + delay < 42949);
  let rotation = 0;
  if (video) {
    const tk = get(trak, 'tkhd'), p = tk.getUint8(0) ? 52 : 40;
    const a = tk.getInt32(p), b = tk.getInt32(p + 4);
    rotation = (Math.round(Math.atan2(b, a) / (Math.PI / 2)) * 90 + 360) % 360;
  }
  return { ...format, samples, scale, duration, rotation, delay, start, seconds, video };
}

export async function inspect(file, { mute = false, signal, contents } = {}) {
  const ranges = [];
  let movie;
  try {
    let count = 0, windowStart = 0, buffer = contents;
    for (let off = 0; off + 8 <= file.size;) {
      signal?.throwIfAborted();
      check(++count <= 2048);
      // One disk read for adjacent ftyp/free/mdat headers, one for a small
      // trailing moov. Never scan through mdat just to locate the next box.
      if (!buffer || Math.min(file.size, off + 16) > windowStart + buffer.byteLength) {
        windowStart = off;
        buffer = await file.slice(off, off + 65536).arrayBuffer();
      }
      const h = new DataView(buffer, off - windowStart);
      const b = header(h, 0, file.size - off);
      if (b.type === 'moov') {
        check(b.end - b.start <= 48 * 1024 * 1024);
        movie = b.end <= h.byteLength
          ? new DataView(buffer, h.byteOffset + b.start, b.end - b.start)
          : new DataView(await file.slice(off + b.start, off + b.end).arrayBuffer());
      }
      if (b.type === 'mdat') ranges.push({ start: off + b.start, end: off + b.end });
      off += b.end;
    }
    check(movie && ranges.length);
    const boxes = children(movie);
    if (find(boxes, 'mvex')) throw new Error('Fragmented movies need the desktop app. Choose a camera MP4 or MOV.');
    const scale = timeScale(get(boxes, 'mvhd'));
    let video, audio;
    for (const b of boxes.filter(b => b.type === 'trak')) {
      const trak = children(b.data), mdia = children(get(trak, 'mdia'));
      const kind = typeAt(get(mdia, 'hdlr'), 8);
      if (!video && kind === 'vide') video = readTrack(trak, mdia, ranges, true, scale);
      if (!audio && !mute && kind === 'soun') {
        try {
          audio = readTrack(trak, mdia, ranges, false, scale);
        } catch {
          throw new Error('This audio cannot be copied as AAC. Turn on Mute or use the desktop app.');
        }
      }
    }
    if (!video) throw new Error('No video track found. Choose an MP4 or MOV with video.');
    return { video, audio };
  } catch (e) {
    if (e instanceof RangeError || e instanceof TypeError) throw new Error(invalid);
    throw e;
  }
}

// Write a fresh allowlist of playback boxes. Never clone a source atom tree.
const zero = n => new Uint8Array(n);
function join(...arrays) {
  const out = zero(arrays.reduce((n, a) => n + a.length, 0));
  let pos = 0;
  for (const a of arrays) { out.set(a, pos); pos += a.length; }
  return out;
}
function words(...values) {
  const out = zero(values.length * 4), view = new DataView(out.buffer);
  values.forEach((v, i) => view.setUint32(i * 4, v));
  return out;
}
const short = (...nums) => Uint8Array.from(nums.flatMap(n => [n >>> 8, n]));
const box = (name, ...data) => join(words(8 + data.reduce((n, a) => n + a.length, 0)), ascii(name), ...data);
const full = (name, flags, ...data) => box(name, words(flags), ...data);
const descriptor = (id, data) => join(Uint8Array.of(id, data.length), data);
const movieScale = 100000;

function matrix(rotation = 0, w = 0, h = 0) {
  const [a,b,x,y] = { 0:[1,0,0,0], 90:[0,1,h,0], 180:[-1,0,w,h], 270:[0,-1,0,w] }[rotation];
  return words(a << 16, b << 16, 0, -b << 16, a << 16, 0, x << 16, y << 16, 1 << 30);
}

function entry(t) {
  const base = join(zero(6), short(1));
  if (t.video) {
    return box('avc1', base, zero(16), short(t.width, t.height), words(72 << 16, 72 << 16, 0),
      short(1), zero(32), short(24, 0xffff), box('avcC', t.config));
  }
  const decoder = descriptor(4, join(Uint8Array.of(0x40, 0x15), zero(11), descriptor(5, t.config)));
  const es = descriptor(3, join(Uint8Array.of(0, 2, 0), decoder, descriptor(6, Uint8Array.of(2))));
  return box('mp4a', base, zero(8), short(t.channels, 16, 0, 0, t.rate, 0), full('esds', 0, es));
}

function runs(samples, name, key) {
  const pairs = [];
  for (const s of samples) {
    if (pairs.length && pairs.at(-1) === s[key]) pairs[pairs.length - 2]++;
    else pairs.push(1, s[key]);
  }
  return full(name, key === 'cts' && samples.some(s => s.cts < 0) ? 1 << 24 : 0,
    words(pairs.length / 2), wordTable(pairs));
}

function wordTable(values) {
  const data = zero(values.length * 4), v = new DataView(data.buffer);
  values.forEach((n, i) => v.setUint32(i * 4, n));
  return data;
}

function trackBox(t, id, chunks, base) {
  const { video, scale, duration, samples, width = 0, height = 0, rotation } = t;
  const delay = Math.round(t.delay * movieScale), span = Math.round(t.seconds * movieScale);
  check(duration <= 0xffffffff && delay + span < 0xffffffff && t.start <= 0x7fffffff);
  const tkhd = full('tkhd', 7, words(0, 0, id, 0, delay + span), zero(8), short(0, 0, video ? 0 : 256, 0),
    matrix(rotation, width, height), words(width << 16, height << 16));
  const edits = box('edts', full('elst', 0, words(delay ? 2 : 1), delay ? words(delay, -1, 65536) : zero(0),
    words(span, t.start, 65536)));
  const mdhd = full('mdhd', 0, words(0, 0, scale, duration), short(0x55c4, 0));
  const hdlr = full('hdlr', 0, words(0), ascii(video ? 'vide' : 'soun'), zero(13));
  const media = video ? full('vmhd', 1, zero(8)) : full('smhd', 0, zero(4));
  const dinf = box('dinf', full('dref', 0, words(1), full('url ', 1)));
  const map = [], keys = [];
  chunks.forEach(({ count }, i) => {
    if (!i || chunks[i - 1].count !== count) map.push(i + 1, count, 1);
  });
  if (video) samples.forEach((s, i) => { if (s.key) keys.push(i + 1); });
  const stbl = box('stbl', full('stsd', 0, words(1), entry(t)), runs(samples, 'stts', 'duration'),
    samples.some(s => s.cts) ? runs(samples, 'ctts', 'cts') : zero(0),
    video ? full('stss', 0, words(keys.length), wordTable(keys)) : zero(0),
    full('stsc', 0, words(map.length / 3), wordTable(map)),
    full('stsz', 0, words(0, samples.length), wordTable(samples.map(s => s.size))),
    full('stco', 0, words(chunks.length), wordTable(chunks.map(c => base + c.off))));
  return box('trak', tkhd, edits, box('mdia', mdhd, hdlr, box('minf', media, dinf, stbl)));
}

export const byteCount = t => t ? t.samples.reduce((sum, s) => sum + s.size, 0) : 0;

export function mux(file, video, audio) {
  check(video.type === 'avc1');
  const tracks = audio ? [video, audio] : [video];
  const ftyp = box('ftyp', ascii('isom'), words(512), ascii('isomiso2avc1mp41'));
  const end = Math.max(...tracks.map(t => t.seconds + t.delay));
  const mvhd = full('mvhd', 0, words(0, 0, movieScale, Math.round(end * movieScale), 65536),
    short(256), zero(10), matrix(), zero(24), words(tracks.length + 1));
  const chunks = tracks.map(() => []), parts = [];
  const slice = (lo, hi) => file instanceof Uint8Array ? file.subarray(lo, hi) : file.slice(lo, hi);
  const cursor = tracks.map(t => ({ i: 0, time: t.delay }));
  let size = 0;
  // Interleave half-second runs. Coalesce adjacent source slices so a long
  // recording doesn't need a Blob object per sample or a second full-file copy.
  while (cursor.some((c, i) => c.i < tracks[i].samples.length)) {
    const k = !audio || cursor[0].time <= cursor[1].time ? 0 : 1;
    const t = tracks[k], c = cursor[k], start = c.i, until = c.time + 0.5;
    const off = size;
    let lo = 0, hi = 0;
    while (c.i < t.samples.length && c.time < until) {
      const s = t.samples[c.i++];
      if (s.data) parts.push(s.data);
      else {
        if (s.off !== hi) {
          if (hi) parts.push(slice(lo, hi));
          lo = s.off;
        }
        hi = s.off + s.size;
      }
      size += s.size;
      c.time += s.duration / t.scale;
    }
    if (hi) parts.push(slice(lo, hi));
    if (c.i === t.samples.length) c.time = Infinity;
    chunks[k].push({ off, count: c.i - start });
  }
  const movie = base => box('moov', mvhd, ...tracks.map((t, i) => trackBox(t, i + 1, chunks[i], base)));
  const base = ftyp.length + movie(0).length + 8;
  check(base + size < 2 ** 32);
  return new Blob([ftyp, movie(base), words(size + 8), ascii('mdat'), ...parts], { type: 'video/mp4' });
}
