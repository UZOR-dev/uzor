"""Offline audio evidence on the 48 kHz programme clock. Voices are session-local labels."""
import csv
import hashlib
import json
import math
import wave
from pathlib import Path

RATE = 48000
TICK = 960  # one 20 ms voting cell


def session(path):
    import onnxruntime as rt
    options = rt.SessionOptions()
    options.intra_op_num_threads = 2
    options.inter_op_num_threads = 1
    if not path.is_file():raise ValueError("missing local model "+path.name)
    try:
        return rt.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])
    except Exception as error:
        raise ValueError("cannot load local model "+path.name) from error


def mono(pcm):
    import numpy as np
    kernel = np.sinc(np.arange(-24,25)*.299)*np.hamming(49)
    data = np.convolve(pcm.mean(axis=1),kernel/kernel.sum(),"full")[24:24+len(pcm):3]
    return (data/32768.).astype(np.float32)


def features(signal):
    """16 kHz, 25 ms windows, 10 ms hop, 80 log-Mel filters, channel mean subtraction."""
    import numpy as np
    x = np.lib.stride_tricks.sliding_window_view(signal*32768.,400)[::160].copy()
    x -= x.mean(axis=1,keepdims=True)
    x[:,1:] -= .97*x[:,:-1].copy()
    x[:,0] *= .03
    bins = np.abs(np.fft.rfft(x*np.hamming(400),512))[:,:256]**2
    hz = np.arange(256)*(16000/512)
    mel = np.log1p(hz/700.)
    bounds = np.linspace(np.log1p(20/700),np.log1p(8000/700),82)
    triangles = np.maximum(0,1-np.abs(mel[:,None]-bounds[None,1:-1])/(bounds[1]-bounds[0]))
    values = np.log(np.maximum(bins@triangles,1.2e-7))
    return (values-values.mean(axis=0)).astype(np.float32)[None]


def speakers(data, models):
    """Resolve the permutation ambiguity of overlapping segmentation windows."""
    import numpy as np
    seg = session(models/"seg.onnx")
    embed = session(models/"speaker.onnx")
    # Local labels A, B and C plus the three labelled pair classes.
    classes = np.array([[0,0,0],[1,0,0],[0,1,0],[0,0,1],[1,1,0],[1,0,1],[0,1,1]],np.float32)
    size = (len(data)+319)//320
    hits = np.zeros((size,10),np.float32)
    weight = np.zeros(size,np.float32)
    centers, audit = [], []
    last = max(0,size-500)
    offsets = [round(i*last/max(1,math.ceil(last/225))) for i in range(math.ceil(last/225)+1)]
    for start in offsets:
        span = min(500,size-start)
        window = np.zeros(160000,np.float32)
        part = data[start*320:start*320+160000]
        window[:len(part)] = part
        scores = seg.run(None,{"x":window[None,None]})[0][0]
        ticks = np.clip(np.rint(((np.arange(span)+.5)*320-495)/270).astype(int),0,len(scores)-1)
        raw = scores[ticks]
        p = np.exp(raw-raw.max(1,keepdims=True))
        masks = p/p.sum(1,keepdims=True)@classes
        voices = []
        region = slice(start,start+span)
        for k in range(3):
            active = masks[:,k]>.55
            if int(active.sum())<8:
                continue
            unique = active & ((masks>.4).sum(axis=1)==1)
            vec = None
            if unique.sum()>=27:
                sample = window[:span*320].reshape(-1,320)[unique].ravel()
                vec = embed.run(None,{"input_features":features(sample)})[0][0].astype(np.float32)
                vec /= max(1e-8,float(np.linalg.norm(vec)))
            # An existing overlap identifies a speaker more reliably than
            # short, noisy embeddings. Never assign two local voices one ID.
            costs = {}
            covered = weight[region]>.01
            for j,(center,_) in enumerate(centers):
                prev = hits[region,j] > .45*weight[region]
                both = int(np.sum(active & prev & covered))
                n = int(np.sum(active & covered))
                cosine = float(center@vec) if center is not None and vec is not None else -1.
                if both>=4 and both>=.48*n:
                    costs[j] = 2+both/max(1,n)
                elif cosine>=.57 and not (n>=12 and both<.15*n):
                    costs[j] = cosine
            voices.append((k,vec,unique.sum(),costs))
        choices = [tuple(v[3])+(-1,) for v in voices]
        from itertools import product
        matches = max((key for key in product(*choices) if len(set(j for j in key if j>=0))==sum(j>=0 for j in key)),
                      key=lambda key:sum(v[3].get(j,0) for v,j in zip(voices,key)))
        w = np.minimum(1.,np.minimum(np.arange(span)+1,np.arange(span,0,-1))/40.).astype(np.float32)
        for (k,vec,n,costs),j in zip(voices,matches):
            match = costs.get(j)
            if j<0:
                if len(centers)>=9:
                    j=9  # unassigned
                else:
                    j=len(centers)
                    centers.append((None,0))
            if vec is not None and j<len(centers):
                old,total=centers[j]
                new=vec*n if old is None else old*total+vec*n
                centers[j]=(new/max(1e-8,float(np.linalg.norm(new))),total+n)
            hits[region,j]+=w*masks[:,k]
            audit.append(dict(window=start,local=k,assigned=j,match=match,cleanFrames=int(n)))
        weight[region]+=w
    scores=hits/np.maximum(weight[:,None],1e-7)
    active=scores>.52
    labels=np.where(active.sum(1)==0,-1,np.where(active.sum(1)>1,-2,scores.argmax(1)))
    # Remove very short islands. Preserve measured simultaneous activity.
    for a,b,key in list(runs(labels)):
        if key!=-2 and b-a<5:
            labels[a:b]=labels[a-1] if a>0 and b<len(labels) and labels[a-1]==labels[b] else -1
    names={}
    for _,_,k in runs(labels):
        if 0<=k<9 and k not in names:names[k]="speaker_"+str(len(names)+1)
    labels=[names.get(int(k),{-1:"rest",-2:"overlap"}.get(int(k),"unknown")) for k in labels]
    return refine(labels,data,embed),audit


