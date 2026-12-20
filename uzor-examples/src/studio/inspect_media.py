"""Build a bounded Studio review packet. Python 3.10+, NumPy, Pillow and FFmpeg.

    python -B inspect_media.py take.mp4 --start 2.5 --duration 6 --out Proof
    python -B inspect_media.py E5h7mluTNh0 --start 1:49:08 --captions notes.vtt --lang ru --out Cues
    python -B inspect_media.py https://example.org/owned.m3u8 --allow-network --duration 8 --out Range

Use sources you are allowed to inspect. --allow-network permits one bounded
public YouTube, Kick or Twitch section through yt-dlp. By default links stay metadata-only.
An attached local copy overrides the network path. Supply it with --attach,
using --origin for a trimmed copy. Sidecar timestamps use source time unless
--caption-offset is supplied. Offline ASR requires a local Vosk model.

Remote input requires explicit consent. Direct files use a short-lived
loopback range adapter. HLS accepts same-origin, unencrypted MPEG-TS media
playlists, measured from the first listed segment. No cookies, provider API
keys, browser state, redirects, page extraction or persisted delivery URLs.
In music mode --studio runs native --analyze. Speech keeps one source mix.
Use --face-model with --extract for an editable recorded performance.
"""

import argparse
from bisect import bisect_right
from contextlib import contextmanager, nullcontext
from fractions import Fraction
import hashlib
import html
import http.client
from http.server import BaseHTTPRequestHandler, HTTPServer
import ipaddress
import json
import math
from pathlib import Path
import re
import socket
import subprocess
from tempfile import TemporaryDirectory, mkdtemp
import threading
import time
from urllib.parse import parse_qs, urljoin, urlsplit
import wave

RATE = 48000
WIDTH, HEIGHT = 192, 108
MAX_FRAMES = 2048
MAX_BYTES = 64 << 20
YOUTUBE = {"youtube.com", "www.youtube.com", "m.youtube.com", "music.youtube.com",
           "youtu.be", "www.youtube-nocookie.com"}
FORMATS = {"mp4": "mov", "m4v": "mov", "m4a": "mov", "m4s": "mov", "mov": "mov",
           "mkv": "matroska", "webm": "matroska", "ts": "mpegts", "avi": "avi",
           "wav": "wav", "flac": "flac", "mp3": "mp3", "ogg": "ogg", "opus": "ogg",
           "aac": "aac", "mpg": "mpeg", "mpeg": "mpeg"}


def seconds(value):
    """Seconds, MM:SS, HH:MM:SS or a platform time hint such as 1h49m8s."""
    value = str(value).strip().lower().replace(",", ".")
    if re.fullmatch(r"\d+(?::\d{1,2}){0,2}(?:\.\d+)?", value):
        result = Fraction()
        for i, part in enumerate(value.split(":")):
            if i and Fraction(part) >= 60:
                raise ValueError("minutes and seconds must be below 60")
            result = 60 * result + Fraction(part)
        return result
    match = re.fullmatch(r"(?:(\d+)h)?(?:(\d+)m)?(?:(\d+(?:\.\d+)?)s)?", value)
    if value and match:
        return sum(Fraction(p or 0) * k for p, k in zip(match.groups(), (3600, 60, 1)))
    raise ValueError("invalid time, use seconds or HH:MM:SS.mmm")


def sec(t):
    return round(float(t), 9)


def provider(value):
    if re.fullmatch(r"[\w-]{11}", value, re.ASCII) and not Path(value).is_file():
        value = "https://youtu.be/" + value
    url = urlsplit(value)
    if not url.scheme or (len(url.scheme) == 1 and value[1:2] == ":"):
        return {"provider": "file", "name": Path(value).name}, Fraction()
    if url.scheme not in ("http", "https") or not url.hostname or url.username is not None:
        raise ValueError("expected a local file, YouTube ID or HTTP(S) URL without user info")
    params = {**parse_qs(url.fragment), **parse_qs(url.query)}
    hint = seconds(params.get("t", params.get("start", ["0"]))[0])
    from broadcast import platform
    service = platform(url, sec(hint))
    if service:
        return service, hint
    if url.hostname in YOUTUBE:
        parts = url.path.strip("/").split("/")
        code = params.get("v", [""])[0]
        if url.hostname == "youtu.be":
            code = parts[0]
        elif len(parts) == 2 and parts[0] in ("shorts", "embed", "live"):
            code = parts[1]
        if not re.fullmatch(r"[a-zA-Z0-9_-]{11}", code):
            raise ValueError("invalid YouTube video ID")
        link = f"https://www.youtube.com/watch?v={code}&t={int(hint)}s"
        return {"provider": "youtube", "id": code, "link": link, "hint_s": sec(hint)}, hint
    host = url.hostname.lower().rstrip(".")
    if any(host == h or host.endswith("." + h) for h in ("youtube.com", "googlevideo.com", "youtube-nocookie.com")):
        raise ValueError("use a YouTube watch link or video ID")
    return {"provider": "hls" if url.path.lower().endswith(".m3u8") else "http",
            "host": host, "hint_s": sec(hint)}, hint


def captions(path, start, end, offset, language, kind, query):
    """Keep source intervals across both edges of the requested window."""
    if not path:
        return {"status": "not_supplied", "coverage": [], "cues": []}
    if not path.is_file() or path.stat().st_size > 8 << 20:
        raise ValueError("expected a local SRT or WebVTT file up to 8 MiB")
    data = path.read_bytes()
    text = data.decode("utf-8-sig").replace("\r\n", "\n").replace("\r", "\n")
    rows, seen = [], set()
    for block in re.split(r"\n[ \t]*\n+", text.strip()):
        lines = block.splitlines()
        if not lines or lines[0].startswith(("NOTE", "STYLE", "REGION")):
            continue
        i = next((i for i, line in enumerate(lines[:2]) if "-->" in line), None)
        if i is None:
            continue
        left, right = lines[i].split("-->", 1)
        if not right.split():
            raise ValueError("caption cue has no end time")
        a, b = seconds(left) + offset, seconds(right.split()[0]) + offset
        if b <= a:
            raise ValueError("caption cue has a nonpositive duration")
        body = "\n".join(lines[i+1:]).strip()
        voice = re.match(r"<v(?:\.[^ >]+)? ([^>]+)>", body)
        speaker = html.unescape(voice[1]) if voice else None
        words = html.unescape(re.sub(r"<[^>]*>", "", body)).strip()
        if not words or (a, b, words, speaker) in seen:
            continue
        seen.add((a, b, words, speaker))
        if a < end and b > start:
            rows.append(dict(start_s=sec(a), end_s=sec(b), text=words, speaker=speaker,
                             match=bool(query and query.casefold() in words.casefold())))
    if not seen:
        raise ValueError("no timed SRT/WebVTT cues")
    rows.sort(key=lambda c: c["start_s"])
    return dict(status="available" if rows else "outside_window", sha256=hashlib.sha256(data).hexdigest(),
                language=language, origin=kind, timing="cue", cues=rows,
                coverage=[[max(sec(start), c["start_s"]), min(sec(end), c["end_s"])] for c in rows])


