"""Sample a virtual camera at the same presentation times as the editor.

Only the compact performance enters the score. The source crop, per-frame
detector observations and calibration evidence stay in the local review.
"""
import json
from pathlib import Path
import math
import hashlib

RATE = 48000
HOP = 1600
SIDE = 320
# Screen left first. Indices correspond to the standard 478 point mesh.
LINES = [
    [10,109,67,103,54,127,234,93,132,58,172,150,149,152,378,379,397,288,361,323,454,356,284,332,297,338,10],
    [70,63,105,66,107],[336,296,334,293,300],
    [33,160,159,158,133,153,145,144,33],[362,385,386,387,263,373,374,380,362],
    [168,6,197,195,5,4,1,2], [98,97,2,326,327],
    [61,37,0,267,291,314,17,84,61],[78,82,13,312,308,317,14,87,78],
    [469,470,471,472,469],[474,475,476,477,474]
]


def region(text):
    try:
        x,y,w,h = map(float, text.split(","))
    except ValueError:
        raise ValueError("use --face-box x,y,width,height in normalized video coordinates") from None
    if not (0 <= x < x+w <= 1 and 0 <= y < y+h <= 1 and min(w,h) >= .02):
        raise ValueError("face crop outside picture or too small")
    return x,y,w,h


def camera_boxes(report,text):
    """Map an inset on the padded review frame to a crop on the original video."""
    stream=next(s for s in report["source"]["streams"] if s["index"]==report["video"]["stream"])
    w,h=stream["width"],stream["height"]
    rotation=next((float(v["rotation"]) for v in stream.get("side_data_list",[]) if "rotation" in v),0)
    if round(rotation/90)%2:w,h=h,w
    scale=min(640/w,360/h)
    a,b=w*scale/640,h*scale/360
    left,top=(1-a)/2,(1-b)/2
    if text=="auto":
        x,y,c,d=report["scene"]["cameraCandidate"]["box"]
        x0,y0=max(0.,(x-left)/a),max(0.,(y-top)/b)
        x1,y1=min(1.,(x+c-left)/a),min(1.,(y+d-top)/b)
        text=",".join(map(str,(x0,y0,x1-x0,y1-y0)))
    x,y,c,d=box=region(text)
    return box,(left+x*a,top+y*b,c*a,d*b)


def decode(args, index, start, count, box, run):
    if not 1 <= count <= 900:
        raise ValueError("face capture expects 1 to 900 frames")
    x,y,w,h = box
    crop = f"crop=iw*{w}:ih*{h}:iw*{x}:ih*{y}:exact=1"
    scale = f"scale={SIDE}:{SIDE}:force_original_aspect_ratio=decrease,pad={SIDE}:{SIDE}:(ow-iw)/2:(oh-ih)/2"
    raw,_ = run(["ffmpeg","-v","error","-nostdin","-threads","2","-filter_threads","1",
                 "-ss",f"{start:.9f}",*args,"-map",f"0:{index}","-vf",f"fps=30:start_time=0,{crop},{scale}",
                 "-frames:v",str(count),"-pix_fmt","rgb24","-f","rawvideo","pipe:1"],timeout=120)
    import numpy as np
    if len(raw) != count*SIDE*SIDE*3:
        raise ValueError("virtual camera and project frame counts disagree")
    return np.frombuffer(raw,np.uint8).reshape((count,SIDE,SIDE,3))


def observe(model, images):
    import numpy as np
    import mediapipe as mp
    if not model.is_file() or model.stat().st_size>64<<20:
        raise ValueError("expected local Face Landmarker .task model")
    vision=mp.tasks.vision
    opts=vision.FaceLandmarkerOptions(base_options=mp.tasks.BaseOptions(model_asset_buffer=model.read_bytes()),
        running_mode=vision.RunningMode.VIDEO, num_faces=1, min_face_detection_confidence=.48,
        min_face_presence_confidence=.52, min_tracking_confidence=.51,
        output_face_blendshapes=True, output_facial_transformation_matrixes=True)
    records=[]
    points=np.zeros((len(images),478,3),dtype="<f4")
    with vision.FaceLandmarker.create_from_options(opts) as detector:
        for i,pixels in enumerate(images):
            frame=mp.Image(image_format=mp.ImageFormat.SRGB,data=pixels)
            result=detector.detect_for_video(frame,round(i*1000/30))
            if not (result.face_landmarks and result.face_blendshapes and result.facial_transformation_matrixes):
                records.append(None)
                continue
            mesh=np.array([(p.x,p.y,p.z) for p in result.face_landmarks[0]])
            weights={w.category_name:round(float(w.score),6) for w in result.face_blendshapes[0]}
            matrix=np.asarray(result.facial_transformation_matrixes[0],dtype=np.float64)
            if (mesh.shape!=(478,3) or matrix.shape!=(4,4) or not np.isfinite(matrix).all() or
                    not np.isfinite(mesh).all() or not all(math.isfinite(x) for x in weights.values())):
                records.append(None)
                continue
            points[i]=mesh
            records.append(dict(matrix=matrix.round(6).tolist(),weights=weights))
    return points,records

