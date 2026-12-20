"""Time-indexed source evidence. All intervals are half-open in source seconds."""
import json
import math
import re
from collections import Counter
from difflib import SequenceMatcher

RATE = 48000
HOP = 1600
MAX_EVENTS = 1024


def write(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, allow_nan=False, indent=2), encoding="utf-8")


def rows(path, start, end):
    """External records are data only. Keep the reporter and provenance explicit."""
    if not path:
        return []
    if path.stat().st_size > 4*1024*1024:
        raise ValueError("event file exceeds 4 MiB")
    obj = json.loads(path.read_bytes())
    if not isinstance(obj, list) or len(obj) > 10000:
        raise ValueError("expected an event array with at most 10000 rows")
    result, known = [], set()
    for row in obj:
        if not isinstance(row, dict) or row.get("kind") not in ("chat","donation","subscription","speech","speaker"):
            raise ValueError("expected chat, donation, subscription, speech or speaker")
        kind = row["kind"]
        a, b = row.get("source_s"), row.get("end_s")
        if type(a) not in (float,int) or not math.isfinite(a) or not 0 <= a <= 1e9:
            raise ValueError("invalid event timestamp")
        if b is None and kind in ("speaker","speech"):
            raise ValueError("speech labels require an interval")
        if b is None:
            b = a + .001
        if type(b) not in (float,int) or not math.isfinite(b) or not a < b <= 1e9+1:
            raise ValueError("invalid end of event")
        if a >= end or b <= start:
            continue
        def field(k, limit=120):
            s = row.get(k, "")
            if not isinstance(s,str) or len(s)>limit:
                raise ValueError("invalid event field "+k)
            return " ".join(s.split())
        author, text = field("author"), field("text", 1000)
        origin = field("origin") or "supplied"
        if origin not in ("supplied","platform","reviewed","test"):
            raise ValueError("unknown event origin")
        item = dict(kind=kind, source_s=a, end_s=b, author=author, text=text,
                    origin=origin, timing=field("timing") or "supplied")
        if kind=="speaker" and not author or kind in ("chat","speech") and not text:
            raise ValueError("empty event")
        if kind=="subscription":
            item["subscription"]=field("subscription") or "membership"
            for k in ("months","count"):
                if k in row:
                    if type(row[k])!=int or not 1<=row[k]<=100000:raise ValueError("invalid subscription duration or count")
                    item[k]=row[k]
        if kind=="donation":
            amount = field("amount",32)
            currency = field("currency",12)
            if not re.fullmatch(r"[0-9]{1,14}([.][0-9]{1,6})?",amount) or not currency:
                raise ValueError("donations require a decimal string and currency")
            item.update(amount=amount,currency=currency)
        key = (kind,field("platform"),field("id"))
        if key[2]:
            if key in known:
                continue
            known.add(key)
            item.update(platform=key[1], externalId=key[2])
        result.append(item)
    return result