# A congested local media volume can take longer than network requests.
# Keep the network watchdog independent of the local decoding budget.
LOCAL_TIMEOUT = 0


def run(cmd, timeout=60):
    if LOCAL_TIMEOUT and "-protocol_whitelist" in cmd and (cmd[cmd.index("-protocol_whitelist")+1]=="file"
            or any(str(v).startswith("http://127.0.0.1:") for v in cmd)):
        timeout=max(timeout,LOCAL_TIMEOUT)
    try:
        p = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, timeout=timeout,
                           creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    except subprocess.TimeoutExpired as e:
        raise ValueError(f"{Path(cmd[0]).name} timed out") from e
    if p.returncode:
        # Diagnostics can include delivery tokens, private filenames or stream titles.
        raise ValueError(f"{Path(cmd[0]).name} failed with status {p.returncode}")
    return p.stdout, p.stderr.decode("utf-8", "replace")


class Remote:
    """One user-approved origin, one pinned address, a shared byte and time budget."""
    def __init__(self, value, loopback):
        url = urlsplit(value)
        self.origin = (url.scheme, url.hostname, url.port)
        self.port = url.port or (443 if url.scheme == "https" else 80)
        addresses = socket.getaddrinfo(url.hostname, self.port, type=socket.SOCK_STREAM)
        self.ip = addresses[0][4][0]
        address = ipaddress.ip_address(self.ip)
        if address.is_multicast or not (address.is_global or (address.is_loopback and loopback)):
            raise ValueError("private destination refused, use --allow-loopback only for a local fixture")
        self.used, self.requests = 0, 0
        self.expires = time.monotonic() + 90
        self.failure = None

    @contextmanager
    def open(self, value, byte_range=None):
        url = urlsplit(value)
        if self.origin != (url.scheme, url.hostname, url.port) or url.username is not None:
            raise ValueError("off-origin segment or user info refused")
        self.requests += 1
        if self.requests > 96 or time.monotonic() > self.expires:
            raise ValueError("request budget exhausted")
        target = url.path or "/"
        if url.query:
            target += "?" + url.query
        cls = http.client.HTTPSConnection if url.scheme == "https" else http.client.HTTPConnection
        conn = cls(url.hostname, self.port, timeout=8)
        # Preserve the original Host header and TLS name while preventing DNS rebinding.
        conn._create_connection = lambda *a, **kw: socket.create_connection((self.ip, self.port), timeout=8)
        try:
            conn.request("GET", target, headers={"Range": byte_range} if byte_range else {})
            response = conn.getresponse()
            if response.status not in (200, 206):
                raise ValueError(f"origin returned HTTP {response.status}, redirects disabled")
            if response.getheader("Content-Encoding", "identity") != "identity":
                raise ValueError("encoded HTTP bodies unsupported")
            yield response
        finally:
            conn.close()

    def chunks(self, response, limit=MAX_BYTES):
        while True:
            if time.monotonic() > self.expires:
                raise ValueError("HTTP time limit exceeded")
            block = response.read(min(65536, 1 + limit, 1 + MAX_BYTES - self.used))
            if not block:
                break
            self.used += len(block)
            limit -= len(block)
            if self.used > MAX_BYTES or limit < 0:
                raise ValueError("HTTP byte limit exceeded")
            yield block

    @contextmanager
    def direct(self, value):
        # FFmpeg sees only an ephemeral loopback file, never the delivery URL.
        remote = self
        route = getattr(remote, "route", "/source")

        class Gate(BaseHTTPRequestHandler):
            timeout = 8

            def log_message(self, *args):
                pass

            def do_GET(self):
                span = self.headers.get("Range", "bytes=0-")
                if self.path != route or not re.fullmatch(r"bytes=\d+-\d*", span):
                    self.send_error(400)
                    return
                try:
                    with remote.open(value, span) as src:
                        if span != "bytes=0-" and src.status != 206:
                            raise ValueError("server does not honor byte ranges")
                        self.send_response(src.status)
                        for key in ("Content-Range", "Content-Length", "Accept-Ranges"):
                            header = src.getheader(key)
                            if header and re.fullmatch(r"[\w \-/*]+", header, re.ASCII):
                                self.send_header(key, header)
                        self.end_headers()
                        for block in remote.chunks(src):
                            self.wfile.write(block)
                except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
                    pass  # The decoder often closes one request to seek elsewhere.
                except (ValueError, OSError, http.client.HTTPException) as e:
                    remote.failure = str(e) if isinstance(e, ValueError) and not isinstance(e, UnicodeError) else "origin unavailable"
                    self.close_connection = True

        with HTTPServer(("127.0.0.1", 0), Gate) as gate:
            thread = threading.Thread(target=gate.serve_forever, args=(0.1,), daemon=True)
            thread.start()
            try:
                yield f"http://127.0.0.1:{gate.server_port}{route}"
            finally:
                gate.shutdown()
                thread.join()

    def hls(self, value, start, end, path):
        # Resolve only the requested media segments. No nested playlists, key
        # loading, discontinuity stitching or page-provided local file paths.
        with self.open(value) as f:
            raw = b"".join(self.chunks(f, 512 << 10))
        lines = raw.decode("utf-8-sig").splitlines()
        if not lines or lines[0].strip() != "#EXTM3U":
            raise ValueError("expected an HLS playlist")
        elapsed, pending = Fraction(), None
        selected = []
        for line in map(str.strip, lines):
            if line.startswith(("#EXT-X-STREAM-INF", "#EXT-X-KEY", "#EXT-X-MAP", "#EXT-X-BYTERANGE",
                                "#EXT-X-DISCONTINUITY", "#EXT-X-GAP", "#EXT-X-I-FRAMES-ONLY")):
                raise ValueError("supply a continuous, unencrypted MPEG-TS media playlist")
            if line.startswith("#EXTINF:"):
                pending = seconds(line.split(":", 1)[1].split(",", 1)[0])
            elif line and not line.startswith("#"):
                if not pending or pending <= 0:
                    raise ValueError("missing HLS segment duration")
                if elapsed < end and elapsed + pending > start:
                    if pending > 30 or len(selected) >= 48:
                        raise ValueError("HLS segment budget exceeded")
                    selected.append((elapsed, urljoin(value, line)))
                elapsed += pending
                pending = None
        if not selected:
            raise ValueError("window outside the listed HLS segments")
        with path.open("xb") as file:
            for _, segment in selected:
                with self.open(segment) as f:
                    for part in self.chunks(f):
                        file.write(part)
        return selected[0][0], dict(playlist_sha256=hashlib.sha256(raw).hexdigest(),
                                    segments=len(selected), listed_s=sec(elapsed),
                                    clock="seconds since start of supplied playlist snapshot")


