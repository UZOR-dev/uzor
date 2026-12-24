"""Infer PCM layers from a single stereo file. No reference stems or annotations here."""
import time
import numpy as np
from scipy import optimize, signal
from scipy.ndimage import uniform_filter1d

import inspect_audio as ia
from fixtures import RATE, TICK, ALERT, read_pcm, write_pcm, chime
from sources import digest, write_json, SEP_HASH
from alerts import detect


def repeat_layer(y,estimate=None):
    # Infer a sample-exact repeat. Most music does not have one.
    mono = y.mean(1)
    n = len(y)
    upper = min(n//4,3*RATE)
    corr = signal.correlate(mono,mono,method="fft")[n-1:n-1+upper]
    corr = corr/corr[0].clip(1e-10)*n/(n-np.arange(upper))
    lag = int(corr[RATE//2:].argmax()+RATE//2)
    info = dict(lag=lag,correlation=float(corr[lag]),accepted=False)
    if corr[lag]<.18:
        return np.zeros_like(y), info
    if estimate is not None:
        info.update(accepted=True,method="stereo pair agreement with partial cycles, highpass 22 Hz")
        return estimate(y,lag),info
    copies = (n+lag-1)//lag
    stack = np.pad(y,((0,copies*lag-n),(0,0)),constant_values=np.nan).reshape(copies,lag,2)
    # Downweight non-repeating transients within each short part of a cycle.
    mid = stack.mean(2)
    median = np.nanmedian(mid,axis=0)
    error = np.nan_to_num(mid-median,nan=.2)
    power = uniform_filter1d(error**2,2401,axis=1)
    weights = np.isfinite(mid)/(power+1e-6)**1.5
    pattern = (np.nan_to_num(stack)*weights[:,:,None]).sum(0)/weights.sum(0)[:,None]
    info["accepted"] = True
    return np.tile(pattern,(copies,1))[:n], info


def alert_layer(y,model):
    mono = y.mean(1)
    events = detect(mono,model)
    part = np.zeros_like(y)
    for row in events:
        # Refine only after detection. Do not remove unconfirmed weak hits.
        row["extracted"] = False
        if row["probability"]<.5:
            continue
        def match(start,hz):
            x = mono[start:start+ALERT]
            tone = chime(hz)
            gain = float(x@tone/(tone@tone))
            return gain,abs(gain)*np.linalg.norm(tone)/max(1e-9,np.linalg.norm(x))
        grid = range(max(0,row["start"]-3*TICK),min(len(y)-ALERT,row["start"]+3*TICK)+1,12)
        _,at,hz = max((match(i,f)[1],i,f) for f in np.arange(row["hz"]-12,row["hz"]+13,2) for i in grid)
        fit = optimize.minimize_scalar(lambda f:-match(at,f)[1],bounds=(hz-2,hz+2),method="bounded")
        hz = float(fit.x)
        score,at = max((match(i,hz)[1],i) for i in range(max(0,at-48),min(len(y)-ALERT,at+48)+1))
        row.update(correlation=float(score),fitHz=hz,fitStart=at)
        if score>.22:
            row["extracted"] = True
            part[at:at+ALERT] += (match(at,hz)[0]*chime(hz))[:,None]
    return part,events


def denoise_mid(y,labels):
    # Estimate a stationary spectrum only from non-speech evidence.
    f,t,z = signal.stft(y,RATE,nperseg=1920,noverlap=1440)
    rest = np.array(labels)[np.minimum((t/.02).astype(int),len(labels)-1)]=="rest"
    if rest.sum()<15:
        return y
    floor = np.median(abs(z[:,rest]),axis=1,keepdims=True)
    mask = np.maximum(.09,1-1.6*floor**2/(abs(z)**2+1e-14))
    return signal.istft(z*mask,RATE,nperseg=1920,noverlap=1440)[1][:len(y)]


def infer_pair(net,segment):
    if hasattr(net,"pair"):
        return net.pair(segment)
    mix = signal.resample_poly(segment,1,3)
    x = np.pad(mix,(0,(-len(mix))%8)).astype(np.float32)
    result = net.run(None,{"mixture":x[None]})[0][0]
    pair = signal.resample_poly(result.astype(float),3,1,axis=0)[:len(segment)]
    # SepFormer estimates have arbitrary gain and sign.
    coeff = np.linalg.lstsq(pair,segment,rcond=1e-5)[0]
    return pair*coeff


def separate(mid,labels,net):
    # Time gates provide exclusive anchors only. A network must supply
    # simultaneous waveforms. Preserve ambiguous residuals if an anchor is missing.
    gate = np.repeat(labels,ia.TICK)[:len(mid)]
    names = sorted(set(k for k in labels if k.startswith("speaker_")))
    layers = {k:mid*uniform_filter1d((gate==k).astype(float),961) for k in names}
    evidence = []
    windows = []
    for i,j,key in ia.runs(labels):
        if key!="overlap":
            continue
        a,b = i*ia.TICK,min(j*ia.TICK,len(mid))
        if windows and a-windows[-1][1]<RATE//2:
            windows[-1][1] = b
        else:
            windows.append([a,b])
    for n,(a,b) in enumerate(windows):
        lo = max(0,a-int(1.45*RATE),(a+windows[n-1][1])//2 if n else 0)
        hi = min(len(mid),b+int(1.45*RATE),(b+windows[n+1][0])//2 if n+1<len(windows) else len(mid))
        item = dict(start=a,end=b,window=[lo,hi],status="unresolved")
        evidence.append(item)
        if b-a>4*RATE or hi-lo<RATE//2:
            continue
        left = [k for k in labels[lo//ia.TICK:a//ia.TICK] if k in names]
        right = [k for k in labels[b//ia.TICK:hi//ia.TICK] if k in names]
        if not (left or right):
            continue
        t = time.perf_counter()
        pair = infer_pair(net,mid[lo:hi])
        item["computeMs"] = (time.perf_counter()-t)*1000
        region = gate[lo:hi]
        # Resolve the row order by projected energy in the exclusive anchors.
        if left:
            side = region[:a-lo]==left[-1]
            support = (pair[:a-lo][side]**2).sum(0)
            primary = left[-1]
        else:
            side = region[b-lo:]==right[0]
            support = (pair[b-lo:][side]**2).sum(0)
            primary = right[0]
        if support.max()<1e-7:
            continue
        if support[1]>support[0]:
            pair = pair[:,::-1]
        secondary = right[0] if left and right and right[0]!=primary else f"candidate_{n+1}"
        layers.setdefault(secondary,np.zeros_like(mid))
        # Never overwrite another speaker outside this ambiguous region.
        u = np.arange(lo,hi)
        fade = np.minimum(np.clip((u-lo)/2400,0,1),np.clip((hi-u)/2400,0,1))
        if hasattr(net,"pair") and left and right and right[0]!=primary:
            # Keep long context for ordering the network outputs, then hand
            # distant exclusive turns back to their full-rate speech track.
            guard = round(.24*RATE)
            transition = RATE//10
            depth = np.minimum(u-a,b-u)
            fade *= np.clip(1+(depth+guard)/transition,0,1)
            item.update(guardSamples=guard,transitionSamples=transition)
        allowed = np.isin(region,[primary,secondary,"overlap","unknown"])
        wet = fade*uniform_filter1d(allowed.astype(float),961)
        for k,x in zip((primary,secondary),pair.T):
            dry = layers[k][lo:hi]
            dry += wet*(x-dry)
        item.update(status="estimated",voiceOrder=[primary,secondary],
                    anchorRatio=float(support.max()/max(1e-8,support.sum())),
                    rightAnchor=right[0] if right else None)
    return layers,evidence


def spans(labels,first,size):
    return [dict(voice=key,sourceSample=first+i*ia.TICK,endSample=first+min(size,j*ia.TICK))
            for i,j,key in ia.runs(labels)]


def activity(y,join_short_gaps=False):
    # Independent waveform activity proxy, including simultaneous outputs.
    from scipy.ndimage import binary_closing, binary_opening
    a = y.mean(1)
    rms = np.sqrt((np.pad(a,(0,(-len(a))%ia.TICK)).reshape(-1,ia.TICK)**2).mean(1))
    active = rms>max(.002,np.percentile(rms,97)*.065)
    active = np.pad(active,12)
    if join_short_gaps:
        # A brief stop between consonants must not remove both short bursts
        # when the minimum-duration test is applied. No gain or PCM changes.
        active = binary_closing(active,iterations=2)
    active = binary_opening(active,iterations=2)
    return binary_closing(active,iterations=6)[12:-12]


def analyze(source,folder,first,model,models,net,provenance):
    started = time.perf_counter()
    folder.mkdir(exist_ok=True,parents=True)
    pcm = read_pcm(source)
    if len(pcm)<3*RATE:
        raise ValueError("Select a 3..30 s segment")
    y = pcm/32768.
    raw_labels,_ = ia.speakers(ia.mono(pcm),models)
    tags = ia.sounds(ia.mono(pcm),models,first,len(pcm))
    adaptive = hasattr(net,"pair")
    if adaptive:
        from isolation import highpass, periodic, vocals
        # Reject drift before searching for repeats as well as comparing copies.
        filtered = signal.sosfiltfilt(signal.butter(4,22,"highpass",fs=RATE,output="sos"),y,axis=0)
        background,period = repeat_layer(filtered,periodic)
    else:
        background,period = repeat_layer(y)
    alert,events = alert_layer(y-background,model)
    clean = y-background-alert
    bed = None
    if adaptive:
        clean = highpass(clean)
        if not period["accepted"]:
            v = vocals(net.model("hd"),clean)
            bed = clean-v
            clean = v
    labels,_ = ia.speakers(ia.mono(clean*32768),models)
    mid = denoise_mid(clean.mean(1),labels)
    voices,windows = separate(mid,labels,net)
    for row in windows:
        row["window"] = [t+first for t in row["window"]]
        row["sourceSample"] = first+row.pop("start")
        row["endSample"] = first+row.pop("end")
    for row in events:
        row["sourceSample"] = first+row.pop("start")
        row["endSample"] = first+row.pop("end")
        if "fitStart" in row:
            row["fitStart"] += first
    layers = {}
    tracks = []
    def add(name,x,kind,method,probability=None,voice=None):
        data = np.rint(x*32768).astype(np.int32)
        path = folder/(name+".wav")
        write_pcm(path,data)
        layers[name] = data
        track = dict(id=name,file=path.name,type=kind,method=method,probability=probability,
                     voice=voice,sourceSample=first,endSample=first+len(data),sha256=digest(path.read_bytes()),
                     rmsDbfs=float(10*np.log10(1e-12+np.mean(x*x))))
        if voice:
            track["active"] = [[first+a*ia.TICK,first+min(b*ia.TICK,len(data))]
                               for a,b,key in ia.runs(activity(x,join_short_gaps=adaptive)) if key]
            if adaptive:
                track["activityMethod"] = "20 ms RMS, close 80 ms, open 100 ms, close 240 ms"
        tracks.append(track)
    for name,x in voices.items():
        method = "highpass, spectral gate, MossFormer2 with estimated high band on overlaps" if adaptive else "mono spectral gate + bounded SepFormer windows"
        add(name,np.column_stack([x,x]),"speech",method,voice=name)
    if bed is not None:
        add("bed",bed,"accompaniment_candidate","HDemucs non-vocal complement, includes other sounds")
    if period["accepted"]:
        music = [c["score"] for r in tags["windows"] for c in r["classes"] if c["name"]=="Music"]
        add("repeat",background,"music_candidate" if music else "repeated_background",
            period.get("method","robust repeated waveform, see YAMNet windows"))
    if np.any(alert):
        add("alert",alert,"two_tone_candidate","matched waveform after logistic detection",
            max(r["probability"] for r in events if r["extracted"]))
    add("residual",(pcm-sum(layers.values()))/32768.,"unknown","unassigned stereo remainder")
    verified = sum(read_pcm(folder/t["file"]) for t in tracks)
    delta = int(abs(pcm-verified).max())
    if delta:
        raise ValueError("PCM accounting failed")
    index = dict(schema="uzor.sound.layers.v1",rate=RATE,sourceSample=first,endSample=first+len(y),
        pts=dict(timeBase=[1,RATE],first=first,interval="[a,b)",basis="decoded source timeline"),
        original=str(source.resolve()),sha256=digest(source.read_bytes()),provenance=provenance,
        tracks=tracks,events=events,period=period,overlap=windows,exclusive=spans(raw_labels,first,len(y)),
        turns=spans(labels,first,len(y)),classes=tags["windows"],pcmMaxError=delta,
        offlineMs=1000*(time.perf_counter()-started),uncertainty="local labels, uncalibrated scores, no identity or cause")
    write_json(folder/"map.json",index)
    print(folder.name,period,windows,flush=True)
    return index


def separator(root):
    path = root/"Models/sepformer.onnx"
    if digest(path.read_bytes())!=SEP_HASH:
        raise ValueError("Unverified separator")
    return ia.session(path)
