"""Source groups, paired controls, integer PCM accounting and reproducible negatives."""
import json
import wave

import numpy as np
from scipy import signal
import parselmouth

from sources import GROUPS, digest, write_json

RATE = 48000
TICK = RATE//100
ALERT = 36*TICK


def load(path):
    return json.loads(path.read_text(encoding="utf-8"))


def read_pcm(path):
    with wave.open(str(path)) as w:
        if (w.getframerate(), w.getsampwidth(), w.getnchannels()) != (RATE,2,2):
            raise ValueError("Expected 48 kHz stereo PCM16")
        if w.getnframes()>30*RATE:
            raise ValueError("Select a window up to 30 s")
        return np.frombuffer(w.readframes(w.getnframes()),dtype="<i2").reshape(-1,2).astype(np.int32)


def write_pcm(path, x):
    if not np.isfinite(x).all() or x.max()>32767 or x.min()<-32768 or x.shape[1]!=2:
        raise ValueError("Invalid or clipped stereo samples")
    with wave.open(str(path),"wb") as w:
        w.setparams((2,2,RATE,0,"NONE","NONE"))
        w.writeframes(np.rint(x).astype("<i2").tobytes())


def mono_file(path):
    src = parselmouth.Sound(str(path))
    x = src.values.mean(0)
    return signal.resample_poly(x, RATE, round(src.sampling_frequency))


def files(root):
    rows = load(root/"Sources/vctk/files.json")
    if len(set(r["sha256"] for r in rows))!=len(rows):
        raise ValueError("Duplicate recording")
    for row in rows:
        path = root/"Sources/vctk"/row["file"]
        if (int(row["speaker"][1:]) not in GROUPS[row["split"]] or
            row["sessionGroup"]!=row["speaker"] or row["id"].split("_")[0]!=row["speaker"] or
            digest(path.read_bytes())!=row["sha256"]):
            raise ValueError("Invalid source group")
    return rows


def level(x, rms):
    return x * (rms/np.sqrt((x*x).mean()+1e-14))


def chime(hz, ratio=1.5):
    t = np.arange(ALERT//2)/RATE
    env = np.minimum(1,t/.004)*np.exp(-7*t)*np.minimum(1,(.18-t)/.016)
    return np.concatenate([env*(np.sin(2*np.pi*t*f)+.17*np.sin(4*np.pi*t*f))
                           for f in (hz,hz*ratio)])


def bed(seed, size):
    """Repeated backing phrase plus uncorrelated room noise. No sampled instruments."""
    rng = np.random.default_rng(seed)
    n = int(rng.choice([160,180,200,220]))*TICK
    t = np.arange(n)/RATE
    x = np.zeros((n,2))
    tonic = rng.uniform(94,159)
    for i,step in enumerate([0,7,10,14,15,12,10,7]):
        h = tonic*2**(step/12)
        u = (t-i*n/8/RATE)%(n/RATE)
        env = np.minimum(1,u/.008)*np.exp(-6*u)
        y = sum(np.sin(2*np.pi*u*h*k)*a for k,a in [(1,.75),(2,.47),(3,.22),(4,.09)])
        x += (env*y)[:,None]*([.72,1.2] if i%2 else [1.25,.78])
        if i%2==0:
            x += (1.3*np.sin(2*np.pi*(56*u+2*(1-np.exp(-36*u))))*np.exp(-19*u))[:,None]
        else:
            x += (.3*rng.normal(size=n)*np.exp(-37*u))[:,None]
    return np.tile(level(x,1),(size//n+1,1))[:size]


def control(root, out):
    out.mkdir(exist_ok=True,parents=True)
    records = {r["id"]:r for r in files(root) if r["split"]=="test"}
    size = 12*RATE
    layers = {}
    truth = {}
    for key, name, offset in [("A","p282_003",.48),("B","p283_004",4.08)]:
        row = records[name]
        x = mono_file(root/"Sources/vctk"/row["file"])
        # Both speakers are dead centre. Pan cannot separate them.
        a = round(offset*RATE)
        y = np.zeros((size,2))
        y[a:a+len(x)] = level(x,.064)[:,None]
        layers[key] = y
        truth[key] = dict(record=row,sourceSample=a,endSample=a+len(x))
    start = 532*TICK
    layers["music"] = .044*bed(31057,size)
    layers["noise"] = np.random.default_rng(1516).normal(0,.002,(size,2))
    layers["alert"] = np.zeros((size,2))
    layers["alert"][start:start+ALERT] = level(chime(973),.053)[:,None]
    scale = min(1,.93/np.max(np.abs(sum(layers.values()))))
    refs = {k:np.rint(x*scale*32768).astype(np.int32) for k,x in layers.items()}
    for k,x in refs.items():
        write_pcm(out/(k+".wav"),x)
    mix = sum(refs.values())
    write_pcm(out/"with.wav",mix)
    write_pcm(out/"without.wav",mix-refs["alert"])
    write_json(out/"truth.json",dict(rate=RATE,sourceSample=0,endSample=size,voices=truth,
        alert=[start,start+ALERT],musicSeed=31057,noiseSeed=1516,commonGain=scale,
        recipe="fixtures.control",files={p.name:digest(p.read_bytes()) for p in sorted(out.glob("*.wav"))}))