def refine(labels,data,embed):
    """Compare timbre again at pauses that a continuous local voice mask crossed."""
    import numpy as np
    # Short islands have insufficient clean speech for a reliable embedding.
    spans=[]
    for a,b,key in runs(labels):
        if not key.startswith("speaker_"):continue
        vec=None
        if b-a>=23:
            x=data[320*a:320*b]
            vec=embed.run(None,{"input_features":features(x)})[0][0]
            vec=vec/max(1e-8,float(np.linalg.norm(vec)))
        spans.append((a,b,key,vec))
    # Agglomerate the closest pairs first. Prior continuity helps in noise
    # but must not force a commentator and a notification voice together.
    groups=[[i] for i,s in enumerate(spans) if s[-1] is not None]
    while len(groups)>1:
        best=None
        for i,g in enumerate(groups):
            for j,h in enumerate(groups[:i]):
                pairs=[(spans[x],spans[y]) for x in g for y in h]
                affinity=sum(float(x[3]@y[3])+(.1 if x[2]==y[2] else 0) for x,y in pairs)/len(pairs)
                if best is None or affinity>best[0]:best=(affinity,i,j)
        if best[0]<.385:break
        _,i,j=best
        groups[j].extend(groups.pop(i))
    groups.sort(key=min)
    assignments={i:"speaker_"+str(j+1) for j,g in enumerate(groups) for i in g}
    for i,(a,b,old,vec) in enumerate(spans):
        key=assignments.get(i,"unknown")
        if vec is None:
            near=[(max(x-b,a-y),assignments[j]) for j,(x,y,label,v) in enumerate(spans)
                  if label==old and v is not None and max(x-b,a-y)<35]
            if near:key=min(near)[1]
        labels[a:b]=[key]*(b-a)
    return labels


def runs(labels):
    a=0
    for i in range(1,len(labels)+1):
        if i==len(labels) or labels[i]!=labels[a]:
            yield a,i,labels[a]
            a=i


