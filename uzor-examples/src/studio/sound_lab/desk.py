"""Prepare immutable input layers and a Studio score for the native sound desk."""
import argparse
import base64
import math
from pathlib import Path
import numpy as np
from scipy import signal
from scipy.ndimage import gaussian_filter1d

from fixtures import RATE, ALERT, read_pcm, write_pcm, load
from delivery import contour, phrase, words as tokens
from sources import digest, write_json
from learn import GRID

BANDS = np.geomspace(65,12000,25)


def spectrum(x):
    # Pool spectral power in time and channel energy, preserving anti-phase signals.
    f,_,z = signal.stft(x.T,RATE,nperseg=1920,noverlap=1440)
    power = (abs(z)**2).mean(0)
    bands = np.stack([power[(a<=f)&(f<b)].sum(0) for a,b in zip(BANDS,BANDS[1:])])
    bins = np.linspace(0,bands.shape[1],193,dtype=int)
    pool = np.stack([bands[:,a:max(a+1,b)].mean(1) for a,b in zip(bins,bins[1:])],axis=1)
    grid = np.rint(np.clip((10*np.log10(1e-12+pool)+85)*255/70,0,255)).astype("u1")
    return base64.b64encode(grid.tobytes()).decode("ascii")


def acoustic(x,words,span):
    track = contour(x)
    hz = [p["hz"] for p in track["curve"]]
    if len(hz)*480<len(x):
        hz.append(None)
    a,b = span
    data = phrase(track,a,b,words)
    groups = []
    for group in data["groups"]:
        lo,hi = group["sourceSample"],group["endSample"]
        nodes = [r for r in data["nuclei"] if lo<=r["sample"]<hi and abs(r["semitones"])<10]
        if len(nodes)<2 or hi-lo<4800:
            continue
        t = np.array([(r["sample"]-lo)/(hi-lo) for r in nodes])
        ideal = (np.arange(len(t))+.5)/len(t)
        delay = np.interp(GRID,np.r_[0,ideal,1],np.r_[0,t,1])-GRID
        def normalized(key,limit):
            seq = np.array([r[key] for r in nodes])
            return gaussian_filter1d(np.interp(GRID,t,seq-np.median(seq)),.6).clip(-limit,limit).round(5).tolist()
        groups.append(dict(samples=[lo,hi],st=normalized("semitones",6),db=normalized("relativeDb",7),
                           delay=delay.clip(-.15,.15).round(5).tolist()))
    return dict(hz=hz,median=track["medianHz"],groups=groups,
                nuclei=[r["sample"] for r in data["nuclei"]],words=words)


def one_shots(bank):
    """Bind at most eight small local WAVs. Runtime commands can only select IDs."""
    bank = bank.resolve(strict=True)
    entries = []
    total = 0
    for path in sorted(bank.glob("*.wav")):
        key = path.stem
        if not path.is_file() or path.resolve().parent!=bank:
            continue
        if not key.isascii() or not key.replace("-","").replace("_","").isalnum() or len(key)>16 or key=="synth":
            continue
        if path.stat().st_size>512*1024:
            continue
        data = path.read_bytes()
        total += len(data)
        if total>2*1024*1024:
            break
        entries.append(dict(id=key,label=key,wav=base64.b64encode(data).decode("ascii"),
                            sha256=digest(data),source=path.name))
        if len(entries)==8:
            break
    if not entries:
        raise ValueError("No small WAVs in the selected bank")
    return entries