def read_lines(images, model):
    """CTC line recognizer with an embedded dictionary. CPU, local files only."""
    import numpy as np
    import onnxruntime as ort
    from PIL import Image
    if not model or not model.is_file():
        raise ValueError("provide a local OCR recognizer")
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 2
    opts.inter_op_num_threads = 1
    try:
        net = ort.InferenceSession(str(model), opts, providers=["CPUExecutionProvider"])
        alphabet = [""] + net.get_modelmeta().custom_metadata_map["character"].splitlines() + [" "]
        for offset in range(0,len(images),16):
            batch = images[offset:offset+16]
            w = min(1152,round(batch[0].shape[1]*48/batch[0].shape[0]))
            data = np.zeros((len(batch),3,48,32*((w+31)//32)),np.float32)
            for i,image in enumerate(batch):
                scaled = Image.fromarray(image).resize((w,48),Image.Resampling.BICUBIC)
                data[i,:,:,:w] = np.asarray(scaled)[:,:,::-1].transpose(2,0,1)/127.5-1
            for line in net.run(None,{net.get_inputs()[0].name:data})[0]:
                ids = line.argmax(1)
                keep = (ids!=0) & (ids!=np.roll(ids,1))
                keep[0] = ids[0]!=0
                text = "".join(alphabet[j] for j in ids[keep])
                conf = float(line.max(1)[keep].mean()) if keep.any() else 0.
                yield " ".join(text.split())[:300], round(conf,3)
    except Exception as exc:
        raise ValueError("local OCR recognizer or alphabet failed") from exc


def parse_line(kind, line):
    if kind=="chat":
        match = re.match(r"^[^\w]?([\w.-]{2,36})\s*[:：]\s*(.+)$", line)
        if match:
            return dict(author=match[1], text=match[2])
    elif (sub:=re.fullmatch(r"([\w.-]{2,36})\s+(?:just\s+)?(resubscribed|subscribed|renewed|подписался|подписалась)(?:\s+for\s+([1-9]\d{0,2})\s+months?)?[!. ]*",line,re.I)):
        item=dict(kind="subscription",author=sub[1],text=line,
                  subscription="renewal" if sub[2].lower() in ("resubscribed","renewed") else "membership")
        if sub[3]:item["months"]=int(sub[3])
        return item
    elif re.search(r"\b(donated|tipped|sent|пожертвовал[аи]?|донат)\b",line,re.I):
        match = re.search(r"([$€₽£])\s*(\d+(?:[.,]\d+)?)|(\d+(?:[.,]\d+)?)\s*(USD|EUR|RUB|KICKS|руб|[$€₽£])",line,re.I)
        if match:
            return dict(author="",text=line,amount=(match[2] or match[3]).replace(",","."),
                        currency=match[1] or match[4])
    return None


def overlay(out, opts, report, args, origin, run, kind):
    from PIL import Image
    import numpy as np
    import hashlib
    project, video = report["project"],report["video"]
    box = opts.chat_box if kind=="chat" else opts.alert_box
    lines = opts.chat_rows if kind=="chat" else opts.alert_rows
    if not box:
        return dict(status="not_requested"), []
    if not args or project["status"]!="available" or video["status"]!="available":
        return dict(status="unavailable"), []
    from face_capture import region
    x,y,w,h = region(box)
    track = next(v for v in report["source"]["streams"] if v["index"]==video["stream"])
    width,height = int(track["width"]),int(track["height"])
    left,top = round(x*width),round(y*height)
    iw,ih = min(round(w*width),width-left),min(round(h*height),height-top)
    if not 1<=lines<=12 or iw<24 or ih<lines*8 or iw>1280 or ih>640:
        raise ValueError("check OCR crop and row count")
    first = project["source_origin_sample"]
    start = max(0.,first/RATE-float(origin))
    count = (project["project_frames"]+2)//3
    if iw*ih*3*count > 160*1024**2:
        raise ValueError("shorten the OCR window or narrow the crop")
    vf = f"fps=30:start_time=0,select=not(mod(n\\,3)),crop={iw}:{ih}:{left}:{top}:exact=1"
    raw,_ = run(["ffmpeg","-v","error","-nostdin","-threads","2","-filter_threads","1","-ss",f"{start:.9f}",
        *args,"-map",f'0:{video["stream"]}',"-vf",vf,"-fps_mode","passthrough","-frames:v",str(count),
        "-pix_fmt","rgb24","-f","rawvideo","pipe:1"],timeout=120)
    if len(raw)!=iw*ih*3*count:
        raise ValueError("unaligned overlay frames")
    images = np.frombuffer(raw,np.uint8).reshape((count,ih,iw,3))
    folder = out / ("Chat" if kind=="chat" else "Alerts")
    folder.mkdir()
    # Follow the same pixels as a line scrolls. A persistent line has one
    # first-visible time. Repeated messages coexisting on screen stay distinct.
    bands = np.rint(np.linspace(0,ih,lines+1)).astype(int)
    crops, tracks, previous = [], [], []
    for frame,screen in enumerate(images):
        current, unused = [], set(range(len(previous)))
        for j in range(lines):
            a,b = bands[j:j+2]
            margin = (b-a)//12
            crop = screen[a+margin:b-margin]
            if crop.std()<4:
                continue
            probe = np.asarray(Image.fromarray(crop).resize((96,12)),dtype=np.int16)
            distances = [(float(np.abs(probe-previous[k][0]).mean()), k) for k in unused]
            diff, ix = min(distances,default=(1000,None))
            if diff<5.0:
                unused.remove(ix)
                key = previous[ix][1]
                tracks[key]["end_s"] = min((first+project["project_frames"]*HOP)/RATE,first/RATE+(frame+1)*.1)
            else:
                key = len(tracks)
                crops.append(crop)
                tracks.append(dict(source_s=first/RATE+frame*.1,
                    end_s=min((first+project["project_frames"]*HOP)/RATE,first/RATE+(frame+1)*.1),
                    row=j, index=frame, frame=frame*3))
            current.append((probe,key))
        previous = current
    result = []
    for tr,(line,quality) in zip(tracks,read_lines(crops,opts.ocr_model)):
        tr.update(raw=line,score=quality)
        item = parse_line(kind,line)
        if not item or quality<.62:
            continue
        k = tr["index"]
        proof = folder/f"{k:03}.png"
        if not proof.exists():
            Image.fromarray(images[k]).save(proof)
        result.append(dict(tr,kind=item.pop("kind",kind),**item,origin="ocr",timing="already_visible" if not k else "first_visible",
                           review="pending",proof=proof.relative_to(out).as_posix()))
    write(folder/"lines.json",tracks)
    return dict(status="observed",crop=[left,top,iw,ih],rows=lines,frames=count,
                clock="10 Hz on project clock",candidates=len(result),lines=folder.name+"/lines.json",
                model=hashlib.sha256(opts.ocr_model.read_bytes()).hexdigest()), result


def merge_overlay(items):
    def plain(s):
        return "".join(k for k in s.casefold() if k.isalnum())
    kept = []
    for row in items:
        match = None
        for other in reversed(kept):
            if other.get("kind")!=row.get("kind"):continue
            if (other["index"]==row["index"] or other["row"]<row["row"]
                    or (other.get("alsoVisible") and other["alsoVisible"][-1][0]==row["index"])):
                continue
            if row["source_s"]-other["end_s"]>.21:
                continue
            if SequenceMatcher(None,plain(other["raw"]),plain(row["raw"])).ratio()>=.80:
                match = other
                break
        if match is None:
            kept.append(row)
        else:
            match["end_s"] = max(match["end_s"],row["end_s"])
            match.setdefault("alsoVisible",[]).append([row["index"],row["row"]])
    return kept


def actor_near(capture, frame):
    """Report movement around a timestamp, never infer intent, addressee or emotion."""
    import base64
    import struct
    from statistics import median
    rows = capture.get("values",[])
    if not rows or not 0<=frame<len(rows):
        return None
    ids = {k:i for i,k in enumerate(capture["channels"])}
    def observed(a,b):
        return [(i,rows[i]) for i in range(max(a,0),min(len(rows),b)) if rows[i][ids["lock"]]>.5]
    before = observed(frame-12,frame)
    after = observed(frame,frame+30)
    note = dict(status="insufficient",before=len(before),after=len(after),
                frames=[max(0,frame-12),frame,min(frame+30,len(rows))])
    if len(before)<6 or len(after)<9:
        return note
    deltas = {}
    for key in ("yaw","pitch","roll","lookX","lookY","jaw","brow","smile","blinkL","blinkR"):
        if key not in ids:
            continue
        j = ids[key]
        base = median(r[j] for _,r in before)
        peak = max(after,key=lambda v:abs(v[1][j]-base))
        deltas[key] = dict(delta=round(peak[1][j]-base,4),frame=peak[0])
    note.update(status="observed",peakChange=deltas)
    body = capture.get("body",{}).get("rows",[])
    if body:
        series = [(i,struct.unpack("<289h",base64.b64decode(body[i]))) for i in range(note["frames"][0],note["frames"][2])]
        hands = {}
        for label,valid,offset in [("left",14,163),("right",83,226)]:
            data = [(i,[round(v/10000,4) for v in sample[offset:offset+3]]) for i,sample in series if sample[valid]>0]
            prev = [p for i,p in data if i<frame]
            post = [(i,p) for i,p in data if i>=frame]
            item = dict(before=len(prev),after=len(post))
            if len(prev)>=3 and len(post)>=3:
                ref = [median(c) for c in zip(*prev)]
                dist,i = max((math.dist(ref[:2],p[:2]),i) for i,p in post)
                item.update(wristDeltaXY=round(dist,4),frame=i)
            hands[label] = item
        note["hands"]=hands
        note["handSides"]="screen left and right"
    return note


def cue_owner(speakers, start, end):
    covering = {v["author"] for v in speakers if v["source_s"]<=start and end<=v["end_s"]}
    if len(covering)!=1:
        return None
    name = next(iter(covering))
    if any(v["author"]!=name and v["source_s"]<end and start<v["end_s"] for v in speakers):
        return None
    return name


def associate(events):
    """Match spoken wording to the visible alert, then find a later different voice.

    Timing alone cannot establish that the next speaker answered the donor.
    """
    speech=[x for x in events if x["kind"]=="speech" and "cue" in x]
    clean=lambda s:"".join(c for c in s.casefold() if c.isalnum())
    for tip in (x for x in events if x["kind"]=="donation"):
        target=clean(tip.get("text",""))
        if len(target)<10:continue
        groups={}
        for line in speech:
            key=line.get("voice")
            if not key or not key.startswith("speaker_"):continue
            for w in line.get("words",[]):
                if tip["source_s"]-1<=w["start_s"]<tip["source_s"]+25:
                    groups.setdefault(key,[]).append((w,line["cue"]))
        best=None
        for voice,words in groups.items():
            spans=[clean(w["text"]) for w,_ in words]
            indices=[i for i,chunk in enumerate(spans) for _ in chunk]
            blocks=SequenceMatcher(None,target,"".join(spans),autojunk=False).get_matching_blocks()
            matches=[p for p in blocks if p.size>=5]
            coverage=sum(p.size for p in matches)/len(target)
            if coverage<.32 or max((p.size for p in matches),default=0)<9:continue
            if best and best["matchedFraction"]>=coverage:continue
            first=indices[matches[0].b]
            last=indices[matches[-1].b+matches[-1].size-1]
            best=dict(voice=voice,matchedFraction=round(coverage,3),
                      start_s=words[first][0]["start_s"],end_s=words[last][0]["end_s"],
                      cues=sorted({c for _,c in words[first:last+1]}))
        if not best:continue
        tip["readAlong"]=best
        for line in speech:
            if line["cue"] in best["cues"]:line["matchesAlert"]=tip["source_s"]
            key=line.get("voice","")
            if (not key.startswith("speaker_") or key==best["voice"] or
                    not best["end_s"]-.2<=line["source_s"]<=best["end_s"]+3.5):continue
            if "responseCandidate" not in tip:
                tip["responseCandidate"]=dict(voice=key,cue=line["cue"],source_s=line["source_s"],
                    frame=line["frame"],text=line["text"],delay_s=round(line["source_s"]-best["end_s"],4),
                    basis="nearby different voice after a text match",causality="unknown")


def index_events(out, opts, report, args, origin, run):
    project = report["project"]
    start, end = report["window"]["start_s"],report["window"]["end_s"]
    path = out/"Project"/"score.json"
    score = json.loads(path.read_bytes()) if project["status"]=="available" else {}
    first = project.get("source_origin_sample",round(start*RATE))
    capture = score.get("avatar",{}).get("capture",{})
    supplied = rows(opts.events,start,end)
    speakers = [x for x in supplied if x["kind"]=="speaker"]
    events = [x for x in supplied if x["kind"]!="speaker"]
    from inspect_chat import connect, tips
    meta = {}
    try:
        log,meta["platform"]=connect(opts,report,out)
        events.extend(log)
        if meta["platform"]["status"] in ("partial","error"):
            report["issues"].append("platform chat coverage incomplete")
    except (ValueError,OSError,KeyError) as exc:
        meta["platform"]=dict(status="error",error=type(exc).__name__)
        report["issues"].append("platform chat failed")
    try:
        cards,meta["tips"]=tips(out,opts,report,args,origin,run)
        events.extend(cards)
    except (ValueError,OSError,KeyError,ImportError) as exc:
        meta["tips"]=dict(status="error",error=type(exc).__name__)
        report["issues"].append("contribution overlay failed")
    for kind in ("chat","donation"):
        try:
            meta[kind], found = overlay(out,opts,report,args,origin,run,kind)
        except (ValueError,ImportError,OSError,KeyError) as err:
            meta[kind] = dict(status="error",error=type(err).__name__)
            report["issues"].append(kind+" overlay failed")
            continue
        # Human corrections cite a specific OCR line. Never collapse two
        # different people with the same text into a single event.
        by_id = {x.get("externalId"):x for x in supplied if x["kind"]==kind and x["origin"]=="reviewed"}
        for row in merge_overlay(found):
            match = by_id.get(f'{kind}-{row["index"]}-{row["row"]}') if row["kind"]==kind else None
            if match:
                match.update(proof=row["proof"],raw=row["raw"],score=row["score"],end_s=max(match["end_s"],row["end_s"]))
            else:
                if kind=="chat":
                    # Preserve both clocks for a matching platform and overlay line.
                    norm=lambda s:"".join(c for c in s.casefold() if c.isalnum())
                    candidates=[item for item in events if item["origin"]=="platform" and item["kind"]=="chat"
                                and not item.get("screen") and abs(item["source_s"]-row["source_s"])<7 and
                                norm(item["author"])==norm(row["author"]) and
                                SequenceMatcher(None,norm(item["text"]),norm(row["text"])).ratio()>=.8]
                    if len(candidates)==1:
                        candidates[0]["screen"]={k:row[k] for k in ("proof","raw","source_s","end_s","score")}
                        continue
                events.append(row)
    for i,c in enumerate(report["text"]["cues"]):
        a,b = c["start_s"],c["end_s"]
        speaker = c.get("speaker") or cue_owner(speakers,a,b)
        event = dict(kind="speech",source_s=a,end_s=b,author=speaker,text=c["text"][:1000],cue=i,
                     speakerSource="caption" if c.get("speaker") else "supplied" if speaker else "unknown",
                     origin=report["text"].get("engine") or report["text"].get("origin","caption"))
        if c.get("voice"):
            event["voice"]=c["voice"]
            if not speaker and c["voice"].startswith("speaker_"):
                event.update(author=c["voice"],speakerSource="diarization")
        words = c.get("words",[])
        if words:
            event["words"]=words
        events.append(event)
    events.sort(key=lambda e:e["source_s"])
    total = len(events)
    events = events[:MAX_EVENTS]
    speech = [row for row in events if row["kind"]=="speech"]
    for i,ev in enumerate(events):
        sample = round(ev["source_s"]*RATE)
        ev.update(id=i,sourceSample=sample,frame=max(0,(sample-first)//HOP))
        ev["timecode"] = f'{sample//(3600*RATE):02}:{sample//(60*RATE)%60:02}:{sample//RATE%60:02}.{sample%RATE//48:03}'
        if ev["kind"] in ("chat","donation","subscription"):
            ev["speechNearby"] = [s.get("cue") for s in speech if "cue" in s and s["end_s"]>ev["source_s"] and s["source_s"]<ev["source_s"]+1.][:4]
        if capture:
            ev["movement"] = actor_near(capture,ev["frame"])
    associate(events)
    if capture and report.get("acoustics",{}).get("status")=="available":
        from inspect_delivery import camera_evidence
        camera_evidence(report["acoustics"],capture)
        detail=json.loads((out/"audio-index.json").read_bytes())
        for key in ("turns","tracks"):detail[key]=report["acoustics"][key]
        write(out/"audio-index.json",detail)
    header = dict(schema="uzor.studio.events.v1",originSample=first,rate=RATE,hop=HOP,
                  clock="source seconds [start,end), project frame relative to originSample",
                  counts=dict(Counter(x["kind"] for x in events)),truncated=total>len(events),
                  observedMotion="normalized channels, 400 ms before and up to 1 s after, no causal attribution",
                  overlays=meta,supplied=dict(Counter(x["kind"] for x in supplied)),
                  withheldSpeech=len(report["text"].get("withheld",[])),
                  camera=report["face"].get("status"),text=report["text"].get("status"))
    write(out/"events.json",dict(header,items=events))
    if score:
        score["review"].update(eventIndex=header,events=events)
        for key in ("acoustics","scene"):
            if report.get(key,{}).get("status")=="available":
                score["review"][key]=report[key]
        if len(json.dumps(score,ensure_ascii=False).encode())>8*1024**2:
            raise ValueError("event index exceeds project limit, shorten window")
        path.write_text(json.dumps(score,ensure_ascii=False,allow_nan=False),encoding="utf-8")
    return dict(status="available" if events else "no_events",file="events.json",**header)
