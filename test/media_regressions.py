"""Black-box checks. Set SHRINK_EXE to the build and put ffmpeg and ffprobe on PATH."""
import array
import json
import os
from pathlib import Path
import re
import subprocess as sp
import sys
import tempfile
import time
import unittest

EXE = Path(os.environ["SHRINK_EXE"]).resolve()


def ff(*args):
    return sp.check_output(["ffmpeg", "-v", "error", "-nostdin", *args])


def bench(src, dest, cap, *options, **kwargs):
    return sp.run([EXE, "--bench", src, dest, str(cap), *options],
                  capture_output=True, **kwargs)


def timing(path):
    # Preserve stream timestamps. Locate the first bright frame of each pulse
    # and decode audio onto the same timeline, including any leading gap.
    log = sp.run(["ffmpeg", "-copyts", "-i", path, "-vf", "scale=8:8,showinfo",
                  "-an", "-f", "null", "-"], capture_output=True, check=True).stderr
    flashes = [float(t) for t, y in re.findall(rb"pts_time:([-\d.]+).*?mean:\[(\d+)", log)
               if int(y) > 210]
    samples = array.array("h", ff("-copyts", "-i", path, "-vn", "-af",
                                 "aresample=48000:first_pts=0", "-ac", "1", "-f", "s16le", "-"))
    pairs = []
    for lo, hi in [(0, 2), (2, 4)]:
        flash = next(t for t in flashes if lo <= t < hi)
        beep = next(n for n in range(lo * 48000, min(len(samples), hi * 48000))
                    if abs(samples[n]) > 5000) / 48000
        pairs.append(flash - beep)
    return pairs