@contextmanager
def input_args(opts, source, start, end, work):
    mode = source["provider"]
    remote = None
    protocols = "file"
    origin = seconds(opts.origin)
    if mode in ("kick","twitch") and opts.allow_network and not opts.attach:
        from broadcast import window
        path = window(source,start,end,work)
        origin,fmt=start,"mov"
    elif mode == "youtube" and opts.allow_network and not opts.attach:
        from media_window import youtube
        path = youtube(source,start,end,work,run)
        origin,fmt=start,"mov"
    elif opts.attach or mode == "file":
        path = Path(opts.attach or opts.source).resolve(strict=True)
        if not path.is_file():
            raise ValueError("attachment must be a regular file")
        fmt = FORMATS.get(path.suffix.lower().lstrip("."))
        root = getattr(opts, "work_root", None)
        if fmt and root and path.drive.casefold() != root.drive.casefold():
            from source_blocks import LocalBlocks
            blocks = LocalBlocks(path, root)
            source.update(bytes=blocks.size, head_tail_sha256=blocks.fingerprint(), access="local")
            try:
                with Remote.direct(blocks, None) as local:
                    # MOV probes can keep the first connection open during a
                    # seek to the tail. Bound each local GET so the serial
                    # gate finishes that request before serving the seek.
                    yield ["-protocol_whitelist", "http,tcp", "-request_size", "262144",
                           "-initial_request_size", "65536", "-f", fmt, "-i", local], origin
            finally:
                try:
                    source["localBlocks"] = blocks.receipt()
                except (ValueError, OSError):
                    source["localBlocksError"] = True
                    raise
            return
        with path.open("rb") as f:
            size = path.stat().st_size
            prefix = f.read(65536)
            f.seek(max(0, size - 65536))
            digest = hashlib.sha256(prefix + f.read(65536)).hexdigest()
        source.update(bytes=size, head_tail_sha256=digest, access="local")
    else:
        if not opts.allow_network:
            raise ValueError("network disabled, use --allow-network for an authorized direct source")
        remote = Remote(opts.source, opts.allow_loopback)
        if mode == "hls":
            path, fmt = work / "segments.ts", "mpegts"
            base, details = remote.hls(opts.source, start-origin, end-origin, path)
            origin += base
            source.update(access="selected_segments", **details)
        else:
            fmt = FORMATS.get(Path(urlsplit(opts.source).path).suffix.lower().lstrip("."))
            if not fmt:
                raise ValueError("expected a direct media filename, not a page or provider link")
            source.update(access="direct")
            with remote.direct(opts.source) as local:
                try:
                    yield ["-protocol_whitelist", "http,tcp", "-f", fmt, "-i", local], origin
                finally:
                    source["transfer_bytes"] = remote.used
                    if remote.failure:
                        source["transport_issue"] = remote.failure
            return
        source["transfer_bytes"] = remote.used
    if not fmt:
        raise ValueError("unsupported local media extension")
    yield ["-protocol_whitelist", protocols, "-f", fmt, "-i", str(path)], origin


def save(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2, allow_nan=False) + "\n", encoding="utf-8")


def probe(args):
    fields = ("format=start_time,duration:stream=index,codec_type,width,height,time_base,codec_name,"
              "start_time,duration,avg_frame_rate:stream_disposition=attached_pic:stream_tags=language:"
              "chapter=start_time,end_time:chapter_tags=title")
    raw, _ = run(["ffprobe", "-v", "error", "-show_entries", fields, "-of", "json", *args])
    return json.loads(raw)


def decode(args, index, begin, end, clock, video):
    # Seek near the target, then select by original timestamps, including the
    # frame straddling the left edge. Keep one following frame for VFR timing.
    seek = max(0, begin - 1)
    if end <= 0:
        raise ValueError("requested window precedes the attached source")
    stop = end + clock + Fraction(1, 4)
    cmd = ["ffmpeg", "-nostdin", "-hide_banner", "-nostats", "-v", "info", "-copyts",
           "-threads", "1", "-filter_threads", "1"]
    if video:
        cmd += ["-max_pixels", "16777216"]
    if seek:
        cmd += ["-ss", f"{sec(seek):.9f}"]
    cmd += [*args, "-map", f"0:{index}"]
    if video:
        vf = (f"trim=end={sec(stop):.9f},trim=end_frame={MAX_FRAMES},scale={WIDTH}:{HEIGHT}:force_original_aspect_ratio=decrease,"
              f"pad={WIDTH}:{HEIGHT}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=rgb24,showinfo")
        cmd += ["-vf", vf, "-fps_mode", "passthrough", "-frames:v", str(MAX_FRAMES),
                "-f", "rawvideo", "pipe:1"]
    else:
        af = (f"atrim=end={sec(stop):.9f},atrim=duration=32,aresample={RATE},asettb=1/{RATE},"
              "aformat=sample_fmts=s16:channel_layouts=stereo,ashowinfo")
        cmd += ["-af", af, "-ac", "2", "-ar", str(RATE), "-f", "s16le", "pipe:1"]
    return run(cmd)


