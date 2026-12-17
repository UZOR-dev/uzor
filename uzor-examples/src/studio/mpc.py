"""Read local MPC drum programs as explicit, whole-WAV Studio assignments.

    python -B mpc.py index Content drums.json
    python -B mpc.py bind Content "My Kit" original.json local.json --slots 1 2 3 11 --extra 5 7
    python -B mpc.py bind Content Demo/Kit.Drum.xpm base.json take.json --slots 1:2 2 3 4 --index drums.json

Use a unique program filename (optional .Drum.xpm) or an exact path under Content.
An instrument with multiple populated layers requires INSTRUMENT:LAYER. Numbers
are one-based. The first four selections map to kick, clap, hat and bell. Extras
are available in the bank. This adapter does not emulate MPC slices, velocity
switching, tuning or inserts. Use only material authorized for the project.
The new score embeds audio. Keep it local. Its .mpc.json sibling and the index
contain relative references and hashes only. Outputs are always new files.
"""

import argparse
from collections import Counter
import hashlib
import io
import json
import math
import os
from pathlib import Path
import re
import stat
import struct
from xml.etree.ElementTree import TreeBuilder
from xml.parsers import expat

import bank

SUFFIX = ".drum.xpm"
MAX_XML = 4 << 20
MAX_INDEX = 16 << 20


def linked(path):
    entry = path.lstat()
    return stat.S_ISLNK(entry.st_mode) or bool(getattr(entry, "st_file_attributes", 0) &
                                              stat.FILE_ATTRIBUTE_REPARSE_POINT)


def programs(root):
    """Enumerate regular files without following a junction in a subdirectory."""
    if not root.is_dir():
        raise ValueError("Content must be a directory")
    for folder, dirs, files in os.walk(root, onerror=raise_os):
        parent = Path(folder)
        dirs[:] = sorted(n for n in dirs if not linked(parent / n))
        for name in sorted(files):
            if name.lower().endswith(SUFFIX) and not linked(parent / name):
                yield parent / name


def raise_os(error):
    raise error


def read_local(path, parent, limit):
    if linked(path) or not path.is_file() or path.resolve(strict=True).parent != parent:
        raise ValueError("expected a regular file directly inside the program folder")
    with path.open("rb") as f:
        data = f.read(limit + 1)
    if len(data) > limit:
        raise ValueError(f"{path.name} exceeds {limit} bytes")
    return data


def drum_xml(data):
    """Reject DTDs before expansion, regardless of the declared text encoding."""
    if len(data) > MAX_XML:
        raise ValueError("XPM exceeds 4 MiB")
    tree = TreeBuilder()
    parser = expat.ParserCreate()
    depth = count = 0

    def forbidden(*_):
        raise ValueError("DTD, entities and processing instructions are forbidden")

    def start(tag, attrs):
        nonlocal depth, count
        depth += 1
        count += 1
        if depth > 48 or count > 90000 or len(attrs) > 40:
            raise ValueError("XPM structure exceeds safety limits")
        tree.start(tag, attrs)

    def end(tag):
        nonlocal depth
        depth -= 1
        tree.end(tag)

    parser.StartDoctypeDeclHandler = parser.EntityDeclHandler = forbidden
    parser.ExternalEntityRefHandler = parser.ProcessingInstructionHandler = forbidden
    parser.StartElementHandler, parser.EndElementHandler = start, end
    parser.CharacterDataHandler = tree.data
    parser.Parse(data, True)
    root = tree.close()
    items = root.findall("Program")
    if root.tag != "MPCVObject" or len(items) != 1 or items[0].get("type") != "Drum":
        raise ValueError("expected one MPCVObject/Program of type Drum")
    return items[0]


def leaf(value):
    """A plain single filename, including Windows path and ADS checks on Unix."""
    if (not value or len(value) > 255 or value in {".", ".."} or value.endswith((".", " "))
            or re.search(r'[\\/:*?"<>|\x00-\x1f\x7f]', value)
            or re.match(r"^(?:con|nul|prn|aux|com[0-9]|lpt[0-9])(?:\.|$)", value, re.I)):
        raise ValueError("unsafe filename or label")
    return value


