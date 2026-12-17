"""PHASE 54: original F-sharp minor 135 BPM acid dub for a 24 s Uzor Studio cut.

The DSP helpers come from the sibling VOLTA 16 generator. The score, voices,
automation and render clock in this file are independent. No input audio.
"""
from argparse import ArgumentParser
import importlib.util
import json
import math
from pathlib import Path
import sys
import wave

import numpy as np
from numba import njit
from scipy import signal

BPM=135
SR=48000
FPS=30
SEED=540135
N=24*SR
PADDED=747*1600
TAU=math.tau
TONIC=42  # F#2
ROOT=Path(__file__).resolve().parent

def load_engine(path):
    spec=importlib.util.spec_from_file_location('volta_dsp',path)
    module=importlib.util.module_from_spec(spec)
    old=sys.dont_write_bytecode
    try:
        sys.dont_write_bytecode=True
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode=old
    if (module.SR,module.N)!=(SR,N):
        raise ValueError('This preset requires the 48 kHz, 24 s VOLTA synthesis helpers.')
    # This isolated instance is used for common DSP, never VOLTA's arrangement.
    module.R=np.random.default_rng(SEED)
    module.rng=module.R.uniform
    module.S=SR*60/(BPM*4)
    return module

def grid(slot):
    # 16000/3 samples per sixteenth. Round the absolute location once.
    return (16000*slot+1)//3

def contour(*points):
    return v.seq(*points,t=v.T*BPM/60.)

def mark(typ,at,**kwargs):
    v.event(typ,int(at),**kwargs)

Q='X...X...X...X...'
OFF='..X...X...X...X.'
BACK='....x.......x...'
REST='................'
K=[Q,Q,Q,Q,Q,Q,REST,Q,Q,Q,Q,Q,'X...X...X.x.XX..','X...............']
H=[REST,REST,REST,REST,OFF,OFF,REST,OFF,OFF,
    '..X...X..xX...X.','..X...X...X..xX.',OFF,'..X...X..xX..xx.','X...............']
C=[REST,REST,REST,REST,REST,'............x...',REST,REST,REST,
    BACK,'....x.......X...',BACK,'....X.......X.xx',REST]
assert len(K)==len(H)==len(C)==14 and all(len(row)==16 for row in K+H+C)

def thump(energy):
    # Three pitch time constants form a deep kick with a rounded midrange knock.
    t=v.time(.405)
    root=v.hz(TONIC-12)
    ph=TAU*(root*t+7.61*(1-np.exp(-t/.049))+.62*(1-np.exp(-t/.0042))+
            .59*(1-np.exp(-t/.00059)))
    amp=np.minimum(1,t/.00032)*np.exp(-np.maximum(t-.022,0)/.115)
    main=np.sin(ph+.055)+.206*np.sin(2*ph-.54)+.054*np.sin(3*ph+.68)
    direct=main*amp
    tape=np.arctan((2.02+.47*energy)*direct)*.83
    crush=v.bp(np.tanh(main*amp*5.),112,2430)
    grit=np.tanh(1.7*crush)*np.exp(-t/.151)
    skin=v.bp(v.noise(len(t)),630,3900)*np.exp(-t/.012)
    metal=v.bp(v.noise(len(t)),3570,11700)*np.exp(-t/.0027)
    beater=(.295*np.sin(4.09*ph)+.268*np.sin(6.7*ph))*np.exp(-t/.014)
    smack=np.sin(TAU*(176*t+.45*(1-np.exp(-t/.006))))*np.exp(-t/.026)
    x=.64*tape+.46*direct+.127*grit+.88*skin+.536*metal+beater+.39*smack
    x=v.hp(np.tanh(1.47*x),27.)
    x*=.75+.28*np.exp(-t/.082)
    if energy<.8:
        x*=np.exp(-t/.074)
    return v.fade(x,.00014,.104)

