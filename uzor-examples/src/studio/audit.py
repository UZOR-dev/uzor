"""Audit 10 s Studio exports and lay out selected source and output frames for human review.

The audio lag is a local check within ±8 stereo samples. A frame delta is
measured on a 320x180 proxy against the independently rendered proof.
Neither test establishes that a study matches its intended aesthetic.
"""
from pathlib import Path
import numpy as np
from PIL import Image,ImageDraw,ImageFont
import json,wave,subprocess as sp,sys,hashlib
import argparse
cli=argparse.ArgumentParser(description="Review native frame proofs and PCM against each encoded study.")
cli.add_argument("projects",type=Path)
cli.add_argument("research",type=Path)
cli.add_argument("reviews",type=Path)
cli.add_argument("output",type=Path)
cli.add_argument("--font",type=Path,required=True)
args=cli.parse_args()
args.output.mkdir()
reviews=json.loads(args.reviews.read_bytes())
papers=args.research
sheet=Image.new('RGB',(1352,6*190+28),'#13161b')
pen=ImageDraw.Draw(sheet)
font=ImageFont.truetype(str(args.font),18)
small=ImageFont.truetype(str(args.font),14)
table={}
for j,(name,r) in enumerate(reviews.items()):
 p=args.projects/name
 video=p/'Film/studio.mp4'
 shots=sorted((p/'Board').glob('*.png'))
 ids=[int(f.stem.split('-')[1]) for f in shots]
 a=json.loads((p/'score.json').read_bytes())
 if a['stage']['brief']['batch']!=r['style'] or len(shots)!=9:
    raise ValueError(f"{name} needs nine native shots linked to {r['style']}")
 def run(*cmd):
    return sp.check_output(['ffmpeg','-nostdin','-v','error','-i',video,*cmd,'-'],stdin=sp.DEVNULL,creationflags=getattr(sp,"CREATE_NO_WINDOW",0))
 frames=np.frombuffer(run('-vf','scale=320:180:flags=area','-pix_fmt','rgb24','-f','rawvideo'),np.uint8).reshape((-1,180,320,3))
 if len(frames)!=300:raise ValueError(f'{name} has {len(frames)} frames')
 errors=[]
 for i,src in zip(ids,shots):
    ref=np.array(Image.open(src).convert('RGB').resize((320,180),Image.Resampling.BOX),dtype=float)
    errors.append(round(float(np.abs(ref-frames[i]).mean()),3))
 with wave.open(str(p/'Channels/mix.wav'),'rb') as w: orig=np.frombuffer(w.readframes(480000),'<i2').astype('f4')/32768
 if len(orig)!=960000:raise ValueError(f"{name} has unexpected audio length")
 dec=np.frombuffer(run('-ac','2','-ar','48000','-f','s16le'),'<i2').astype('f4')[:960000]/32768
 def corr(k):
    if k>0:return float(np.dot(orig[:-k*2],dec[k*2:]))
    if k<0:return float(np.dot(orig[-k*2:],dec[:k*2]))
    return float(np.dot(orig,dec))
 lag=max(range(-8,9),key=corr)
 rms=lambda x:np.sqrt(np.mean(x*x))
 info=dict(frames=len(frames),captured=ids,mae=errors,within_8_samples=lag,peak=round(float(np.max(abs(orig))),4),
    correlation=round(float(np.corrcoef(orig,dec)[0,1]),5),rms=round(float(20*np.log10(rms(orig))),3),
    movie_sha256=hashlib.sha256(video.read_bytes()).hexdigest())
 measured=p/'Analysis/report.json'
 if measured.exists():
    report=json.loads(measured.read_bytes())
    estimate=report['music'].get('bpm_candidate')
    tempo=a['bpm']
    info['clock']=dict(score=tempo,estimated=estimate,
        relationship='unknown' if not estimate else 'same' if estimate==tempo else
        'half-time' if estimate*2==tempo else 'double-time' if estimate==tempo*2 else 'different')
    info['changes']=report['video'].get('changes',{}).get('pairs')
    info['attacks']=len(report['audio'].get('attacks',[]))
 print(name,max(errors),lag,info.get('clock'),flush=True)
 table[name]=info
 y=14+j*190
 pen.text((19,y),r['style']+'   /   '+r['title']+'   ·   '+str(a['bpm'])+' BPM',font=font,fill='#d4fc79')
 ref=json.loads((papers/'studio-search/packs'/(r['style']+'.json')).read_bytes())
 im=Image.open(papers/ref['media'][0]).convert('RGB')
 pen.text((19,y+36),ref['title'],font=small,fill='#bcc2cf')
 for half in range(2):
    strip=im.crop((half*im.width//2,0,(half+1)*im.width//2,im.height))
    strip.thumbnail((322,54))
    sheet.paste(strip,(19,y+63+half*54))
 for k,ix in enumerate(dict(blue=[1,4,7],nod=[1,4,6],cinder=[1,4,6],dust=[0,5,8],spring=[0,4,8],glass=[0,2,5])[name]):
    x=354+k*331
    pen.text((x,y+3),'STUDIO    /    F %03d    ·    %.2f s'%(ids[ix],ids[ix]/30),font=small,fill='#bcc2cf')
    sheet.paste(Image.fromarray(frames[ids[ix]]).resize((292,164)),(x,y+23))
(args.output/'encoded.json').write_text(json.dumps(table,indent=2))
sheet.save(args.output/'Proof.jpg',quality=95)
if not all(max(r['mae'])<8 and r['correlation']>.96 and r['within_8_samples']==0 and r['peak']<1 for r in table.values()):
    raise SystemExit("inspect the encoded frame and audio differences")