def scalar(element, tag, default=""):
    matches = element.findall(tag)
    if not matches:
        return default
    if len(matches) != 1 or len(matches[0]):
        raise ValueError(f"invalid or ambiguous {tag}")
    value = matches[0].text or ""
    # Some original filenames contain a space immediately before ".WAV".
    if tag in {"SampleName", "SampleFile"} and value.strip():
        return value
    return value.strip()


def numbered(parent, path, limit):
    seen = set()
    for item in parent.findall(path):
        value = item.get("number", "")
        if not value.isascii() or not value.isdecimal() or not 1 <= int(value) <= limit:
            raise ValueError(f"invalid {path} number")
        number = int(value)
        if number in seen:
            raise ValueError(f"duplicate {path} number {number}")
        seen.add(number)
        yield number, item


def check_float(data, bits):
    # The Rust bank rejects non-finite floats and magnitudes above 32.
    pos = 12
    while pos + 8 <= len(data):
        tag, count = struct.unpack_from("<4sI", data, pos)
        pos += 8
        if tag == b"data":
            samples = struct.iter_unpack("<f" if bits == 32 else "<d", memoryview(data)[pos:pos+count])
            if any(not math.isfinite(x) or abs(x) > 32 for x, in samples):
                raise ValueError("invalid float amplitude")
            return
        pos += count + (count & 1)
    raise ValueError("missing float audio")


