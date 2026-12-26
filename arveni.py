"""arveni, prototype 0

  python arveni.py check  films/the-hat.arv
  python arveni.py still  films/the-hat.arv --look gouache --at 2.5,7,14
  python arveni.py render films/the-hat.arv --look gouache

The engine is plain JavaScript and WGSL running in headless Chrome. This file
serves it on localhost, receives finished frames and hands them to FFmpeg.
"""
import argparse
import http.server
import json
import mimetypes
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
from pathlib import Path

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "out"
BROWSERS = [
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "google-chrome", "chromium",
]


class Job:
    """Everything the page needs to know, and everything it sends back."""

    def __init__(self, config, name):
        self.config = config
        self.name = name
        self.done = threading.Event()
        self.failed = None
        self.encoder = None
        self.frames = 0
        self.total = 0
        self.started = time.time()
        self.last_seen = time.time()
        self.outputs = []
        self.score = None

    def frame(self, query, body):
        w, h = int(query["w"]), int(query["h"])
        if self.config["mode"] == "still":
            path = OUT / "stills" / f"{self.name}-{query['label']}.png"
            path.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(
                ["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba",
                 "-s", f"{w}x{h}", "-i", "-", "-frames:v", "1", "-pix_fmt", "rgb24", str(path)],
                input=body, check=True)
            self.outputs.append(path)
            print(f"  still {path.relative_to(ROOT)}", flush=True)
            return
        if self.encoder is None:
            path = OUT / f"{self.name}.mp4"
            path.parent.mkdir(parents=True, exist_ok=True)
            self.outputs.append(path)
            self.encoder = subprocess.Popen(
                ["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba",
                 "-s", f"{w}x{h}", "-r", query["fps"], "-i", "-",
                 "-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
                 "-c:v", "libx264", "-preset", "slow", "-crf", "15",
                 "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709",
                 "-movflags", "+faststart", str(path)],
                stdin=subprocess.PIPE)
        self.encoder.stdin.write(body)
        self.frames += 1
        self.total = int(query["total"])
        if self.frames % 24 == 0 or self.frames == self.total:
            rate = self.frames / (time.time() - self.started)
            print(f"  {self.frames}/{self.total} frames, {rate:.1f} fps", flush=True)


def make_handler(job):
    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, *args):
            pass

        def reply(self, code, body=b"", kind="text/plain"):
            self.send_response(code)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            path = urllib.parse.unquote(urllib.parse.urlparse(self.path).path)
            if path == "/job.json":
                return self.reply(200, json.dumps(job.config).encode(), "application/json")
            target = (ROOT / path.lstrip("/")).resolve()
            if ROOT not in target.parents or not target.is_file():
                return self.reply(404, b"not found")
            kind = "text/javascript" if target.suffix == ".js" else (
                mimetypes.guess_type(target.name)[0] or "text/plain; charset=utf-8")
            self.reply(200, target.read_bytes(), kind)

        def do_POST(self):
            url = urllib.parse.urlparse(self.path)
            query = dict(urllib.parse.parse_qsl(url.query))
            body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
            job.last_seen = time.time()
            try:
                if url.path == "/frame":
                    job.frame(query, body)
                elif url.path == "/log":
                    print("  " + body.decode("utf-8", "replace").replace("\n", "\n  "), flush=True)
                elif url.path == "/score":
                    job.score = json.loads(body)
                elif url.path == "/fail" and not job.done.is_set():  # closing the browser also "loses" the card
                    job.failed = body.decode("utf-8", "replace")
                    job.done.set()
                elif url.path == "/done":
                    job.done.set()
            except Exception as error:  # surface encoder trouble instead of hanging
                job.failed = f"{type(error).__name__}: {error}"
                job.done.set()
            self.reply(200, b"ok")

    return Handler


class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True

    def handle_error(self, request, client_address):
        # Chrome drops its open connections when we close it. That's expected.
        if not isinstance(sys.exc_info()[1], ConnectionError):
            super().handle_error(request, client_address)


def find_browser():
    for candidate in BROWSERS:
        if os.path.exists(candidate):
            return candidate
        found = shutil.which(candidate)
        if found:
            return found
    sys.exit("No Chrome or Edge found. The prototype engine needs one of them for WebGPU.")


def one_at_a_time():
    """Hold a local port while rendering, so two films never fight over the graphics card.

    The system frees the port even if a render crashes, which a lock file would not survive."""
    waiting = False
    while True:
        turn = socket.socket()
        try:
            turn.bind(("127.0.0.1", 47811))
            return turn
        except OSError:
            turn.close()
            if not waiting:
                print("  waiting for another render to finish", flush=True)
            waiting = True
            time.sleep(1)