def route(word,labels,origin):
    from collections import Counter
    a=max(0,round(word["start_s"]*RATE)-origin)
    b=min(len(labels)*TICK,round(word["end_s"]*RATE)-origin)
    support=Counter()
    for i in range(a//TICK,(b+TICK-1)//TICK):
        support[labels[i]]+=min((i+1)*TICK,b)-max(i*TICK,a)
    support.pop("rest",None)
    total=sum(support.values())
    if not total or total<min(TICK*2,(b-a)*.30):return "unknown"
    if support["overlap"]>=total*.2:return "overlap"
    group,best=support.most_common(1)[0]
    return group if best>=total*.65 else "unknown"


def attribute(text,labels,origin,query=None):
    revised=[]
    for cue in text["cues"]:
        if cue.get("speaker") or not cue.get("words"):
            revised.append(cue)
            continue
        words=cue["words"]
        for word in words:word["voice"]=route(word,labels,origin)
        for a,b,key in runs([w["voice"] for w in words]):
            line=" ".join(w["text"] for w in words[a:b])
            revised.append(dict(cue,voice=key,start_s=words[a]["start_s"],end_s=words[b-1]["end_s"],
                                words=words[a:b],text=line,match=bool(query and query.casefold() in line.casefold())))
    text["cues"]=revised
    text["coverage"]=[[c["start_s"],c["end_s"]] for c in revised]

def moment(origin, a, b):
    return dict(source_s=(origin+a)/RATE,end_s=(origin+b)/RATE,frame=a//1600,
                sourceSample=origin+a,endSample=origin+b)


def split(folder,pcm,origin,labels):
    """Time gates with an exact PCM partition. An overlap is stored only once."""
    import numpy as np
    folder.mkdir()
    segments = []
    tracks = []
    check = np.zeros(pcm.shape,np.int32)
    for a,b,key in runs(labels):
        first,last=a*TICK,min(len(pcm),b*TICK)
        segments.append(dict(voice=key,**moment(origin,first,last)))
    for key in dict.fromkeys(labels):
        signal = np.zeros_like(pcm)
        frames = 0
        for a,b,name in runs(labels):
            if name==key:
                start,stop=a*TICK,min(b*TICK,len(pcm))
                signal[start:stop] = pcm[start:stop]
                frames += stop-start
        if not signal.any():continue
        file=folder/(key+".wav")
        with wave.open(str(file),"wb") as w:
            w.setparams((2,2,RATE,0,"NONE","NONE"))
            w.writeframes(signal.astype("<i2",copy=False).tobytes())
        check += signal
        tracks.append(dict(voice=key,file=folder.name+"/"+file.name,activeSamples=frames,
                           peak=float(np.abs(signal.astype(np.int32)).max())/32768.))
    if not np.array_equal(check,pcm):raise ValueError("voice gate reconstruction failed")
    return dict(method="exclusive_time_gates",rate=RATE,sourceSample=origin,samples=len(pcm),
                reconstructionError=0,tracks=tracks,turns=segments)


def sounds(data, models, first, size, library=None):
    """AudioSet probabilities are window estimates. Dictionary matches are suggestions only."""
    import numpy as np
    with (models/"yamnet.csv").open(encoding="utf-8-sig") as file:
        tags = [r["display_name"] for r in csv.DictReader(file)]
    reader = session(models/"yamnet.onnx")
    prob,vectors,_=reader.run(None,{"waveform":data})
    def unit(v):
        return v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1e-8)
    references=[]
    if library:
        paths=sorted(library.glob("*.wav"))[:65]
        if len(paths)>64 or not paths:raise ValueError("select a local folder with 1..64 reference WAVs")
        for path in paths:
            if path.is_symlink() or path.stat().st_size>8*1024**2:continue
            try:
                with wave.open(str(path),"rb") as f:
                    if f.getnchannels() not in (1,2) or f.getsampwidth()!=2 or not 8000<=f.getframerate()<=96000:continue
                    y=np.frombuffer(f.readframes(f.getframerate()*6),dtype="<i2").reshape(-1,f.getnchannels()).mean(1)
                    if len(y)<8 or not y.any():continue
                    y=np.interp(np.arange(0,len(y),f.getframerate()/16000),np.arange(len(y)),y)/32768.
                vec=reader.run(["output_1"],{"waveform":y.astype(np.float32)})[0]
                references.append((path.name,unit(vec)))
            except (wave.Error,EOFError):
                continue
    windows=[]
    for i,probs in enumerate(prob):
        begin=i*23040
        if begin>=size:break
        row=moment(first,begin,min(size,begin+46080))
        row["classes"]=[dict(name=tags[j],score=round(float(probs[j]),4))
                        for j in probs.argsort()[::-1][:4] if probs[j]>=.25]
        if references and row["classes"] and row["classes"][0]["name"]!="Silence":
            similarity,name=max((float((ref@unit(vectors[i])).max()),name) for name,ref in references)
            if similarity>=.65:row["similar"]=dict(reference=name,cosine=round(similarity,4))
        windows.append(row)
    return dict(method="YAMNet",references=len(references),windows=windows)


