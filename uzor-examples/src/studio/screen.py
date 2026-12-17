"""Verify the generated scores in native Studio and make one contact per study.

    python -B screen.py path/to/uzor-studio Atlas

The covers are frames from the compiled stage. Nothing is downloaded or run
from the inventory. This tool is for local, generated, media-free studies.
"""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import re
import subprocess as sp


def run(argv):
    res = sp.run(argv, capture_output=True, stdin=sp.DEVNULL, timeout=180,
                 creationflags=getattr(sp, "CREATE_NO_WINDOW", 0))
    if res.returncode:
        raise ValueError(res.stderr.decode(errors="replace")[-512:])
    return res.stdout


def cover(exe, path, frame, scale="480:270"):
    rgba = run([exe, "--score", path, "--feed", "stage", "--pipe", str(frame), "1"])
    if len(rgba) != 1440 * 810 * 4 or len(set(rgba[::4])) < 4:
        raise ValueError("empty or incomplete frame")
    proc = sp.run(["ffmpeg", "-nostdin", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba",
                   "-s", "1440x810", "-i", "-", "-filter_threads", "1", "-vf", f"scale={scale}",
                   "-frames:v", "1", "-threads", "1", "-q:v", "3", "-f", "image2pipe", "-vcodec", "mjpeg", "-"],
                  capture_output=True, input=rgba, timeout=30, creationflags=getattr(sp, "CREATE_NO_WINDOW", 0))
    if proc.returncode or not proc.stdout.startswith(b"\xff\xd8"):
        raise ValueError("could not encode contact")
    return proc.stdout, hashlib.sha256(rgba).hexdigest()


def contact(exe, folder, item, feeds):
    key = item["style"]
    if not re.fullmatch(r"S[0-9]{3}", key):
        raise ValueError("invalid study ID")
    path = folder / "Studies" / (key + ".json")
    raw = path.read_bytes()
    score = json.loads(raw)
    if any(field in score for field in ("film", "kit", "bank")):
        raise ValueError("expected a generated composition without media")
    if score["director"]["batch"] != key or score["fps"] != 30 or score["durationSamples"] != 480000:
        raise ValueError("study ID or duration mismatch")
    beats = score["bpm"] / 6
    end = 0
    shots = score["stage"]["children"]
    for shot in shots:
        a, b = shot["beats"]
        if a != end or not (end < b <= beats) or shot["feed"] not in feeds:
            raise ValueError("invalid shot sequence")
        end = b
    if end != beats:
        raise ValueError("missing end of sequence")
    # Prefer the least represented source so that the sheet covers more feeds.
    shot = min(shots, key=lambda x: feeds[x["feed"]])
    feed = shot["feed"]
    frame = min(299, round(sum(shot["beats"]) * 150 / beats))
    out = folder / "Posters" / (key + ".jpg")
    jpg, digest = cover(exe, path, frame)
    with out.open("xb") as f:
        f.write(jpg)
    feeds[feed] += 1
    return dict(style=key, frame=frame, source=feed, shots=len(shots),
                scoreDigest=hashlib.sha256(raw).hexdigest(),
                frameDigest=digest)


def screen(exe, folder):
    with (folder / "styles.csv").open(encoding="utf-8-sig") as f:
        styles = list(csv.DictReader(f))
    feeds = {src: 0 for row in styles for src in row["feeds"].split(" | ")}
    (folder / "Posters").mkdir()
    results = []
    errors = {}
    for item in styles:
        try:
            results.append(contact(exe, folder, item, feeds))
        except (KeyError, ValueError, OSError, sp.TimeoutExpired) as e:
            errors[item["style"]] = str(e)
    with (folder / "screen.json").open("x", encoding="utf-8") as f:
        json.dump(dict(results=results, errors=errors, feeds=feeds), f, indent=2)
    print(f"{len(results)} stages rendered, {len(errors)} errors")
    if errors:
        raise SystemExit(str(list(errors.items())[:3]))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("exe", type=Path)
    cli.add_argument("folder", type=Path)
    screen(**vars(cli.parse_args()))
