import { inspect, byteCount, mux } from './mp4.js';

const us = 1_000_000;
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const browserHelp = 'Try an updated Safari or Chrome, or use Video Shrink on a computer.';
const codecError = kind => new Error('This browser cannot ' + kind + '. ' + browserHelp);

export function plan(video, audio, { maxBytes, fps = 0, resolution = 0 }, factor = 1) {
  const { width, height, samples, seconds, scale, duration } = video;
  const sourceRate = samples.length * scale / duration;
  const maxRate = Math.min(fps || 60, sourceRate);
  // stsz, stss, variable stts/ctts, chunk offsets and fixed movie headers.
  const overhead = 4096 + (audio?.samples.length || 0) * 5 + Math.ceil(seconds * maxRate) * 24;
  const budget = maxBytes - byteCount(audio) - overhead;
  const bitrate = Math.floor(budget * 8 * factor / seconds);
  if (bitrate < 48000) {
    throw new Error(audio ? 'Too little space for video with this audio. Try Mute or a larger limit.'
      : 'Choose a larger limit or a shorter video.');
  }
  const rate = Math.min(maxRate, bitrate < 3_000_000 ? 30 : 60);
  const target = Math.sqrt(bitrate / (rate * 0.083) * Math.min(height, width) / Math.max(height, width));
  const cap = Math.min(resolution || 1080, Math.max(180, target));
  const ratio = Math.min(1, cap / Math.min(width, height), 1920 / Math.max(width, height));
  const even = n => Math.max(2, Math.round(n * ratio / 2) * 2);
  const swap = video.rotation % 180;
  return { width: even(swap ? height : width), height: even(swap ? width : height), rate, bitrate, overhead };
}

async function supported(api, config, kind) {
  for (const hardwareAcceleration of ['prefer-hardware', 'no-preference']) {
    const candidate = { ...config, hardwareAcceleration };
    try {
      if ((await api.isConfigSupported(candidate)).supported) return candidate;
    } catch { /* Some engines reject hints or unsupported codec strings. */ }
  }
  throw codecError(kind);
}

function surface(width, height, rotation) {
  const canvas = typeof OffscreenCanvas === 'function' ? new OffscreenCanvas(width, height)
    : document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext('2d', { alpha: false });
  if (!ctx) throw codecError('resize this video');
  ctx.translate(width / 2, height / 2);
  ctx.rotate(rotation * Math.PI / 180);
  const w = rotation % 180 ? height : width, h = rotation % 180 ? width : height;
  return frame => {
    ctx.drawImage(frame, -w / 2, -h / 2, w, h);
    return new VideoFrame(canvas, { timestamp: frame.timestamp });
  };
}