def picture(raw, log, track, offset, start, end, threshold):
    import numpy as np
    # The filter graph can use a different rational time base than the container.
    base = re.findall(r"config in time_base:\s*(\d+/\d+)", log)
    rows = re.findall(r"\bn:\s*\d+\s+pts:\s*(-?\d+)\s+pts_time:([^\r\n]+)", log)
    if len(set(base)) != 1 or not rows or len(raw) != len(rows) * WIDTH * HEIGHT * 3:
        raise ValueError("no picture or mismatched decoded frames and PTS")
    unit = Fraction(base[0])
    pts = [int(p) for p, _ in rows]
    if any(b <= a for a, b in zip(pts, pts[1:])):
        raise ValueError("non-increasing picture clock, select a continuous interval")
    images = np.frombuffer(raw, np.uint8).reshape((-1, HEIGHT, WIDTH, 3))
    frames, changes, spans = [], [], []
    prev, older = None, None
    for i, (_, meta) in enumerate(rows):
        t = offset + unit * pts[i]
        dur = re.search(r"\bduration:\s*(\d+)", meta)
        if i + 1 < len(pts):
            stop = offset + unit * pts[i+1]
            if dur and int(dur[1]) and stop > t + (int(dur[1]) + 1) * unit:
                stop = t + unit * int(dur[1])
        elif dur and int(dur[1]):
            stop = t + unit * int(dur[1])
        else:
            stop = t + unit  # No measured duration for this final frame.
        if t >= end or stop <= start:
            continue
        a, b = max(t, start), min(stop, end)
        if spans and spans[-1][1] == sec(a):
            spans[-1][1] = sec(b)
        else:
            spans.append([sec(a), sec(b)])
        if frames and frames[-1][1] < t:
            prev, older = None, None
        frames.append((t, stop, pts[i], images[i]))
        tiny = images[i, ::2, ::2].astype(np.int16)
        if prev is not None:
            delta = float(np.abs(tiny - prev).mean()) / 255
            if delta >= threshold:
                kind = "change"
                if older is not None and changes and changes[-1]["right_pts"] == pts[i-1]:
                    if np.abs(tiny - older).mean() < 255 * threshold / 2:
                        changes[-1]["kind"], kind = "possible_flash_in", "possible_flash_out"
                changes.append(dict(kind=kind, source_s=sec(t), left_pts=pts[i-1], right_pts=pts[i],
                                    score=round(delta, 6), review="pending"))
        older, prev = prev, tiny
    if not frames:
        raise ValueError("no picture in requested window")
    report = dict(status="available", stream=track["index"], coverage=spans, time_base=base[0],
                  source_offset_s=sec(offset), first_pts=frames[0][2], last_pts=frames[-1][2],
                  frame_count=len(frames), frame_limit_reached=len(rows) == MAX_FRAMES,
                  proxy=[WIDTH, HEIGHT], detector="mean absolute RGB difference on half-size proxy",
                  threshold=threshold, candidates=changes, proxy_sha256=hashlib.sha256(raw).hexdigest())
    return report, frames


def local_changes(frames, output, hot):
    """Measure changed pixels, not camera semantics. Never compare across a PTS gap."""
    import numpy as np
    from PIL import Image, ImageDraw
    cols, rows = 24, 14
    xs = np.arange(cols+1)*WIDTH//cols
    ys = np.arange(rows+1)*HEIGHT//rows
    counts = np.outer(np.diff(ys), np.diff(xs))
    history, pairs = [], []
    for i, (left, right) in enumerate(zip(frames, frames[1:])):
        if left[1] < right[0]:
            continue
        delta = np.abs(right[3].astype(np.int16)-left[3]).mean(axis=2)
        cells = np.add.reduceat(np.add.reduceat(delta, ys[:-1], axis=0), xs[:-1], axis=1)/counts
        heat = np.rint(cells).astype(np.uint8)
        row, col = np.unravel_index(heat.argmax(), heat.shape)
        peak = int(heat[row, col])
        # Region around the strongest change. Local motion survives even
        # when the average stays below the global cut threshold.
        active = heat >= max(10, peak * .45)
        stack, component = [(row,col)], []
        while stack:
            y,x = stack.pop()
            if 0 <= y < rows and 0 <= x < cols and active[y,x]:
                active[y,x] = False
                component.append((y,x))
                stack.extend(((y,x+1),(y,x-1),(y+1,x),(y-1,x)))
        bounds = None
        if component:
            yy,xx = zip(*component)
            bounds = [int(xs[min(xx)]), int(ys[min(yy)]), int(xs[max(xx)+1]), int(ys[max(yy)+1])]
        area = float((heat >= 10).mean())
        change = dict(source_s=sec(right[0]), pts=[left[2],right[2]], peak=peak,
                      mean=round(float(delta.mean()),3), area=round(area,4), bounds=bounds,
                      heat=heat.ravel().tolist())
        if peak >= 10:
            pairs.append((i,change))
        history.append(change)
    # Suppress near-identical adjacent impacts. Alternate close detail and broad changes.
    selected = []
    detail = sorted(pairs, key=lambda x: -x[1]["peak"]*(1-x[1]["area"]))
    broad = sorted(pairs, key=lambda x: -x[1]["mean"])
    for pair in zip(detail,broad):
        for i,event in pair:
            if len(selected) < hot and all(abs(e["source_s"]-event["source_s"])>.20 for _,e in selected):
                selected.append((i,event))
    selected.sort(key=lambda t: t[0])
    path = None
    if selected:
        sheet = Image.new("RGB", (WIDTH*3+16,(HEIGHT+24)*len(selected)+4), "#10141a")
        for j,(i,event) in enumerate(selected):
            y = j*(HEIGHT+24)+4
            heat = np.array(event["heat"], dtype=np.uint8).reshape((rows,cols))
            field = np.zeros((HEIGHT,WIDTH),dtype=np.uint8)
            for k in range(rows):
                field[ys[k]:ys[k+1]] = np.repeat(heat[k],np.diff(xs))
            layer = Image.fromarray(np.minimum(255,field.astype(np.uint16)*3).astype(np.uint8))
            now = Image.fromarray(frames[i+1][3])
            view = Image.composite(Image.new("RGB",now.size,"#ff6436"),now.convert("L").convert("RGB"),layer)
            if event["bounds"]:
                ImageDraw.Draw(view).rectangle(event["bounds"],outline="#b7ffc2")
            for x,tile in enumerate((Image.fromarray(frames[i][3]), now, view)):
                sheet.paste(tile,(4+x*(WIDTH+4),y))
            ImageDraw.Draw(sheet).text((6,y+HEIGHT+2),
                f"{event['source_s']:.3f}s   PTS {event['pts']}   changed cells {100*event['area']:.1f}%   peak {event['peak']}",fill="#dce8f4")
        path = "changes.jpg"
        sheet.save(output / path, quality=94)
    save(output / "changes.json", dict(metric="mean absolute RGB change, 0..255", grid=[cols,rows],
         rect="left top right bottom, exclusive", proxy=[WIDTH,HEIGHT], stack=history))
    return dict(stack="changes.json", sheet=path, pairs=len(history), selected=[e["pts"] for _,e in selected],
                highlights=[{k:v for k,v in e.items() if k!="heat"} for _,e in selected])