def cymbal(opened):
    # Metallic partials plus a fast spray of high-passed noise.
    t=v.time(.273 if opened else .066)
    z=np.zeros_like(t)
    for carrier,modulator in ((3291,2267),(4201,2433),(4986,4347),(6049,2905),(7195,3217),(8829,1542)):
        wav=TAU*carrier*v.rng(.984,1.016)*t+v.rng(0,TAU)
        z+=np.sin(wav+1.63*np.sin(TAU*modulator*t))
    dry=v.bp(z,2790,11900,3)*.38
    air=v.hp(v.noise(len(t)),5300,3)
    env=.54*np.exp(-t/.005)+.71*np.exp(-t/(.078 if opened else .023))
    x=v.filt((.886*dry+.77*air)*env,13800)
    return v.fade(x,.00023,.029 if opened else .007)

def percussion():
    kicks=[]
    lo=v.empty()
    hi=v.empty()
    for b in range(14):
        for j in range(16):
            s=grid(b*16+j)
            if K[b][j]!='.':
                energy=(1.03 if b>=7 else .96) if K[b][j]=='X' else .58
                v.add(lo,s,thump(energy),.87*energy)
                kicks.append((s,energy))
                mark('kick',s,velocity=energy)
            if H[b][j]!='.':
                bright=H[b][j]=='X'
                velocity=(.245 if bright else .088)*v.rng(.94,1.05)
                a=s+round(v.rng(12,106))+(119 if j%2 else 0)
                v.add(hi,a,cymbal(bright),velocity,-.16 if bright else .43)
                mark('hat',a,open=bright,velocity=round(velocity,3))
            if C[b][j]!='.':
                velocity=(.145 if C[b][j]=='X' else .101)*v.rng(.95,1.06)
                a=s+round(v.rng(35,91))
                v.add(hi,a,v.clap(velocity,j>12),velocity,.17)
                mark('snare' if j>12 else 'clap',a,velocity=round(velocity,3))
    drums=.963*np.tanh((lo+hi)*1.24)
    reflections=v.room(hi,.46,.008,570,10400)*.33+v.room(lo,.42,.009,330,5310)*.119
    return drums,reflections,kicks

def undercurrent(kicks):
    # Bass pulses between kicks. No stereo phase differences below 160 Hz.
    bass=v.empty()
    for b in range(13):
        if b==6:
            continue
        for j in range(16):
            if j%4==0 or K[b][j]!='.' or (b==12 and j>=10):
                continue
            s=grid(b*16+j)+(123 if j%2 else 0)
            t=v.time(.127)
            note=TONIC-12
            if (b,j) in ((5,13),(10,13),(11,5)):
                note+=3
            f=v.hz(note)
            ph=TAU*(f*t+.055*(1-np.exp(-t/.006)))
            core=.92*np.sin(ph+.16)+.37*np.sin(2*ph+.43)+.127*np.sin(3*ph-.3)
            edge=np.sin(2.01*ph+.56*np.sin(ph))*np.exp(-t/.054)
            gate=np.minimum(1,t/.0037)*np.exp(-t/.164)*np.clip((.116-t)/.018,0,1)
            y=(v.drive(core,1.18)+.21*edge)*gate
            vel=(.23,.37,.325)[j%4-1]*v.rng(.94,1.03)
            v.add(bass,s,v.fade(y,.001,.012),vel)
            mark('bass',s,midi=note,velocity=round(vel,3))
    return v.bp(bass,32,552)*v.duck(kicks,.012,.082,.043,.95)[:,None]


# Relative semitones, + accent, ~ slide into next step, . rest.
MOTIFS={
    'A':'0 0 +0 0 . 0 0 +0 0 0 +0 0 0 +3~ 0 0',
    'B':'0 0 +0 0 . 0 0 +0 0 0 +0 0 0 0 0 +0',
    'C':'0 0 +0 0 . 0 0 +0 0 0 +0 0 0 +3~ 0 +10',
    'D':'0 0 +0 0 . 0 0 +0 0 0 +0 0 +7~ 10 0 +0',
    'E':'0 0 +0 0 . 0 0 +0 0 +0 0 0 +3~ 0 . .',
    'F':'+12~ 15 . +12 . 7 +10~ 12 . +3 0 +0 +12~ 19 . .',
    'G':'0 0 +0 0 . 0 0 +0 0 0 +0 0 +7~ 10 7 +3',
    'H':'0 +3~ 0 0 . 0 0 +0 0 0 +0 0 0 +3~ 0 0',
    'I':'0 0 +0 0 . +3~ 0 +0 0 0 +0 0 +7~ 10 0 +12',
    'J':'0 0 +12~ 15 . 0 0 +12 0 0 +12~ 10 0 +7~ 3 0',
    'L':'0 0 +12~ 15 0 +7 0 +10 0 +12~ 19 +22 +24 . . .',
    'Z':'+12~ 0 . . . . . . . . . . . . . .'}
