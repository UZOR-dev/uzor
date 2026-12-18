"""Extract upper body and hands from the same camera tile as the face."""
import hashlib
import base64


def measure(frames, pose_task, hands_task):
    import mediapipe as mp
    import numpy as np
    vision=mp.tasks.vision
    def base(path):
        if not path.is_file() or path.stat().st_size>64<<20:
            raise ValueError("expected local Pose and Hand Landmarker tasks")
        return mp.tasks.BaseOptions(model_asset_buffer=path.read_bytes())
    po=vision.PoseLandmarkerOptions(base_options=base(pose_task),
        running_mode=vision.RunningMode.VIDEO,num_poses=1,
        min_pose_detection_confidence=.33,min_pose_presence_confidence=.36,min_tracking_confidence=.43)
    ho=vision.HandLandmarkerOptions(base_options=base(hands_task),
        running_mode=vision.RunningMode.VIDEO,num_hands=2,
        min_hand_detection_confidence=.32,min_hand_presence_confidence=.36,min_tracking_confidence=.39)
    body=np.zeros((len(frames),33,4),dtype="<f4")
    hands=np.zeros((len(frames),2,21,3),dtype="<f4")
    labels=np.zeros((len(frames),2),dtype="<f4")
    with vision.PoseLandmarker.create_from_options(po) as pose, vision.HandLandmarker.create_from_options(ho) as palm:
        for i,pixels in enumerate(frames):
            image=mp.Image(image_format=mp.ImageFormat.SRGB,data=pixels)
            timestamp=round(i*1000/30)
            p=pose.detect_for_video(image,timestamp)
            h=palm.detect_for_video(image,timestamp)
            if p.pose_landmarks:
                body[i]=[(m.x,m.y,m.z,m.visibility) for m in p.pose_landmarks[0]]
            for j,(points,scores) in enumerate(zip(h.hand_landmarks,h.handedness)):
                hands[i,j]=[(m.x,m.y,m.z) for m in points]
                labels[i,j]=scores[0].score*(1 if scores[0].category_name=="Right" else -1)
    if not np.isfinite(body).all() or not np.isfinite(hands).all():
        raise ValueError("invalid pose or hand landmark coordinates")
    return body,hands,labels


# The two streams can reorder their detections independently. Anchor each
# hand at a pose wrist. A weak handedness cue must not swap crossed arms.
def associate(pose, hands, labels, last):
    import numpy as np
    cand=[]
    for side in range(2):
        wrist=pose[16-side]
        opts=[(-1,.245)]
        for j,label in enumerate(labels):
            if not label:
                continue
            root=hands[j,0,:2]
            distance=np.linalg.norm(root-wrist[:2])
            if distance>.29 or wrist[3]<.19:
                continue
            history=0 if last[side] is None else min(.24,np.linalg.norm(root-last[side]))
            prior=0.06 if label*(1-2*side)<-.74 else 0
            opts.append((j,float(distance)+.24*history+prior))
        cand.append(opts)
    return min((c+d,i,j) for i,c in cand[0] for j,d in cand[1] if i!=j or i<0)[1:]


def refine(images, body, hands, labels, task):
    """Retry uncovered wrists on local tiles. Keep the primary detections."""
    import numpy as np
    import mediapipe as mp
    from PIL import Image
    vision=mp.tasks.vision
    opts=vision.HandLandmarkerOptions(base_options=mp.tasks.BaseOptions(model_asset_buffer=task.read_bytes()),
        running_mode=vision.RunningMode.IMAGE,num_hands=1,
        min_hand_detection_confidence=.30,min_hand_presence_confidence=.44)
    out=hands.copy()
    scores=labels.copy()
    added=np.zeros(labels.shape,dtype=bool)
    prev=[None,None]
    with vision.HandLandmarker.create_from_options(opts) as detector:
        for i,p in enumerate(body):
            if min(p[12,3],p[11,3])<.42:
                prev=[None,None]
                continue
            pair=list(associate(p,out[i],scores[i],prev))
            for side,j in enumerate(pair):
                wrist=p[16-side]
                if j>=0 or wrist[3]<.28 or not (-.07<wrist[0]<1.07 and .06<wrist[1]<.94):
                    continue
                edge=images.shape[1]
                reach=np.clip(p[20-side,:2]-wrist[:2],-.15,.15)
                center=wrist[:2]+.57*reach
                size=round(edge*.63)
                x,y=np.rint(center*edge-size/2).astype(int)
                crop=Image.fromarray(images[i]).crop((x,y,x+size,y+size)).resize((384,384),Image.Resampling.BICUBIC)
                h=detector.detect(mp.Image(image_format=mp.ImageFormat.SRGB,data=np.asarray(crop)))
                if not h.hand_landmarks:
                    continue
                points=np.asarray([(q.x,q.y,q.z) for q in h.hand_landmarks[0]])*(size/edge)
                points[:,:2]+=np.array([x,y])/edge
                if not np.isfinite(points).all() or np.linalg.norm(points[0,:2]-wrist[:2])>.19:
                    continue
                if any(np.linalg.norm(points[0,:2]-out[i,k,0,:2])<.105 for k in pair if k>=0):
                    continue
                slot=next(k for k in (0,1) if k not in pair)
                label=h.handedness[0][0]
                out[i,slot]=points
                scores[i,slot]=label.score*(1 if label.category_name=="Right" else -1)
                pair[side]=slot
                added[i,slot]=True
            prev=[out[i,j,0,:2] if j>=0 else None for j in pair]
    return out,scores,added


def smooth(seq):
    import numpy as np
    padded=np.pad(seq,[(2,2)]+[(0,0)]*(seq.ndim-1),mode="edge")
    return sum(k*padded[i:i+len(seq)] for i,k in enumerate([.06,.22,.44,.22,.06]))


