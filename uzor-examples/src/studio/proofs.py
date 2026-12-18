"""Materialize six time-indexed native proofs per short score and pair them with the evidence strips."""
import argparse, csv, hashlib, json, math, wave
from pathlib import Path
import numpy as np
from PIL import Image,ImageDraw,ImageFont

def read(p):
    return json.loads(p.read_bytes())

def png_frame(frame):
    return Image.fromarray(frame[:,:,:3])

def proof(d):
    rec=read(d/"receipt.json")
    w,h=rec["width"],rec["height"]
    shots=rec["shots"]
    x=np.fromfile(d/"strip.rgba",dtype="u1").reshape(len(shots),h,w,4)
    if not (x[...,3]==255).all():
        raise ValueError(f"{d.name}: incomplete coverage")
    y=x[:,:,:,:3].astype("f4")
    change=np.abs(np.diff(y,axis=0)).mean(axis=(1,2,3))
    contrast=y.mean(axis=3).std(axis=(1,2))
    spatial=y.mean(axis=3)
    detail=np.abs(np.diff(spatial,axis=2)).mean(axis=(1,2))
    # Pick a representative shot by spatial contrast, detail and visibility.
    pick=int(np.argmax(contrast+3*detail+np.array([bool(z["scene"]["controls"]) for z in shots])*7))
    png_frame(x[pick]).save(d/"cover.jpg",quality=93,subsampling=0)
    sheet=Image.new("RGB",(w*3,h*2))
    for j,item in enumerate(x):
        sheet.paste(png_frame(item),(w*(j%3),h*(j//3)))
    sheet.save(d/"sheet.jpg",quality=89)
    with wave.open(str(d/"preview.wav")) as audio:
        if audio.getframerate()!=48000 or audio.getnchannels()!=2 or audio.getnframes()!=rec["samples"]:
            raise ValueError(f"{d.name}: wrong sample clock")
        pcm=np.frombuffer(audio.readframes(audio.getnframes()),dtype="<i2").astype("f4")/32768.
    controls=[x["scene"]["controls"] for x in shots]
    row=dict(id=d.name,samples=rec["samples"],frames=rec["frames"],tempo=rec["bpm"],duration=round(rec["samples"]/48000,3),
             pick=pick,visible=sum(bool(r) for r in controls),objects=[x["scene"]["primitives"] for x in shots],
             change=round(float(change.mean()),2),still=int((change<0.7).sum()),contrast=round(float(contrast.min()),1),
             peak=round(float(np.max(np.abs(pcm))),4),db=round(float(10*np.log10(1.e-10+(pcm**2).mean())),1),
             clips=int((np.abs(pcm)>=.99995).sum()),backend=shots[0]["render"],
             picture=hashlib.sha256(x.tobytes()).hexdigest(),wave=hashlib.sha256(pcm.tobytes()).hexdigest())
    row["flags"]=[k for k,v in dict(offscreen=row["visible"]<5,quiet=row["db"]<-29,clipped=row["clips"]>0,
                    flat=row["contrast"]<12,frozen=row["still"]>1,lowMotion=row["change"]<2.).items() if v]
    (d/"scan.json").write_text(json.dumps(row,indent=2),encoding="utf-8")
    print(d.name," ".join(row["flags"]),row["db"],row["change"]) if row["flags"] else None
    return row

def run(root,research,briefs,review):
    plans={r["style"]:r for r in csv.DictReader(briefs.open(encoding="utf-8-sig"),delimiter="\t")}
    review.mkdir(parents=True,exist_ok=True)
    data=[]
    cards=sorted(p for p in root.iterdir() if (p/"receipt.json").is_file())
    for d in cards:
        row=proof(d)
        data.append(row)
    for k in ("picture","wave"):
        if len(set(r[k] for r in data if r["id"].startswith("S")))!=sum(r["id"].startswith("S") for r in data):
            raise ValueError("identical proofs "+k)
    (review/"scan.json").write_text(json.dumps(data,indent=2),encoding="utf-8")
    def label(draw,xy,s,size,color="white"):
        try:font=ImageFont.truetype("arial.ttf",size)
        except OSError:font=ImageFont.load_default()
        draw.text(xy,s,fill=color,font=font)
    # Reference rows are evidence only. They are never used as texture data.
    for page in range(0,len(cards),8):
        chunk=cards[page:page+8]
        board=Image.new("RGB",(1512,len(chunk)*245),"#11161b")
        draw=ImageDraw.Draw(board)
        for i,d in enumerate(chunk):
            row=data[page+i]
            y=i*245
            if d.name in plans:
                style=read(research/"studio-search"/"packs"/(d.name+".json"))
                rel=next(s for s in style["media"] if s.startswith("studio-content/frames/"))
                src=(research/rel).resolve()
                if not src.is_relative_to(research.resolve()):raise ValueError("bad reference")
                ref=Image.open(src).convert("RGB")
                ref.thumbnail((1480,83))
                board.paste(ref,(12,y+27))
                label(draw,(12,y+3),d.name+"    "+style["title"]+"     |    "+plans[d.name]["prop"][:80],17)
            else:label(draw,(12,y+3),d.name,16)
            label(draw,(1190,y+3),str(row["tempo"])+" BPM   "+str(row["db"])+" dB    "+",".join(row["flags"]),15,"#5bebbc")
            sheet=Image.open(d/"sheet.jpg")
            for j in range(6):
                a=(j%3)*480
                b=j//3*270
                im=sheet.crop((a,b,a+480,b+270)).resize((246,135),Image.Resampling.LANCZOS)
                board.paste(im,(12+248*j,y+109))
        board.save(review/("pair%02d.jpg"%(page//8+1)),quality=91)
    for page in range(0,len(cards),36):
        chunk=cards[page:page+36]
        board=Image.new("RGB",(6*302,math.ceil(len(chunk)/6)*197),"#11151c")
        for i,d in enumerate(chunk):
            x=i%6*302;y=i//6*197
            board.paste(Image.open(d/"cover.jpg").resize((300,169),Image.Resampling.LANCZOS),(x,y))
            label(ImageDraw.Draw(board),(x+3,y+171),d.name+"   "+str(data[page+i]["tempo"])+" bpm",15,"#c0d8d6")
        board.save(review/("gallery%d.jpg"%(page//36+1)),quality=92)
    print("scanned",len(data),"unique",len(set(d["picture"] for d in data)),"visuals",
          len(set(d["wave"] for d in data)),"scores",sorted(set(d["backend"] for d in data)))
if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("studies",type=Path)
    cli.add_argument("research",type=Path)
    cli.add_argument("review",type=Path)
    cli.add_argument("--briefs",type=Path,default=Path(__file__).with_name("presets")/"venues"/"briefs.tsv")
    a=cli.parse_args()
    run(a.studies,a.research,a.briefs,a.review)