FORM='A B A C D E F A G H I J L Z'.split()
# Filter and delay timebase in quarter notes, independent of the video clock.
FILTER=[(0,.242),(.8,.218),(3.1,.231),(4.5,.251),(6.,.218),(8.,.226),(10.7,.257),
        (12.,.235),(15.1,.281),(16.,.2),(18.7,.267),(20.,.212),(22.5,.29),(23.9,.45),
        (24.,.68),(24.8,.51),(25.7,.76),(26.3,.53),(27.3,.81),(27.8,.24),(28.,.27),
        (29.75,.209),(31.6,.24),(33.85,.29),(35.2,.22),(36.1,.262),(37.35,.313),
        (39.65,.257),(40.1,.331),(42.7,.38),(43.82,.5),(44.1,.68),(45.31,.45),
        (46.4,.74),(47.57,.51),(48.,.69),(50.2,.82),(51.2,.87),(51.89,.41),
        (52.,.69),(52.7,.218),(54.,.13)]

@njit(cache=False)
def diode_ladder(pitch,gate,env_on,accent,shape,sw,fs):
    # Four oversampled low-pass stages. Mix the last two taps for a more
    # open slope. Saturation in the feedback path rounds the resonance.
    u1=u2=u3=u4=amp=env=emph=phase=0.
    note=dest=42.
    out=np.zeros(len(gate)*4)
    for i in range(len(gate)):
        if pitch[i]>0.:
            dest=pitch[i]
            if env_on[i]>0.:
                note=dest
                env=1.
            elif accent[i]>0.:
                env=max(.71,env)
            if accent[i]>0.:
                emph=min(1.09,1.+.2*emph)
        note+=(dest-note)*.00096
        amp+=(gate[i]-amp)*(.0145 if gate[i]>.1 else .0057)
        env*=.999678-.000062*emph
        emph*=.999705
        drift=.016*math.sin(21.83*i/fs)+.011*math.sin(5.1*i/fs)
        f=440.*2**((note-69.+drift)/12.)
        ctrl=shape[i]
        cutoff=166.+.37*f+202.*ctrl**2+env*(202.+1405.*ctrl**1.54)*(1.+emph*1.57)+179.*emph
        a=math.tan(math.pi*min(5980.,cutoff)/(4.*fs))
        g=a/(1.+a)
        res=3.76+.056*math.cos(1.87*i/fs)-.108*emph-.072*ctrl
        for j in range(4):
            phase+=f/(4.*fs)
            if phase>=1.: phase-=1.
            saw=2.*phase-1.
            square=.91 if phase>.531 else -.803
            x=saw*(1.-sw[i])+sw[i]*square
            fb=(1.-g)*(u4+g*(u3+g*(u2+g*u1)))
            inp=math.tanh((1.22*x-res*fb)/(1.+res*g**4))
            v1=g*(inp-u1)
            y1=u1+v1
            u1=y1+v1
            v2=g*(y1-u2)
            y2=u2+v2
            u2=y2+v2
            v3=g*(y2-u3)
            y3=u3+v3
            u3=y3+v3
            v4=g*(y3-u4)
            y4=u4+v4
            u4=y4+v4
            color=.98*y4+.73*y3-.19*y2
            z=color*amp*(.67+.12*env+.53*emph)
            out[i*4+j]=math.tanh(2.12*z+.21*z*z)
    return out

