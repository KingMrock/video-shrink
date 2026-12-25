'use strict';
// node test/bench.js [--gpu] after a Tauri release build. Node only drives the generated fixture.
const {execFileSync} = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const root = path.join(__dirname, '..');
const dir = fs.mkdtempSync(path.join(require('node:os').tmpdir(), 'video-bench-'));
const suffix = process.platform === 'win32' ? '.exe' : '';
const ff = 'ffmpeg' + suffix;
const binary = path.join(root, 'src-tauri', 'target', 'release', 'VideoShrink' + suffix);
process.env.PATH = path.join(root, 'bin') + path.delimiter + process.env.PATH;
const GPS = '+48.8577+002.2950/';

function clip(name, args) {
  const file = path.join(dir, name);
  if (!fs.existsSync(file)) {
    execFileSync(ff, ['-v', 'error', '-y', ...args, `${file}.tmp.mp4`], { windowsHide: true });
    fs.renameSync(`${file}.tmp.mp4`, file);
  }
  return file;
}
// A slow zoom into a fractal with a test card moving across: detail, motion and flat areas, a little noise.
// hard: finer detail and strong noise, which no encoder can keep at these sizes.
const scene = (w, h, fps, secs, hard) => ['-filter_complex_threads', '2', '-f', 'lavfi', '-i',
  `mandelbrot=s=960x540:r=${fps}:maxiter=${hard ? 400 : 120}:start_scale=${hard ? 3 : 1.2}:end_scale=0.05:end_pts=${hard ? 600 : 1200},`
  + `${hard ? '' : 'gblur=sigma=1.2,'}scale=${w}:${h}:flags=bicubic,trim=duration=${secs}[a];`
  + `testsrc2=s=${Math.round(w / 8) * 2}x${Math.round(h / 8) * 2}:r=${fps}:d=${secs}[b];`
  + `[a][b]overlay=x='mod(t*${Math.round(w / 12)},${w})':y=${Math.round(h / 2)},noise=alls=${hard ? 6 : 2}:allf=t[out0]`,
  '-f', 'lavfi', '-i', `anoisesrc=d=${secs}:a=0.2:c=pink:seed=7,aformat=channel_layouts=stereo`, '-t', String(secs)];
// Written the way iPhones do: plain text keys in the file.
const gps = ['-movflags', 'use_metadata_tags', '-metadata', `com.apple.quicktime.location.ISO6709=${GPS}`,
  '-metadata', 'com.apple.quicktime.creationdate=2026-07-14T21:30:00+0200', '-metadata', 'title=Private title'];

try {
  const input = clip('game1080p60.mp4', [...scene(1920, 1080, 60, 20), '-c:v', 'libx264', '-preset', 'veryfast',
    '-b:v', '40M', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-b:a', '160k', ...gps]);
  const args = ['--smoke', input];
  if (process.argv.includes('--gpu')) args.push('--gpu');
  console.log(execFileSync(binary, args, { windowsHide: true, encoding: 'utf8' }).trim());
} finally {
  fs.rmSync(dir, {recursive: true, force: true});
}
