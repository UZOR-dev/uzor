"""An independent envelope control for an existing utterance. Keep words and waveform phase."""
import numpy as np
from scipy import signal
from scipy.ndimage import gaussian_filter1d

from fixtures import RATE, read_pcm, write_pcm, load
from sources import write_json
import delivery
import speech


def envelope(pcm,semitones):
    if not np.isfinite(semitones) or abs(semitones)>3:
        raise ValueError("Spectral envelope shift must be in [-3,3] semitones")
    if semitones==0:
        return pcm.copy()
    # A smoothed log envelope moves independently of harmonic spacing. Retain
    # phase, suppress the change in unvoiced frication, bound each gain.
    f,ts,z = signal.stft(pcm.mean(1)/32768.,RATE,nperseg=1920,noverlap=1440)
    env = gaussian_filter1d(np.log(np.maximum(abs(z),1e-6)),5.4,axis=0)
    shifted = np.stack([np.interp(f*2**(-semitones/12),f,column) for column in env.T],axis=1)
    mask = np.minimum(np.clip((f-100)/250,0,1),np.clip((6800-f)/1800,0,1))
    track = delivery.contour(pcm.mean(1)/32768.)
    voiced = [p["hz"] is not None for p in track["curve"]]
    strength = np.interp(ts,(np.arange(len(voiced))+.5)*.01,gaussian_filter1d(np.array(voiced,float),1.2))
    gain = np.exp(np.clip(shifted-env,-.8,.8)*mask[:,None]*strength)
    # Match each frame's level in the transformed band.
    rms = np.sqrt((abs(z)**2).sum(0).clip(1e-12)/(abs(z*gain)**2).sum(0).clip(1e-12))
    delta = signal.istft(z*(gain*rms-1),RATE,nperseg=1920,noverlap=1440)[1][:len(pcm)]
    return pcm+np.rint(delta[:,None]*32768).astype(np.int32)


def morph(root,base):
    folder = base/"Speech"
    src = read_pcm(folder/"after.wav")
    if not np.array_equal(envelope(src,0),src):
        raise ValueError("Bypass changed PCM")
    shift = 2.
    rendered = envelope(src,shift)
    write_pcm(folder/"morph.wav",rendered)
    def f0(y):
        return delivery.contour(y.mean(1)/32768.)["medianHz"]
    model = root.parent/"InspectEvents/Ops/small"
    asr = speech.recognize((0,rendered),model,"ru",None)
    words = delivery.wer(load(folder/"scores.json")["ru"]["words"]["reference"],asr)
    write_json(folder/"morph.json",dict(input="after.wav",file="morph.wav",rate=RATE,sourceSample=0,endSample=len(src),
        envelopeShiftSt=shift,method="voiced log-magnitude envelope warp, phase retained",
        dryMedianHz=f0(src),afterMedianHz=f0(rendered),wordCheck=words,bypassExact=True))
