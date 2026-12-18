"""Assemble the offline comparison desk from the research packs, plans and actual proofs."""
import argparse
import base64
import csv
import json
from pathlib import Path
from venues import SHOTS


def image(path):
    if not path.is_file() or path.suffix.lower() not in {".jpg", ".jpeg", ".png"}:
        raise ValueError(f"expected a still: {path}")
    mime = "image/png" if path.suffix.lower() == ".png" else "image/jpeg"
    return "data:" + mime + ";base64," + base64.b64encode(path.read_bytes()).decode("ascii")


def load(p):
    return json.loads(p.read_bytes())


def build(args):
    with args.briefs.open(encoding="utf-8-sig", newline="") as file:
        plans = {p["style"]:p for p in csv.DictReader(file, delimiter="\t")}
    designs = {}
    for src in sorted((args.research / "studio-search" / "packs").glob("S???.json")):
        d = load(src)
        meta = d["data"]
        links = d["links"]
        edit = next((v for v in links if v["type"]=="edit"), {})
        rel = next(v for v in d["media"] if v.startswith("studio-content/frames/"))
        plate = (args.research / rel).resolve()
        if not plate.is_relative_to(args.research.resolve()):
            raise ValueError("invalid plate location")
        designs[d["id"]] = dict(id=d["id"], title=d["title"], note=d["note"], ref=image(plate),
            data=meta, source=edit.get("source",""), edit=edit.get("note",""), clip=edit.get("title",""),
            evidence=edit.get("data",{}), trace=edit.get("trace",""), brief=plans[d["id"]],
            connections=[dict(id=v["id"],title=v["title"],kind=v["type"]) for v in links if v["type"]!="edit"])
    if designs.keys() != plans.keys():
        raise ValueError("research index and plans disagree")
    reviews = load(args.review)
    for name in SHOTS:
        path = args.takes / name
        score = load(path / "score.json")
        review = reviews[name]
        board = path / review.get("board", "Board")
        film = path / review.get("film", "Film")
        proof = load(board / "proof.json")["shots"]
        movie = film / "studio.mp4"
        streams = load(film / "streams.json")
        if not movie.is_file() or len(proof)!=len(SHOTS[name]):
            raise ValueError(f"missing proof for {name}")
        row = designs[review["style"]]
        if "score" in row or score["composer"]["song"] != name:
            raise ValueError(f"wrong study binding for {name}")
        analysis = path / "Analysis"
        if (analysis / "report.json").is_file():
            metrics = load(analysis / "report.json")
            delta = metrics["video"].get("changes", {})
            row["analysis"] = dict(tempo=metrics["music"].get("bpm_candidate"),
                changes=delta.get("pairs"), hits=len(metrics["audio"].get("attacks",[])),
                shots=len(metrics["video"].get("candidates",[])),
                links={key:(analysis / file).resolve().as_uri() for key,file in (
                    ("board","board.jpg"),("events","report.json"),("heat","changes.jpg"),
                    ("changes","changes.json"),("song","music.json")) if (analysis / file).is_file()})
        row.update(name=name, score=score, review=review, sheet=image(board / "sheet.jpg"),
                   cover=image(board / "cover.jpg"), frames=SHOTS[name], film=movie.resolve().as_uri(),
                   proof=(board / "proof.json").resolve().as_uri(), streams=streams["streams"])
    if args.studies:
        first_pass={}
        assessment={}
        if args.notes:
            for file in ("daylight.json","midnight.json"):
                first_pass.update(load(args.notes/file))
        if args.assessment:
            for file in ("daylight.json","midnight.json"):
                assessment.update(load(args.assessment/file))
        for style,row in designs.items():
            if "score" in row:
                continue
            root=args.studies/style
            score=load(root/"score.json")
            rec=load(root/"receipt.json")
            scan=load(root/"scan.json")
            if score["composer"]["song"]!=style or rec["song"]!=style or scan["id"]!=style:
                raise ValueError(f"mismatched render for {style}")
            controls=list(dict.fromkeys((c["name"],c["id"].rsplit("/",1)[1])
                for shot in rec["shots"] for c in shot["scene"]["controls"]))
            audio=(root/"preview.wav").resolve()
            if not audio.is_file():raise ValueError(f"no music for {style}")
            movie=root/"study.mp4"
            row.update(film=movie.resolve().as_uri() if movie.is_file() else None,assessment=assessment.get(style),
                name=style,study=True,score=score,cover=image(root/"cover.jpg"),sheet=image(root/"sheet.jpg"),
                proof=(root/"receipt.json").resolve().as_uri(),audio=audio.as_uri(),
                frames=[shot["frame"] for shot in rec["shots"]],duration=scan["duration"],scan=scan,
                firstPass=first_pass.get(style),cuts=[shot["frames"][0] for shot in rec["cuts"]],
                review=dict(title=row["title"],music=score["title"],
                    hit="Громкость в кадре  ·  "+"  /  ".join(f"{label} → {lane}" for label,lane in controls)
                        if controls else "На контрольных кадрах нет доступной ручки.",
                    gap=f'{scan["backend"]}   ·   {scan["db"]} dBFS RMS   ·   '+
                        f'управление в {scan["visible"]} из 6 кадров'+
                        ("   ·   проверить "+", ".join(scan["flags"]) if scan["flags"] else "")))
    return list(designs.values())


if __name__ == "__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("research", type=Path)
    cli.add_argument("takes", type=Path)
    cli.add_argument("review", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--briefs", type=Path, default=Path(__file__).with_name("presets") / "venues" / "briefs.tsv")
    cli.add_argument("--studies",type=Path,help="Short native studies, after proofs.py")
    cli.add_argument("--notes",type=Path,help="Optional first-pass review directory")
    cli.add_argument("--assessment",type=Path,help="Optional revised review directory")
    opts=cli.parse_args()
    body=json.dumps(build(opts), ensure_ascii=False, separators=(",",":"))
    with opts.output.open("x", encoding="utf-8") as file:
        file.write(body)
