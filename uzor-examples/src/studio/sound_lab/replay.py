"""Replay a local audition recipe without invoking a device or dereferencing arbitrary paths."""
import argparse
from pathlib import Path
import numpy as np
from fixtures import read_pcm, write_pcm, load, RATE
from sources import digest


def replay(study, request):
    key = request["id"]
    if request["version"]!=1 or request["rate"]!=RATE or key not in {"with","without","Probe","Speech"}:
        raise ValueError("Unsupported recording or format")
    folder = study/key
    if key=="Speech":
        original = folder/"morph.wav"
        first = 0
        dry = read_pcm(folder/"before.wav")
        pitch = read_pcm(folder/"after.wav")
        layers = {"dry":dry,"difference":pitch-dry,"timbre":read_pcm(original)-pitch}
    else:
        idx = load(folder/"map.json")
        original = Path(idx["original"])
        first = idx["sourceSample"]
        dry = read_pcm(original)
        layers = {r["id"]:read_pcm(folder/r["file"]) for r in idx["tracks"]}
    if digest(original.read_bytes())!=request["sha256"] or not np.array_equal(sum(layers.values()),read_pcm(original)):
        raise ValueError("Source or layer mismatch")
    lo,hi = request["sourceSample"]-first,request["endSample"]-first
    if type(lo)!=int or type(hi)!=int or not 0<=lo<hi<=len(dry):
        raise ValueError("Invalid sample interval")
    controls = request["layers"]
    if sorted(r["id"] for r in controls)!=sorted(layers) or type(request["bypass"])!=bool:
        raise ValueError("Incorrect layer set")
    solo = any(r["solo"] for r in controls)
    out = np.zeros_like(dry[lo:hi],dtype=float)
    for row in controls:
        if type(row["solo"])!=bool or type(row["mute"])!=bool or not -90<=row["gainDb"]<=12:
            raise ValueError("Invalid controls")
        if (row["solo"] or not solo) and not row["mute"]:
            out += layers[row["id"]][lo:hi]*10**(row["gainDb"]/20)
    if request["bypass"]:
        return dry[lo:hi],0
    out = np.sign(out)*np.floor(abs(out)+.5)
    clipped = int(np.sum((out>32767)|(out< -32768)))
    return np.clip(out,-32768,32767).astype(np.int32),clipped


if __name__=="__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("study",type=Path)
    cli.add_argument("recipe",type=Path)
    cli.add_argument("output",type=Path)
    args = cli.parse_args()
    if args.output.exists():
        cli.error("Choose a new file")
    samples,clipped = replay(args.study,load(args.recipe))
    write_pcm(args.output,samples)
    print(f"{len(samples)} stereo frames, {clipped} clipped channel samples")