def inspect_wav(path):
    if linked(path) or not path.is_file() or path.resolve(strict=True).parent != path.parent:
        raise ValueError("linked or non-regular WAV")
    with path.open("rb") as file:
        meta = bank.header(file)
        file.seek(0)
        digest = hashlib.sha256()
        for block in iter(lambda: file.read(1 << 20), b""):
            digest.update(block)
        meta.update(file=path.name, sha256=digest.hexdigest())
        if bank.eligible(meta) and meta["codec"] == "float":
            file.seek(0)
            check_float(file.read(bank.MAX_BANK * 3 // 4 + 1), meta["bits"])
    return meta


def layer_info(layer, neighbors, cache):
    name = scalar(layer, "SampleName")
    file = scalar(layer, "SampleFile")
    if not name and not file:
        return {"status": "empty"}
    row = {}
    try:
        row["name"] = leaf((name or file).strip())
        filename = file or name
        if not filename.lower().endswith(".wav"):
            if file and Path(file).suffix:
                raise ValueError("only adjacent WAV files are supported")
            filename += ".wav"
        paths = neighbors.get(leaf(filename).casefold(), [])
        if not paths:
            return dict(row, status="missing", expected=filename)
        if len(paths) != 1:
            raise ValueError("multiple case-insensitive WAV matches")
        path = paths[0]
        if path not in cache:
            cache[path] = inspect_wav(path)
        row.update(cache[path])
        if not bank.eligible(row):
            raise ValueError("WAV exceeds eight seconds or the 6 MiB encoded bank limit")
        for tag, default in (("Active", "true"), ("Mute", "false"), ("Loop", "false"),
                             ("Direction", "0"), ("SliceLoop", "0")):
            if scalar(layer, tag, default).lower() != default:
                raise ValueError(f"unsupported {tag} setting")
        row["slice"] = [int(scalar(layer, tag, "0")) for tag in ("SliceStart", "SliceEnd")]
        row["status"] = "ready"
    except (OSError, ValueError, struct.error) as error:
        row.update(status="unsupported", error=error.strerror if isinstance(error, OSError) else str(error))
    return row


def describe(root, path, cache):
    if not path.resolve(strict=True).is_relative_to(root):
        raise ValueError("program outside Content")
    data = read_local(path, path.parent, MAX_XML)
    program = drum_xml(data)
    name = leaf(scalar(program, "ProgramName") or path.name[:-len(SUFFIX)])
    neighbors = {}
    for item in path.parent.iterdir():
        if item.suffix.lower() == ".wav":
            neighbors.setdefault(item.name.casefold(), []).append(item)
    slots = []
    counts = Counter()
    for number, item in numbered(program, "Instruments/Instrument", 128):
        layers = []
        empty = []
        for n, layer in numbered(item, "Layers/Layer", 4):
            info = layer_info(layer, neighbors, cache)
            counts[info["status"]] += 1
            if info["status"] == "empty":
                empty.append(n)
            else:
                layers.append(dict(layer=n, **info))
        slots.append(dict(instrument=number, layers=layers, emptyLayers=empty))
    if not slots:
        raise ValueError("program has no instruments")
    ready = sum(any(l["status"] == "ready" for l in s["layers"]) for s in slots)
    summary = dict(instruments=len(slots), emptyInstruments=sum(not s["layers"] for s in slots),
                   readyInstruments=ready, layers=sum(counts.values()), emptyLayers=counts["empty"],
                   namedLayers=sum(counts.values()) - counts["empty"], readyLayers=counts["ready"],
                   missingLayers=counts["missing"], unsupportedLayers=counts["unsupported"])
    return dict(name=name, path=path.relative_to(root).as_posix(), sha256=hashlib.sha256(data).hexdigest(),
                counts=summary, instruments=slots)


def index(root):
    root = root.resolve(strict=True)
    records, cache = [], {}
    counts = Counter()
    ready_paths, hashes = set(), set()
    for path in programs(root):
        try:
            row = describe(root, path, cache)
        except (ValueError, OSError, expat.ExpatError, LookupError) as error:
            reason = error.strerror if isinstance(error, OSError) else str(error)
            records.append(dict(path=path.relative_to(root).as_posix(), error=reason))
            continue
        records.append(row)
        counts.update(row["counts"])
        for slot in row["instruments"]:
            for layer in slot["layers"]:
                if layer["status"] == "ready":
                    ready_paths.add(path.parent / layer["file"])
                    hashes.add(layer["sha256"])
    counts.update(dict(programs=len(records), invalidPrograms=sum("error" in p for p in records),
                       readyFiles=len(ready_paths), uniqueReadyAudio=len(hashes)))
    return dict(version=1, counts=dict(counts), programs=records)


def locate(root, program):
    target = Path(program)
    choices = list(programs(root))
    if target.is_absolute() or target.parent != Path("."):
        if ".." in target.parts:
            raise ValueError("parent traversal is not a program path")
        matches = [p for p in choices if p == root / target]
    else:
        stem = leaf(program).casefold()
        name = stem if stem.endswith(SUFFIX) else stem + SUFFIX
        matches = [p for p in choices if p.name.casefold() == name]
    if not matches:
        raise ValueError("no matching drum program under Content")
    if len(matches) > 1:
        paths = ", ".join(p.relative_to(root).as_posix() for p in matches)
        raise ValueError(f"ambiguous name, use a relative program path from the index: {paths}")
    return matches[0]


def selection(record, token):
    if not re.fullmatch(r"[0-9]{1,3}(?::[1-4])?", token):
        raise ValueError(f"expected INSTRUMENT or INSTRUMENT:LAYER, got {token!r}")
    value, _, sub = token.partition(":")
    instrument = int(value)
    slots = [slot for slot in record["instruments"] if slot["instrument"] == instrument]
    if len(slots) != 1:
        raise ValueError(f"instrument {instrument} not present")
    choices = slots[0]["layers"]
    if sub:
        choices = [item for item in choices if item["layer"] == int(sub)]
    if not choices:
        raise ValueError(f"instrument {token} is empty or the layer is absent")
    if len(choices) > 1:
        layers = ", ".join(f"{instrument}:{l['layer']}" for l in choices)
        raise ValueError(f"choose a specific layer for instrument {instrument}: {layers}")
    row = choices[0]
    if row["status"] != "ready":
        raise ValueError(f"instrument {token} {row['status']}: {row.get('error', row.get('expected'))}")
    return instrument, row


def read_json(path, limit):
    if path.stat().st_size > limit:
        raise ValueError(f"{path.name} exceeds {limit} bytes")
    value = json.loads(path.read_text(encoding="utf-8-sig"))
    if not isinstance(value, dict):
        raise ValueError(f"expected an object in {path.name}")
    return value


def bind(root, program, source, slots, extra=(), catalog=None):
    if len(slots) != 4 or len(extra) > 12:
        raise ValueError("select four voices and at most twelve extra samples")
    root = root.resolve(strict=True)
    path = locate(root, program)
    if not isinstance(read_json(source, bank.MAX_SCORE).get("composer"), dict):
        raise ValueError("expected a Studio score with a composer object")
    current = describe(root, path, {})
    prior = None
    if catalog:
        entries = read_json(catalog, MAX_INDEX)["programs"]
        hits = [r for r in entries if r["path"] == current["path"]]
        if len(hits) != 1 or hits[0].get("sha256") != current["sha256"]:
            raise ValueError("program missing from index or XPM SHA-256 changed")
        prior = hits[0]
    samples, labels, assignments, refs = {}, {}, {}, []
    size = 0
    for i, token in enumerate([*slots, *extra]):
        number, row = selection(current, token)
        if prior and selection(prior, token)[1]["sha256"] != row["sha256"]:
            raise ValueError(f"instrument {token} WAV SHA-256 differs from index")
        name = row["file"]
        identity = f"mpc_{current['sha256'][:12]}_{number}_{row['layer']}"
        if identity in samples:
            raise ValueError(f"duplicate instrument layer {token}")
        size += 4 * ((row["bytes"] + 2) // 3)
        if size > bank.MAX_BANK:
            raise ValueError(f"selection exceeds 6 MiB encoded at {token}, remove a sample")
        data = read_local(path.parent / name, path.parent, bank.MAX_BANK * 3 // 4)
        if hashlib.sha256(data).hexdigest() != row["sha256"]:
            raise ValueError(f"WAV changed during import at {token}")
        samples[identity] = data
        labels[identity] = f"{number:02} · {Path(name).stem.replace('-', ' ')}"[:64]
        voice = bank.TRACKS[i] if i < 4 else None
        if voice:
            assignments[voice] = identity
        refs.append(dict(id=identity, track=voice, instrument=number, layer=row["layer"],
                         file=name, sha256=row["sha256"], label=labels[identity], slice=row["slice"]))
    score = bank.add(source, samples, labels, assignments)
    score.setdefault("live", {})["kit"] = "analog"
    score.setdefault("desk", {})["start"] = "desk/atelier/pads"
    score["redrum"] = False
    descriptor = dict(version=1, mode="whole WAV", program=current["name"], path=current["path"],
                      sha256=current["sha256"], assignments=assignments, samples=refs)
    return score, descriptor


def encoded(value):
    return json.dumps(value, ensure_ascii=False, allow_nan=False, indent=2).encode("utf-8")


def write_new(root, files):
    created = []
    try:
        for path, data in files:
            if path.resolve().is_relative_to(root.resolve(strict=True)):
                raise ValueError("outputs must be outside the read-only Content directory")
            with path.open("xb") as file:
                created.append(path)
                file.write(data)
    except Exception:
        for path in created:
            path.unlink(missing_ok=True)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    cmds = parser.add_subparsers(dest="action", required=True)
    scan = cmds.add_parser("index", help="inventory adjacent WAVs without embedding any sound")
    scan.add_argument("content", type=Path)
    scan.add_argument("output", type=Path)
    attach = cmds.add_parser("bind", help="create a local score and an audio-free descriptor")
    attach.add_argument("content", type=Path)
    attach.add_argument("program")
    attach.add_argument("score", type=Path)
    attach.add_argument("output", type=Path)
    attach.add_argument("--slots", nargs=4, required=True, metavar=("KICK", "CLAP", "HAT", "BELL"))
    attach.add_argument("--extra", nargs="+", default=[], metavar="SLOT")
    attach.add_argument("--index", type=Path, help="verify program and selected WAV digests before embedding")
    args = parser.parse_args()
    try:
        if args.action == "index":
            listing = index(args.content)
            write_new(args.content, [(args.output, encoded(listing))])
            print(json.dumps(listing["counts"]))
        else:
            score, descriptor = bind(args.content, args.program, args.score, args.slots, args.extra, args.index)
            data = encoded(score)
            if len(data) > bank.MAX_SCORE:
                raise ValueError("combined Studio score exceeds 8 MiB")
            sidecar = args.output.with_suffix(".mpc.json")
            write_new(args.content, [(sidecar, encoded(descriptor)), (args.output, data)])
            print(f"{descriptor['program']}: {len(descriptor['samples'])} samples, local score {args.output.name}, {sidecar.name}")
    except (OSError, ValueError, TypeError, LookupError, struct.error, expat.ExpatError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
