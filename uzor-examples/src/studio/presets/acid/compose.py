"""VOLTA 16. Original synthesis for a 16-bar, 160 BPM Uzor Studio session.
No sample files or external instruments. All times zero based except bar labels.
Rebuild with Python 3.13, NumPy, SciPy and Numba. No input files required.
"""
from argparse import ArgumentParser
from pathlib import Path
import math, json, struct, wave
import numpy as np
from scipy import signal
from numba import njit

BPM=160
SEED=126160
SR=48000
S=SR*60//(BPM*4)
B=S*16
N=16*B
names=('drums','bass','chords','lead','fx')
T=np.arange(N)/SR
R=np.random.default_rng(SEED)
TAU=math.tau
rng=R.uniform
events=[]
def hz(m): return 440.*2**((m-69)/12)
def samples(s): return round(s*SR)
def ticks(s): return round(s*S)
def time(s): return np.arange(samples(s))/SR
def empty(): return np.zeros((N,2))
def seq(*pairs, t=T): return np.interp(t,*zip(*pairs))
def db(x): return 20*np.log10(x+1e-12)
def noise(n): return R.standard_normal(n)
def sig_rms(x): return np.sqrt(np.mean(np.square(x)))
def filt(x,cut,mode='low',order=2):
    return signal.sosfilt(signal.butter(order,cut,btype=mode,fs=SR,output='sos'),x,axis=0)
def hp(x,cut,order=2): return filt(x,cut,'high',order)
def bp(x,l,h,order=2): return filt(x,(l,h),'bandpass',order)
def drive(x,amount): return np.tanh(x*amount)/np.tanh(amount)
def pan(x,pos): return x[:,None]*np.sqrt([1.-pos,1.+pos])
def fade(x,start=.001,end=.006):
    a=min(len(x),samples(start))
    b=min(len(x),samples(end))
    if a: x[:a]*=np.sin(np.linspace(0,np.pi/2,a)).reshape((a,)+(1,)*(x.ndim-1))**2
    if b: x[-b:]*=np.cos(np.linspace(0,np.pi/2,b)).reshape((b,)+(1,)*(x.ndim-1))**2
    return x
def add(out,at,x,gain=1.,pos=0.):
    if len(x)==0 or at>=len(out) or at+len(x)<=0: return
    length=min(len(x),len(out)-at)
    x=x[max(0,-at):length]
    if out.ndim==2 and x.ndim==1: x=pan(x,pos)
    out[max(0,at):max(0,at)+len(x)]+=x*gain
def echo(x,delay,feedback,n,low=490,high=7800):
    dry=bp(x,low,high)
    out=empty()
    for i in range(1,n+1):
        rpt=dry[:,::-1] if i%2 else dry
        offset=ticks(i*delay)
        add(out,offset,rpt*np.array([1.13,.53] if i%2 else [.57,1.08]),feedback**(i-1))
        dry=filt(dry,high*.84)
    return out
def room(x,decay=1.,pre=.019,low=280,high=8000):
    # Decorrelated diffuse fields and clustered early wall returns.
    t=time(decay*1.25)
    wet=empty()
    for side in range(2):
        random=noise(len(t))
        ir=random*np.exp(-6.91*t/decay)*(1.-np.exp(-t/.008))
        ir*=.72/np.linalg.norm(ir)
        for i,delay in enumerate([.003,.009,.0125,.021,.029,.043,.055,.070]):
            idx=samples(delay+rng(-.001,.001))
            ir[idx]+=(-1)**(side+i)*.15*np.exp(-i*.12)
        wet[:,side]=signal.fftconvolve(.72*x[:,side]+.28*x[:,1-side],ir)[:N]
    return np.roll(bp(wet,low,high),samples(pre),axis=0)*np.minimum(1.,np.maximum(0,(T-pre)*400))[:,None]
def duck(key,attack=.005,hold=.058,release=.09,depth=.8):
    env=np.ones(N)
    t=time(hold+release*2.7+attack)-attack
    for at,v in key:
        off=at-samples(attack)
        l=max(0,off)
        r=min(N,off+len(t))
        u=t[l-off:r-off]
        g=np.where(u<0,np.clip(1+u/attack,0,1),np.exp(-(np.maximum(0,u-hold)/release)**2))
        env[l:r]=np.minimum(env[l:r],1-depth*min(1,v)*g)
    return env