def sound(raw, log, track, offset, start, end, musical=True):
    import numpy as np
    from analysis import listen
    rows = re.findall(r"\bn:\s*\d+\s+pts:\s*(-?\d+)[^\r\n]*?\bnb_samples:\s*(\d+)", log)
    pcm = np.frombuffer(raw, "<i2").reshape(-1, 2)
    if not rows or len(pcm) != sum(int(n) for _, n in rows):
        raise ValueError("no sound or mismatched decoded samples and PTS")
    # Keep gaps separate. Permit one coarse input tick of rounding jitter.
    tolerance = max(1, min(48, math.ceil(RATE * Fraction(track["time_base"]))))
    groups, cursor, expected = [], 0, None
    for pts, length in rows:
        t, n = int(pts) + round(offset * RATE), int(length)
        if expected is not None and abs(t - expected) <= tolerance:
            t = expected
        if expected is not None and t < expected:
            raise ValueError("overlapping audio packets, select a continuous interval")
        expected = t + n
        a, b = max(round(start * RATE), t), min(round(end * RATE), t + n)
        if b > a:
            if groups and groups[-1][1] == a:
                groups[-1][1] = b
            else:
                groups.append([a, b, cursor + a - t])
        cursor += n
    if not groups:
        raise ValueError("no sound in requested window")
    events, coverage, levels = [], [], []
    for a, b, i in groups:
        y = pcm[i:i+b-a]
        x = listen.samples(y)
        coverage.append([sec(a / RATE), sec(b / RATE)])
        levels.append(listen.levels(listen.readings(x), np.abs(x).max(axis=0)))
        if musical and len(y) >= listen.N:
            for hit in listen.attacks(y, Fraction(RATE), None):
                sample = a + int(hit["sample"])
                events.append(dict(sample=sample, source_s=sec(sample / RATE),
                                   rms_20ms_dbfs=hit["rms_20ms_dbfs"], peak_20ms_dbfs=hit["peak_20ms_dbfs"]))
    report = dict(status="available", stream=track["index"], coverage=coverage,
                  clock="source at 48000 Hz", jitter_tolerance_samples=tolerance,
                  levels_by_interval=levels, attacks=events, detector="listen spectral flux and onset refinement" if musical else None)
    return report, (groups[0][0], y) if len(groups) == 1 else None


def music(studio, segment, work, out, retain=False):
    if segment is None:
        raise ValueError("select continuous sound before estimating music")
    sample, pcm = segment
    wav, project = (out / "mix.wav",out / "Project") if retain else (work / "mix.wav",work / "analysis")
    with wave.open(str(wav), "wb") as w:
        w.setparams((2, 2, RATE, 0, "NONE", "NONE"))
        w.writeframes(pcm.tobytes())
    run([str(studio.resolve(strict=True)), "--analyze", str(project), str(wav)], timeout=300)
    data = json.loads((project / "score.json").read_bytes())["transcription"]
    data.update(source_origin_sample=sample, clock="samples relative to source_origin_sample",
                interpretation="Musical estimates only. Recurrence can also arise from speech.")
    save(out / "music.json", data)
    return dict(status="estimated", file="music.json", bpm_candidate=data["bpm"],
                tempo_source=data.get("tempoSource"), key=data.get("key"), evidence=data.get("evidence"),
                pitch_model=data.get("pitchModel"), stem_model=data.get("stemModel"),
                recurrence=data["confidence"])


def storyboard(out, frames, report, origin, start, end, hot, query):
    """Select by source PTS. Keep original times separate from 30 fps review slots."""
    from PIL import Image, ImageDraw
    times = [f[0] for f in frames]
    chosen = {}

    def mark(i, reason):
        if 0 <= i < len(frames):
            chosen.setdefault(i, set()).add(reason)

    def locate(t, reason):
        i = bisect_right(times, t) - 1
        if i >= 0 and t < frames[i][1]:
            mark(i, reason)

    mark(0, "start")
    mark(len(frames) - 1, "end")
    for i in range(math.ceil((end-start)/2)):
        locate(start + i * 2, "overview")
    changes = report["video"]["candidates"]
    by_pts = {row[2]: i for i, row in enumerate(frames)}
    for pair in report["video"].get("changes", {}).get("selected", []):
        mark(by_pts[pair[1]], "motion")
    for change in sorted(changes, key=lambda x: -x["score"])[:hot]:
        i = by_pts[change["right_pts"]]
        for j, name in enumerate(("before", "change", "after"), i-1):
            mark(j, name)
    attacks = report["audio"].get("attacks", [])
    for hit in sorted(attacks, key=lambda h: h["rms_20ms_dbfs"] if h["rms_20ms_dbfs"] is not None else -999,
                      reverse=True)[:hot]:
        locate(Fraction(hit["sample"], RATE), "attack")
    cues = [c for c in report["text"]["cues"] if not query or c["match"]]
    for cue in cues[:32]:
        locate(max(start, Fraction(str(cue["start_s"]))), "text")
    cols = min(4, len(chosen))
    sheet = Image.new("RGB", (cols*WIDTH, math.ceil(len(chosen)/cols)*(HEIGHT+20)), "#171920")
    draw = ImageDraw.Draw(sheet)
    shots = []
    for tile, (index, reasons) in enumerate(sorted(chosen.items())):
        t, stop, pts, image = frames[index]
        at = max(t, start)
        x, y = tile % cols * WIDTH, tile // cols * (HEIGHT+20)
        sheet.paste(Image.fromarray(image), (x, y))
        tags = sorted(reasons)
        draw.text((x+3, y+HEIGHT+2), f"{sec(t):.3f}s  {' '.join(tags)[:21]}", fill="#f3f3ea")
        shots.append(dict(frame=max(0, int((at-origin)*30)), window_frame=int((at-start)*30),
                          source_s=sec(t), end_s=sec(stop), source_pts=pts, tile=tile, reasons=tags))
    sheet.save(out / "board.jpg", quality=92)
    save(out / "story.json", dict(shots=shots, fps=30, frame_origin_s=sec(origin),
                                  window_origin_s=sec(start), source_time_base=report["video"]["time_base"]))
    return dict(status="available", sheet="board.jpg", story="story.json", count=len(shots),
                frame_reference="30 fps Studio project from same source, original PTS retained")


ERRORS = (ValueError, OSError, http.client.HTTPException, ImportError, KeyError, ZeroDivisionError)