class Media(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.out = self.root / "output.mp4"

    def test_stereo_tail(self):
        for intro in ("0", "0.2*sin(2200*t)"):
            with self.subTest(intro=intro):
                src = self.root / ("silence.mkv" if intro == "0" else "centre.mkv")
                ff("-f", "lavfi", "-i", "testsrc2=s=160x96:r=5:d=52",
                   "-f", "lavfi", "-i",
                   f"aevalsrc=if(lt(t\\,50)\\,{intro}\\,0.3*sin(3000*t))|"
                   f"if(lt(t\\,50)\\,{intro}\\,0.3*sin(6000*t)):s=48000:d=52",
                   "-c:v", "libx264", "-preset", "ultrafast", "-c:a", "pcm_s16le", src)
                dest = src.with_suffix(".mp4")
                result = bench(src, dest, 6000000, check=True)
                self.assertFalse(json.loads(result.stdout)["mono_audio"])
                pcm = array.array("h", ff("-ss", "51", "-i", dest, "-vn", "-ac", "2",
                                         "-f", "s16le", "-"))
                self.assertGreater(max(abs(l-r) for l, r in zip(pcm[::2], pcm[1::2])), 1000)

    def test_silence_is_not_mono_evidence(self):
        src = self.root / "silent.mkv"
        ff("-f", "lavfi", "-i", "testsrc2=s=160x96:r=5:d=4",
           "-f", "lavfi", "-i", "anullsrc=cl=stereo:r=48000:d=4",
           "-c:v", "libx264", "-c:a", "pcm_s16le", src)
        for cap in (500000, 120000):
            with self.subTest(cap=cap):
                dest = self.root / f"{cap}.mp4"
                bench(src, dest, cap, check=True)
                channels = sp.check_output(["ffprobe", "-v", "error", "-select_streams", "a:0",
                                            "-show_entries", "stream=channels", "-of", "csv=p=0", dest])
                self.assertEqual(int(channels), 2)

    @unittest.skipUnless(sys.platform == "win32", "Windows Media Foundation")
    def test_flash_beep(self):
        for fps, gpu in [(24, True), (24, False), (30, True), (30, False), (60, True)]:
            with self.subTest(fps=fps, gpu=gpu):
                preset = "ultrafast" if fps == 30 else "veryfast"
                src = self.root / f"{fps}-{gpu}.mp4"
                ff("-f", "lavfi", "-i", f"testsrc2=s=640x360:r={fps}:d=4",
                   "-f", "lavfi", "-i",
                   "aevalsrc=0.6*sin(6283*t)*(between(t\\,0.25\\,0.35)+"
                   "between(t\\,3.5\\,3.6)):s=48000:d=4",
                   "-vf", "drawbox=color=white:t=fill:enable='between(t,0.25,0.35)+between(t,3.5,3.6)'",
                   "-c:v", "libx264", "-preset", preset, "-crf", "8", "-c:a", "aac", src)
                before = timing(src)
                dest = self.root / f"{fps}-{gpu}-converted.mp4"
                options = ["--native", "--gpu"] if gpu else ["--native"]
                result = bench(src, dest, 450000, *options)
                if result.returncode:
                    self.assertIn(b"needs FFmpeg", result.stderr)
                    self.assertFalse(dest.exists())
                    self.assertNotEqual(preset, "ultrafast", "ordinary offline encode must work")
                    result = bench(src, dest, 450000, check=True)
                self.assertFalse(json.loads(result.stdout)["copy"])
                after = timing(dest)
                delta = [round((b-a)*1000, 3) for a, b in zip(before, after)]
                print(f"{fps} fps, backend {json.loads(result.stdout)['native_backend']}, "
                      f"added video lag (ms) {delta}", flush=True)
                self.assertLessEqual(max(map(abs, delta)), 1000/fps)

    @unittest.skipUnless(sys.platform == "win32", "Windows Media Foundation")
    def test_edited_movie_refused_before_encoding(self):
        source = self.root / "source.mp4"
        src = self.root / "edit.mp4"
        ff("-f", "lavfi", "-i", "testsrc2=s=640x360:r=60:d=6", "-f", "lavfi", "-i",
           "sine=d=6:r=48000", "-c:v", "libx264", "-preset", "ultrafast", "-g", "600",
           "-c:a", "aac", source)
        ff("-ss", "3.18", "-i", source, "-c", "copy", src)
        start = time.monotonic()
        result = bench(src, self.out, 300000, "--native", "--gpu", timeout=2)
        self.assertIn(b"needs FFmpeg", result.stderr)
        self.assertFalse(self.out.exists())
        self.assertLess(time.monotonic()-start, 1.5)

    def test_existing_destination(self):
        src = self.root / "source.mp4"
        ff("-f", "lavfi", "-i", "testsrc2=d=1", "-c:v", "libx264", src)
        old = b"previous file"
        self.out.write_bytes(old)
        self.assertNotEqual(bench(src, self.out, 1000000).returncode, 0)
        self.assertEqual(self.out.read_bytes(), old)
        self.assertNotEqual(bench(src, self.out, 1, "--overwrite").returncode, 0)
        self.assertEqual(self.out.read_bytes(), old)
        bench(src, self.out, 1000000, "--overwrite", check=True)
        self.assertGreater(self.out.stat().st_size, len(old))

    def test_remux_preserves_packets_within_chosen_limit(self):
        src = self.root / "short.mkv"
        ff("-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=1",
           "-c:v", "libx264", "-preset", "ultrafast", src)
        def video_packets(path):
            return sp.check_output([
                "ffprobe", "-v", "error", "-select_streams", "v:0", "-show_packets",
                "-show_entries", "packet=data_hash", "-show_data_hash", "sha256",
                "-of", "csv=p=0", path,
            ]).splitlines()

        cap = 10_000_000
        result = bench(src, self.out, cap, check=True)
        packets = video_packets(src)
        self.assertEqual(len(packets), 30)
        self.assertEqual(video_packets(self.out), packets)
        self.assertTrue(json.loads(result.stdout)["copy"])
        self.assertGreater(self.out.stat().st_size, src.stat().st_size)
        self.assertLessEqual(self.out.stat().st_size, cap)
        tight = self.root / "tight.mp4"
        result = bench(src, tight, src.stat().st_size, check=True)
        self.assertFalse(json.loads(result.stdout)["copy"])
        self.assertLessEqual(tight.stat().st_size, src.stat().st_size)


if __name__ == "__main__":
    unittest.main(verbosity=2)