def squelch(kicks):
    pitch,gate,trigger,accent=np.zeros((4,N))
    masks=[]
    legato=False
    for b,key in enumerate(FORM):
        line=MOTIFS[key].split()
        assert len(line)==16
        mask=''
        for j,word in enumerate(line):
            if word=='.':
                mask+='.'
                legato=False
                continue
            start=grid(b*16+j)
            at=start+round(v.rng(-13,15))+(113 if j%2 else 0) if j else start
            hot='+' in word
            slide='~' in word
            midi=TONIC+int(word.rstrip('~'))
            pitch[at]=midi
            trigger[at]=int(not legato)
            accent[at]=int(hot)
            hold=.82 if hot else v.rng(.614,.721)
            end=grid(b*16+j+1)+200 if slide else at+round(hold*16000/3)
            gate[at:end]=1.
            mask+=('X' if hot else 'x')
            mark('acid',at,bar=b+1,step=j,midi=midi,accent=hot,slideIn=legato,slideOut=slide)
            legato=slide
        masks.append(mask)
    knob=contour(*FILTER)
    mix=contour((0,.176),(8,.24),(19,.09),(24,.33),(27,.26),(28,.13),(36,.1),(45,.41),(51,.28))
    x=signal.resample_poly(diode_ladder(pitch,gate,trigger,accent,knob,mix,SR),1,4)
    x=v.hp(x,59)
    dry=v.drive(x,1.52)
    sheen=signal.sosfiltfilt(signal.butter(2,(617,4910),btype='bandpass',fs=SR,output='sos'),dry)
    bright=np.clip((.65-knob)*2.63,0.,1.)
    upper=v.bp(v.drive(v.hp(x,507),4.09),569,6810)
    y=v.hp(v.filt(.92*dry+(.14+.61*bright)*sheen+(.19+.225*bright)*upper,9410),83)
    y*=contour((0,.99),(16,.97),(23,.99),(24,1.02),(27.4,1.11),(28,1.),(42,.97),(45,.96),(50,.98),(52,1.03))
    stereo=v.pan(y,.028)
    air=v.bp(y,780,5970)
    stereo+=np.column_stack((np.roll(air,546),-np.roll(air,779)))*.143
    send=contour((0,.31),(15,.43),(23,.47),(24,1.),(27.,1.21),(28,.44),(38,.57),(45,.82),(52.,1.22))
    fx=v.echo(stereo,3,.44,5,542,5720)*.24+v.room(stereo,.98,.014,705,8140)*.21
    return .322*(stereo+send[:,None]*fx)*v.duck(kicks,.008,.024,.038,.52)[:,None],masks


def struck_chord(notes,decay):
    t=v.time(decay*3.4)
    z=np.zeros((len(t),2))
    for k,midi in enumerate(notes):
        f=v.hz(midi)
        for side in (-1,1):
            ph=TAU*f*2**((side*6+v.rng(-3,3))/1200)*(t+.00034*np.sin(TAU*t*4.3+k))
            metal=np.sin(1.997*ph+.41*np.sin(3.96*ph))*np.exp(-t/.094)
            tone=signal.sawtooth(ph+.26*metal,width=.926)+.64*np.sin(ph+1.24*metal)
            z+=v.pan(tone,side*(.21+k*.09))
    z/=v.sig_rms(z)
    env=(1.-np.exp(-t/.003))*np.exp(-t/decay)
    band=v.bp(z,405,1800)*.62+v.bp(z,1820,4830)*.36
    return v.fade(v.hp(v.drive((z*.6+band)*env[:,None],1.21),260),.002,.04)

def spaces(kicks):
    st=v.empty()
    x=v.empty()
    minor=[54,61,64,69]
    fourth=[52,59,64,68]
    fifth=[49,56,61,64]
    for slot,chord,vel,duration in [
        (92,minor,.34,.102),(96,fourth,.37,.11),(112,minor,.56,.14),
        (150,fifth,.41,.068),(158,fourth,.49,.079),(170,minor,.57,.091),
        (178,minor,.48,.104),(186,fourth,.41,.07),(191,fifth,.39,.066),
        (198,minor,.49,.097),(202,fourth,.57,.068),(208,minor,.93,.158)]:
        a=grid(slot)
        v.add(st,a,struck_chord(chord,duration),vel)
        mark('stab',a,midi=chord,velocity=vel)
    st=st+v.echo(st,3,.57,5,490,6360)*.36+v.room(st,1.12,.021,380,6100)*.55
    st*=v.duck(kicks,.007,.023,.042,.46)[:,None]*.141
    for where,vel in ((16,.18),(24,.26),(28,.57),(44,.37),(52,.75)):
        at=grid(4*where)
        t=v.time(.82)
        spray=v.bp(v.noise(len(t)),2760,15100)*np.exp(-t/.253)
        flash=v.bp(v.noise(len(t)),1500,7600)*np.exp(-t/.136)
        hit=np.column_stack([spray,flash])*.162
        v.add(x,at,v.fade(hit,.001,.031),vel)
        mark('impact',at,velocity=vel)
    for where,dur,vel in ((24,1.2,.43),(27.63,3.54,.9),(44,1.77,.57),(51.8,3.5,.71)):
        at=round(where*SR*60/BPM)
        t=v.time(dur*60/BPM)
        q=t/t[-1]
        z=v.bp(v.noise(len(t)),660,9580)
        ph=TAU*np.cumsum(v.hz(54)*(1.+2.6*q*q))/SR
        shiver=np.sin(ph+.37*np.sin(2.07*ph))*.67+.75*np.sin(1.005*ph)
        riser=(.079*z+.035*shiver)*q**2
        v.add(x,at-len(t),v.fade(riser,.008,.015),vel,.33)
        mark('riserEnd',at)
    t=v.time(.79)
    sub=np.sin(TAU*(v.hz(30)*t+4.1*(1.-np.exp(-t/.063))))*np.exp(-t/.274)
    v.add(x,grid(208),v.fade(sub,.059,.058),.178)
    return st,v.hp(x+v.room(x,1.1,.017,392,8530)*.43,28)

