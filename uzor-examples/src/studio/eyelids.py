"""Fit a small, replaceable eyelid calibration from reviewed target poses.

Targets are animator preferences, not anatomical ground truth. The same
function maps both eyes with mirrored inputs. Keep both eyes of each holdout
frame outside the fit. Do not mix adjacent duplicate frames across sessions.
"""
import json
from pathlib import Path
import numpy as np


def features(mesh, rows):
    def ratio(a,b,c,d):
        dist=lambda j,k: np.linalg.norm(mesh[:,j]-mesh[:,k],axis=1)
        return dist(a,b)/np.maximum(.001,dist(c,d))
    def eye(side):
        gap=ratio(159,145,33,133) if not side else ratio(386,374,362,263)
        # The mesh aperture is a second cue when yaw skews the detector's
        # blink coefficient. Standardize in fixed units for profile reuse.
        return np.stack((np.ones(len(rows)),(gap-.25)*4,rows[:,8+side],
                         rows[:,9-side],rows[:,2]*2,rows[:,1]*(1 if side else -1)),axis=1)
    return np.stack([eye(0),eye(1)],axis=1)


def apply(mesh, values, profile):
    if profile.get("schema")!="studio.eyelids.v1":
        raise ValueError("unrecognized eyelid profile")
    try:
        coef=np.asarray(profile.get("coefficients"),dtype=float)
    except TypeError as e:
        raise ValueError("invalid eyelid coefficients") from e
    if coef.shape!=(6,) or not np.isfinite(coef).all() or np.max(np.abs(coef))>10:
        raise ValueError("invalid eyelid coefficients")
    rows=np.asarray(values,dtype=float).copy()
    outputs=(features(mesh,rows)@coef).clip(0,1)
    for i,found in enumerate(rows[:,0]):
        if found:
            rows[i,8:10]=outputs[i]
        elif i:
            rows[i,8:10]=rows[i-1,8:10] if i<3 or rows[i-3:i,0].any() else rows[i-1,8:10]*.72
    return rows.round(5).tolist()


def fit(mesh,values,labels):
    rows=np.asarray(values,dtype=float)
    if not labels or len({l["frame"] for l in labels})!=len(labels):
        raise ValueError("provide distinct frames")
    if any(not isinstance(l["frame"],int) or not 0<=l["frame"]<len(rows) or
           not rows[l["frame"],0] or l["split"] not in ("fit","check") for l in labels):
        raise ValueError("only label detected frames and mark fit or check")
    y=np.array([l["blink"] for l in labels],dtype=float)
    if y.shape!=(len(labels),2) or not (np.isfinite(y).all() and y.min()>=0 and y.max()<=1):
        raise ValueError("expected two eyelid closures per frame, from zero to one")
    ids=np.array([l["frame"] for l in labels])
    keep=np.array([l["split"]=="fit" for l in labels])
    if keep.sum()<6 or keep.all():
        raise ValueError("need six or more fit frames and independent check frames")
    x=features(mesh,rows)[ids[keep]].reshape(-1,6)
    # Regularize towards the existing observation on small training sets.
    reg=.25
    prior=np.array([0.,0.,1.,0.,0.,0.])
    w=np.linalg.solve(x.T@x+np.eye(6)*reg,x.T@y[keep].reshape(-1)+reg*prior)
    profile=dict(schema="studio.eyelids.v1",coefficients=w.round(7).tolist())
    corrected=np.array(apply(mesh,rows,profile))
    def mae(table):
        return round(float(np.abs(table[ids[~keep],8:10]-y[~keep]).mean()),5)
    profile["evaluation"]=dict(fitFrames=int(keep.sum()),checkFrames=int((~keep).sum()),
        metric="MAE to chosen eyelid positions",before=mae(rows),after=mae(corrected))
    return profile


if __name__=="__main__":
    import argparse
    parser=argparse.ArgumentParser(description=__doc__)
    for key in ("face","labels","profile"):
        parser.add_argument(key,type=Path)
    args=parser.parse_args()
    mesh=np.load(args.face/"landmarks.npy",allow_pickle=False)
    score=json.loads((args.face/"score.json").read_bytes())
    capture=score["avatar"]["capture"]
    if capture.get("profile"):
        parser.error("fit from an unmodified capture")
    profile=fit(mesh,capture["values"],json.loads(args.labels.read_bytes()))
    with args.profile.open("x",encoding="utf-8") as f:
        json.dump(profile,f,indent=2,allow_nan=False)
    print(json.dumps(profile["evaluation"]))