def brief(out, report, hot):
    """Bounded evidence index. Coincidence on the source clock does not imply causality."""
    video, audio, text = (report[k] for k in ("video", "audio", "text"))
    changes = video.get("changes", {})
    project = report["project"]
    events = []
    if report["board"]["status"] == "available":
        story = json.loads((out / "story.json").read_bytes())
        motion = {x["pts"][1]: x for x in changes.get("highlights", [])}
        for shot in story["shots"]:
            event = dict(shot)
            if shot["source_pts"] in motion:
                event["motion"] = motion[shot["source_pts"]]
            events.append(event)
    hits = audio.get("attacks", [])
    for onset in sorted(hits, key=lambda h: h["rms_20ms_dbfs"] if h["rms_20ms_dbfs"] is not None else -999,
                        reverse=True)[:hot]:
        events.append(dict(onset, reasons=["audio_onset"]))
    # Keep speech navigable for audio-only inputs and for cues in picture gaps.
    for i,cue in enumerate(text["cues"][:32]):
        events.append(dict(source_s=cue["start_s"], end_s=cue["end_s"], cue=i, reasons=["cue_start"]))
    for event in events:
        t = event["source_s"]
        event["speech"] = []
        for i,c in enumerate(text["cues"]):
            if c["start_s"] <= t < c["end_s"]:
                item = dict(cue=i, text=c["text"][:180])
                word = next((w for w in c.get("words", []) if w["start_s"] <= t < w["end_s"]), None)
                if word:
                    item["word"] = word
                event["speech"].append(item)
                if len(event["speech"]) == 3:
                    break
    files = ("report.json","events.json","audio-index.json","scene-index.json","platform.json","board.jpg","story.json","changes.jpg","changes.json","Frames/index.json",
             "transcript.json","transcript.vtt","mix.wav","Samples/index.json","music.json","Project/sequence.mid",
             "Project/score.json")
    return dict(schema="uzor.studio.brief.v1", status=report["status"], mode=report["mode"],
                window=report["window"], clock="source seconds, [start,end)", source_time_base=video.get("time_base"),
                capabilities=report["capabilities"], event_index=report.get("events"),
                speakerTracks=report.get("acoustics",{}).get("tracks",[]),
                cameraCandidate=report.get("scene",{}).get("cameraCandidate"), files=[name for name in files if (out/name).is_file()],
                frames=video.get("frame_count",0), frame_limit_reached=video.get("frame_limit_reached",False),
                proxy_px=video.get("proxy"), changed_pairs_measured=changes.get("pairs",0),
                audio_coverage=audio["coverage"], mix_origin_sample=project.get("source_origin_sample") if project.get("mix") else None,
                rate=RATE, channels=project.get("channels"), music=report["music"], onsets=len(hits),
                text_origin=text.get("origin"), cue_count=len(text["cues"]), cue_starts_included=min(32,len(text["cues"])),
                events=sorted(events,key=lambda e:e["source_s"]))


def issue(error):
    # Avoid exposing private paths and request parameters in shared packets.
    if isinstance(error, ImportError):
        return "missing dependency: " + str(error.name)
    if isinstance(error, FileNotFoundError):
        return "requested file or executable not found"
    if isinstance(error, UnicodeError):
        return "invalid text encoding"
    return str(error) if isinstance(error, ValueError) else type(error).__name__