def render(root):
    root.mkdir(exist_ok=True,parents=True)
    drums,reflections,kicks=percussion()
    bass=undercurrent(kicks)
    lead,masks=squelch(kicks)
    chords,fx=spaces(kicks)
    out=[drums,bass,chords,lead,fx+reflections]
    edit=contour((0,1),(27.47,1),(27.69,.062),(27.98,.062),(28,1),
                 (53.01,1),(53.54,.71),(53.88,.21),(54.,0.))
    summed=np.zeros((N,2),dtype=np.float32)
    for name,x in zip(v.names,out):
        x=v.fade(x*edit[:,None],.00016,.052)
        assert np.isfinite(x).all() and np.abs(x).max()<1.
        v.print_report(name,x)
        # Pad to the source timeline only after all filters and delays.
        v.N=PADDED
        try:
            v.write_float(root,name,np.pad(x,((0,PADDED-N),(0,0))))
        finally:
            v.N=N
        summed+=x.astype(np.float32)
    preview=.76*np.tanh(summed*1.18)
    v.print_report('master',preview)
    with wave.open(str(root/'preview.wav'),'wb') as f:
        f.setparams((2,2,SR,N,'NONE','not compressed'))
        f.writeframes(np.asarray(preview*32767,dtype='<i2').tobytes())
    records=[]
    for b,key in enumerate(FORM):
        at=grid(b*16)
        records.append(dict(bar=b+1,kick=K[b],clap=C[b],hat=H[b],acid=masks[b],bell=masks[b],
                            motif=key,startSample=at,startFrame=round(at/1600,6)))
    milestones=[]
    for label,beat in [('opening',0),('reprise',8),('openHats',16),('break',24),
                       ('drop',28),('answer',36),('highSlides',44),('fill',48),('button',52)]:
        at=grid(beat*4)
        mark('cue',at,name=label)
        milestones.append(dict(name=label,beat=beat,seconds=round(at/SR,7),frame30=round(at/1600,6),sample=at))
    info=dict(title='PHASE 54',seed=SEED,bpm=BPM,signature=[4,4],bars=records,rate=SR,
              frames=747,fps=FPS,seconds=N/SR,samples=PADDED,durationFrames=720,durationSamples=N,
              samplesPerSixteenth=16000/3,beats=54,key='F# minor',source='Original synthesized voices only',
              stems=list(v.names),kickSamples=[int(at) for at,_ in kicks],
              motifs=MOTIFS,filterShape=[[beat*60/BPM,value] for beat,value in FILTER],
              milestones=milestones,events=sorted(v.events,key=lambda e:e['sample']))
    (root/'pattern.json').write_text(json.dumps(info,indent=2),encoding='utf-8')

if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,default=ROOT,help='Output directory (default: script directory)')
    default=ROOT/'compose.py'
    parser.add_argument('--engine',type=Path,default=default,help='Path to VOLTA 16 compose.py')
    args=parser.parse_args()
    v=load_engine(args.engine)
    render(args.out)