def build(out,book,idx,speech=None,transcripts=None,bank=None):
    out.mkdir(parents=True,exist_ok=True)
    source = Path(idx["original"])
    if digest(source.read_bytes())!=idx["sha256"]:
        raise ValueError("Source changed")
    first = idx["sourceSample"]
    pcm = read_pcm(source)
    n = len(pcm)
    if n!=idx["endSample"]-first:
        raise ValueError("Source clock mismatch")
    original = out/"original.wav"
    if not original.exists():
        write_pcm(original,pcm)
    if not np.array_equal(read_pcm(original),pcm):
        raise ValueError("Project source changed")
    rows,edits,regions = [],[],[]
    if speech:
        regions = [dict(samples=[g["sourceSample"],g["endSample"]],label="Phrase") for g in speech["groups"]]
    else:
        for r in idx["overlap"]+[r for r in idx["events"] if r.get("extracted")]:
            span = [r["sourceSample"]-first,r["endSample"]-first]
            if "fitStart" in r:
                span = [r["fitStart"]-first,r["fitStart"]-first+ALERT]
            regions.append(dict(samples=span,
                                label="Overlap" if "window" in r else "Chime"))
    for row in idx["tracks"]:
        file = out/row["file"]
        if digest(file.read_bytes())!=row["sha256"]:
            raise ValueError("Layer changed "+file.name)
        x = read_pcm(file)/32768.
        record = dict(row,spectrum=spectrum(x))
        if row["type"]=="two_tone_candidate":
            record["events"] = [r["samples"] for r in regions if r["label"]=="Chime"]
        if row["voice"]:
            words = speech["words"] if speech else (transcripts or {}).get(row["id"],[])
            span = (speech["sourceSample"],speech["endSample"]) if speech else (0,n)
            record.update(acoustic(x.mean(1),words,span))
        rows.append(record)
        edits.append(dict(points=[.5]*9,profile=[0,0,0]))
    profiles = [dict(zip(("st","db","delay"),np.asarray(p["knots"]).T.tolist())) for p in book["profiles"]]
    info = dict(usage=idx["provenance"],original=idx["original"],sha256=idx["sha256"],
                model=book["schema"],source=book["source"],timing="local except word and active samples")
    board = dict(version=1,rate=RATE,original=original.name,layers=rows,profiles=profiles,edits=edits,
                 regions=regions,bandsHz=BANDS.round(2).tolist(),provenance=info,selected=0,bypass=False)
    score = dict(version=1,bars=math.ceil(n/96000),bpm=120,fps=30,master="linear",durationSamples=n,
                 performance={},review=dict(audio=True,mode="speech",origin=first),
                 desk=dict(channel=4,start="desk/sound"),soundDesk=board)
    if bank and any(row.get("events") for row in rows):
        score["bank"] = one_shots(bank)
        info["bank"] = dict(path=str(bank.resolve()),usage="local audition only",training=False)
    write_json(out/"score.json",score)
    print(out.name,n,[(r["id"],len(r.get("groups",[]))) for r in rows],flush=True)


def projects(root,out):
    base = root/"Cycle01"
    book = load(out/"gestures.json")
    for folder in ["with","without","Probe","VoicesStudy"]:
        idx = load(out/folder/"map.json")
        transcripts = {}
        for r in idx["tracks"]:
            path = out/folder/(r["id"]+".json")
            if r["voice"] and path.is_file():
                transcripts[r["id"]] = tokens(load(path))
        bank = root.parent/"Library/Sessions/Bank"
        build(out/folder,book,idx,transcripts=transcripts,bank=bank if bank.is_dir() else None)
    line = base/"Speech/before.wav"
    folder = out/"Speech"
    folder.mkdir(exist_ok=True)
    if not (folder/"original.wav").exists():
        write_pcm(folder/"original.wav",read_pcm(line))
    row = dict(id="line",voice="local_1",type="speech",method="isolated reference",
               file="original.wav",sha256=digest((folder/"original.wav").read_bytes()))
    idx = dict(original=str(line),sha256=digest(line.read_bytes()),sourceSample=0,endSample=len(read_pcm(line)),
               tracks=[row],provenance=dict(usage="evaluation only",corpus="FLEURS ru_ru",file=str(base/"Speech/ru.json")))
    build(folder,book,idx,load(base/"Speech/ru-phrase.json"))


if __name__=="__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("out",type=Path)
    args = cli.parse_args()
    projects(args.root,args.out)