CHANNELS=["lock","yaw","pitch","roll","lookX","lookY","smile","brow","blinkL","blinkR",
          "jaw","round","wide","browBias","smirk","squint","pan","rise","lean"]


def measure(row, mesh):
    import numpy as np
    # Invert the camera-aligned Rz(roll) Ry(yaw) Rx(-pitch) convention.
    m=np.asarray(row["matrix"])
    yaw=math.asin(float(np.clip(-m[2,0],-1.,1.)))
    pitch=math.atan2(-m[2,1],m[2,2])
    roll=math.atan2(m[1,0],m[0,0])
    w=row["weights"]
    mean=lambda k:(w[k+"Right"]+w[k+"Left"])*.5
    diff=lambda k:w[k+"Left"]-w[k+"Right"]
    # Eye-local displacement complements the classifier. Do not equate
    # either measurement with an absolute gaze target on the monitor.
    def iris(a,b,k):
        line=mesh[b,:2]-mesh[a,:2]
        return float(np.dot(mesh[k,:2]-mesh[a,:2],line)/max(1e-6,np.dot(line,line))-.5)
    gx=.5*(diff("eyeLookOut")-diff("eyeLookIn"))+1.6*(iris(33,133,468)+iris(362,263,473))
    gy=mean("eyeLookUp")-mean("eyeLookDown")
    def dist(a,b):
        return float(np.linalg.norm(mesh[a]-mesh[b]))
    aperture=dist(13,14)/max(.001,dist(78,308))
    brow=.6*w["browInnerUp"]+.75*mean("browOuterUp")-.46*mean("browDown")
    bias=diff("browOuterUp")-.5*diff("browDown")
    smile=mean("mouthSmile")-.7*mean("mouthFrown")
    jaw=w["jawOpen"]*1.12+aperture*.99
    ctr=(mesh[234]+mesh[454])*.5
    size=dist(10,152)
    return [1.,yaw,pitch,roll,gx,gy,smile,brow,w["eyeBlinkRight"],w["eyeBlinkLeft"],
            jaw,w["mouthPucker"]+w["mouthFunnel"],mean("mouthStretch")*2+.38*smile,
            bias,diff("mouthSmile"),mean("eyeSquint"),ctr[0],1.-ctr[1],size]


def convert(points,records):
    import numpy as np
    ok=np.array([r is not None for r in records])
    if not ok.any():
        raise ValueError("No visible face in selected region")
    raw=np.array([measure(r,p) if r else [0.]*len(CHANNELS) for p,r in zip(points,records)])
    neutral=np.median(raw[ok],axis=0)
    floor=np.quantile(raw[ok],.12,axis=0)
    v=raw.copy()
    # Partial recentering preserves the direction of a side-facing actor.
    v[:,1:4]=(raw[:,1:4]-neutral[1:4]*[.63,.69,.66])*[1.20,1.30,1.15]
    v[:,4:6]=(raw[:,4:6]-neutral[4:6]*.78)*[1.1,.86]
    v[:,6]=.13+1.48*raw[:,6]
    v[:,7]=.5+1.48*(raw[:,7]-neutral[7])
    v[:,8:10]=(raw[:,8:10]-np.minimum(.28,floor[8:10])-.065)*1.79
    v[:,10]=(raw[:,10]-.014)*1.28
    v[:,11:13]=raw[:,11:13]*[1.45,1.38]
    v[:,13:16]=(raw[:,13:16]-neutral[13:16])*[1.75,2.,1.8]
    v[:,16:18]=(raw[:,16:18]-neutral[16:18])*[3.0,2.1]
    v[:,18]=(raw[:,18]/max(.05,neutral[18])-1.)*1.65
    v[:,6:13]=v[:,6:13].clip(0,1)
    v=v.clip(-1,1)
    v[:,1:4]=v[:,1:4].clip([-.69,-.38,-.46],[.69,.38,.46])
    idle=np.zeros(len(CHANNELS))
    idle[6:8]=[.13,.5]
    last=idle.copy()
    gap=0
    values=[]
    for found,x in zip(ok,v):
        if not found:
            gap+=1
            if gap>3:
                last=last*.72+idle*.28
            last[0]=0
        else:
            gap=0
            if min(x[8:10])>.63:
                x[4:6]=last[4:6]
            # One-pole filter, faster on blinks and speech, slower on the
            # noisy iris centres. Large movements release their own damping.
            amount=np.array([1.,.61,.62,.65,.31,.32,.54,.48,.84,.84,.82,.67,.67,.41,.42,.45,.51,.51,.48])
            amount=np.minimum(1.,amount+np.abs(x-last)*.37)
            last+=amount*(x-last)
        values.append(last.round(5).tolist())
    return values,neutral.round(6).tolist()