// A single, cancellable encode pass. Race capability checks, reads and flush
// against the same watchdog. Close codecs synchronously on abort or timeout.
async function encode(file, video, settings, signal, notify) {
  if (!globalThis.VideoDecoder || !globalThis.VideoEncoder || !globalThis.VideoFrame) {
    throw codecError('compress video here');
  }
  const { width, height, rate, bitrate } = settings;
  let decoder, encoder, failure, rejectPass, timer, last = performance.now();
  const stopped = new Promise((_, reject) => { rejectPass = reject; });
  const close = () => {
    if (decoder && decoder.state !== 'closed') decoder.close();
    if (encoder && encoder.state !== 'closed') encoder.close();
  };
  function fail(error) {
    if (failure) return;
    failure = error;
    rejectPass(error);
    close();
  }
  const abort = () => fail(signal.reason);
  const guard = () => { if (failure) throw failure; };
  const working = () => { last = performance.now(); };
  async function run() {
    const dec = await supported(VideoDecoder, {
      codec: video.codec, description: video.config, codedWidth: video.width, codedHeight: video.height
    }, 'read ' + (video.type === 'avc1' ? 'H.264' : 'HEVC'));
    guard();
    const level = rate > 30 ? '2a' : width * height <= 1280 * 720 ? '1f' : '28';
    // A very short HEVC clip may have hundreds of megabits/s of unused
    // budget. Keep the requested rate within the AVC level and picture size.
    const ceiling = Math.min(level === '1f' ? 14e6 : level === '28' ? 20e6 : 50e6,
      Math.max(128000, Math.ceil(width * height * rate / 4)));
    const enc = await supported(VideoEncoder, {
      codec: 'avc1.4200' + level, width, height, bitrate: Math.min(bitrate, ceiling), framerate: rate,
      latencyMode: 'realtime', avc: { format: 'avc' }
    }, 'encode H.264');
    guard();
    const draw = surface(width, height, video.rotation);
    let config, next = 0, submitted = 0, outstanding = 0, lastKey = -Infinity;
    const samples = [];
    encoder = new VideoEncoder({
      error: () => fail(codecError('finish the H.264 encode')),
      output(chunk, info) {
        try {
          working();
          const desc = info?.decoderConfig?.description;
          if (desc) {
            const current = new Uint8Array(desc);
            if (config && (config.length !== current.length || config.some((x, i) => x !== current[i]))) {
              throw codecError('keep a consistent H.264 format');
            }
            config = current.slice();
          }
          const data = new Uint8Array(chunk.byteLength);
          chunk.copyTo(data);
          samples.push({ data, size: data.length, pts: chunk.timestamp, key: chunk.type === 'key' });
          notify(Math.min(0.99, chunk.timestamp / (us * video.seconds)), enc.hardwareAcceleration);
        } catch (e) { fail(e); }
      }
    });
    decoder = new VideoDecoder({
      error: () => fail(codecError('decode this video')),
      output(frame) {
        try {
          working();
          outstanding--;
          const pts = frame.timestamp;
          if (pts < 0 || pts >= video.seconds * us || pts + 500 < next || failure) return;
          const resized = draw(frame);
          try {
            const keyFrame = pts - lastKey >= 2 * us;
            if (keyFrame) lastKey = pts;
            encoder.encode(resized, { keyFrame });
            submitted++;
            next = Math.max(next + us / rate, pts + 0.5 * us / rate);
          } finally { resized.close(); }
        } catch { fail(codecError('resize or encode this clip')); }
        finally { frame.close(); }
      }
    });
    encoder.configure(enc);
    decoder.configure(dec);
    let buffer, offset = 0, time = -video.start;
    const ticks = n => Math.round(us * n / video.scale);
    for (let i = 0; i < video.samples.length; i++) {
      guard();
      // Keep codec queues and the number of unreturned surfaces bounded even
      // when decodeQueueSize drops before the hardware returns a frame.
      while (decoder.decodeQueueSize >= 6 || encoder.encodeQueueSize >= 5 || outstanding >= 20) {
        await wait(3);
        guard();
      }
      const s = video.samples[i];
      if (!buffer || s.off < offset || s.off + s.size > offset + buffer.byteLength) {
        offset = s.off;
        buffer = await file.slice(offset, offset + Math.max(2 ** 21, s.size)).arrayBuffer();
        guard();
      }
      const chunk = new EncodedVideoChunk({
        type: s.key ? 'key' : 'delta', timestamp: ticks(time + s.cts), duration: ticks(s.duration),
        data: new Uint8Array(buffer, s.off - offset, s.size)
      });
      decoder.decode(chunk);
      outstanding++;
      time += s.duration;
      if (i % 24 === 23) await wait(0);
    }
    await decoder.flush();
    guard();
    await encoder.flush();
    guard();
    if (!config || !samples.length || !samples[0].key || samples.length !== submitted) {
      throw codecError('produce a complete MP4');
    }
    // Preserve variable presentation timing, including encoders that reorder.
    const clock = samples.map(s => s.pts).sort((a, b) => a - b);
    const duration = Math.round(video.seconds * us);
    clock[0] = 0;
    clock.push(duration);
    samples.forEach((s, i) => {
      s.duration = clock[i + 1] - clock[i];
      s.cts = s.pts - clock[i];
    });
    return { type: 'avc1', video: true, config, width, height, samples, scale: us, duration,
      start: 0, delay: video.delay, seconds: video.seconds, rotation: 0 };
  }
  signal.throwIfAborted();
  signal.addEventListener('abort', abort, { once: true });
  timer = setInterval(() => {
    if (performance.now() - last > 20000) fail(codecError('finish this clip in time'));
  }, 1000);
  try {
    return await Promise.race([run(), stopped]);
  } finally {
    clearInterval(timer);
    signal.removeEventListener('abort', abort);
    close();
  }
}

export async function shrink(file, options) {
  const { maxBytes, mute, fps, resolution, signal = new AbortController().signal, onProgress = () => {} } = options;
  if (!Number.isSafeInteger(maxBytes) || maxBytes <= 0 || maxBytes > 2_000_000_000) {
    throw new Error('Choose a limit up to 2,000 MB.');
  }
  signal.throwIfAborted();
  onProgress({ stage: 'Reading', fraction: 0 });
  // Avoid hundreds of File.slice calls on interleaved short clips. Large
  // inputs still use lazy, file-backed segments and bounded decoder reads.
  const contents = file.size <= Math.min(maxBytes, 8 * 1024 * 1024) ? await file.arrayBuffer() : null;
  const { video, audio } = await inspect(file, { mute, signal, contents });
  signal.throwIfAborted();
  const rate = video.samples.length * video.scale / video.duration;
  const result = (blob, track, attempts) => ({
    blob, attempts, audio: !!audio, width: track.width, height: track.height,
    fps: track.samples.length * track.scale / track.duration
  });
  if (video.type === 'avc1' && (!resolution || Math.min(video.width, video.height) <= resolution)
      && (!fps || rate <= fps + 0.01) && byteCount(video) + byteCount(audio) <= maxBytes) {
    const copy = mux(contents ? new Uint8Array(contents) : file, video, audio);
    if (copy.size <= maxBytes) return result(copy, video, 0);
  }
  let factor = 1;
  for (let attempt = 1; attempt <= 4; attempt++) {
    signal.throwIfAborted();
    const settings = plan(video, audio, options, factor);
    const stage = attempt === 1 ? 'Shrinking' : 'Retrying';
    const report = (fraction, acceleration) => onProgress({ stage, fraction, attempt, settings, acceleration });
    report(0);
    const output = await encode(file, video, settings, signal, report);
    signal.throwIfAborted();
    const blob = mux(file, output, audio);
    if (blob.size <= maxBytes) return result(blob, output, attempt);
    const fixed = blob.size - byteCount(output);
    factor *= Math.min(0.82, 0.92 * (maxBytes - fixed) / (blob.size - fixed));
  }
  throw new Error('The result still exceeds the limit. Try Mute, a shorter clip or a larger limit.');
}
