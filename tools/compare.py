"""One film, every look, in one video.

  python tools/compare.py the-hat gouache vector paper
  python tools/compare.py g/the-gift gouache vector paper clay --center 870 --first 5.3

The looks are frame-synced because they come from the same script, so this can
wipe from one to another in the middle of a movement. It ends with all of them
side by side, with the picture at --center (in pixels from the left) in the middle
of every panel. The first wipe comes at --first seconds: every look sets its own
title, so wait until the title is gone.
"""
import subprocess
import sys
from pathlib import Path

import numpy as np

OUT = Path(__file__).resolve().parent.parent / "out"
W, H, FPS = 1920, 1080, 24
SIZE = W * H * 3
SLANT = 0.32  # how far the wipe leans, as a fraction of the height


def reader(path):
    return subprocess.Popen(["ffmpeg", "-v", "error", "-i", str(path), "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                            stdout=subprocess.PIPE, bufsize=SIZE)


def ease(x):
    x = min(1.0, max(0.0, x))
    return x * x * (3 - 2 * x)


# Signed distance to a leaning edge, once per pixel
YY, XX = np.mgrid[0:H, 0:W].astype(np.float32)
LEAN = XX + (YY - H / 2) * SLANT


def over(base, top, edge):
    """Reveal `top` to the left of a leaning white line."""
    d = LEAN - edge
    a = np.clip(0.5 - d, 0, 1)[..., None]
    line = np.clip(3.0 - np.abs(d), 0, 1)[..., None]
    out = base * (1 - a) + top * a
    return out * (1 - line) + np.array([255, 250, 240], np.float32) * line


def main():
    args, options = sys.argv[1:], {"--center": 1085.0, "--first": 1.9}
    for o in options:
        if o in args:
            at = args.index(o)
            options[o] = float(args[at + 1])
            del args[at:at + 2]
    center, first = options["--center"], int(options["--first"] * FPS)
    name, looks = args[0], args[1:]
    films = [OUT / f"{name}-{look}.mp4" for look in looks]
    probe = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v", "-show_entries", "stream=nb_frames", "-of", "csv=p=0",
                            str(films[0])], capture_output=True, text=True, check=True)
    total = int(probe.stdout)
    streams = [reader(f) for f in films]
    target = OUT / f"{name}-every-look.mp4"
    writer = subprocess.Popen(["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
                               "-i", str(films[0]), "-map", "0:v", "-map", "1:a?", "-c:a", "copy",
                               "-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p", "-c:v", "libx264", "-preset", "medium", "-crf", "16",
                               "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart", str(target)],
                              stdin=subprocess.PIPE)
    n, finale = len(looks), total - int(2.6 * FPS)
    beat, wipe = int(1.9 * FPS), int(0.75 * FPS)
    reach = W + H * SLANT  # far enough to clear both corners
    for f in range(total):
        frames = [np.frombuffer(s.stdout.read(SIZE), np.uint8).reshape(H, W, 3).astype(np.float32) for s in streams]
        turn, into = divmod(max(0, f - first + beat), beat)
        out = frames[turn % n]
        if turn and into < wipe:
            out = over(frames[(turn - 1) % n], frames[turn % n], -H * SLANT / 2 + reach * ease(into / wipe))
        if f >= finale:
            out, panel = out.copy(), W / n
            for i in range(n - 1, -1, -1):
                shift = int(center - (i + 0.5) * panel)
                moved = np.roll(frames[i], -shift, axis=1)
                k = ease((f - finale - i * 4) / wipe)
                edge = (i + 1) * panel if i < n - 1 else W + H * SLANT
                out = over(out, moved, -H * SLANT / 2 + (edge + H * SLANT / 2) * k) if k > 0 else out
        writer.stdin.write(np.clip(out, 0, 255).astype(np.uint8).tobytes())
    writer.stdin.close()
    writer.wait()
    for s in streams:
        s.kill()
    print(target)


if __name__ == "__main__":
    main()