def recover(text,turns,first,pcm,opts,recognize):
    """Retry long uncovered speech islands once without duplicating text or overriding abstentions."""
    if text.get("engine")!="faster-whisper":return
    covered=text.get("cues",[])+text.get("withheld",[])
    for turn in turns:
        if not turn["voice"].startswith("speaker_"):continue
        lo,hi=turn["sourceSample"],turn["endSample"]
        if hi-lo<2*RATE or any(c["start_s"]<hi/RATE and c["end_s"]>lo/RATE for c in covered):continue
        retry=recognize((lo,pcm[lo-first:hi-first]),opts.asr_model,opts.lang,opts.query)
        candidates=retry.get("cues",[])
        # Restrict the retry to sustained speech with multiple supported words.
        words=[w for c in candidates for w in c["words"]]
        confidence=sum(w.get("confidence") or 0 for w in words)/max(1,len(words))
        accepted=bool(len(words)>=3 and confidence>=.55)
        text.setdefault("rescanned",[]).append(dict(source_samples=[lo,hi],accepted=accepted))
        if accepted:
            text["cues"].extend(dict(c,rescanned=True) for c in candidates)
            text["status"]="available"
        text.setdefault("withheld",[]).extend(retry.get("withheld",[]))
    text["cues"].sort(key=lambda c:c["start_s"])


def analyze(out,opts,segment,text):
    if not opts.audio_models or segment is None:return {}
    first,pcm=segment
    models=opts.audio_models
    audio=mono(pcm)
    labels,audit=speakers(audio,models)
    layers=split(out/"Speakers",pcm,first,labels)
    if text.get("status")=="no_words" and not text.get("withheld") and opts.asr_model and sum(key.startswith("speaker_") for key in labels)>=75:
        # A long lead-in can suppress a whole decoder window. Retry once
        # on each half at a measured pause. Keep the original sample clock.
        from speech import recognize
        spans=[t for t in layers["turns"] if t["voice"]=="rest" and t["endSample"]-t["sourceSample"]>=TICK*8]
        mid=first+len(pcm)//2
        if spans and len(pcm)>=8*RATE:
            boundary=min(((t["sourceSample"]+t["endSample"])//2 for t in spans),key=lambda n:abs(n-mid))-first
            if min(boundary,len(pcm)-boundary)>=2*RATE:
                rescans=[recognize((first+i,pcm[i:j]),opts.asr_model,opts.lang,opts.query)
                         for i,j in [(0,boundary),(boundary,len(pcm))]]
                text["cues"]=[c for r in rescans for c in r["cues"]]
                text["withheld"]=[c for r in rescans for c in r.get("withheld",[])]
                text["splitAtSample"]=first+boundary
                if text["cues"]:text["status"]="available"
    if opts.asr_model and text.get("engine")=="faster-whisper":
        from speech import recognize
        recover(text,layers["turns"],first,pcm,opts,recognize)
    attribute(text,labels,first,opts.query)
    from inspect_delivery import measure
    measure(layers,audio,text["cues"])
    classes=sounds(audio,models,first,len(pcm),opts.sound_bank)
    models_used={k:hashlib.sha256((models/k).read_bytes()).hexdigest()
                 for k in ("seg.onnx","speaker.onnx","yamnet.onnx","yamnet.csv")}
    detail=dict(layers,windows=classes["windows"],matches=audit,models=models_used,references=classes["references"])
    (out/"audio-index.json").write_text(json.dumps(detail,ensure_ascii=False,indent=2),encoding="utf-8")
    return dict(layers,windows=classes["windows"],references=classes["references"],file="audio-index.json")