def capture(out, opts, report, args, origin, segment, run):
    import numpy as np
    import base64
    from media_window import write_json
    from PIL import Image, ImageDraw
    folder=out/"Face"
    folder.mkdir()
    first,pcm=segment
    count=report["project"]["project_frames"]
    box,display_box=camera_boxes(report,opts.face_box)
    images=decode(args,report["video"]["stream"],max(0.,first/RATE-float(origin)),count,box,run)
    try:
        pts,raw=observe(opts.face_model,images)
    except (RuntimeError,AttributeError,TypeError) as err:
        raise ValueError("Face Landmarker failed. Check local model and Python runtime") from err
    values,neutral=convert(pts,raw)
    np.save(folder/"landmarks.npy",pts,allow_pickle=False)
    write_json(folder/"observations.json",dict(hop=HOP,rate=RATE,sourceSample=first,records=raw))
    ids=sorted({i for chain in LINES for i in chain})
    lines=[[ids.index(k) for k in chain] for chain in LINES]
    wire=np.rint(pts[:,ids,:2].clip(0,1)*1023).astype(np.int32).reshape(count,-1).tolist()
    motion=dict(rate=RATE,hop=HOP,channels=CHANNELS,values=values,lines=lines,mesh=wire,
                sourceSample=first,box=box,displayBox=display_box,neutral=neutral)
    if opts.face_profile:
        import eyelids
        if opts.face_profile.stat().st_size>65536:
            raise ValueError("eyelid profile too large")
        profile=json.loads(opts.face_profile.read_bytes())
        if not isinstance(profile,dict):
            raise ValueError("invalid eyelid calibration")
        motion["values"]=eyelids.apply(pts,values,profile)
        motion["profile"]=dict(schema=profile["schema"],coefficients=profile["coefficients"])
    body=None
    if opts.pose_model:
        import gesture_capture
        body=gesture_capture.attach(out,opts,images,motion)
    actor=dict(events=[],model=opts.face_actor,capture=motion)
    # Embed a mono dialogue preview. The review project always plays the
    # actual stereo input without layering another copy on top.
    mono=pcm[:count*HOP].astype(np.float32).mean(axis=1)
    taps=np.sinc(np.arange(-20,21)*.46)*np.hamming(41)
    half=np.convolve(mono,taps/taps.sum(),"full")[20:20+len(mono):2]
    actor["pcm24"]=base64.b64encode(np.rint(half).clip(-32768,32767).astype("<i2").tobytes()).decode("ascii")
    speaking=dict(version=1,fps=30,bpm=120,bars=(count+59)//60,master="linear",performance={},
                  durationSamples=count*HOP,avatar=actor,desk=dict(start="desk/avatar/performance" if body else "desk/avatar/tracking"))
    write_json(folder/"score.json",speaking)
    analysis=out/"Project"/"score.json"
    score=json.loads(analysis.read_bytes())
    # A mixed programme contains music and effects. Keep its stereo bands
    # as the only audible signal. Drive the lips from the camera, and keep
    # the complete mono preview in the standalone face score only.
    if score["review"].get("mode")=="mixed" or not score["review"].get("audio"):
        actor.pop("pcm24",None)
    score["avatar"]=actor
    if body:
        gesture_capture.camera_reel(out,score,images)
    if len(json.dumps(score).encode())>8*1024**2:
        raise ValueError("project too large for capture, shorten review interval")
    write_json(analysis,score)
    # A time-labelled strip at source resolution for comparison. Missing
    # frames are explicit and never mistaken for a measured pose.
    picks=np.linspace(0,count-1,min(count,15),dtype=int).tolist()
    sheet=Image.new("RGB",(5*208,((len(picks)+4)//5)*232),"#121725")
    draw=ImageDraw.Draw(sheet)
    for k,i in enumerate(picks):
        x,y=k%5*208,k//5*232
        sheet.paste(Image.fromarray(images[i]).resize((204,204)),(x,y))
        draw.text((x+4,y+209),f"F{i:03}    {(first+i*HOP)/RATE:.3f}s   {'LOCK' if raw[i] else 'LOST'}",fill="#a9f6dc")
    sheet.save(folder/"board.jpg",quality=95)
    return dict(status="available",body=body,actor=opts.face_actor, frames=count, detected=sum(bool(x) for x in raw),
                missing=[i for i,x in enumerate(raw) if x is None], source_sample=first,rate=RATE,
                hop=HOP,box=box,source="recorded camera", calibration="median and eyelid baseline per clip",
                model_sha256=hashlib.sha256(opts.face_model.read_bytes()).hexdigest(),
                channels=CHANNELS,board="Face/board.jpg",score="Face/score.json",
                landmarks="Face/landmarks.npy",observations="Face/observations.json")
