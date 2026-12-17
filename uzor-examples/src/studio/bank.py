"""Catalogue local WAVs without copying them or attach selected one-shots to a Studio score.

    python bank.py index MySounds index.json
    python bank.py originals score.json studio.json
    python bank.py add score.json kit.json --sample punch=kick.wav --assign kick=punch
    python bank.py add kit.json kit2.json --sample grain=rim.wav --label "grain=Dry rim"

Indexing records a relative path, SHA-256 and RIFF header facts. 'add' embeds
explicit files. 'originals' generates a new kit. Use sounds cleared for the target
project. A saved score, self-contained page or take includes the embedded WAVs.
"""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import re
import struct
import unicodedata


MAX_BANK = 6 * 1024 * 1024
MAX_SCORE = 8 * 1024 * 1024
TRACKS = ("kick", "clap", "hat", "bell")


def header(file):
    """Probe the stream without decoding samples. Studio validates sample data at load."""
    length = file.seek(0, 2)
    file.seek(0)
    magic = file.read(12)
    if magic[:4] == b"\x00\x05\x16\x07":
        raise ValueError("AppleDouble sidecar")
    if magic[:4] != b"RIFF" or magic[8:] != b"WAVE":
        raise ValueError("expected RIFF/WAVE")
    end = 8 + int.from_bytes(magic[4:8], "little")
    if end > length:
        raise ValueError("truncated RIFF")
    fmt, size, sampler_metadata = None, None, False
    while file.tell() < end:
        if end - file.tell() < 8:
            raise ValueError("partial WAV chunk")
        tag, n = struct.unpack("<4sI", file.read(8))
        next_chunk = file.tell() + n
        if next_chunk > end and not (sampler_metadata and tag == b"data" and next_chunk == length):
            raise ValueError("truncated WAV chunk")
        if tag == b"atem":
            sampler_metadata = True
        elif tag == b"fmt ":
            if fmt is not None or n < 16:
                raise ValueError("invalid WAV format")
            fmt = file.read(min(n, 40))
            if fmt[:2] == b"\xfe\xff":
                if len(fmt) < 40 or not 22 <= int.from_bytes(fmt[16:18], "little") <= n - 18:
                    raise ValueError("invalid extensible WAV header")
                if fmt[26:40] != bytes.fromhex("000000001000800000aa00389b71"):
                    raise ValueError("unknown WAV subtype")
        elif tag == b"data":
            if size is not None:
                raise ValueError("duplicate WAV audio")
            size = n
        file.seek(next_chunk + (n & 1))
    if not fmt or not size:
        raise ValueError("missing WAV format or audio")
    kind, channels, rate, byte_rate, stride, bits = struct.unpack_from("<HHIIHH", fmt)
    if channels not in (1, 2) or not 8000 <= rate <= 192000:
        raise ValueError("expected mono or stereo WAV at 8 to 192 kHz")
    if kind == 0xFFFE:
        valid, mask, kind = struct.unpack_from("<HIH", fmt, 18)
        if mask not in (0, 4 if channels == 1 else 3):
            raise ValueError("unsupported WAV channel layout")
        if valid > bits or (kind == 3 and valid not in (0, bits)):
            raise ValueError("unsupported WAV bit precision")
    if bits not in {1: (8, 16, 24, 32), 3: (32, 64)}.get(kind, ()):
        raise ValueError("unsupported WAV codec")
    if stride != channels * bits // 8 or rate * stride != byte_rate or size % stride:
        raise ValueError("inconsistent WAV sample alignment")
    return {"codec": "pcm" if kind == 1 else "float", "bits": bits, "channels": channels,
            "rate": rate, "frames": size // stride, "bytes": length}


def eligible(info):
    return info["frames"] <= 8 * info["rate"] and 4 * ((info["bytes"] + 2) // 3) <= MAX_BANK


def index(root):
    if not root.is_dir():
        raise ValueError("expected a sample directory")
    rows = []
    for path in sorted(root.rglob("*")):
        if path.suffix.lower() != ".wav" or not path.is_file() or path.is_symlink():
            continue
        row = {"path": path.relative_to(root).as_posix()}
        try:
            with path.open("rb") as file:
                info = header(file)
                file.seek(0)
                digest = hashlib.sha256()
                for block in iter(lambda: file.read(1024 * 1024), b""):
                    digest.update(block)
            row.update(info, sha256=digest.hexdigest(), oneShotHeader=eligible(info))
        except (OSError, ValueError, struct.error) as error:
            row["error"] = str(error)
        rows.append(row)
    return {"files": rows}


def pairs(items):
    result = {}
    for pair in items:
        key, sep, value = pair.partition("=")
        if not key or not sep or not value or key in result:
            raise ValueError(f"expected a unique NAME=VALUE, received {pair!r}")
        result[key] = value
    return result


def add(source, samples, labels, assignments):
    if source.stat().st_size > MAX_SCORE:
        raise ValueError("score exceeds 8 MiB")
    score = json.loads(source.read_text(encoding="utf-8-sig"))
    bank = score.setdefault("bank", [])
    ids = {row["id"] for row in bank}
    size = sum(len(row["wav"]) for row in bank)
    if len(bank) + len(samples) > 64 or labels.keys() - samples.keys():
        raise ValueError("expected up to 64 samples and a label only for each new ID")
    for identity, path in samples.items():
        if identity in ids or identity == "synth" or not re.fullmatch(r"[a-zA-Z0-9_-]{1,40}", identity):
            raise ValueError(f"invalid or duplicate sample ID {identity!r}")
        label = labels.get(identity, identity)
        if not label.strip() or len(label) > 64 or any(unicodedata.category(c) == "Cc" for c in label):
            raise ValueError(f"invalid label for sample {identity}")
        if isinstance(path, bytes):
            data = path
        else:
            with Path(path).open("rb") as file:
                data = file.read(MAX_BANK * 3 // 4 + 1)
        size += 4 * ((len(data) + 2) // 3)
        if size > MAX_BANK:
            raise ValueError("encoded bank exceeds 6 MiB")
        info = header(io.BytesIO(data))
        if not eligible(info):
            raise ValueError(f"sample {identity} exceeds eight seconds")
        bank.append(dict(info, id=identity, label=label, sha256=hashlib.sha256(data).hexdigest(),
                         wav=base64.b64encode(data).decode("ascii")))
        ids.add(identity)
    for voice, identity in assignments.items():
        if voice not in TRACKS or identity not in ids:
            raise ValueError(f"unknown drum assignment {voice}={identity}")
        score.setdefault("kit", {})[voice] = identity
    return score


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    cmds = parser.add_subparsers(dest="action", required=True)
    scan = cmds.add_parser("index", help="read WAV headers and hash local files")
    scan.add_argument("directory", type=Path)
    scan.add_argument("output", type=Path)
    kit = cmds.add_parser("originals", help="generate eight original WAVs and assign the first four")
    kit.add_argument("score", type=Path)
    kit.add_argument("output", type=Path)
    attach = cmds.add_parser("add", help="embed explicit WAVs in a new score")
    attach.add_argument("score", type=Path)
    attach.add_argument("output", type=Path)
    attach.add_argument("--sample", action="append", required=True, metavar="ID=PATH")
    attach.add_argument("--label", action="append", default=[], metavar="ID=LABEL")
    attach.add_argument("--assign", action="append", default=[], metavar="VOICE=ID")
    args = parser.parse_args()
    try:
        if args.action == "index":
            result = index(args.directory)
        elif args.action == "originals":
            from voices import VOICES, render
            result = add(args.score, {name: render(name) for name in VOICES},
                         {name: name.title() for name in VOICES}, dict(zip(TRACKS, VOICES)))
        else:
            result = add(args.score, pairs(args.sample), pairs(args.label), pairs(args.assign))
        data = json.dumps(result, indent=2, ensure_ascii=False, allow_nan=False).encode("utf-8")
        if args.action != "index" and len(data) > MAX_SCORE:
            raise ValueError("combined project exceeds 8 MiB")
        with args.output.open("xb") as file:
            file.write(data)
    except (OSError, TypeError, KeyError, ValueError, struct.error) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
