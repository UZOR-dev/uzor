"""Clear, bounded public live and VOD windows for Studio's media desk.

Based on Flint's studio_kick importer. Signed media URLs are ephemeral.
Only a canonical public link, segment checksums and clocks leave the adapter.
"""
from datetime import datetime
from statistics import median
import hashlib
import json
import re
import subprocess
from urllib.parse import urljoin, urlsplit

MIB = 1024 * 1024


class ReviewError(ValueError):
    pass


def platform(url, hint):
    host = url.hostname.lower().rstrip(".").removeprefix("www.")
    if host not in ("twitch.tv", "kick.com"):
        return None
    if url.scheme != "https" or url.port not in (443, None) or url.username is not None:
        raise ReviewError("Expected a public HTTPS channel or VOD")
    provider = host.split(".", 1)[0]
    path = url.path.strip("/")
    vod = (r"[\w-]{1,60}/videos/[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}"
           if provider == "kick" else r"videos/\d{1,24}")
    if re.fullmatch(vod, path, re.I | re.ASCII):
        mode = "vod"
    elif re.fullmatch(r"[a-zA-Z0-9_-]{1,60}", path) and path not in ("videos", "directory"):
        mode = "live"
    else:
        raise ReviewError("Expected a channel or VOD URL")
    root = "https://kick.com/" if provider == "kick" else "https://www.twitch.tv/"
    return dict(provider=provider, link=root+path, hint_s=hint, mode=mode)


def read_public(url, limit):
    import requests
    u = urlsplit(url)
    if (u.scheme != "https" or u.port not in (443, None) or u.username is not None
            or not u.hostname or not u.hostname.endswith((".live-video.net", ".kick.com", ".ttvnw.net", ".twitchcdn.net", ".cloudfront.net"))):
        raise ReviewError("Unexpected media origin")
    with requests.get(url, timeout=15, stream=True, allow_redirects=False) as response:
        if response.status_code != 200:
            raise ReviewError("Media server returned HTTP " + str(response.status_code))
        data = response.raw.read(limit + 1, decode_content=True)
        if not data or len(data) > limit:
            raise ReviewError("Media response outside review bounds")
        return data


def select(text, mode, start, duration):
    rows = []
    pos = 0.0
    date, size, discontinuity = None, None, False
    if not text.startswith("#EXTM3U"):
        raise ReviewError("Missing media playlist")
    for line in text.splitlines():
        if line.startswith(("#EXT-X-KEY", "#EXT-X-MAP", "#EXT-X-BYTERANGE", "#EXT-X-GAP")):
            raise ReviewError("Only continuous, clear MPEG-TS segments are supported")
        if line.startswith("#EXT-X-PROGRAM-DATE-TIME:"):
            date = line.split(":", 1)[1]
        elif line == "#EXT-X-DISCONTINUITY":
            discontinuity = True
        elif line.startswith("#EXTINF:"):
            size = float(line.split(":", 1)[1].split(",")[0])
        elif line and not line.startswith("#"):
            if size is None or not 0 < size <= 15:
                raise ReviewError("Invalid segment duration")
            rows.append((pos, size, date, discontinuity, line))
            pos += size
            date, size, discontinuity = None, None, False
    left = pos - duration if mode == "live" else (start or 0)
    if left < -0.001 or left + duration > pos + 0.001:
        raise ReviewError("Requested interval is outside the available window")
    chosen = [r for r in rows if r[0] + r[1] > left + 1e-6 and r[0] < left + duration - 1e-6]
    if not 1 <= len(chosen) <= 40 or any(r[3] for r in chosen[1:]):
        raise ReviewError("Missing or discontinuous interval")
    for a, b in zip(chosen, chosen[1:]):
        if a[2] and b[2]:
            delta = datetime.fromisoformat(b[2]) - datetime.fromisoformat(a[2])
            if abs(delta.total_seconds() - a[1]) > 0.01:
                raise ReviewError("Discontinuous programme clock")
    return chosen, max(0, round(left - chosen[0][0], 6))


class Quiet:
    def debug(self, *_):
        pass
    warning = error = debug


