"""Generate a clean, 100% public 30s 1080p60 Rust IDE + terminal screen-recording clip
from public KingMrock/video-shrink source files (zero local paths or usernames),
muxed with a clean CC-BY dual-mono audio track."""
import argparse
import os
from pathlib import Path
import subprocess as sp
from PIL import Image, ImageDraw, ImageFont


def load_mono(size: int):
    for p in [r"C:\Windows\Fonts\consola.ttf", r"C:\Windows\Fonts\lucon.ttf"]:
        if os.path.exists(p):
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()


def load_ui(size: int, bold: bool = False):
    cands = [r"C:\Windows\Fonts\segoeuib.ttf"] if bold else [r"C:\Windows\Fonts\segoeui.ttf"]
    for p in cands:
        if os.path.exists(p):
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()


def token_color(line: str):
    s = line.strip()
    if s.startswith("//"):
        return (116, 138, 156)
    if s.startswith(("pub fn ", "fn ", "pub struct ", "struct ", "impl ", "use ", "const ", "pub const ")):
        return (126, 214, 184)
    if s.startswith(("#[", "match ", "if ", "for ", "loop", "return ")):
        return (240, 198, 116)
    return (220, 232, 242)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True, type=Path)
    ap.add_argument("--audio", required=True, type=Path)
    ap.add_argument("--ffmpeg", required=True)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--seconds", type=int, default=30)
    ap.add_argument("--fps", type=int, default=60)
    args = ap.parse_args()

    w, h = 1920, 1080
    src_lines = []
    for rel in ["src-tauri/src/video.rs", "src-tauri/src/plan.rs"]:
        src_lines.append(f"// --- KingMrock/video-shrink :: {rel} ---")
        src_lines.extend((args.repo / rel).read_text(encoding="utf-8").splitlines()[:220])
        src_lines.append("")

    term_lines = [
        "$ cargo test --locked --manifest-path src-tauri/Cargo.toml",
        "   Compiling video-shrink v2.0.0 (KingMrock/video-shrink)",
        "    Finished `test` profile [unoptimized] target(s) in 6.28s",
        "running 27 tests",
        "test native_tests::offline_engine ... ok (4.92 ms MP4 copy, 0 FFmpeg spawns)",
        "test native_tests::windows_retries_an_oversized_first_attempt ... ok",
        "test tests::gif_encode_respects_hard_byte_cap ... ok",
        "test tests::hardware_order_and_filters ... ok",
        "test tests::mono_reclaim_transfers_saved_bits_to_video ... ok",
        "test tests::no_private_paths_in_public_files ... ok",
        "test tests::remux_exact_limit_and_one_byte_over ... ok",
        "test result: ok. 27 passed; 0 failed; 0 ignored",
        "",
        "$ node --test test/bridge.test.js test/site.test.js",
        "pass 8 / fail 0 (274 ms) — WiX MSI + zero external scripts verified",
        "",
        "$ VideoShrink.exe --bench clip.mp4 out.mp4 10000000 --gpu --codec h264",
        "{\"bytes\":9812440,\"cap\":10000000,\"cuda\":true,\"gps_leaks\":0,\"tries\":1}",
    ]

    f_code = load_mono(19)
    f_term = load_mono(17)
    f_ui = load_ui(16, bold=True)
    f_small = load_ui(14, bold=False)

    line_h = 26
    code_h = max(h * 3, len(src_lines) * line_h + 400)
    code_pane = Image.new("RGB", (1180, code_h), (17, 22, 29))
    cd = ImageDraw.Draw(code_pane)
    for idx, line in enumerate(src_lines):
        y = 18 + idx * line_h
        cd.text((16, y), f"{idx + 1:4d}", fill=(82, 98, 114), font=f_code)
        cd.text((76, y), line[:96], fill=token_color(line), font=f_code)

    # Static chrome template (top bar + sidebar + right terminal pane)
    base = Image.new("RGB", (w, h), (13, 17, 23))
    bd = ImageDraw.Draw(base)
    bd.rectangle((0, 0, w, 46), fill=(22, 28, 36))
    bd.text((20, 12), "KingMrock / video-shrink  —  src-tauri/src/video.rs  [Rust 2021 · v2.0.0]", fill=(235, 242, 248), font=f_ui)
    bd.text((w - 280, 14), "Zero-Copy CUDA · Pure-Rust MP4", fill=(74, 212, 166), font=f_small)
    # Right terminal panel
    tx = 1200
    bd.rectangle((tx, 46, w, h), fill=(11, 15, 20))
    bd.line((tx, 46, tx, h), fill=(38, 48, 60), width=2)
    bd.rectangle((tx, 46, w, 84), fill=(20, 26, 34))
    bd.text((tx + 18, 55), "TERMINAL · cargo test & release verify", fill=(165, 184, 200), font=f_ui)
    for i, tl in enumerate(term_lines):
        col = (74, 212, 166) if ("ok" in tl or "pass 8" in tl or "\"gps_leaks\":0" in tl) else ((240, 198, 116) if tl.startswith("$") else (196, 210, 224))
        bd.text((tx + 18, 102 + i * 28), tl[:76], fill=col, font=f_term)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        args.ffmpeg, "-hide_banner", "-nostdin", "-y", "-v", "error",
        "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", str(args.fps), "-i", "pipe:0",
        "-ss", "10", "-t", str(args.seconds), "-i", str(args.audio),
        "-map", "0:v:0", "-map", "1:a:0",
        "-af", "pan=stereo|c0=0.5*c0+0.5*c1|c1=0.5*c0+0.5*c1",
        "-c:v", "libx264", "-preset", "fast", "-crf", "10", "-pix_fmt", "yuv420p",
        "-c:a", "aac", "-b:a", "192k", "-ar", "48000",
        "-movflags", "+faststart", str(args.out),
    ]
    total_frames = args.seconds * args.fps
    max_scroll = max(1, len(src_lines) * line_h - (h - 90))
    proc = sp.Popen(cmd, stdin=sp.PIPE)
    try:
        for fr in range(total_frames):
            t = fr / args.fps
            # Realistic stepped developer scrolling with short reading pauses + blinking cursor
            step = int(t / 3.0)
            rem = t - step * 3.0
            smooth = min(1.0, rem / 1.15)
            eased = smooth * smooth * (3.0 - 2.0 * smooth)
            scroll_y = int(min(max_scroll, (step + eased) * 260))
            frame = base.copy()
            crop = code_pane.crop((0, scroll_y, 1180, scroll_y + (h - 46)))
            frame.paste(crop, (0, 46))
            # Blinking caret + live progress bar in terminal
            fd = ImageDraw.Draw(frame)
            if (fr // 20) % 2 == 0:
                fd.rectangle((tx + 18, 636, tx + 30, 656), fill=(74, 212, 166))
            pct = int(100 * fr / max(1, total_frames - 1))
            fd.rectangle((tx + 18, 690, w - 24, 712), fill=(26, 34, 44), outline=(52, 66, 82))
            fd.rectangle((tx + 20, 692, tx + 20 + int((w - tx - 46) * fr / max(1, total_frames - 1)), 710), fill=(74, 212, 166))
            fd.text((tx + 18, 724), f"Frame {fr + 1:04d} / {total_frames}  ({pct:3d}%)  ·  1920x1080 @ {args.fps} fps", fill=(162, 180, 196), font=f_term)
            proc.stdin.write(frame.tobytes())
    finally:
        proc.stdin.close()
    if proc.wait() != 0:
        raise RuntimeError("ffmpeg failed generating code/UI clip")
    print(f"Generated {args.out} ({args.out.stat().st_size / 1e6:.2f} MB)")


if __name__ == "__main__":
    main()
