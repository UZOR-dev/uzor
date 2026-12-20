"""A small supervised detector for one ascending two-tone family. No semantic attribution."""
import sys
from pathlib import Path
import numpy as np
from scipy import optimize, signal, special
from scipy.ndimage import uniform_filter1d

from fixtures import RATE, TICK, ALERT, chime, bed, level, files, mono_file, write_json

BINS = np.arange(46,84, dtype=int)
UPPER = np.rint(BINS*1.5).astype(int)
SPAN = ALERT//TICK


def features(y):
    # A local hypothesis is a pair of successive tones, not an energy peak.
    x = signal.resample_poly(y,1,6)
    frames = np.lib.stride_tricks.sliding_window_view(np.pad(x,160),320)[::80]
    power = abs(np.fft.rfft(frames*np.hanning(320),512))**2
    p = uniform_filter1d(power,5,axis=1)*5
    def mean(z,a,b):
        sums = np.vstack([np.zeros((1,z.shape[1])),z.cumsum(0)])
        h = len(z)-SPAN
        return (sums[b:b+h]-sums[a:a+h])/(b-a)
    f = mean(p,2,14)
    s = mean(p,20,32)
    a,b = f[:,BINS],s[:,UPPER]
    joint = np.log(a+1e-8)+np.log(b+1e-8)
    peak = joint.argmax(1)
    i = np.arange(len(peak))
    def ratio(u,v):
        return np.log((u[i,peak]+1e-6)/(v[i,peak]+1e-6)).clip(-9,9)
    total = power[:,3:200].sum(axis=1,keepdims=True)
    lo = ratio(a,mean(total,2,14)+np.zeros_like(a))
    hi = ratio(b,mean(total,20,32)+np.zeros_like(b))
    bands = np.stack([
        lo,hi,np.minimum(lo,hi),ratio(a,s[:,BINS]),ratio(b,f[:,UPPER]),
        ratio(a,mean(p[:,BINS],15,18)),ratio(b,mean(p[:,UPPER],33,36)),
        abs(ratio(a,b)),ratio(mean(p[:,BINS],1,6),mean(p[:,BINS],11,16)),
        ratio(mean(p[:,UPPER],19,24),mean(p[:,UPPER],29,34)),
        ratio(a,(f[:,BINS-5]+f[:,BINS+5])*.5),ratio(b,(s[:,UPPER-5]+s[:,UPPER+5])*.5),
    ],axis=1)
    return bands,BINS[peak]*(8000/512),np.maximum(lo,hi)


def examples(root, split):
    rng = np.random.default_rng({"train":2120,"validation":3814,"test":7407}[split])
    for row in files(root):
        if row["split"]!=split:
            continue
        x = mono_file(root/"Sources/vctk"/row["file"])
        size = min(len(x)//TICK,340)*TICK
        a = rng.integers(0,len(x)-size+1)
        x = level(x[a:a+size],.055)
        seed = int(rng.integers(100000))
        x += rng.uniform(.017,.062)*bed(seed,size).mean(1)
        x += rng.normal(0,rng.uniform(.001,.012),size)
        freq = rng.uniform(760,1250)
        strength = rng.uniform(.012,.065)
        start = int(rng.integers(9,size//TICK-SPAN-9))*TICK
        hard = int(rng.integers(0,3))
        for positive in [False,True]:
            y = x.copy()
            if positive or hard:
                ratio = 1.5 if positive else (1 if hard==1 else .75)
                y[start:start+ALERT] += level(chime(freq,ratio),strength)
            meta = dict(id=row["id"],seed=seed,positive=positive,hz=freq,rms=strength,
                        distractor=None if positive else ["none","flat","descending"][hard],
                        start=start,end=start+ALERT)
            yield features(y),meta


def train(cases):
    xs,ys = [],[]
    for (x,_,_),row in cases:
        delta = abs(np.arange(len(x))-row["start"]//TICK) if row["positive"] else np.full(len(x),99)
        keep = (delta<=2)|(delta>6)
        xs.append(x[keep])
        ys.append((delta[keep]<=2).astype(float))
    x = np.concatenate(xs)
    y = np.concatenate(ys)
    mu,sigma = x.mean(0),x.std(0).clip(.01)
    h = np.column_stack([np.ones(len(y)),(x-mu)/sigma])
    def loss(w):
        logits = h@w
        return (np.sum(np.logaddexp(0,logits)-y*logits)+.5*w@w,
                h.T@(special.expit(logits)-y)+w)
    result = optimize.minimize(loss,np.zeros(h.shape[1]),method="L-BFGS-B",jac=True)
    if not result.success:
        raise ValueError(result.message)
    return dict(model="uzor.chime.logistic.v1",mu=mu.tolist(),sigma=sigma.tolist(),
                weights=result.x.tolist(),trainingFrames=len(x),positiveFrames=int(y.sum()))


def scores(feat, model):
    x,hz,base = feat
    w = np.array(model["weights"])
    return special.expit((x-model["mu"])/model["sigma"]@w[1:]+w[0]),hz,base


def hits(values, threshold):
    peaks = signal.find_peaks(np.r_[-np.inf,values,-np.inf],height=threshold,distance=SPAN)[0]-1
    return peaks


def detect(y,model):
    values,hz,_ = scores(features(y),model)
    return [dict(start=int(i*TICK),end=int(i*TICK+ALERT),hz=float(hz[i]),
                 probability=float(values[i])) for i in hits(values,model["threshold"])]


def evaluate(rows,threshold,base=False):
    tp,fp,fn,errors = 0,0,0,[]
    for (prob,_,energy),meta in rows:
        at = hits(energy if base else prob,threshold)
        near = abs(at*TICK-meta["start"])
        good = bool(meta["positive"] and len(near) and near.min()<=6*TICK)
        tp += int(good)
        fp += len(at)-int(good)
        fn += int(meta["positive"] and not good)
        if good:
            errors.append(int(near.min()))
    return dict(tp=tp,fp=fp,fn=fn,F1=2*tp/max(1,2*tp+fp+fn),
                boundaryMAEms=float(np.mean(errors)/48) if errors else None)


def fit(root,out):
    out.mkdir(exist_ok=True,parents=True)
    training = list(examples(root,"train"))
    model = train(training)
    valid = [(scores(f,model),r) for f,r in examples(root,"validation")]
    for name,base,grid in [("threshold",False,np.arange(.1,1,.025)),
                           ("levelThreshold",True,np.arange(-4,0,.025))]:
        best = max(grid,key=lambda v:(evaluate(valid,v,base)["F1"],-abs(v-(.5 if not base else -1))))
        model[name] = float(best)
    write_json(out/"chime.json",model)
    test = [(scores(f,model),r) for f,r in examples(root,"test")]
    report = dict(collarMs=60,matching="one-to-one onset and offset, fixed 360 ms support",
                  splitBeforeSlicing=True)
    for k,data in (("validation",valid),("test",test)):
        report[k] = dict(logistic=evaluate(data,model["threshold"]),
                         singleBand=evaluate(data,model["levelThreshold"],True))
    write_json(out/"events.json",report)
    for k,data in (("train",training),("validation",valid),("test",test)):
        write_json(out/(k+".json"),[dict(r,predicted=[] if k=="train" else
            [int(i*TICK) for i in hits(vals[0],model["threshold"])]) for vals,r in data])
    print(report,model["threshold"])


if __name__=="__main__":
    fit(Path(sys.argv[1]),Path(sys.argv[2]))
