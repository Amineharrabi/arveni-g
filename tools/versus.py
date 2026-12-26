"""Compare two versions of one film, moment by moment.

  python tools/versus.py out/the-hat-gouache.mp4 out/g/the-hat-gouache.mp4 --cuts 5.5,10.5
  python tools/versus.py out/g/the-gift-paper.mp4 --cuts 5,10.5,17

With two films it saves a sheet, the first film on the left and the second on
the right. With one or two it reports size, length, sound, and every place where
the picture jumps although there is no cut, or stands completely still.
"""
import argparse
import json
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image

SMALL = (160, 90)


def ask(path):
    out = subprocess.run(["ffprobe", "-v", "error", "-count_packets", "-show_entries",
                          "stream=codec_type,codec_name,width,height,nb_read_packets,r_frame_rate,duration", "-of", "json", str(path)],
                         capture_output=True, text=True, check=True)
    streams = json.loads(out.stdout)["streams"]
    video = next(s for s in streams if s["codec_type"] == "video")
    audio = next((s for s in streams if s["codec_type"] == "audio"), None)
    up, down = map(int, video["r_frame_rate"].split("/"))
    return {"size": (video["width"], video["height"]), "frames": int(video["nb_read_packets"]), "fps": up / down,
            "sound": f"{audio['codec_name']} {float(audio['duration']):.2f}s" if audio else "none"}


def small_frames(path):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", str(path), "-vf", f"scale={SMALL[0]}:{SMALL[1]}:flags=area", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
                         capture_output=True, check=True).stdout
    return np.frombuffer(raw, np.uint8).reshape(-1, SMALL[1], SMALL[0], 3).astype(np.float32)


def loudness(path):
    said = subprocess.run(["ffmpeg", "-hide_banner", "-nostats", "-i", str(path), "-map", "0:a?", "-af", "ebur128=peak=true", "-f", "null", "-"],
                          capture_output=True, text=True).stderr
    tail = said[said.rfind("Summary:"):] if "Summary:" in said else ""
    pick = lambda key: next((line.split(":")[1].strip() for line in tail.splitlines() if line.strip().startswith(key + ":")), "?")
    return f"{pick('I')}, peak {pick('Peak')}" if tail else "no sound"


def still(path, t, width):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-ss", f"{t:.3f}", "-i", str(path), "-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"],
                         capture_output=True, check=True).stdout
    import io
    im = Image.open(io.BytesIO(raw)).convert("RGB")
    return im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)


def motion(path, info, cuts):
    f = small_frames(path)
    step = np.abs(np.diff(f, axis=0)).mean(axis=(1, 2, 3))
    at = (np.arange(len(step)) + 1) / info["fps"]
    # A look that holds a pose moves in steps, so a change is judged against the other changes around it
    moves = step > 0.02
    usual = np.median(step[moves]) if moves.any() else 0.0
    jumps = []
    for k in np.flatnonzero(step > 6):
        around = [step[j] for j in range(max(0, k - 12), min(len(step), k + 13)) if j != k and moves[j]]
        if step[k] > 2.5 * max(np.median(around) if around else 0.0, usual, 1.0):
            jumps.append((at[k], step[k]))
    is_cut = lambda t: any(abs(t - c) < 1.5 / info["fps"] for c in cuts)
    missing = [c for c in cuts if not any(abs(t - c) < 1.5 / info["fps"] for t, _ in jumps)]
    jumps = [f"{t:.2f}s ({s:.1f})" for t, s in jumps if not is_cut(t)]
    # Longest run of identical pictures. Looks that hold a pose repeat two or three on purpose.
    longest = run = 0
    for s in step:
        run = run + 1 if s < 0.02 else 0
        longest = max(longest, run)
    return f"usual change {usual:.2f}, jumps outside cuts: {', '.join(jumps) or 'none'}; cuts not seen: {missing or 'none'}; longest freeze {longest + 1 if longest else 0} frames"


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("films", nargs="+", type=Path)
    p.add_argument("--cuts", default="", help="film seconds where a new shot starts")
    p.add_argument("--at", default="", help="moments for the sheet; without it, evenly spread")
    p.add_argument("--count", type=int, default=12)
    p.add_argument("--out", type=Path)
    a = p.parse_args()
    cuts = [float(x) for x in a.cuts.split(",") if x]
    with ThreadPoolExecutor(4) as pool:
        infos = list(pool.map(ask, a.films))
        moves = list(pool.map(lambda x: motion(x[0], x[1], cuts), zip(a.films, infos)))
        louds = list(pool.map(loudness, a.films))
        for f, i, m, l in zip(a.films, infos, moves, louds):
            print(f"{f}\n  {i['size'][0]}x{i['size'][1]}, {i['frames']} frames at {i['fps']:g} fps = {i['frames'] / i['fps']:.2f}s, sound {i['sound']}, {l}\n  {m}")
        if len(a.films) != 2:
            return
        long = min(i["frames"] / i["fps"] for i in infos)
        times = [float(x) for x in a.at.split(",") if x] or [(k + 0.5) * long / a.count for k in range(a.count)]
        w = 480
        pairs = list(pool.map(lambda t: [still(f, t, w) for f in a.films], times))
    h = max(im.height for pair in pairs for im in pair)
    columns = 2
    rows = -(-len(times) // columns)
    sheet = Image.new("RGB", (columns * (2 * w + 12), rows * (h + 12)), "white")
    for k, pair in enumerate(pairs):
        for j, im in enumerate(pair):
            sheet.paste(im, (k % columns * (2 * w + 12) + j * w, k // columns * (h + 12)))
    target = a.out or a.films[1].with_name(f"versus-{a.films[1].stem}.png")
    sheet.save(target)
    print(f"sheet: {target}  moments: {', '.join(f'{t:.2f}' for t in times)}")


if __name__ == "__main__":
    main()