def event(kind,sample,**params):
    events.append(dict(type=kind,sample=int(sample),seconds=round(sample/SR,6),frame30=round(sample/1600,5),**params))

# Each row is a bar. Small hits, late offbeats and a dotted response offset the grid.
K=[
'X...X...X...X...', 'X...X...X...X...',
'X...X...X...X...', 'X...X...X...X..x',
'X...X...X...X...', 'X...X...X..x....',
'X...............', '................',
'X...X...X...X...', 'X...X...X...X...',
'X...X...X...X...', 'X...X...X..x.X..',
'X...X...X...X...', 'X...X...X...X..x',
'X...X..xX.x.X...', 'X...............']
C=[
'................', '................', '................', '............x...',
'....x.......x...', '....x.......X...', '................', 'x.x.x.x.x.x.XX..',
'................', '................', '............x...', '....x.......x...',
'....x.......X...', '....x.......X...', '....X.......X.xx', 'X...............']
H=[
'................', '................', '................', '..x...x...x...x.',
'..X...X...X...X.', '..X...X...X.....', '................', '................',
'..X...X...X...X.', '..X...X...X...X.', '..X...X...X...X.', '..X...X...X..xx.',
'.xX...X..xX...X.', '..X..xX...X..xX.', '.xX..xX...X.x.xx', 'X...............']
assert all(len(p)==16 for p in K+C+H)
kicks=[]
def kick(tone,vel):
    # Separate clipped body, front impact and a short driven tail. Final G1.
    t=time(.38)
    phi=TAU*(hz(31)*t+1.86*(1-np.exp(-t/.032))+.91*(1-np.exp(-t/.006))+.48*(1-np.exp(-t/.0011)))
    wave=np.sin(phi)+.218*np.sin(2*phi+.45)+.084*np.sin(3*phi-.82)
    bump=1-np.exp(-t/.00034)
    body=wave*bump*np.exp(-t/.116)
    throat=drive(body,1.65+tone*.42)
    rough=bp(drive(wave*np.exp(-t/.125),5.6),98,2300)
    grit=drive(rough,1.35)*np.exp(-t/.185)
    crash=bp(noise(len(t)),3150,12300)*np.exp(-t/.0026)*.63
    knock=bp(noise(len(t)),590,3190)*np.exp(-t/.011)*.39
    snap=.19*np.sin(phi*4.03)*np.exp(-t/.013)+.13*np.sin(phi*7.01)*np.exp(-t/.007)
    transient=.28*np.sin(TAU*(158*t+.46*(1-np.exp(-t/.007))))*np.exp(-t/.029)
    x=(.47*throat+.54*body+(.169+.041*tone)*grit+crash+knock+snap+transient)
    x=hp(np.tanh(x*1.37),24.)
    x*=.71+.31*np.exp(-t/.067)
    if vel<.9: x*=np.exp(-t/.072)
    return fade(x,.00018,.077)
def clap(power,roll=False):
    t=time(.32)
    raw=noise(len(t))
    env=np.zeros(len(t))
    for j in range(4):
        dt=t-j*.0108-rng(0,.0013)
        env+=np.exp(-np.maximum(dt,0)/(.0068 if j<3 else .064))*(dt>=0)*(.8 if j<3 else 1.)
    a=bp(raw,640,8800)
    b=bp(raw,1050,1560)
    shell=np.sin(TAU*(182*t+.67*(1-np.exp(-t/.009))))+.34*np.sin(TAU*343*t+.55)
    drum=shell*np.exp(-t/.052)
    if roll: return fade(hp(drive(.68*drum+bp(raw,570,9400)*np.exp(-t/.052)*.58,2.),118),.0004,.022)
    return fade(hp(drive((.42*a+.71*b)*env+.5*drum,1.65),145),.00035,.022)
