"""Evaluate without giving annotations, references or the mix recipe to the estimator."""
import numpy as np
from scipy import signal
from scipy.optimize import linear_sum_assignment

from fixtures import RATE, read_pcm, load
from sources import write_json

# Listening review of isolated VCTK tracks, rounded to 20 ms, not model labels.
SPEECH = {"A":[(1.32,2.94),(3.32,6.78)],"B":[(4.36,8.20)]}
HOP = 960


def der(ref, hyp):
    # One global permutation. No collar, never drop simultaneous frames.
    ov = ref.astype(int).T @ hyp.astype(int)
    i,j = linear_sum_assignment(-ov)
    nr,nh = ref.sum(1),hyp.sum(1)
    miss = int(np.maximum(nr-nh,0).sum())
    fa = int(np.maximum(nh-nr,0).sum())
    confusion = int(np.minimum(nr,nh).sum()-ov[i,j].sum())
    total = int(nr.sum())
    return dict(miss=miss,falseAlarm=fa,confusion=confusion,speakerFrames=total,
                DER=(miss+fa+confusion)/total,overlapFrames=int((nr>1).sum()))


def diarization(index):
    n = (index["endSample"]-index["sourceSample"])//HOP
    def grid(spans):
        x = np.zeros(n,bool)
        for a,b in spans:
            x[round(a/HOP):round(b/HOP)] = True
        return x
    ref = np.stack([grid([(a*RATE,b*RATE) for a,b in spans]) for spans in SPEECH.values()],1)
    # An unassigned overlap is no identified talker, so score both misses.
    base = index["exclusive"]
    ids = sorted({r["voice"] for r in base if r["voice"].startswith("speaker_")})
    gate = [grid([(r["sourceSample"],r["endSample"]) for r in base if r["voice"]==key]) for key in ids]
    hyp = [grid(r["active"]) for r in index["tracks"] if r["voice"]]
    return dict(reference=SPEECH,frameSamples=HOP,collar=0,
                unassignedOverlap="miss both",timeGate=der(ref,np.stack(gate,1)),
                waveformActivity=der(ref,np.stack(hyp,1)))


def sisdr(ref,y):
    x = ref-ref.mean()
    y = y-y.mean()
    pred = x*((x*y).sum()/max(1e-14,(x*x).sum()))
    if (pred*pred).sum()<1e-13:
        return None
    return round(float(10*np.log10((pred*pred).sum()/max(1e-14,((y-pred)**2).sum()))),3)


def score(folder,refs,mix):
    idx = load(folder/"map.json")
    tracks = {r["id"]:read_pcm(folder/r["file"]).astype(float) for r in idx["tracks"]}
    result = dict(der=diarization(idx),pcmMaxError=idx["pcmMaxError"],events=idx["events"])
    mapping = {"A":"speaker_1","B":"candidate_1","music":"repeat","alert":"alert"}
    if "speaker_2" in tracks:
        mapping["B"] = "speaker_2"
    for mode in ("full","above45Hz"):
        def filt(y):
            if mode=="full":
                return y
            return signal.sosfiltfilt(signal.butter(4,45,"highpass",fs=RATE,output="sos"),y,axis=0)
        clean = {k:filt(v) for k,v in refs.items()}
        original = filt(mix)
        rows = {}
        for key,name in mapping.items():
            if name not in tracks:
                continue
            y = filt(tracks[name])
            for zone,span in [("all",slice(None)),("overlap",slice(round(4.36*RATE),round(6.78*RATE)))]:
                ref = clean[key][span]
                before = sisdr(ref,original[span])
                after = sisdr(ref,y[span])
                row = dict(inputDb=before,outputDb=after,improvementDb=round(after-before,3))
                if key in ("A","B"):
                    other = clean["B" if key=="A" else "A"][span]
                    # Joint projection removes accidental correlation with target,
                    # backing and alert. This does not measure nonlinear artefacts.
                    design = np.stack([x.ravel() for x in [ref,other,clean["music"][span],clean["alert"][span] if "alert" in clean else np.zeros_like(ref)]],1)
                    coeff = np.linalg.lstsq(design,y[span].ravel(),rcond=1e-7)[0]
                    ratio = np.linalg.norm(other)*abs(coeff[1])/max(1e-14,np.linalg.norm(ref)*abs(coeff[0]))
                    row["otherVoiceDbRelativeToTarget"] = round(float(20*np.log10(max(1e-12,ratio))),3)
                rows.setdefault(key,{})[zone] = row
        result[mode] = rows
    return result


def evaluate(base):
    folder = base/"Reference"
    refs = {k:read_pcm(folder/(k+".wav")).astype(float) for k in ["A","B","alert","music","noise"]}
    report = {}
    for case in ["with","without"]:
        mix = read_pcm(folder/(case+".wav")).astype(float)
        active = {k:v for k,v in refs.items() if case=="with" or k!="alert"}
        if not np.array_equal(sum(active.values()),mix):
            raise ValueError("Reference PCM mismatch")
        report[case] = score(base/case,active,mix)
    write_json(base/"metrics.json",report)
    return report
