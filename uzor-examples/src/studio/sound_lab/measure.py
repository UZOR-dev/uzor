"""Evaluate the exported PCM independently of the mixer's requested profile."""
import argparse
from pathlib import Path
import numpy as np
from scipy.optimize import linear_sum_assignment

from fixtures import load, read_pcm
from sources import write_json
import speech
from delivery import contour, wer


def evaluate(root,run,asr_model):
    reference=load(root/"Cycle01/Speech/word-check.json")["after"]["reference"]
    before=read_pcm(run/"neutral.wav")
    controls=load(run/"curve.json")
    groups=controls["groups"]
    dry=contour(before.mean(1)/32768.)
    def pitch(track,sample):
        items=[p["hz"] for p in track["curve"] if p["hz"] and abs(p["sample"]-sample)<1200]
        return float(np.median(items)) if items else None
    mask=np.zeros(len(before),bool)
    for g in groups:
        a,b=g["sourceSample"],g["endSample"]
        mask[a+1:b-1]=True
    result={}
    for name in ["neutral","timing","gesture","timbre"]:
        y=read_pcm(run/(name+".wav"))
        assert y.shape==before.shape
        track=contour(y.mean(1)/32768.)
        asr=speech.recognize((0,y),asr_model,"ru",None)
        write_json(run/(name+".words.json"),asr)
        pairs=[]
        for g in groups:
            a,b=g["sourceSample"],g["endSample"]
            found=[p["sample"] for p in track["nuclei"] if a<=p["sample"]<b]
            expected=g["nuclei"]
            if not found or not expected:
                continue
            cost=np.abs(np.subtract.outer([r[1] for r in expected],found))
            rows,cols=linear_sum_assignment(cost)
            for i,j in zip(rows,cols):
                if cost[i,j]>3600:
                    continue
                x,target=expected[i]
                observed=found[j]
                base=pitch(dry,x)
                now=pitch(track,observed)
                delta=round(float(12*np.log2(now/base)),3) if base and now else None
                desired=np.interp((x-a)/(b-a),np.linspace(0,1,9),g["deltaSt"])
                pairs.append(dict(source=x,target=target,observed=observed,deltaSt=delta,
                                  requestedSt=round(float(desired),3)))
        shifts=np.array([(r["observed"]-r["source"])/48 for r in pairs])
        errors=np.array([(r["observed"]-r["target"])/48 for r in pairs])
        pitch_changes=np.array([[r["requestedSt"],r["deltaSt"]] for r in pairs if r["deltaSt"] is not None])
        data=dict(samples=len(y),outsideMaxPcm=int(abs(y[~mask]-before[~mask]).max()),observedNuclei=len(track["nuclei"]),
                  sourceNuclei=sum(len(g["nuclei"]) for g in groups),matched=len(pairs),
                  medianAbsShiftMs=float(np.median(abs(shifts))),maxAbsShiftMs=float(max(abs(shifts))),
                  requestedTimingMaeMs=float(np.mean(abs(errors))),pitchPairs=len(pitch_changes),
                  pitchDeltaMaeSt=float(np.mean(abs(pitch_changes[:,0]-pitch_changes[:,1]))),
                  medianAbsDeltaSt=float(np.median(abs(pitch_changes[:,1]))),words=wer(reference,asr))
        print(name,data,flush=True)
        result[name]=dict(data,points=pairs)
    write_json(run/"measurements.json",result)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("run",type=Path)
    cli.add_argument("model",type=Path)
    args=cli.parse_args()
    evaluate(args.root,args.run,args.model)