def inspect(opts, source, start, end):
    out = opts.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    source.update(usage="review_only", observed_utc=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()))
    musical=opts.mode in ("music","mixed")
    report = dict(schema="uzor.studio.review.v1", source=source, mode=opts.mode,
                  window=dict(start_s=sec(start), end_s=sec(end), interval="[start,end)"),
                  video=dict(status="unavailable", coverage=[]), audio=dict(status="unavailable", coverage=[]),
                  text=dict(status="not_supplied", coverage=[], cues=[]),
                  board=dict(status="unavailable"), chapters=[], issues=[],
                  music=dict(status="unavailable" if opts.studio and musical else "not_requested"))
    try:
        report["text"] = captions(opts.captions, start, end, opts.caption_offset,
                                  opts.lang, opts.caption_kind, opts.query)
    except ERRORS as error:
        report["text"].update(status="error", reason=issue(error))
    frames = []
    report["events"]=dict(status="unavailable")
    report["acoustics"]=dict(status="unavailable" if opts.audio_models else "not_requested")
    report["scene"]=dict(status="unavailable" if opts.vision_models else "not_requested")
    report["face"]=dict(status="unavailable" if opts.face_model else "not_requested")
    report["project"]=dict(status="unavailable" if opts.extract else "not_requested")
    if source["provider"] in ("youtube","kick","twitch") and not opts.attach and not opts.allow_network:
        source.update(access="link_only", reason="No platform media or captions requested. "
                      "Use --allow-network or attach permitted local media with --attach and timed text with --captions.")
    else:
        try:
            # A managed review keeps scratch outside both the published packet
            # and the source archive. Its owner controls retention and cleanup.
            if opts.work_root:
                scratch = opts.work_root / "scratch"
                scratch.mkdir(parents=True, exist_ok=True)
                workspace = nullcontext(mkdtemp(dir=scratch, prefix="review-"))
            else:
                workspace = TemporaryDirectory(dir=out)
            with workspace as directory:
                work = Path(directory)
                with input_args(opts, source, start, end, work) as (args, origin):
                    meta = probe(args)
                    fmt, streams = meta.get("format", {}), meta.get("streams", [])
                    clock = Fraction(fmt.get("start_time", "0"))
                    offset = origin - clock
                    source.update(streams=streams, origin_s=sec(origin), container=fmt)
                    for chapter in meta.get("chapters", []):
                        a, b = [Fraction(chapter[k]) + offset for k in ("start_time", "end_time")]
                        if a < end and b > start:
                            report["chapters"].append(dict(start_s=sec(a), end_s=sec(b),
                                                           title=chapter.get("tags", {}).get("title")))
                    for kind, requested in (("video", opts.video_stream), ("audio", opts.audio_stream)):
                        track = next((s for s in streams if s.get("codec_type") == kind
                                      and not s.get("disposition", {}).get("attached_pic")
                                      and requested in (None, s["index"])), None)
                        if not track:
                            report[kind]["reason"] = "no matching stream"
                            continue
                        try:
                            raw, log = decode(args, track["index"], start-origin, end-origin, clock, kind == "video")
                            if kind == "video":
                                report[kind], frames = picture(raw, log, track, offset, start, end, opts.threshold)
                                report[kind]["changes"] = local_changes(frames, out, opts.hot)
                            else:
                                report[kind], segment = sound(raw, log, track, offset, start, end, musical)
                        except ERRORS as error:
                            report[kind].update(status="error", reason=issue(error))
                            continue
                        if kind=="audio" and segment is not None and opts.asr_model and not opts.captions:
                            try:
                                from speech import recognize
                                report["text"]=recognize(segment,opts.asr_model,opts.lang,opts.query)
                            except ERRORS as error:
                                report["text"].update(status="error",reason=issue(error))
                        if kind=="audio" and segment is not None and opts.audio_models:
                            try:
                                from inspect_audio import analyze
                                report["acoustics"]=dict(status="available",**analyze(out,opts,segment,report["text"]))
                            # Native model providers use distinct error types.
                            # A failed optional model must preserve the input mix.
                            except Exception as error:
                                report["acoustics"].update(status="error",reason=issue(error))
                        if kind=="audio" and not musical and opts.extract:
                            try:
                                if segment is None:
                                    raise ValueError("select continuous sound before editing speech")
                                from media_window import project
                                report["project"]=project(out,segment,report,frames,args,origin,run)
                            except ERRORS as error:
                                report["project"].update(status="error",reason=issue(error))
                        if kind == "audio" and opts.studio and musical:
                            try:
                                report["music"] = music(opts.studio, segment, work, out, opts.extract)
                            except ERRORS as error:
                                report["music"].update(status="error", reason=issue(error))
                            if opts.extract and report["music"]["status"]=="estimated":
                                try:
                                    from media_window import project
                                    report["project"]=project(out,segment,report,frames,args,origin,run)
                                except ERRORS as error:
                                    report["project"].update(status="error", reason=issue(error))
                    if opts.extract and frames and not any(s.get("codec_type")=="audio" for s in streams):
                        # A silent movie still needs an exact editing clock. Never
                        # publish synthetic audio observations in the scan.
                        try:
                            import numpy as np
                            from media_window import project
                            first=round(frames[0][0]*RATE)
                            span=round(frames[-1][1]*RATE)-first
                            segment=(first,np.zeros((span,2),dtype="<i2"))
                            report["project"]=project(out,segment,report,frames,args,origin,run)
                        except ERRORS as error:
                            report["project"].update(status="error",reason=issue(error))
                    if opts.vision_models and report["project"]["status"]=="available" and frames:
                        try:
                            from inspect_people import scene
                            report["scene"]=scene(out,opts.vision_models,report)
                        except ERRORS+(RuntimeError,) as error:
                            report["scene"].update(status="error",reason=issue(error))
                    if opts.auto_person and not frames:
                        report["face"]=dict(status="no_video")
                    elif opts.auto_person and report["scene"]["status"]=="available" and not report["scene"].get("cameraCandidate"):
                        report["face"]=dict(status="no_inset")
                    elif opts.auto_person and report["project"].get("project_frames",0)>900:
                        report["face"]=dict(status="window_too_long",max_frames=900)
                    elif opts.face_model and report["project"]["status"]=="available" and frames:
                        try:
                            if opts.face_box=="auto" and not report["scene"].get("cameraCandidate"):
                                raise ValueError("no reliable camera tile, select a face region")
                            from face_capture import capture
                            report["face"]=capture(out,opts,report,args,origin,segment,run)
                        except ERRORS as error:
                            report["face"].update(status="error",reason=issue(error))
                    try:
                        from stream_events import index_events
                        report["events"]=index_events(out,opts,report,args,origin,run)
                    except ERRORS as error:
                        report["events"].update(status="error",reason=issue(error))
        except ERRORS as error:
            report["issues"].append(issue(error))
    if frames:
        try:
            clock0=Fraction(report["project"]["source_origin_sample"],RATE) if report["project"]["status"]=="available" else origin
            report["board"] = storyboard(out, frames, report, clock0, start, end, opts.hot, opts.query)
        except ERRORS as error:
            report["board"].update(status="error", reason=issue(error))
    report["vector"] = dict(status="not_requested" if not opts.vectorizer else "unavailable")
    if opts.vectorizer and frames:
        try:
            from PIL import Image
            from vector_review import evaluate
            if opts.trace_at is not None:
                target = seconds(opts.trace_at)
                frame = next((f for f in frames if f[0] <= target < f[1] and start <= target < end), None)
                if frame is None:
                    raise ValueError("no picture at requested time")
            else:
                changes = report["video"]["candidates"]
                pts = max(changes, key=lambda x:x["score"])["right_pts"] if changes else frames[0][2]
                frame = next(f for f in frames if f[2] == pts)
            result = evaluate(opts.vectorizer, Image.fromarray(frame[3]), out / "vector")
            report["vector"] = dict(status="available", source_s=sec(frame[0]), source_pts=frame[2],
                scope="decoded review proxy", file="vector/parity.json", lower_error=result["lower_error"])
        except ERRORS as error:
            report["vector"].update(status="error", reason=issue(error))
    if report["text"]["status"]=="available" or report["text"].get("withheld"):
        from speech import transcript
        transcript(out, report["text"])
    tracks = ("video", "audio", "text", "music", "board", "vector","project","face","events","scene","acoustics")
    states = {k: report[k]["status"] for k in tracks}
    if states["video"] == "available" or states["audio"] == "available":
        status = "partial" if "error" in states.values() or report["issues"] else "observed"
    elif states["text"] == "available":
        status = "text_only"
    else:
        status = "link_only" if source.get("access") == "link_only" else "unavailable"
    report.update(status=status, capabilities=states)
    report["brief"] = "brief.json"
    save(out / "report.json", report)
    save(out / "brief.json", brief(out, report, opts.hot))
    print(json.dumps(dict(status=status, report=str(out / "report.json"), brief=str(out / "brief.json"), capabilities=states)))
    optional_skip=opts.auto_person and states["face"] in ("no_inset","no_video","window_too_long")
    return int(status=="unavailable" or source.get("localBlocksError",False)
               or (opts.face_model is not None and states["face"]!="available" and not optional_skip)
               or any(states[k]=="error" for k in ("events","scene","acoustics")) or any(v["status"]=="error" for v in report["events"].get("overlays",{}).values()))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("source", help="local file, authorized direct URL, YouTube watch link or ID")
    parser.add_argument("--out", type=Path, required=True, help="new review directory")
    parser.add_argument("--work-root", type=Path, help="local scratch and bounded source blocks")
    parser.add_argument("--start", help="source seconds or HH:MM:SS.mmm, defaults to link time or zero")
    parser.add_argument("--duration", default="10", help="review length in seconds, up to 30")
    parser.add_argument("--attach", type=Path, help="permitted local media for a platform link")
    parser.add_argument("--origin", default="0", help="source timestamp of the attached media start")
    parser.add_argument("--allow-network", action="store_true", help="permit the specified HTTP(S), HLS or public platform source")
    parser.add_argument("--allow-loopback", action="store_true", help="also permit a local test server")
    parser.add_argument("--events",type=Path,help="Local source-time chat, donation and speaker sidecar")
    parser.add_argument("--audio-models",type=Path,help="Local segmentation, speech embedding and sound model folder")
    parser.add_argument("--vision-models",type=Path,help="Local object and face detector folder")
    parser.add_argument("--sound-bank",type=Path,help="Folder of PCM16 reference WAVs for sound comparisons")
    parser.add_argument("--chat-log",type=Path,help="Local platform JSON or JSONL")
    parser.add_argument("--chat-provider",choices=["youtube","twitch","kick"])
    parser.add_argument("--kick-chat",help="Numeric chat room for Kick replay")
    parser.add_argument("--window-utc",help="UTC instant of the requested start (ISO-8601)")
    parser.add_argument("--tip-box",help="Normalized two-block name and price alert area")
    parser.add_argument("--chat-box",help="Normalized chat strip x,y,width,height excluding the camera")
    parser.add_argument("--chat-rows",type=int,default=5,help="Number of complete chat lines")
    parser.add_argument("--alert-box",help="Normalized contribution alert strip x,y,width,height")
    parser.add_argument("--alert-rows",type=int,default=1)
    parser.add_argument("--ocr-model",type=Path,help="Local CTC line recognizer ONNX with alphabet")
    parser.add_argument("--mode", choices=["music","speech","mixed"], default="speech",
                        help="speech keeps the programme intact, music estimates notes, mixed also accepts camera and speech")
    parser.add_argument("--face-profile", type=Path, help="Optional fitted eyelid calibration JSON")
    parser.add_argument("--pose-model",type=Path,help="Local MediaPipe Pose Landmarker task")
    parser.add_argument("--hand-model",type=Path,help="Local MediaPipe Hand Landmarker task")
    parser.add_argument("--auto-person",action="store_true",help="Track an observed camera if present")
    parser.add_argument("--face-model",type=Path, help="Local MediaPipe Face Landmarker task")
    parser.add_argument("--face-box",default="0,0,1,1",help="Normalized x,y,width,height of the virtual camera")
    parser.add_argument("--face-actor",choices=("echo","rook"),default="echo")
    parser.add_argument("--asr-model", type=Path, help="offline Vosk model if no sidecar was supplied")
    parser.add_argument("--captions", type=Path, help="authorized local UTF-8 SRT or WebVTT")
    parser.add_argument("--caption-offset", type=Fraction, default=0, help="add signed seconds to sidecar times")
    parser.add_argument("--lang", default="und", help="language tag of the supplied captions")
    parser.add_argument("--caption-kind", choices=["supplied", "author", "machine", "translation", "reviewed"],
                        default="supplied")
    parser.add_argument("--query", help="mark case-insensitive caption matches on the board")
    parser.add_argument("--studio", type=Path, help="local Uzor Studio executable for musical --analyze")
    parser.add_argument("--video-stream", type=int, help="absolute ffprobe stream index")
    parser.add_argument("--audio-stream", type=int, help="absolute ffprobe stream index")
    parser.add_argument("--threshold", type=float, default=.10, help="minimum RGB change, default 0.10")
    parser.add_argument("--hot", type=int, default=6, help="strongest changes and attacks to mark, 0 to 16 each")
    parser.add_argument("--vectorizer", type=Path, help="Uzor vectorizer executable for a comparison of one proxy frame")
    parser.add_argument("--trace-at", help="absolute seconds for SVG comparison, defaults to strongest change")
    parser.add_argument("--extract", action="store_true",help="retain native project, MIDI, audio slices and source frames")
    parser.add_argument("--local-timeout",type=int,default=0,help="Local file decode timeout floor in seconds, up to 900")
    opts = parser.parse_args()
    if not 0<=opts.local_timeout<=900:parser.error("expected a local timeout between 0 and 900")
    global LOCAL_TIMEOUT
    LOCAL_TIMEOUT = opts.local_timeout
    if opts.work_root:
        opts.work_root = opts.work_root.resolve()
        if opts.out.resolve().drive.casefold() != opts.work_root.drive.casefold():
            parser.error("process the review on the work volume before archiving")
    if opts.kick_chat and (not opts.allow_network or opts.chat_log):
        parser.error("select either a chat log or public Kick replay with --allow-network")
    if opts.tip_box and opts.alert_box:parser.error("select one alert recognizer")
    if opts.sound_bank and not opts.audio_models:parser.error("sound references require --audio-models")
    if opts.vision_models and not opts.extract:parser.error("object detection requires --extract")
    if opts.auto_person and (not opts.face_model or opts.face_box!="auto"):
        parser.error("--auto-person requires --face-model and --face-box auto")
    if opts.face_box=="auto" and not opts.vision_models:parser.error("auto camera requires --vision-models")
    if (opts.chat_box or opts.alert_box or opts.tip_box) and (not opts.extract or not opts.ocr_model):
        parser.error("overlay OCR needs --extract and --ocr-model")
    if (opts.pose_model or opts.hand_model) and not (opts.pose_model and opts.hand_model and opts.face_model):
        parser.error("upper body needs --face-model, --pose-model and --hand-model together")
    if opts.face_profile and not opts.face_model:
        parser.error("--face-profile requires --face-model")
    if opts.face_model and (not opts.extract or opts.mode not in ("speech","mixed")):
        parser.error("face tracking needs --extract in speech or mixed mode")
    if opts.extract and not opts.studio:
        parser.error("--extract requires --studio EXE")
    if opts.trace_at is not None and not opts.vectorizer:
        parser.error("--trace-at needs --vectorizer")
    try:
        source, hint = provider(opts.source)
        start = seconds(opts.start) if opts.start is not None else hint
        duration = seconds(opts.duration)
        seconds(opts.origin)
        if not 0 < duration <= 30 or start > 1000000000:
            raise ValueError("use a nonnegative start and 0 < duration <= 30 seconds")
        if not 0 <= opts.hot <= 16 or not 0 < opts.threshold <= 1:
            raise ValueError("expected 0..16 hot marks and 0 < threshold <= 1")
        if opts.attach and source["provider"] not in ("youtube","kick","twitch"):
            raise ValueError("--attach expects a platform reference")
        return inspect(opts, source, start, start + duration)
    except (ValueError, OSError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    raise SystemExit(main())
