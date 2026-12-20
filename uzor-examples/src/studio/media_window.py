"""Studio's bounded input adapter, native edit bridge and source-aligned sample bank."""
from pathlib import Path
import sys
import json
import wave
import hashlib

RATE = 48000
TRACKS = ("drums","bass","chords","lead","fx")


def youtube(source, start, end, work, run):
    # No account state. Build a canonical input from the validated identifier.
    # A provider failure never turns into a reconstructed or synthetic window.
    target = work / "window.mp4"
    source.update(access="requested_window")
    first = float(start)
    last = float(end)
    run([sys.executable,"-B","-P","-m","yt_dlp","--ignore-config","--no-playlist",
         "--no-cache-dir","--js-runtimes","node","--no-progress","--quiet","--no-warnings",
         "--socket-timeout","12","--retries","1","--fragment-retries","1","--no-part",
         "--no-overwrites","--download-sections",f"*{first:.9f}-{last:.9f}",
         "--force-keyframes-at-cuts","-f",
         "bv[ext=mp4][vcodec^=avc][protocol=https][height<=720]+ba[ext=m4a][protocol=https]/b[ext=mp4][height<=720]",
         "--merge-output-format","mp4","--output",str(work / "window.%(ext)s"),
         "https://www.youtube.com/watch?v="+source["id"]],timeout=150)
    if not target.is_file() or not 0 < target.stat().st_size <= 64*1024**2:
        raise ValueError("no bounded media response")
    source.update(access="public_window", bytes=target.stat().st_size,
                  sha256=hashlib.sha256(target.read_bytes()).hexdigest(),
                  clock_note="PTS of the requested section, mapped to source seconds by its requested offset")
    return target


def write_json(path, data):
    path.write_text(json.dumps(data,ensure_ascii=False,allow_nan=False,separators=(",",":")),encoding="utf-8")


def slices(root, pcm, origin, attacks, score):
    # Slice the decoded mix once. This preserves a lossless join even for a
    # silence before the first onset. Store the same indices for all stems.
    import numpy as np
    marks = [0]
    for at in sorted({h["sample"]-origin for h in attacks}):
        if at-marks[-1] >= 1680 and len(pcm)-at>=960 and len(marks)<512:
            marks.append(at)
    speech=score.get("review",{}).get("mode")=="speech"
    if len(marks)==1 and not speech:
        marks.extend(t["sample"] for t in score["transcription"]["steps"][::4]
                     if 0<t["sample"]<len(pcm)-960)
    folder=root / "Samples"
    folder.mkdir()
    lanes = {}
    if speech:
        lanes["source"]=pcm.astype("<f4")/32768.
    for key in (() if speech else TRACKS):
        content = (root / "Project" / (key+".wav")).read_bytes()
        if content[20:24]!=b"\x03\0\x02\0" or content[36:40]!=b"data":
            raise ValueError("unexpected native stem format")
        lanes[key] = np.frombuffer(content, dtype="<f4", offset=44).reshape((-1,2))
    peak=float(np.abs(pcm.astype(np.float32)/32768-sum(v[:len(pcm)] for v in lanes.values())).max())
    items = []
    digest=hashlib.sha256()
    for i,(a,b) in enumerate(zip(marks,marks[1:]+[len(pcm)])):
        raw=pcm[a:b].tobytes()
        digest.update(raw)
        name=f"cut-{i:03}.wav"
        with wave.open(str(folder / name),"wb") as w:
            w.setparams((2,2,RATE,0,"NONE","NONE"))
            w.writeframes(raw)
        power=[round(float(np.sqrt(np.mean(track[a:b]**2))),6) for track in lanes.values()]
        items.append(dict(file=name,samples=[a,b],source_samples=[origin+a,origin+b],frame=a//1600,
                          rms=power,lane=list(lanes)[int(np.argmax(power))],sha256=hashlib.sha256(raw).hexdigest()))
    if digest.digest()!=hashlib.sha256(pcm.tobytes()).digest():
        raise ValueError("non-contiguous sample export")
    write_json(folder / "index.json",dict(rate=RATE,source_origin_sample=origin,
               lanes=list(lanes),items=items,mix_sha256=digest.hexdigest(),max_stem_sum_error=peak))
    return items,peak