def resolve(url, mode):
    import yt_dlp
    with yt_dlp.YoutubeDL(dict(format="best[height<=720]/best", quiet=True, logger=Quiet(),
                               noplaylist=True, cachedir=False, socket_timeout=12, retries=1)) as y:
        info = y.extract_info(url, download=False)
    if mode == "live" and not info.get("is_live"):
        raise ReviewError("Channel offline")
    choices = [item for item in info.get("formats", []) if
               item.get("protocol", "").startswith("m3u8") and not item.get("has_drm")
               and item.get("acodec") != "none" and item.get("vcodec") != "none"
               and 0 < (item.get("height") or 0) <= 720]
    if not choices:
        raise ReviewError("No compatible public rendition up to 720p")
    return dict(choices[-1], id=info["id"])


def command(args, timeout=120):
    return subprocess.run(args, stdin=subprocess.DEVNULL, capture_output=True, check=True,
                          timeout=timeout, creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)).stdout


def check_clock(path):
    raw = command(["ffprobe", "-v", "error", "-protocol_whitelist", "file", "-f", "mpegts",
                   "-show_entries", "packet=stream_index,pts_time,duration_time:stream=index,codec_type",
                   "-of", "json", str(path)])
    probe = json.loads(raw)
    for kind in ("video", "audio"):
        sid = next(s["index"] for s in probe["streams"] if s["codec_type"] == kind)
        rows = sorted((float(p["pts_time"]), float(p.get("duration_time", 0)))
                      for p in probe["packets"] if p["stream_index"] == sid)
        if len(rows) < 2:
            raise ReviewError("No packet clock")
        # Twitch AVC often carries PTS but no packet duration. Require
        # regular presentation intervals before inferring the missing value.
        cadence = median(b[0]-a[0] for a,b in zip(rows,rows[1:]))
        if not 0 < cadence <= .2 or any(b[0] <= a[0] or abs(b[0]-a[0]-(a[1] or cadence)) > .002
                                       for a,b in zip(rows,rows[1:])):
            raise ReviewError("Packet timing gap in " + kind + ". Choose another interval")


def window(source, start, end, work):
    mode = source["mode"]
    if mode == "live" and start:
        raise ReviewError("Use a VOD to request a source offset")
    duration = float(end-start)
    source.update(access="requested_window")
    try:
        info = resolve(source["link"], mode)
        playlist = read_public(info["url"], 4*MIB).decode("utf-8-sig")
        rows, skip = select(playlist, mode, float(start), duration)
        movie = work / "review.mov"
        meta = dict(id=info["id"], format=info["format_id"], first_segment_utc=rows[0][2],
                    offset_in_first_s=skip, duration_s=duration, review_fps=30, segments=[],
                    clock_note="VOD source seconds" if mode == "vod" else "relative to captured live window")
        path = work / "window.ts"
        with path.open("xb") as f:
            for _, length, _, _, part in rows:
                data = read_public(urljoin(info["url"], part), min(18*MIB, 64*MIB-f.tell()))
                if len(data) < 376 or data[0] != 71 or data[188] != 71:
                    raise ReviewError("Unexpected segment format")
                f.write(data)
                meta["segments"].append(dict(duration_s=length, sha256=hashlib.sha256(data).hexdigest()))
        check_clock(path)
        # Keep the presentation-clock review separate from source packet timing.
        command(["ffmpeg", "-nostdin", "-v", "error", "-n", "-threads", "2", "-filter_threads", "1",
                 "-protocol_whitelist", "file", "-f", "mpegts", "-i", str(path), "-ss", str(skip),
                 "-t", str(duration), "-map", "0:v:0", "-map", "0:a:0", "-vf", "fps=30",
                 "-c:v", "libx264", "-threads", "2", "-preset", "veryfast", "-crf", "16",
                 "-c:a", "pcm_s16le", "-ar", "48000", "-map_metadata", "-1", str(movie)])
        source.update(access="public_window", **meta)
        return movie
    except (ReviewError, ImportError):
        raise
    except Exception as exc:
        # Keep extractor URLs, response content and signed paths out of reports.
        raise ReviewError("Platform window unavailable ("+type(exc).__name__+")") from None