def hat(openness,ride=False):
    length=.71 if ride else .23 if openness else rng(.026,.075)
    t=time(length)
    partials=[338.,471.,667.,724.,861.,1024.,1707.,2140.,2906.,3450.]
    metal=np.zeros_like(t)
    for partial in partials:
        w=TAU*t*partial*rng(.971,1.035)
        metal+=np.tanh(np.sin(w+rng(0,6)+.45*np.sin(3.2*w))*5)
    air=hp(noise(len(t)),6100,3)
    pulse=hp(metal*.24,5360,4)
    if ride:
        bell=np.zeros_like(t)
        for f in [987,1869,2312,3221,3993,4672,5833,6164,7875,8045,10116,11220]:
            bell+=np.sin(TAU*t*f*rng(.998,1.002)+rng(0,TAU))*np.exp(-t/rng(.11,.35))
        ring=.15*bell
        x=ring+np.exp(-t/.25)*(.23*metal+.63*air)
        return fade(bp(x,2100,14300),.0014,.086)
    env=.37*np.exp(-t/.006)+.68*np.exp(-t/(.068 if openness else .022))
    return fade(filt((1.01*air+.98*pulse)*env,15100),.00046,.018 if openness else .007)

def percussion():
    d=empty()
    cl=empty()
    hh=empty()

    for b in range(16):
        for i in range(16):
            at=b*B+i*S
            strong=b>=8
            if K[b][i]!='.':
                v=1. if K[b][i]=='X' else .58
                if b==6:v=.83
                kicks.append((at,v))
                event('kick',at,velocity=v)
                add(d,at,kick(strong,v),v*(.84 if strong else .812))
            if C[b][i]!='.':
                roll=b==7 or i in (7,14,15)
                v=(.157 if C[b][i]=='X' else .11)*rng(.93,1.03)
                if b==7:v=.065+i*.009
                a=at+round(rng(10,125))
                add(cl,a,clap(v,roll),v,rng(-.11,.11))
                event('clap' if not roll else 'snare',a,velocity=round(v,3))
                if b==7 and i>=8:
                    for delay in ([1.] if i in (8,10) else [.5]):
                        add(cl,a+ticks(delay),clap(v,True),v*.8,rng(-.32,.32))
                        event("snareEcho",a+ticks(delay),velocity=round(v*.8,3))
            if H[b][i]!='.':
                weak=H[b][i]=='x'
                a=at+round(rng(-22,130))+(186 if i%2 else 0)
                v=(rng(.038,.081) if weak else rng(.158,.172))*(1.08 if strong else .96)
                add(hh,a,hat(not weak),v,-.15 if not weak else .38)
                event('hat',a,open=not weak,velocity=round(v,3))
            if b in [12,13] and i in (3,6,9,15):
                tt=time(.117)
                f=[705.,792.,625.,879.][(i//3)%4]
                body=np.sin(TAU*(f*tt+.21*(1-np.exp(-tt/.003))))+.4*np.sin(TAU*f*1.527*tt)
                rim=fade((body+.56*noise(len(tt)))*np.exp(-tt/.021),.0003,.006)
                a=at+round(rng(100,300))
                v=rng(.026,.049)
                add(cl,a,hp(rim,350),v,.32 if i in (3,9) else -.34)
                event("rim",a,velocity=round(v,3))
    d=hp(d,21.)
    f=room(cl,.58,.007,510,9200)*.37+room(hh,.62,.013,1200,13500)*.24
    f+=room(d,.45,.009,215,4700)*.12
    drums=d+cl+hh
    drums=.955*np.tanh(drums*1.25)
    return drums,d,f


def rolling(d):
    bass=empty()
    for b in range(15):
        if b in [6,7]:continue
        for i in range(16):
            if i%4==0 or K[b][i]!='.' or (b==5 and i>=11) or (b==14 and i>=13):continue
            if i==15 and b in (3,11):continue
            at=b*B+i*S+(132 if i%2 else 18)
            midi=31
            if b in (13,14) and i==11:midi=34
            if b in (4,14) and i==7:midi=32
            if i==3 and b in (4,12):midi=43
            if b==11 and i==7:midi=38
            f=hz(midi)
            t=time(.113)
            phase=TAU*(f*t+.061*(1-np.exp(-t/.008)))
            sub=np.sin(phase)+.334*np.sin(phase*2+.23)+.078*np.sin(phase*3)
            grit=np.sin(phase*2.002+.85*np.sin(phase))*np.exp(-t/.092)
            bite=np.tanh(3.2*(np.sin(2.0*phase)+.28*np.sin(4*phase)))
            env=np.minimum(1,t/.003)*np.exp(-t/.13)
            env*=np.clip((.095-t)/.018,0,1)
            note=fade((drive(sub,1.15)+.15*grit+.094*bite)*env,.001,.012)
            v=(.342 if i%4==2 else .33 if i%4==3 else .219)*rng(.96,1.06)
            if b<8:v*=.87
            add(bass,at,note,v)
            event('bass',at,midi=midi,velocity=round(v,3))
    # Diffuse a mono send from the kick then compress and filter its return.
    rum=room(d,.51,.008,74,321)
    rum=bp(drive(np.mean(rum,axis=1),5.),55,283)
    bass+=.091*rum[:,None]
    bass=hp(filt(bass,602),31.)
    return bass*duck(kicks,.017,.041,.046,.99)[:,None]

# Semitone offsets from G2. A number is a note, + is an accent,
# ~ slides into the next hit. Tied entries keep the gate and filter decay.
motifs={
'A':'0 0 +0 0 0 0 0 +0 0 0 +0 0 0 0 0 +0',
'B':'0 0 +0 0 0 0 0 +0 0 0 +0 0 0 0 +3~ 0',
'C':'0 0 +0 0 0 0 0 +0 0 0 +0 0 +12~ 10 0 +0',
'D':'0 0 +0 0 0 0 0 +0 0 0 +0 0 0 +3~ 0 .',
'E':'0 . +0 . . . . +0 . . +0 . . . . +0',
'F':'0 0 +0 0 0 0 0 +0 0 0 +0~ 12 . . . .',
'G':'+12~ 15 . 12 7~ 10 . 0 +7 . +12~ 19~ 24 . . .',
'I':'0 0 +12~ 10 0 0 0 +3~ 7 0 +0 0 0 +12~ 15 7',
'J':'0 0 +12~ 10 0 0 +0 3~ 7 +10 0 +12 . . . .',
'Z':'+12~ 0 . . . . . . . . . . . . . .'}
bars='A A A B C F E G A A A D I I J Z'.split()
masks=[]
cutoff_shape=[(0,.27),(.24,.25),(1.2,.27),(1.8,.29),(2.84,.26),(3.,.31),(4.1,.28),
(4.5,.30),(5.4,.31),(5.92,.37),(6,.32),(7.13,.37),(7.5,.36),(8.33,.46),(8.9,.27),
(9,.24),(10.1,.23),(10.9,.4),(11.74,.94),(11.81,.22),(12,.35),(13.1,.32),
(13.45,.34),(14.6,.32),(14.97,.36),(15.3,.33),(16.5,.35),(17.65,.53),(17.94,.39),
(18,.72),(19.28,.6),(19.78,.83),(20.82,.57),(21,.79),(22.05,.89),(22.43,.43),
(22.5,.81),(22.94,.2),(24,0.)]
@njit(cache=False)
def ladder(target,gate,trigger,accent,shape,sw,fs):
    # Oversampled four-pole ladder with implicit feedback, a soft input stage
    # and accent-sensitive resonance and filter decay.
    a=b=c=d=phase=env=amp=emph=0.
    note=43.
    dest=43.
    out=np.zeros(len(target)*4)
    for i in range(len(target)):
        if target[i]>0.:
            dest=target[i]
            if trigger[i]>0.:
                note=dest
                env=1.
            elif accent[i]>0.:
                env=max(env,.76)
            if accent[i]>0.:
                emph=1.
        env*=.99959-.000071*emph+.000016*math.cos(1.7*i/fs)
        emph*=.99943
        amp+=(gate[i]-amp)*(.014 if gate[i]>.4 else .005)
        note+=(dest-note)*.00128
        drift=.033*math.sin(31.*i/fs)+.011*math.sin(8.7*i/fs)
        f=440.*2**((note-69.+drift)/12.)
        ctrl=shape[i]
        cutoff=170.+f*.37+350.*ctrl**2+env*(97.+2120.*ctrl**1.95)*(1.+emph*1.98)+114.*emph
        cut=math.tan(math.pi*min(cutoff,6100.)/(4.*fs))
        g=cut/(1.+cut)
        res=3.57+.092*math.sin(2.55*i/fs)-.074*emph
        for j in range(4):
            phase=phase+f/(4.*fs)
            if phase>=1.:phase-=1.
            saw=2.*phase-1.
            pulse=.95 if phase>.57 else -.71
            x=saw*(1.-sw[i])+sw[i]*pulse
            feedback=(1.-g)*(d+g*(c+g*(b+g*a)))
            inp=math.tanh((1.36*x-res*feedback)/(1.+res*g**4))
            v=g*(inp-a)
            s1=v+a
            a=s1+v
            v=g*(s1-b)
            s2=v+b
            b=s2+v
            v=g*(s2-c)
            s3=v+c
            c=s3+v
            v=g*(s3-d)
            s4=v+d
            d=s4+v
            y=(s4+.42*s3)*amp*(.73+.66*emph+.14*env)
            out[i*4+j]=math.tanh(2.17*y)
    return out

def acid():
    target,gate,trigger,accent=np.zeros((4,N))
    tied=False
    for b,key in enumerate(bars):
        pattern=motifs[key].split()
        assert len(pattern)==16
        mask=''
        for i,tok in enumerate(pattern):
            if tok=='.':
                mask+='.'
                tied=False
                continue
            glide='~' in tok
            hot='+' in tok
            pitch=43+int(tok.replace('~',''))
            a=b*B+i*S+(69 if i%2 else 0)
            a+=int(rng(-24,30)) if i else 0
            target[a]=pitch
            trigger[a]=float(not tied)
            accent[a]=float(hot)
            gate[a:a+(S+320 if glide else round(S*(.794 if hot else rng(.57,.74))))]=1.
            mask+=('X' if hot else 'x')
            event('acid',a,bar=b+1,step=i,midi=pitch,accent=hot,slideIn=tied,slideOut=glide)
            tied=glide
        masks.append(mask)
    shape=seq(*cutoff_shape)
    sw=seq((0,.03),(6,.27),(9,.06),(14,.12),(18,.41),(20,.08),(22,.32))
    y=signal.resample_poly(ladder(target,gate,trigger,accent,shape,sw,SR),1,4)
    y=hp(y,65)
    sheen=bp(drive(hp(y,560),3.15),580,7000)
    y=filt(.91*drive(y,1.24)+.138*sheen,8900)
    y=hp(y,89)
    dim=seq((0,.93),(1,.96),(3,1.),(7,.98),(9,1.01),(11.7,1.12),(12,1.04),(17.8,1.05),(22.49,1.06),(23.,.77))
    y=y*dim
    pre=pan(y,.04)
    wide=bp(y,690,4400)
    pre+=np.column_stack((np.roll(wide,520),-np.roll(wide,697)))*.081
    fx=echo(pre,3,.54,6,470,6100)*.19+room(pre,1.21,.021,740,7540)*.16
    return (pre+seq((0,.41),(8,.62),(9.,1.21),(11.8,1.),(12.,.46),(17.,.49),(18.,.77),(22.,1.02))[:,None]*fx)*duck(kicks,.009,.015,.034,.42)[:,None]*.341


def stab(pitches,stretch,octave=0):
    t=time(.68*stretch)
    voices=empty()[:len(t)]
    for j,key in enumerate(pitches):
        root=hz(key+octave)
        for k,spread in enumerate([-13,-6,-2,2,7,14]):
            f=root*2**((spread+rng(-1,1))/1200.)
            phase=(f*t+f*.0011*(1.-np.exp(-t/.016))+.00045*f*np.sin(TAU*t*rng(2.,6.))+rng(0.,1.))
            # Pair asymmetric ramps with opposite slopes.
            saw=signal.sawtooth(phase*TAU,width=.955)
            fl=signal.sawtooth(phase*TAU*1.001,width=.12)
            tone=saw-.43*fl
            voices+=pan(tone,(-1)**k*(.12+.13*k))*(1. if j>0 else 1.24)
    voices/=sig_rms(voices)
    chime=np.column_stack([np.sin(TAU*t*f)*np.exp(-t/.104) for f in [1051,1043]])
    env=(1.-np.exp(-t/.0054))*np.exp(-t/(.092*stretch))
    env*=1.-.19*np.sin(TAU*t*10.67)
    vowels=bp(voices,625,1010)+bp(voices,1550,2010)*.62+bp(voices,2850,3570)*.31
    bright=filt(voices,5310)*np.exp(-t[:,None]/(.098*stretch))
    body=filt(voices,1270)
    y=(.53*body+.31*bright+.55*vowels+.29*chime)*env[:,None]
    return hp(fade(drive(y,1.8),.002,.01),208)
def rave():
    C1=[55,62,67,70]
    C2=[53,60,65,69]
    C3=[56,63,68,72]
    C4=[50,57,62,65]
    st=empty()
    for b,i,chord,v,len_ in [
        (4,0,C1,.56,1.44),(5,4,C3,.54,1.14),(5,10,C2,.41,.66),(6,0,C1,.9,2.52),
        (7,2,C2,.49,1.1),(8,0,C1,.54,1.14),
        (12,0,C1,.93,1.41),(12,6,C1,.73,.68),(12,12,C2,.76,1.1),
        (13,3,C1,.54,.64),(13,10,C3,.74,.77),(13,14,C2,.62,1.1),
        (14,6,C1,.81,1.),(14,10,C1,.74,.72),(14,12,C4,.62,.94),
        (15,0,C1,1.03,1.86)]:
        at=b*B+S*i
        add(st,at,stab(chord,len_),v)
        event('stab',at,midi=chord,velocity=v)
    y=bp(st,179,9000)
    y+=room(y,1.65,.018,510,9600)*.38+echo(y,3,.44,5,670,6120)*.25
    return .157*y*duck(kicks,.007,.013,.046,.33)[:,None]

def atmosphere():
    fx=empty()
    for at,v in [(6,.38),(9,.55),(12,.75),(18,.57),(22.5,.68)]:
        t=time(1.62)
        wash=bp(noise(len(t)),2250,14100)*np.exp(-t/.43)
        x=bp(noise(len(t)),1160,11100)*np.exp(-t/.353)
        impact=bp(noise(len(t)),350,2680)*np.exp(-t/.19)
        splash=np.column_stack((wash,x))*.072+.145*impact[:,None]
        crash=hat(True,True)
        add(splash,0,crash,.126)
        add(fx,samples(at),fade(splash,.002,.023),v)
        event('impact',samples(at),velocity=v)
    for at,duration,v in [(6,.44,.37),(9,.79,.59),(11.79,2.54,.87),(18,1.2,.42),(22.5,1.31,.69)]:
        t=time(duration)
        u=t/duration
        riser=bp(noise(len(t)),830,6800)
        spray=bp(noise(len(t)),1320,12860)
        f=hz(52)*(1+u**2*2.9)
        ph=TAU*np.cumsum(f)/SR
        whine=np.sin(ph+.24*np.sin(2.07*ph))+.62*np.sin(ph*1.004)
        pulse=.65+.35*np.sin(TAU*t*SR/S)
        swell=.046*pan(whine*pulse,-.18)+np.column_stack((riser,spray))*.104
        add(fx,samples(at)-len(t),fade(swell*(u**2)[:,None],.012,.013),v)
        event('riserEnd',samples(at))
    for at in [0.,9.,12.,22.5]:
        t=time(1.26)
        fall=np.sin(TAU*(hz(31)*t+4.8*(1.-np.exp(-t/.094))))
        fall=np.tanh(2.4*fall)*np.exp(-t/.38)
        add(fx,samples(at),fade(fall,.072,.062),.14 if at in (9.,22.5) else .043)
    # A thin, distant metallic bed behind the break, with a delayed answer.
    t=time(2.75)
    for i,f in enumerate((hz(50),hz(55),hz(62),hz(67),hz(70),hz(74))):
        phase=TAU*(f*t+.008*f*np.sin(TAU*t*.45+i))
        ring=.031*np.sin(phase+.95*np.sin(phase*2.001))
        add(fx,samples(9.),fade(ring,.17,.89),1.,(-1)**i*.61)
    return hp(fx+room(fx,1.24,.023,470,8200)*.37,26)

def print_report(label,x):
    print(f'{label:12} RMS {db(sig_rms(x)):.2f} dBFS   Peak {db(np.abs(x).max()):.2f} dBFS')
def write_float(root,name,x):
    data=np.asarray(x,dtype='<f4').tobytes()
    header=struct.pack('<4sI4s4sIHHIIHH4sI',b'RIFF',36+len(data),b'WAVE',b'fmt ',16,3,2,SR,SR*8,8,32,b'data',len(data))
    assert len(header)==44 and len(data)==N*8
    (root/f'{name}.wav').write_bytes(header+data)
def session(root):
    root.mkdir(exist_ok=True,parents=True)
    drums,kick_bus,roomy=percussion()
    print('Rhythm ready',flush=True)
    bass=rolling(kick_bus)
    lead=acid()
    print('Acid ready',flush=True)
    chords=rave()
    fx=atmosphere()+roomy
    # Cut the inhale short before the accented return. Reserve the final
    # second and a half for ringing steel, a last chord and a diffuse tail.
    stop=seq((0,1),(11.763,1),(11.828,.051),(11.991,.051),(12,1),
        (23.18,1),(23.58,.72),(23.82,.33),(24,0))
    cue=[('opening',0),('acid',3),('response',6),('break',9),('snareRise',10.5),('intake',11.8125),
         ('drop',12),('answer',15),('highSlides',18),('lastFill',21),('button',22.5),('tail',23.25)]
    for label,sec in cue:event('cue',samples(sec),name=label)
    out=[drums,bass,chords,lead,fx]
    summed=np.zeros((N,2),dtype=np.float32)
    for name,x in zip(names,out):
        x*=stop[:,None]
        x=fade(x,.00022,.071)
        assert np.isfinite(x).all()
        print_report(name,x)
        write_float(root,name,x)
        summed+=x.astype(np.float32)
    preview=.76*np.tanh(summed*1.18)
    preview[-2400:]*=np.arange(2400,0,-1)[:,None]/2400.
    print_report('master',preview)
    print('Bar RMS:',[round(float(db(sig_rms(preview[B*i:B*(i+1)]))),1) for i in range(16)])
    with wave.open(str(root/'preview.wav'),'wb') as file:
        file.setparams((2,2,SR,N,'NONE','not compressed'))
        file.writeframes(np.asarray(preview*32767,dtype='<i2').tobytes())
    records=[]
    for b,key in enumerate(bars):
        records.append(dict(bar=b+1,kick=K[b],clap=C[b],hat=H[b],acid=masks[b],bell=masks[b],
                    motif=key,startSample=b*B,startFrame=b*45))
    pattern=dict(title='VOLTA 16',seed=SEED,bpm=BPM,signature=[4,4],bars=records,
        rate=SR,frames=720,fps=30,seconds=N/SR,samples=N,samplesPerSixteenth=S,
        key='G minor with Ab passing tone',source='Original synthesized voices only',
        stems=list(names),kickSamples=[int(at) for at,v in kicks],
        milestones=[dict(name=k,seconds=v,frame30=v*30,sample=samples(v)) for k,v in cue],
        motifs=motifs,filterShape=cutoff_shape,events=sorted(events,key=lambda e:e['sample']))
    (root/'pattern.json').write_text(json.dumps(pattern,indent=2),encoding='utf-8')

if __name__=='__main__':
    parser=ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,default=Path(__file__).resolve().parent,
        help='Destination directory for five stems, preview.wav and pattern.json (default: script directory)')
    session(parser.parse_args().out)
