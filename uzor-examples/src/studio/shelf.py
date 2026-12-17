"""Bundle verified local studies and four performances in one Studio host."""
from pathlib import Path
import base64
import csv
import hashlib
import json
import re
from screen import cover


def record(key, raw, image, **metadata):
    score = json.loads(raw)
    if any(field in score for field in ("film", "kit", "bank")) or not score.get("composer"):
        raise ValueError("choose a local composition without media")
    if len(image) > 1024**2 or not image.startswith(b"\xff\xd8"):
        raise ValueError("invalid study cover")
    return dict(id=key, score=score, jpg=base64.b64encode(image).decode("ascii"), **metadata)


def collection(exe, masters, atlas):
    items = []
    for key, frame, name, genre, feed in [
        ("shape", 248, "Soft Hardware", "Hardtek", "desk/form"),
        ("relay", 127, "Orbital Call", "Jungle", "desk/director"),
        ("stamp", 146, "Just One Clap", "Hard dance", "desk/atelier/pads"),
        ("tide", 53, "Low Water", "Downtempo", "desk/atelier/synth"),
    ]:
        path = masters / key / "score.json"
        if key == "shape" and not path.exists():
            path = Path(__file__).with_name("presets") / "cuts" / "shape.json"
        items.append(record(key, path.read_bytes(), cover(exe, path, frame, "720:405")[0], name=name, genre=genre, feed=feed))
    screen = json.loads((atlas / "screen.json").read_bytes())
    proof = {item["style"]: item["scoreDigest"] for item in screen["results"]}
    if screen["errors"]:
        raise ValueError("screening needs review")
    with (atlas / "styles.csv").open(encoding="utf-8-sig") as file:
        for style in csv.DictReader(file):
            key = style["style"]
            if not re.fullmatch(r"S[0-9]{3}", key):
                raise ValueError("invalid study ID")
            raw = (atlas / "Studies" / (key + ".json")).read_bytes()
            if proof.pop(key, None) != hashlib.sha256(raw).hexdigest():
                raise ValueError(f"{key} changed since screening")
            items.append(record(key, raw, (atlas / "Posters" / (key + ".jpg")).read_bytes(),
                                name=style["title"], genre=style["referenceGenre"], group=style["family"],
                                probe=style["test"], feed="desk/director"))
    if proof:
        raise ValueError("unexpected scores in screening")
    return json.dumps(items, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
