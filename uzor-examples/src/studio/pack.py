"""Pack a Studio score, optional raw takes and web bindings into a local page."""
import argparse
import base64
import gzip
import hashlib
import html
import json
from pathlib import Path
import re
import struct
import zlib


def media(score, root):
    """Index the original full-resolution RGBA frames, sharing exact repeats."""
    packed = bytearray(b"UZR1")
    for name, spec in sorted(score.get("film", {}).get("sources", {}).items()):
        if not root or not re.fullmatch(r"[a-zA-Z0-9_-]+", name):
            raise ValueError("Provide --reel for a film with valid source IDs")
        count = spec["frames"]
        size = spec["width"] * spec["height"] * 4
        file = root / (name + ".rgba")
        if file.stat().st_size != count * size or not 1 <= size <= 64 * 1024**2:
            raise ValueError(f"{name} has invalid media geometry or length")
        refs = {}
        with file.open("rb") as f:
            for i in range(count):
                frame = f.read(size)
                key = hashlib.sha256(frame).digest()
                if key in refs:
                    packed.extend(struct.pack("<II", 0, refs[key]))
                else:
                    refs[key] = i
                    compressed = zlib.compress(frame, 3)
                    packed.extend(struct.pack("<I", len(compressed)))
                    packed.extend(compressed)
                if len(packed) > 160 * 1024**2:
                    raise ValueError("Web reel exceeds 160 MiB")
    return packed


def encode(blob):
    return base64.b64encode(gzip.compress(blob, compresslevel=5, mtime=0)).decode("ascii")


def pack(bindings, score_file, output, reel=None, feed="desk", stems=None, atlas=None, venues=None):
    if not re.fullmatch(r"[a-zA-Z0-9_/-]+", feed):
        raise ValueError("Invalid feed")
    glue = (bindings / "studio.js").read_text(encoding="utf-8")
    wasm = (bindings / "studio_bg.wasm").read_bytes()
    if not wasm.startswith(b"\0asm") or "export function open_studio(" not in glue or re.search(r"</script\b", glue, re.I):
        raise ValueError("Expected wasm-bindgen --target web --out-name studio")
    score = score_file.read_bytes()
    packed = media(json.loads(score), reel)
    if stems:
        if "composer" in json.loads(score):
            raise ValueError("A Rust composition generates its own parts. Omit --stems or pack the frozen Parts score.")
        paths = [stems / (name + ".wav") for name in ("drums", "bass", "chords", "lead", "fx")]
        if sum(p.stat().st_size for p in paths) > 184 * 1024**2:
            raise ValueError("Web stem data exceeds 184 MiB")
        tracks = bytearray()
        for path in paths:
            tracks.extend(path.read_bytes())
        original = stems / "score.json"
        if original.is_file():
            saved = json.loads(original.read_bytes())["performance"]
            pattern = {"program": saved.get("program"),
                       "events": [e for e in saved.get("events", []) if e.get("action") == "pattern"]}
            tracks.extend(json.dumps({"performance": pattern}, separators=(",", ":")).encode())
        packed = b"UZS1" + struct.pack("<I", len(tracks)) + tracks + packed
    gallery = ""
    if venues:
        if atlas or stems or reel:
            raise ValueError("The directed studies include their own scores and media")
        score = venues.read_bytes()
        gallery = Path(__file__).with_name("venues.html").read_text(encoding="utf-8")
    if atlas:
        if stems or reel:
            raise ValueError("The study shelf uses local compositions only")
        from shelf import collection
        score = collection(*atlas)
        gallery = Path(__file__).with_name("shelf.html").read_text(encoding="utf-8")
    fonts = Path(__file__).resolve().parents[3] / "uzor-fonts/fonts"
    body = Path(__file__).with_name("studio.html").read_text(encoding="utf-8")
    for name, value in {
        "FONT": base64.b64encode((fonts/"Inter-400.ttf").read_bytes()).decode("ascii"),
        "LICENSE": html.escape((fonts/"Inter-OFL.txt").read_text(encoding="utf-8")),
        "WASM": encode(wasm), "FEED": feed, "SCORE": encode(score),
        "REEL": encode(packed), "BINDINGS": glue, "INDEX": gallery,
    }.items():
        body = body.replace("__" + name + "__", value)
    with output.open("x", encoding="utf-8") as file:
        file.write(body)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("bindings", type=Path)
    cli.add_argument("score_file", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--reel", type=Path)
    cli.add_argument("--stems", type=Path)
    cli.add_argument("--feed", default="desk")
    cli.add_argument("--atlas", nargs=3, type=Path, metavar=("EXE", "MASTERS", "SCREENED"))
    cli.add_argument("--venues", type=Path, help="local directed study index")
    pack(**vars(cli.parse_args()))