def follow(signal, found, idle, hold=3, fade=7):
    """Preserve short occlusions, release to rest during prolonged absence."""
    import numpy as np
    out=np.empty_like(signal)
    prev=idle
    gap=0
    for i,visible in enumerate(found):
        if visible:
            prev=signal[i]
            gap=0
        else:
            gap+=1
        w=max(0.,1-max(0,gap-hold)/fade)
        out[i]=idle+(prev-idle)*w
    return smooth(out)


def solve(body,hands,labels):
    import numpy as np
    count=len(body)
    visible=body[:,[12,11],3].min(axis=1)>.42
    if not visible.any():
        raise ValueError("no visible shoulders inside selected camera tile")
    shoulders=body[:,[12,11],:3].copy()
    shoulders[:,:,2]-=shoulders[:,:,2].mean(axis=1,keepdims=True)
    ref=np.median(shoulders[visible],axis=0)
    shoulders=follow(shoulders,visible,ref)
    prev=[None,None]
    match=[]
    for i,p in enumerate(body):
        pair=associate(p,hands[i],labels[i],prev) if visible[i] else (-1,-1)
        match.append(pair)
        prev=[hands[i,j,0,:2] if j>=0 else None for j in pair]
    blocks=[visible[:,None],shoulders.reshape(count,6)]
    measurements=[body[:,[12,11,14,13,16,15],:3]]
    for side in range(2):
        indices=np.array([p[side] for p in match])
        found=indices>=0
        wrist=body[:,16-side].copy()
        elbow=body[:,14-side].copy()
        points=hands[np.arange(count),indices].copy()
        points[~found]=0
        wrist[found,:2]=points[found,0,:2]
        wrist[found,3]=np.maximum(.92,wrist[found,3])
        # Depth is relative to the shoulders. Wrist visibility is independent
        # of finger lock when a hand moves past the edge of the source.
        for joint in (elbow,wrist):
            joint[:,2]-=body[:,[12,11],2].mean(axis=1)
        elbow[:,3]*=visible
        wrist[:,3]*=visible
        confidence=np.clip((wrist[:,3]-.24)*2.65,0.,1.)
        s=ref[side]
        rest=np.array([s[0]+(1 if side else -1)*.11,s[1]+.37,-.13])
        e=follow(elbow[:,:3],elbow[:,3]>.31,rest)
        w=follow(wrist[:,:3],wrist[:,3]>.23,rest+[0,.24,-.13])
        # Store the real shape and orientation relative to its own wrist.
        # The renderer scales the metacarpals to suit each character.
        delta=points[:,1:,:]-points[:,:1,:]
        scale=np.linalg.norm(delta[:,[4,8,12,16]],axis=2).mean(axis=1)
        valid=found&(scale>.018)&(scale<.49)
        points[~valid]=0
        measurements.append(points)
        delta/=np.maximum(.018,scale)[:,None,None]
        zero=np.zeros((20,3))
        shape=follow(delta,valid,zero,hold=5,fade=9)
        weight=follow(valid.astype(float),valid,0.,hold=5,fade=9)
        blocks.extend((e,w,smooth(confidence)[:,None],valid[:,None],weight[:,None],shape.reshape(count,60)))
    rows=np.column_stack(blocks)
    # First 145 values drive the character. Append 48 original camera-space XYZ triples.
    observed=np.concatenate(measurements,axis=1).reshape(count,144)
    return np.rint(np.column_stack((rows,observed)).clip(-3,3)*10000).astype('<i2')


def attach(out,opts,images,motion):
    import numpy as np
    try:
        body,initial,primary=measure(images,opts.pose_model,opts.hand_model)
        hands,labels,extra=refine(images,body,initial,primary,opts.hand_model)
    except (RuntimeError,AttributeError,TypeError) as err:
        raise ValueError("pose or hand inference failed") from err
    rows=solve(body,hands,labels)
    np.savez_compressed(out/"Face"/"body.npz",pose=body,hands=hands,labels=labels,
                        firstPassHands=initial,firstPassLabels=primary,fromCrop=extra)
    motion["body"]=dict(schema="studio.upper.v1",rows=[base64.b64encode(row.tobytes()).decode("ascii") for row in rows])
    baseline=solve(body,initial,primary)
    pairs_before=int(((baseline[:,14]>0)&(baseline[:,83]>0)).sum())
    locks=(rows[:,14]>0).astype(int)+(rows[:,83]>0).astype(int)
    return dict(schema="studio.upper.v1",landmarks="Face/body.npz",frames=len(rows),
                additional_candidates=int(extra.sum()),both_first_pass=pairs_before,shoulders=int((rows[:,0]>0).sum()),one_or_more=int((locks>=1).sum()),
                both=int((locks==2).sum()),left=int((rows[:,14]>0).sum()),right=int((rows[:,83]>0).sum()),
                model_sha256=[hashlib.sha256(p.read_bytes()).hexdigest() for p in (opts.pose_model,opts.hand_model)])


def camera_reel(out,score,images):
    """The camera proxy is a local review input, never a texture on the actor."""
    import numpy as np
    sources=score["film"]["sources"]
    if "actor_camera" in sources:
        raise ValueError("camera source already exists")
    n,h,w,_=images.shape
    rgba=np.empty((h,w,4),dtype=np.uint8)
    rgba[:,:,3]=255
    with (out/"Project"/"actor_camera.rgba").open("xb") as f:
        for image in images:
            rgba[:,:,:3]=image
            f.write(rgba.tobytes())
    sources["actor_camera"]=dict(width=w,height=h,frames=n)
    score["avatar"]["monitor"]="actor_camera"