def project(root, segment, report, frames, args, origin, run):
    from PIL import Image
    first,pcm=segment
    path = root / "Project"
    speech=report.get("mode")=="speech"
    cues=report["text"].get("cues",[])
    if speech or report["audio"].get("status")!="available":
        from speech import prepare
        score=prepare(root,pcm,report["audio"].get("status")=="available")
        attacks=[{"sample":round(c[t]*RATE)} for c in cues for t in ("start_s","end_s")]
    else:
        score=json.loads((path / "score.json").read_bytes())
        attacks=report["audio"].get("attacks",[])
    # All local edit positions are relative to the first actual audio sample.
    # Reject discontinuities rather than closing genuine source gaps.
    if len(report["video"].get("coverage",[]))>1:
        raise ValueError("choose a continuous picture interval for an editable film")
    has_audio=report["audio"].get("status")=="available"
    items,peak=slices(root,pcm,first,attacks,score) if has_audio else ([],None)
    rows=[]
    nframes=(len(pcm)+1599)//1600
    bounds=[]
    if frames:
        pictures=root / "Frames"
        pictures.mkdir()
        for i,(t,stop,pts,im) in enumerate(frames):
            name=f"{i:04}.jpg"
            Image.fromarray(im).save(pictures/name,quality=92)
            sample=round(t*RATE)-first
            rows.append(dict(file=name,pts=pts,source_s=round(float(t),9),sample=sample,
                             frame=max(0,sample//1600),end_s=round(float(stop),9)))
        write_json(pictures / "index.json",dict(time_base=report["video"]["time_base"],images=rows))
        start=first/RATE-float(origin)
        full=len(pcm)//1600
        if start<-.001 or full<1:
            raise ValueError("no complete project frame")
        video=path / "source.rgba"
        run(["ffmpeg","-v","error","-nostdin","-n","-threads","2","-filter_threads","2",
             "-ss",f"{max(start,0):.9f}",*args,"-map",f'0:{report["video"]["stream"]}',
             "-vf","fps=30:start_time=0,scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:(ow-iw)/2:(oh-ih)/2",
             "-frames:v",str(full),"-pix_fmt","rgba","-f","rawvideo",str(video)],timeout=120)
        nframes,rem=divmod(video.stat().st_size,640*360*4)
        if not nframes or rem:raise ValueError("missing or incomplete picture proxy")
        # A cutaway may last only one project frame. Preserve separate cuts
        # on adjacent frames. Keep classified flash pairs in the scan only.
        bounds=[0]
        for change in report["video"]["candidates"]:
            cut=(round(change["source_s"]*RATE)-first+800)//1600
            if (change["kind"]=="change" and bounds[-1]<cut<nframes and
                    len(bounds)<48):
                bounds.append(cut)
        bounds.append(nframes)
        clips=[dict(id=f"shot{i:03}",source="source",track=0,span=[a,b],range=[a,b-1],
                    keys=[[0,960,540,1920,1]]) for i,(a,b) in enumerate(zip(bounds,bounds[1:]))]
        score["film"]=dict(paper="#0b0c11",sources=dict(source=dict(width=640,height=360,frames=nframes)),clips=clips)
    # Compact source indices survive an ordinary project save. Raw data and
    # full history stay in the review packet instead of bloating each edit.
    motion={}
    if (root/"changes.json").is_file():
        for event in json.loads((root/"changes.json").read_bytes())["stack"]:
            frame=(round(event["source_s"]*RATE)-first)//1600
            if frame<0 or frame>=nframes:continue
            if frame not in motion or event["mean"]>motion[frame]["mean"]:
                motion[frame]=dict(mean=event["mean"],area=event["area"],bbox=event["bounds"],
                                   pts=event["pts"],heat=bytes(event["heat"]).hex())
    score["review"]=dict(mode=report.get("mode","music"),origin=first,rate=RATE,frames=nframes,bounds=bounds,
        audio=has_audio,sourceFrames=len(rows),grid=[24,14],motion=[motion.get(i) for i in range(nframes)],
        samples=[dict(samples=x["samples"],lane=x["lane"],rms=x["rms"]) for x in items],
        changes=[dict(frame=(round(x["source_s"]*RATE)-first+800)//1600,score=x["score"],kind=x["kind"])
                 for x in report["video"].get("candidates",[])],
        captions=[{k:v for k,v in c.items() if k in ("start_s","end_s","text")} for c in report["text"].get("cues",[])[:500]])
    score["desk"]["start"]="desk/media"
    if len(json.dumps(score,ensure_ascii=False).encode())>8*1024**2:
        raise ValueError("analysis exceeds project capacity")
    write_json(path / "score.json",score)
    return dict(status="available",directory="Project",source_origin_sample=first,channels=(["source"] if speech else score["transcription"].get("evidence",{}).get("channels",TRACKS)) if has_audio else [],
                stems=("original programme" if speech else "estimated additive bands, not isolated studio recordings") if has_audio else "silent editing clock",max_stem_sum_error=peak,
                mix="mix.wav" if has_audio else None,sequence="Project/sequence.mid" if (path/"sequence.mid").is_file() else None,
                samples="Samples/index.json" if has_audio else None,count=len(items),
                frames="Frames/index.json" if rows else None,source_frames=len(rows),project_frames=nframes,
                clip_boundaries=bounds)
