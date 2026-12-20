"""Learn anonymous, time-normalized gesture prototypes from independent training readers."""
import argparse
from pathlib import Path
import numpy as np
from scipy.ndimage import gaussian_filter1d
from fixtures import RATE, files, mono_file
from sources import write_json
from delivery import contour, phrase

GRID = np.linspace(0,1,9)
# Balance semitones, speaker-relative amplitude and relative phase.
SCALES = np.array([3.,4.,.065])


def observations(x):
    track = contour(x)
    data = phrase(track,0,len(x))
    for group in data["groups"]:
        a,b = group["sourceSample"],group["endSample"]
        points = [p for p in data["nuclei"] if a<=p["sample"]<b and abs(p["semitones"])<10]
        if len(points)<5 or b-a<.85*RATE:
            continue
        locations = np.array([(p["sample"]-a)/(b-a) for p in points])
        pitch = np.array([p["semitones"] for p in points])
        power = np.array([p["relativeDb"] for p in points])
        # Each nucleus is one unit of articulation. Remove rate and pitch register.
        ideal = (np.arange(len(points))+.5)/len(points)
        delay = np.interp(GRID,np.r_[0,ideal,1],np.r_[0,locations,1])-GRID
        def curve(values):
            return gaussian_filter1d(np.interp(GRID,locations,values-np.median(values)),.6)
        yield np.stack([curve(pitch).clip(-6,6),curve(power).clip(-7,7),delay.clip(-.15,.15)],1),[a,b]


def fit(x,k):
    def optimize(seed):
        start = np.random.default_rng(seed).choice(len(x),k,replace=False)
        centers = x[start]
        for _ in range(45):
            distance = np.mean((x[:,None]-centers[None])**2,axis=(2,3))
            labels = distance.argmin(1)
            if np.bincount(labels,minlength=k).min()<2:
                return None
            updated = np.stack([x[labels==j].mean(0) for j in range(k)])
            if np.max(abs(centers-updated))<1e-8:
                break
            centers = updated
        return float(distance.min(1).mean()),centers,labels
    attempts = [v for seed in range(32) if (v:=optimize(seed)) is not None]
    if not attempts:
        raise ValueError("Insufficient independent group coverage")
    return min(attempts,key=lambda a:a[0])


def train(root,out):
    splits = {"train":[],"validation":[],"test":[]}
    for row in files(root):
        for v,span in observations(mono_file(root/"Sources/vctk"/row["file"])):
            splits[row["split"]].append((v,dict(id=row["id"],samples=span,reader=row["speaker"])))
    rows = splits["train"]
    x = np.stack([r[0] for r in rows])/SCALES
    # Learn independent codebooks so a preferred cadence does not force pitch or level.
    books = [fit(x[:,:,i:i+1],4) for i in range(3)]
    centers = np.concatenate([r[1] for r in books],axis=2)
    average = np.mean([r[0] for r in rows],axis=0)
    scores = {}
    for split,data in splits.items():
        x = np.stack([r[0] for r in data])
        mse = ((x[:,None]/SCALES-centers[None])**2).mean(2)
        target = np.stack([centers[mse[:,:,i].argmin(1),:,i] for i in range(3)],2)*SCALES
        def errors(pred):
            return np.sqrt(np.mean((x-pred)**2,axis=(0,1))).round(5).tolist()
        scores[split] = dict(groups=len(data),readers=sorted(set(r[1]["reader"] for r in data)),
            averageRmse=errors(average),nearestRmse=errors(target))
    profiles = []
    for i,c in enumerate(centers*SCALES):
        members = [[r[1] for j,r in enumerate(rows) if labels[j]==i] for _,_,labels in books]
        profiles.append(dict(id=f"P{i+1}",knots=c.round(5).tolist(),groups=list(map(len,members)),
                             readers=[len(set(m["reader"] for m in dim)) for dim in members],members=members))
    model = dict(schema="uzor.sound.rhythm.v1",rate=RATE,fields=["relativeSt","relativeDb","phaseDelay"],
                 grid=GRID.tolist(),normalizers=SCALES.tolist(),profiles=profiles,mse=[r[0] for r in books],results=scores,
                 method="Independent 4-centroid squared-error quantization over normalized nucleus trajectories",
                 evaluation="nearest prototype reconstruction given the observed phrase, not style prediction",
                 corpus="VCTK 0.92 mic2, CC BY 4.0",source=str(root/"Sources/vctk/files.json"),
                 exclusions="no VOD, no FLEURS, no identity assignment, no speaker samples in weights")
    write_json(out,model)
    print(scores)
    for p in profiles:
        print(p["id"],p["groups"],p["readers"],np.round(p["knots"],3).T.tolist())
    return model


if __name__=="__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("out",type=Path)
    args = cli.parse_args()
    train(args.root,args.out)
