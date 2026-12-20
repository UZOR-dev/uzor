"""Speech structure on the source sample clock, independent of the instrument estimator."""
import math

RATE=48000
HOP=960


def contour(signal):
    """16 kHz waveform, 40 ms frames, 20 ms hop. Zero marks unvoiced intervals."""
    import numpy as np
    # Compare windows by the normalized difference at each candidate period.
    x=np.pad(signal,(160,480))
    windows=np.lib.stride_tricks.sliding_window_view(x,640)[::320][:math.ceil(len(signal)/320)]
    x=windows.astype(np.float64)
    x-=x.mean(axis=1,keepdims=True)
    energy=np.sqrt((x*x).mean(axis=1))
    spectra=np.fft.rfft(x,1024)
    corr=np.fft.irfft(spectra*np.conj(spectra),1024)[:,:251]
    power=np.pad(np.cumsum(x*x,axis=1),((0,0),(1,0)))
    lag=np.arange(251)
    divisor=power[:,-1:] - power[:,lag]+power[:,640-lag]
    similarity=2*corr/np.maximum(1e-8,divisor)
    periods=[]
    for level,row in zip(energy,similarity):
        candidates=np.flatnonzero((row[39:-1]>row[38:-2])&(row[39:-1]>=row[40:]))+39
        if not len(candidates) or level<.002:
            periods.append(0.)
            continue
        top=row[candidates].max()
        if top<.59:
            periods.append(0.)
            continue
        k=candidates[row[candidates]>=max(.59,top-.10)][0]
        a,b,c=row[k-1:k+2]
        period=k+.5*(a-c)/min(-1.e-9,a-2*b+c)
        periods.append(round(16000/period,2))
    clean=periods.copy()
    for i in range(1,len(periods)-1):
        a,b,c=periods[i-1:i+2]
        if a*c>0 and max(a,c)<1.17*min(a,c) and (b<.73*a or b>1.45*a):
            clean[i]=round((a+c)/2,2)
    return clean,np.round(20*np.log10(energy.clip(1.e-5)),1).tolist()


def measure(layers,mono,cues):
    import numpy as np
    pitch,level=contour(mono)
    first=layers["sourceSample"]
    for row in layers["tracks"]:
        key=row["voice"]
        if not key.startswith("speaker_"):continue
        turns=[t for t in layers["turns"] if t["voice"]==key]
        pooled,energy,pulses=[],[],[]
        for t in turns:
            a=(t["sourceSample"]-first)//HOP
            b=(t["endSample"]-first+HOP-1)//HOP
            f=pitch[a:b]
            db=level[a:b]
            voiced=[x for x in f if x]
            pooled+=voiced
            energy+=db
            hits=[]
            for j in sorted(range(2,len(db)-2),key=lambda j:-db[j]):
                if not f[j] or db[j]<-47 or max(db[j-2:j+3])>db[j]:continue
                if any(abs(j-k)<6 for k in hits):continue
                if db[j]-min(db[max(0,j-4):j+5])>=3:hits.append(j)
            points=[first+HOP*(a+i)+HOP//2 for i in sorted(hits)]
            pulses+=points
            t["delivery"]=dict(hop=HOP,f0Hz=f,rmsDb=db,accentSamples=points,
                               medianHz=round(float(np.median(voiced)),2) if voiced else None)
        seconds=row["activeSamples"]/RATE
        words=[w for c in cues for w in c.get("words",[]) if w.get("voice")==key]
        gaps=[round(b["source_s"]-a["end_s"],4) for a,b in zip(turns,turns[1:])]
        def stats(data):
            if not data:return None
            return np.round(np.percentile(data,[10,50,90]),2).tolist()
        row["delivery"]=dict(seconds=round(seconds,3),words=len(words),gaps_s=gaps,
                            voiced_s=round(len(pooled)*.02,3),f0HzP10P50P90=stats(pooled),
                            rmsDbP10P50P90=stats(energy),accents=len(pulses),
                            accentsPerActiveSecond=round(len(pulses)/seconds,2),
                            recognizedWordsPerActiveSecond=round(len(words)/seconds,2) if words else None)


def camera_evidence(layers,capture):
    """Compare visible mouth activity during single-voice intervals. No assignment of identity."""
    channels=capture.get("channels",[])
    if "jaw" not in channels or "lock" not in channels:return
    import numpy as np
    jaw=channels.index("jaw")
    lock=channels.index("lock")
    values=capture.get("values",[])
    hop=capture.get("hop",1600)
    origin=capture.get("sourceSample",layers.get("sourceSample",0))
    if not values or not hop:return
    changes={}
    for turn in layers.get("turns",[]):
        a=max(1,math.ceil((turn["sourceSample"]-origin)/hop)+1)
        b=min(len(values),math.ceil((turn["endSample"]-origin)/hop))
        activity=[abs(values[i][jaw]-values[i-1][jaw]) for i in range(a,b)
                  if min(values[i][lock],values[i-1][lock])>.5]
        if len(activity)<3:continue
        changes.setdefault(turn["voice"],[]).extend(activity)
        turn["mouth"]=dict(measuredPairs=len(activity),meanJawStep=round(float(np.mean(activity)),5))
    for track in layers.get("tracks",[]):
        key=track["voice"]
        inside=changes.get(key,[])
        others=[v for voice,steps in changes.items() if voice.startswith("speaker_") and voice!=key for v in steps]
        if not key.startswith("speaker_") or min(len(inside),len(others))<22:continue
        own,other=map(lambda a:float(np.mean(a)),(inside,others))
        track["cameraEvidence"]=dict(measuredPairs=len(inside),otherPairs=len(others),
            meanJawStep=round(own,5),otherVoiceJawStep=round(other,5),
            motionRatio=round(own/max(.001,other),2),
            evidence="higher visible articulation" if own>=1.8*other and own>.02 else "inconclusive",
            identity="unknown")
