"""Voiced vowel hypotheses, word links, timing profiles and duration-locked contour edits."""
import re
import numpy as np
from scipy import signal
from scipy.ndimage import gaussian_filter1d
from scipy.optimize import linear_sum_assignment
import parselmouth as pm
from parselmouth.praat import call

from fixtures import RATE, TICK, mono_file, write_pcm, files, load
from sources import write_json, digest

# Single-reviewer approximate vowel centres in ms on isolated recordings,
# from listening and waveform review. Weak vowels can be elided. Keep
# separate from the detector, including missed and disputed nuclei.
REVIEW = {
    "ru": [[990],[1240,1430],[1540],[1700,1840,1940],[2040],
           [2250,2490,2670],[3270],[3380,3560,3740],[3860,3960],[4140],
           [4320,4520,4660],[5260],[5320,5380,5560]],
    "en": [[980],[1340],[1530],[1680],[1980],[2200],[3020],[3290],[3640],
           [3960],[4180],[4440],[4790],[4910,5020],[5140],[5360],[5600],
           [5700],[5880,5980],[6160]],
}


def contour(x, first=0, median=None):
    """10 ms grid. Missing voice or low periodicity is a gap, never zero Hz."""
    n = len(x)
    pitch = pm.Sound(x,RATE).to_pitch_ac(time_step=.01,pitch_floor=72,pitch_ceiling=390,
                                          voicing_threshold=.48,silence_threshold=.06)
    t = np.arange(TICK//2,n,TICK)
    nearest = np.clip(np.round((t/RATE-pitch.x1)/pitch.dx).astype(int),0,pitch.n_frames-1)
    f = pitch.selected_array["frequency"][nearest]
    strength = pitch.selected_array["strength"][nearest]
    def power(y):
        z = np.pad(y,(TICK*2,TICK*2))
        w = np.lib.stride_tricks.sliding_window_view(z,3*TICK)[t+TICK//2]
        return 10*np.log10(1e-12+np.mean(w*w,axis=1))
    level = power(x)
    band = power(signal.sosfilt(signal.butter(3,[280,3200],"bandpass",fs=RATE,output="sos"),x))
    high = power(signal.sosfilt(signal.butter(3,3600,"highpass",fs=RATE,output="sos"),x))
    voiced = (f>0)&(strength>.49)&(level>max(-59,np.percentile(level,95)-31))
    f[~voiced] = 0
    if median is None and voiced.any():
        median = float(np.median(f[voiced]))
    st = np.zeros_like(f)
    st[voiced] = 12*np.log2(f[voiced]/(median or 1))
    # Suppress percussive frication and reject isolated band-energy maxima.
    env = gaussian_filter1d(band+np.minimum(0,band-high+3)*.65,1.35)
    peaks = signal.find_peaks(env,distance=7,prominence=1.6)[0]
    simple = signal.find_peaks(gaussian_filter1d(level,1.35),distance=7,prominence=1.6)[0]
    nodes = []
    floor = max(-56,np.percentile(band,95)-26)
    for i in peaks:
        if not voiced[i] or env[i]<floor or voiced[max(0,i-2):i+3].sum()<3:
            continue
        a,b = int(i),int(i)
        while a>0 and voiced[a-1] and env[a-1]>env[i]-6 and i-a<12:
            a-=1
        while b+1<len(f) and voiced[b+1] and env[b+1]>env[i]-6 and b-i<12:
            b+=1
        db = float(level[i]-np.median(level[voiced]))
        accent = .5*db+float(st[i])+.18*(b-a+1-7)
        nodes.append(dict(sample=int(first+t[i]),start=int(first+a*TICK),end=int(first+min((b+1)*TICK,n)),
             durationMs=(b-a+1)*10,relativeDb=round(db,2),semitones=round(float(st[i]),2),
             hz=round(float(f[i]),1),strength=round(float(strength[i]),3),
             prominence=round(accent,2),accentCandidate=bool(accent>3),
             weakCandidate=bool(b-a<6 and db<-2.5),kind="voiced band peak"))
    points = [dict(sample=int(first+at),hz=round(float(f[i]),2) if voiced[i] else None,
              st=round(float(st[i]),2) if voiced[i] else None,rmsDb=round(float(level[i]),2),
              periodicity=round(float(strength[i]),3)) for i,at in enumerate(t)]
    return dict(sample=first,endSample=first+n,medianHz=median,hop=TICK,curve=points,
                nuclei=nodes,energyPeaks=(first+t[simple]).tolist())


def phrase(track,a,b,words=()):
    nodes = [dict(node) for node in track["nuclei"] if a<=node["sample"]<b]
    points = [dict(r,phase=round((r["sample"]-a)/(b-a),6)) for r in track["curve"] if a<=r["sample"]<b]
    for node in nodes:
        node["phase"] = round((node["sample"]-a)/(b-a),6)
        node["word"] = next((w["text"] for w in words if w["source_samples"][0]<=node["sample"]<w["source_samples"][1]),None)
    threshold = max(-57,np.percentile([r["rmsDb"] for r in points],90)-28)
    silent = [r["hz"] is None and r["rmsDb"]<threshold for r in points]
    pauses,groups = [],[]
    first = a
    from inspect_audio import runs
    for i,j,quiet in runs(silent):
        if quiet and j-i>=18:
            lo,hi = max(a,points[i]["sample"]-240),min(b,points[j-1]["sample"]+240)
            if lo>first:
                groups.append([first,lo])
            pauses.append(dict(sourceSample=lo,endSample=hi,durationMs=round((hi-lo)/48,1),breath="unresolved"))
            first = hi
    if first<b:
        groups.append([first,b])
    rows = []
    for lo,hi in groups:
        seq = [r for r in nodes if lo<=r["sample"]<hi]
        f = [p["st"] for p in points if lo<=p["sample"]<hi and p["hz"]]
        ending = float(np.median(f[-4:])-np.median(f[-16:-8])) if len(f)>=16 else None
        rows.append(dict(sourceSample=lo,endSample=hi,count=len(seq),
                         nucleiPerSecond=round(len(seq)*RATE/(hi-lo),2),endingDeltaSt=ending))
    motifs = []
    for g in groups:
        seq = [r for r in nodes if g[0]<=r["sample"]<g[1]]
        for i in range(len(seq)-2):
            for j in range(i+3,len(seq)-2):
                def fragment(k):
                    triad = seq[k:k+3]
                    return np.r_[np.diff([r["semitones"] for r in triad])/2,
                                 np.diff([r["sample"] for r in triad])/(RATE*.08)]
                if np.linalg.norm(fragment(i)-fragment(j))<1.2:
                    motifs.append([seq[i]["sample"],seq[j]["sample"]])
    active = sum(y-x for x,y in groups)
    return dict(sourceSample=a,endSample=b,voiceMedianHz=track["medianHz"],words=words,curve=points,nuclei=nodes,
                pauses=pauses,groups=rows,motifCandidates=motifs[:12],
                overallNucleiPerSecond=round(len(nodes)*RATE/(b-a),2),
                articulationNucleiPerSecond=round(len(nodes)*RATE/active,2) if active else None)


def evaluate_nodes(track, lang):
    reference = np.array([ms*48 for group in REVIEW[lang] for ms in group])
    def match(samples):
        distance = abs(reference[:,None]-np.array(samples)[None,:])/48
        i,j = linear_sum_assignment(np.where(distance<=70,distance,1e6))
        ok = distance[i,j]<=70
        good = int(ok.sum())
        return dict(matches=good,expected=len(reference),predicted=len(samples),F1=round(2*good/(len(reference)+len(samples)),4),
                    meanErrorMs=round(float(distance[i,j][ok].mean()),2) if good else None,
                    missedMs=[int(n/48) for k,n in enumerate(reference) if k not in i[ok]])
    return dict(reviewMs=REVIEW[lang],toleranceMs=70,review="rough one-listener estimates, no independent phone labels",
                voiced=match([r["sample"] for r in track["nuclei"]]),energy=match(track["energyPeaks"]))


def edit(x,points):
    """Sparse anchors [sample, pitch in semitones, level in dB]. No text generation."""
    t,st,db = np.array(points,float).T
    if (t[0]!=0 or t[-1]!=len(x) or np.any(np.diff(t)<=0) or not np.isfinite(points).all()
        or np.max(abs(st))>5 or np.max(abs(db))>6):
        raise ValueError("Invalid contour")
    if not st.any() and not db.any():
        return x.copy()
    sound = pm.Sound(x,RATE)
    m = call(sound,"To Manipulation",.01,72,390)
    old = call(m,"Extract pitch tier")
    new = call("Create PitchTier","edited",0,len(x)/RATE)
    for i in range(1,call(old,"Get number of points")+1):
        at = call(old,"Get time from index",i)
        freq = call(old,"Get value at index",i)
        call(new,"Add point",at,freq*2**(np.interp(at*RATE,t,st)/12))
    call([new,m],"Replace pitch tier")
    y = call(m,"Get resynthesis (overlap-add)").values[0]
    if len(y)!=len(x):
        raise ValueError("PSOLA changed length")
    at = np.arange(len(y))
    # Keep dry gaps, boundaries and unvoiced consonants.
    voiced = np.array([r["hz"] is not None for r in contour(x)["curve"]],float)
    mask = np.interp(at,TICK*(np.arange(len(voiced))+.5),gaussian_filter1d(voiced,1.15))
    mask *= np.clip(np.interp(at,t,np.abs(st)+np.abs(db))*2,0,1)
    mask *= (at>=t[1]) & (at<t[-2])
    return x+mask*(y*10**(np.interp(at,t,db)/20)-x)


def wer(text,asr):
    def tokens(s):
        return re.findall(r"[a-zа-яё0-9]+",s.lower().replace("ё","е"))
    ref = tokens(text)
    hyp = tokens(" ".join(c["text"] for c in asr["cues"]))
    prev = list(range(len(hyp)+1))
    for a in ref:
        curr = [prev[0]+1]
        for j,b in enumerate(hyp):
            curr.append(min(prev[j+1]+1,curr[j]+1,prev[j]+int(a!=b)))
        prev = curr
    return dict(reference=text,hypothesis=" ".join(hyp),errors=prev[-1],words=len(ref),WER=prev[-1]/len(ref))


def profile_set(root):
    # No absolute pitch or spectral embedding is used in this comparison.
    rows = []
    for src in files(root):
        if src["split"]!="test":
            continue
        track = contour(mono_file(root/"Sources/vctk"/src["file"]))
        nodes = track["nuclei"]
        if len(nodes)<4:
            continue
        dt = np.diff([n["sample"]/RATE for n in nodes])
        valid = dt[dt<.5]
        if len(valid)<2:
            continue
        freq = [p["st"] for p in track["curve"] if p["st"] is not None]
        features = [float(np.median(valid)),float(np.std(valid)/np.mean(valid)),
                    float(np.percentile(freq,90)-np.percentile(freq,10))]
        rows.append(dict(voice=src["speaker"],text=src["text"],id=src["id"],values=features))
    def distance(x,y):
        return float(np.linalg.norm((np.array(x["values"])-y["values"])/[.08,.25,5.]))
    same,different = [],[]
    for i,r in enumerate(rows):
        for s in rows[:i]:
            if r["voice"]==s["voice"] and r["text"]!=s["text"]:
                same.append(distance(r,s))
            if r["voice"]!=s["voice"] and r["text"]==s["text"]:
                different.append(distance(r,s))
    return dict(columns=["medianInterNucleusSeconds","intervalCV","p90MinusP10St"],
                scales=[.08,.25,5],observations=rows,
                sameVoiceNewText=dict(n=len(same),medianDistance=float(np.median(same))),
                otherVoiceSameText=dict(n=len(different),medianDistance=float(np.median(different))),
                caveat="Descriptive paired distances, confounded by delivery, text and nucleus errors. No identity score.")


ANCHORS = [(0,0,0),(900,0,0),(1220,-1.7,-1.4),(1800,2.4,2.2),(2440,1.4,1),
           (2690,3.8,2),(2800,0,0),(3190,0,0),(3510,2.5,2.8),(4000,0,0),
           (4540,-3.7,-1.6),(4700,0,0),(5140,0,0),(5420,2.5,1.7),(5600,3.8,1.4),(5780,0,0),(7080,0,0)]


def words(asr):
    return [w for c in asr["cues"] for w in c["words"]]


def delivery(root,out):
    inputs = root/"Sources"
    ru = next(r for r in load(inputs/"fleurs/files.json") if r["name"]=="10479628937192443242.wav")
    if digest((inputs/"fleurs"/ru["name"]).read_bytes())!=ru["sha256"]:
        raise ValueError("Russian recording fingerprint changed")
    en = next(r for r in files(root) if r["id"]=="p282_003")
    dry = mono_file(inputs/"fleurs"/ru["name"])
    x = mono_file(inputs/"vctk"/en["file"])
    controls = [[ms*48,st,db] for ms,st,db in ANCHORS]
    if not np.array_equal(edit(dry,[(0,0,0),(len(dry),0,0)]),dry):
        raise ValueError("Non-exact bypass")
    wet = edit(dry,controls)
    for name,y in [("before",dry),("after",wet)]:
        path = out/(name+".wav")
        write_pcm(path,np.column_stack([y,y])*32768)
    info = dict(rate=RATE,sourceSample=0,endSample=len(dry),source=ru,columns=["sample","deltaSt","gainDb"],
                points=controls,method="Praat PSOLA with voiced crossfade",bypassExact=True)
    write_json(out/"edit.json",info)
    records = {}
    for lang,y,ref,span in [("ru",dry,ru,[.92,5.78]),("en",x,en,[.84,6.32])]:
        asr = load(out/(lang+".json"))
        measures = contour(y)
        p = phrase(measures,*[round(t*RATE) for t in span],words(asr))
        p.update(label=lang+"-local-1",source=ref,clock="decoded 48 kHz mono",
                 boundaryEvidence="listening",wordEvidence="ASR on dry recording",
                 caution="Vowel supports, accent, reduction and motifs are acoustic candidates")
        records[lang] = dict(timing=evaluate_nodes(measures,lang),words=wer(ref["text"],asr))
        if lang=="ru":
            after = contour(wet,median=measures["medianHz"])
            altered = phrase(after,p["sourceSample"],p["endSample"],p["words"])
            altered.update(reference="ru-phrase.json",wordEvidence="fixed dry alignment")
            write_json(out/"after-phrase.json",altered)
            records[lang].update(fixedSamples=len(wet)==len(dry),dryMedianHz=measures["medianHz"],
                                  changedRmsDb=float(10*np.log10(np.mean((wet-dry)**2))))
        write_json(out/(lang+"-phrase.json"),p)
    records["stability"] = profile_set(root)
    write_json(out/"scores.json",records)
    return records