def fitting_jobs(most=3):
    """Leave room for whatever else is using the graphics card."""
    try:
        free = subprocess.run(["nvidia-smi", "--query-gpu=memory.free", "--format=csv,noheader,nounits"],
                              capture_output=True, text=True, check=True).stdout.split()[0]
        return max(1, min(most, int(free) // 900))
    except (OSError, subprocess.CalledProcessError, ValueError, IndexError):
        return 1


def run(config, name, page="engine/index.html", patience=60):
    job = Job(config, name)
    server = Server(("127.0.0.1", 0), make_handler(job))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    profile = tempfile.mkdtemp(prefix="arveni-")
    browser = subprocess.Popen(
        [find_browser(), "--headless=new", f"--user-data-dir={profile}", "--no-first-run",
         "--no-default-browser-check", "--disable-extensions", "--enable-unsafe-webgpu",
         "--disable-background-timer-throttling", "--disable-renderer-backgrounding",
         f"http://127.0.0.1:{server.server_address[1]}/{page}"],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        while not job.done.wait(1):
            if browser.poll() is not None:
                job.failed = "The browser closed before the render finished."
                break
            if time.time() - job.last_seen > patience:
                job.failed = f"The engine went quiet for {patience} seconds."
                break
    finally:
        browser.terminate()
        try:
            browser.wait(10)
        except subprocess.TimeoutExpired:
            browser.kill()
        if job.encoder:
            job.encoder.stdin.close()
            job.encoder.wait()
        server.shutdown()
        shutil.rmtree(profile, ignore_errors=True)
    if job.failed:
        print("\n" + job.failed, file=sys.stderr)
        sys.exit(1)
    return job


def render_split(config, name, jobs):
    """Each worker draws a stretch of the film. FFmpeg joins them without re-encoding."""
    names = [f"{name}.part{i}" for i in range(jobs)]
    failures = []

    def work(i):
        for attempt in range(3):
            try:
                return run({**config, "part": [i, jobs]}, names[i])
            except SystemExit:
                print(f"  worker {i + 1} stopped, attempt {attempt + 1} of 3", file=sys.stderr, flush=True)
        failures.append(i)

    threads = [threading.Thread(target=work, args=(i,)) for i in range(jobs)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    parts = [OUT / f"{n}.mp4" for n in names]
    listing = OUT / f"{name}.parts.txt"
    try:
        if failures:
            sys.exit(f"{len(failures)} of {jobs} render workers failed, so no film was written.")
        listing.write_text("".join(f"file '{p.name}'\n" for p in parts), encoding="utf-8")
        subprocess.run(["ffmpeg", "-y", "-v", "error", "-f", "concat", "-safe", "0", "-i", str(listing),
                        "-c", "copy", "-movflags", "+faststart", str(OUT / f"{name}.mp4")], check=True)
    finally:
        for path in [*parts, listing]:
            path.unlink(missing_ok=True)


def add_sound(config, name):
    """Compose from the film's own timeline and lay it under the picture."""
    try:
        import sound
    except ImportError:
        return print("  no sound: it needs numpy (pip install numpy)")
    score = run({**config, "mode": "score"}, name).score
    film, track, silent = OUT / f"{name}.mp4", OUT / f"{name}.wav", OUT / f"{name}.silent.mp4"
    sound.compose(score, track)
    film.replace(silent)
    subprocess.run(["ffmpeg", "-y", "-v", "error", "-i", str(silent), "-i", str(track), "-c:v", "copy",
                    "-c:a", "aac", "-b:a", "224k", "-shortest", "-movflags", "+faststart", str(film)], check=True)
    silent.unlink()
    track.unlink()
    print("  sound added")


def main():
    parser = argparse.ArgumentParser(prog="arveni", description="Describe a world, render it in any look.")
    parser.add_argument("command", choices=["check", "still", "render"])
    parser.add_argument("film")
    parser.add_argument("--look", default="gouache")
    parser.add_argument("--at", default="0", help="seconds, comma separated (still)")
    parser.add_argument("--scale", type=float, default=1.0, help="render size multiplier")
    parser.add_argument("--silent", action="store_true", help="skip the soundtrack")
    parser.add_argument("--jobs", type=int, default=0, help="parallel render workers (default: what fits in free GPU memory)")
    args = parser.parse_args()

    film = Path(args.film).resolve()
    if ROOT not in film.parents or not film.is_file():
        sys.exit(f"Can't find {args.film} inside {ROOT}")
    config = {"mode": args.command, "film": film.relative_to(ROOT).as_posix(), "look": args.look,
              "at": [float(t) for t in args.at.split(",")], "scale": args.scale}
    started = time.time()
    name = f"{film.stem}-{args.look}"
    turn = one_at_a_time() if args.command == "render" else None
    jobs = args.jobs or fitting_jobs()
    if args.command == "render" and jobs > 1:
        print(f"  {jobs} workers", flush=True)
        render_split(config, name, jobs)
    else:
        run(config, name)
    if args.command == "render" and not args.silent:
        add_sound(config, name)
    if turn:
        turn.close()
    if args.command != "check":
        print(f"done in {time.time() - started:.1f}s")


if __name__ == "__main__":
    main()
