"""Fetch only selected open corpus rows. Do not fetch VODs or train on review data."""
import argparse
import concurrent.futures
import hashlib
import json
from pathlib import Path
import tarfile
import urllib.request

# The HF split name is a storage location. Assign independent experiments by
# speaker before any decoding, slicing, noise generation or mixture creation.
GROUPS = {
    "train": {284:1963, 285:2813, 301:4753, 302:5575},
    "validation": {303:6197, 304:6901},
    "test": {282:293, 283:1025},
}
VCTK = "0492fa00cf72afb16e753e95d0ec3439eebb07a6"
FLEURS = "70bb2e84b976b7e960aa89f1c648e09c59f894dd"
SEP = "9e2bd8ea10824394f796a1a5229a0478dce3d119"
SEP_HASH = "759a0326c99b6fc695bebb7ac9c8037c3d15d44ecf277c07d8d6edfb44db0084"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def get(link, limit=4_000_000):
    with urllib.request.urlopen(link, timeout=100) as response:
        data = response.read(limit+1)
        if len(data)>limit:
            raise ValueError("Exceeded size cap")
        return data


def write_json(out, data):
    out.write_text(json.dumps(data, ensure_ascii=False, indent=2)+"\n", encoding="utf-8")


def fetch_vctk(root):
    folder = root/"Sources"/"vctk"
    folder.mkdir(exist_ok=True, parents=True)
    def speaker(job):
        split, sid, start = job
        url = ("https://datasets-server.huggingface.co/rows?dataset=thelarryproject/vctk"
               f"&config=default&split=train&offset={start}&length=36")
        rows = []
        for obj in json.loads(get(url))["rows"]:
            sample = obj["row"]
            key = sample["id"]
            if sample["mic_id"]!="mic2" or sample["speaker_id"]!=f"p{sid}":
                continue
            if key not in [f"p{sid}_{n:03}" for n in (2,3,4,5,6,7,10,12)]:
                continue
            url = sample["audio"][0]["src"]
            if not url.startswith(f"https://datasets-server.huggingface.co/cached-assets/thelarryproject/vctk/--/{VCTK}/"):
                raise ValueError("Corpus revision changed")
            path = folder/(key+".flac")
            data = path.read_bytes() if path.exists() else get(url)
            if data[:4]!=b"fLaC":
                raise ValueError("Expected FLAC")
            if not path.exists():
                path.write_bytes(data)
            rows.append(dict(split=split, speaker=f"p{sid}", sessionGroup=f"p{sid}",
                             id=key, text=sample["text_original"], file=path.name,
                             sha256=digest(data), mic="mic2", row=obj["row_idx"],
                             source=url.split("?")[0]))
        if len(rows)<4:
            raise ValueError(f"Too few clips for {sid}")
        print(sid, split, len(rows), flush=True)
        return rows
    jobs = [(s,k,v) for s,people in GROUPS.items() for k,v in people.items()]
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        rows = sum(pool.map(speaker, jobs), [])
    if len(set(r["sha256"] for r in rows))!=len(rows):
        raise ValueError("Corpora must be disjoint")
    write_json(folder/"files.json",rows)


def fetch_ru(root):
    url = f"https://huggingface.co/datasets/google/fleurs/resolve/{FLEURS}/data/ru_ru/"
    rows = {x.split("\t")[1]:x.split("\t") for x in get(url+"dev.tsv").decode().splitlines()}
    out = root/"Sources"/"fleurs"
    out.mkdir(parents=True,exist_ok=True)
    found = []
    with urllib.request.urlopen(url+"audio/dev.tar.gz",timeout=100) as stream, tarfile.open(fileobj=stream,mode="r|gz") as tar:
        for member in tar:
            name = member.name.split("/")[-1]
            if name not in rows or not member.isfile() or not (170000<member.size<700000):
                continue
            if not name.endswith(".wav") or not name[:-4].isdigit():
                raise ValueError("Unexpected filename")
            data = tar.extractfile(member).read()
            if data[:4]!=b"RIFF":
                continue
            info = rows[name]
            (out/name).write_bytes(data)
            found.append(dict(name=name,sha256=digest(data),text=info[2],id=info[0],sex=info[-1]))
            if len(found)>=16:
                break
    write_json(out/"files.json",found)


if __name__=="__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("asset",choices=["vctk","fleurs","sepformer"])
    args = cli.parse_args()
    if args.asset=="sepformer":
        dest = args.root/"Models"/"sepformer.onnx"
        dest.parent.mkdir(exist_ok=True,parents=True)
        data = get(f"https://huggingface.co/codebucketsolutions/sepformer-whamr16k-onnx/resolve/{SEP}/sepformer.onnx",140_000_000)
        if digest(data)!=SEP_HASH:
            raise ValueError("Unverified separator")
        dest.write_bytes(data)
    else:
        (fetch_ru if args.asset=="fleurs" else fetch_vctk)(args.root)
