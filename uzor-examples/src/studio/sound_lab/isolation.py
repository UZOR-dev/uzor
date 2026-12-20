"""Second pass. The repeat estimator, vocal estimator and talker estimator have distinct outputs."""
import numpy as np
from scipy import signal
from scipy.ndimage import uniform_filter1d
import inspect_audio as ia
from fixtures import RATE
from sources import digest, get

MODELS = {
    "moss": ("mhavo/mossformer2-ss-16k-onnx", "3be7f95237b5121caf41dec4c62b0af341a640af",
             "mossformer2_ss_16k.onnx", "54f956bd96736b6f8713d6d31599c31f12cfe591875768088cbe893193f7f1b6", "Apache-2.0"),
    "hd": ("chartreuse-verte/HDemucs-High-Vocals-ONNX", "bfe91fe1beb6a8c146197fe8106493a1d67f5d19",
           "hdemucs-high-vocals.onnx", "806696c599cc58694e5251873b8db11c618288638e28bd0d81e039a0d65532fe", "MIT"),
}

def provision(root):
    for repo,rev,name,sha,_ in MODELS.values():
        dest = root/"Models"/name
        if not dest.exists():
            data = get(f"https://huggingface.co/{repo}/resolve/{rev}/{name}",350_000_000)
            if digest(data)!=sha:
                raise ValueError(f"{name} fingerprint changed")
            dest.write_bytes(data)


def highpass(x):
    return signal.sosfiltfilt(signal.butter(4,45,"highpass",fs=RATE,output="sos"),x,axis=0)


def periodic(y,lag):
    # Pick copies by pair agreement. The loudest voice or the most often
    # voiced phase must not become the backing template. Require two votes.
    count = min(16,len(y)//lag)
    stack = y[:count*lag].reshape(count,lag,2)
    mono = stack.mean(2)
    distance = np.full((count,lag),np.inf)
    for i in range(count):
        for j in range(i):
            error = uniform_filter1d((mono[i]-mono[j])**2,1441)
            np.minimum(distance[i],error,out=distance[i])
            np.minimum(distance[j],error,out=distance[j])
    weights = uniform_filter1d(1/(distance+1e-6)**2,481,axis=1)
    weights = np.maximum(0,weights)
    pattern = (stack*weights[:,:,None]).sum(0)/weights.sum(0).clip(1e-9)[:,None]
    return np.tile(pattern,(len(y)//lag+1,1))[:len(y)]


def hdemucs_segment(net,x):
    # HDemucs uses quarter-stride centred frame origins and orthonormal spectra.
    nfft,hop = 4096,1024
    n = len(x)
    frames = (n+hop-1)//hop
    pad = hop*3//2
    win = signal.windows.hann(nfft,sym=False)
    y = np.pad(x.T,((0,0),(pad,pad+frames*hop-n)),mode="reflect")
    windows = np.lib.stride_tricks.sliding_window_view(y,nfft,axis=1)[:,::hop]
    z = np.fft.rfft(windows*win,axis=-1,norm="ortho")[:,:,:-1].transpose(0,2,1)
    spec = np.stack([z.real,z.imag],1).reshape(1,4,2048,frames).astype("f")
    wave = x.T[None].astype("f")
    time_branch,frequency = net.run(["time","freq"],{"wave":wave,"spec":spec})
    z = frequency[0,::2]+1j*frequency[0,1::2]
    inv = np.fft.irfft(np.pad(z,((0,0),(0,1),(0,0))).transpose(0,2,1),norm="ortho")*win
    output = np.zeros_like(y)
    for i in range(frames):
        output[:,i*hop:i*hop+nfft] += inv[:,i]
    return (output[:,pad:pad+n]/1.5+time_branch[0]).T


def vocals(net,pcm):
    x = signal.resample_poly(pcm,147,160,axis=0)
    width = 441000
    weight = np.zeros(len(x))
    out = np.zeros_like(x)
    # Distribute surplus context instead of padding a short final window.
    spans = max(1,int(np.ceil(max(0,len(x)-width)/(width-44100)))+1)
    for i in range(spans):
        start = round(i*max(0,len(x)-width)/max(1,spans-1))
        stop = min(len(x),start+width)
        y = x[start:stop]
        scale = max(1e-6,np.std(y.mean(1)))
        chunk = np.pad(y/scale,((0,width-len(y)),(0,0)))
        v = hdemucs_segment(net,chunk)[:len(y)]*scale
        envelope = np.minimum(1,np.minimum(np.arange(len(y))+1,len(y)-np.arange(len(y)))/44100.)
        out[start:stop] += envelope[:,None]*v
        weight[start:stop] += envelope
    return signal.resample_poly(out/weight[:,None],160,147,axis=0)[:len(pcm)]


def paired(net,y):
    # Match the unordered pair in adjacent 4 s chunks by waveform correlation
    # on shared context. A single global scale fit retains the local dynamics.
    x = signal.resample_poly(y,1,3)
    n = len(x)
    size = 64000
    total = max(1,int(np.ceil(max(0,n-size)/32000))+1)
    result = np.zeros((n,2))
    weight = np.zeros(n)
    for i in range(total):
        start = round(i*max(0,n-size)/max(1,total-1))
        end = min(start+size,n)
        part = x[start:end]
        pad = (size-len(part))//2
        inp = np.pad(part,(pad,size-len(part)-pad))
        output = net.run(["sources"],{"mix":inp[None].astype("f")})[0].T[pad:pad+len(part)]
        output = output*np.linalg.lstsq(output,part,rcond=1e-5)[0]
        if i:
            prev = result[start:end]
            if (prev*output[:,::-1]).sum()>(prev*output).sum():
                output = output[:,::-1]
        window = np.minimum(1,np.minimum(np.arange(len(part))+1,len(part)-np.arange(len(part)))/8000)
        result[start:end] += output*window[:,None]
        weight[start:end] += window
    return signal.resample_poly(result/weight[:,None],3,1,axis=0)[:len(y)]


class Isolator:
    def __init__(self,models):
        self.models = models
        self.nets = {}

    def model(self,key):
        if key not in self.nets:
            _,_,name,sha,_ = MODELS[key]
            file = self.models/name
            if digest(file.read_bytes())!=sha:
                raise ValueError("Unverified model "+name)
            self.nets[key] = ia.session(file)
        return self.nets[key]

    def pair(self,y):
        return paired(self.model("moss"),y)
