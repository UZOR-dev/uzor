"""Source-space observations for people, objects and candidate camera tiles."""
import json
import hashlib
import math


def iou(a,b):
    x,y,w,h=a
    l,t,u,v=b
    area=max(0,min(x+w,l+u)-max(x,l))*max(0,min(y+h,t+v)-max(y,t))
    return area/max(1e-8,w*h+u*v-area)


def assign(current,previous,counter):
    occupied=set()
    for item in current:
        candidates=[(iou(item["box"],old["box"]),old["id"]) for old in previous
                    if old["class"]==item["class"] and old["id"] not in occupied]
        overlap,tag=max(candidates,default=(0,None))
        if overlap<.25:
            counter+=1
            tag=counter
        item["id"]=tag
        occupied.add(tag)
    return counter


def layout(tiles,count,frames):
    """Estimate an inset at a persistent corner face. Confirm its two visible edges."""
    import numpy as np
    if not tiles:return None
    samples=max(tiles.values(),key=len)
    if len(samples)<max(3,count*.48):return None
    boxes=np.asarray([s[1] for s in samples])
    x,y,w,h=np.median(boxes,axis=0)
    cx,cy=x+w/2,y+h/2
    if np.std(boxes[:,0])>.06 or np.std(boxes[:,1])>.10:return None
    # Strong persistent discontinuities can distinguish a camera border
    # from an edge in the programme. This is a geometric proposal.
    H,W=frames.shape[1:3]
    left,top=cx<.5,cy<.5
    def border(horizontal):
        edges=[]
        for index,_ in samples[:24]:
            area=frames[index][:,:,:3].astype(np.int16)
            if not left:area=area[:,::-1]
            if not top:area=area[::-1]
            if horizontal:area=area.transpose(1,0,2)
            band=area[:round(area.shape[0]*.2),:round(area.shape[1]*.54)]
            edges.append(np.abs(np.diff(band,axis=1)).mean(axis=(0,2)))
        energy=np.median(edges,axis=0)
        bound=((cy if top else 1-cy)+h*.65) if horizontal else ((cx if left else 1-cx)+w*.65)
        size=H if horizontal else W
        low=max(4,round(bound*size))
        if low>=len(energy):return None
        best=int(energy[low:].argmax())+low
        return (best+1)/size if energy[best]>=12 else None
    width,height=border(False),border(True)
    if not width or not height:return None
    return dict(box=[0 if left else 1-width,0 if top else 1-height,width,height],
                votes=len(samples),samples=count,method="recurrent corner face and median image edges")


def region_motion(frames,proposal):
    """Use disjoint pixels on the same decoded frames as the Studio player."""
    import numpy as np
    if not proposal:return []
    h,w=frames.shape[1:3]
    x,y,a,b=proposal["box"]
    left,right=round(x*w),round((x+a)*w)
    top,bottom=round(y*h),round((y+b)*h)
    area=(right-left)*(bottom-top)
    total=w*h
    if not 0<area<total:return []
    result=[None]
    def group(n,count,delta):
        return dict(pixels=n,active=round(count/n,5),meanDelta=round(delta/(3*n),4))
    prev=frames[0,:,:,:3].astype(np.int16)
    for frame in frames[1:]:
        curr=frame[:,:,:3].astype(np.int16)
        change=np.abs(curr-prev).sum(axis=2,dtype=np.int16)
        inside=change[top:bottom,left:right]
        hits=int(np.count_nonzero(inside>=30))
        delta=int(inside.sum())
        result.append(dict(camera=group(area,hits,delta),
                           programme=group(total-area,int(np.count_nonzero(change>=30))-hits,int(change.sum())-delta),
                           method="640x360 disjoint pixels, mean absolute RGB change >= 10"))
        prev=curr
    return result


def scene(out,models,report):
    import numpy as np
    import mediapipe as mp
    from mediapipe.tasks.python import vision, BaseOptions
    project=report["project"]
    n=project["project_frames"]
    pixels=np.memmap(out/"Project"/"source.rgba",dtype=np.uint8,mode="r",shape=(n,360,640,4))
    people=vision.ObjectDetectorOptions(base_options=BaseOptions(model_asset_path=str(models/"objects.tflite")),
                                        score_threshold=.42,max_results=12)
    heads=vision.FaceDetectorOptions(base_options=BaseOptions(model_asset_path=str(models/"face.tflite")),
                                      min_detection_confidence=.55)
    seen,tracks,prev={},[],[]
    serial=0
    hop=12
    start=project["source_origin_sample"]/48000
    with vision.ObjectDetector.create_from_options(people) as detector, vision.FaceDetector.create_from_options(heads) as faces:
        for i in range(0,n,hop):
            im=pixels[i,:,:,:3]
            objects=[]
            def run(det,box,face=False):
                x,y,w,h=box
                view=np.ascontiguousarray(im[y:y+h,x:x+w])
                result=det.detect(mp.Image(image_format=mp.ImageFormat.SRGB,data=view))
                for obj in result.detections:
                    b=obj.bounding_box
                    ox,oy=max(0,x+b.origin_x),max(0,y+b.origin_y)
                    right=min(640,x+b.origin_x+b.width)
                    bottom=min(360,y+b.origin_y+b.height)
                    if right<=ox or bottom<=oy:continue
                    kind="face" if face else obj.categories[0].category_name
                    rect=[round(v,5) for v in (ox/640,oy/360,(right-ox)/640,(bottom-oy)/360)]
                    if any(o["class"]==kind and iou(o["box"],rect)>.38 for o in objects):continue
                    objects.append(dict(box=rect,**{"class":kind},score=round(obj.categories[0].score,4)))
            run(detector,(0,0,640,360))
            run(faces,(0,0,640,360),True)
            # A small inset is often invisible to a detector on the full frame.
            for x in (0,416):
                for y in (0,194):run(faces,(x,y,224,166),True)
            serial=assign(objects,prev,serial)
            used=set()
            for item in objects:
                if item["class"]!="face":continue
                x,y,w,h=item["box"]
                a,b=x+w*.5,y+h*.5
                if min(a,1-a)>.26 or min(b,1-b)>.34:continue
                corner=(a<.5,b<.5)
                if corner not in used:seen.setdefault(corner,[]).append((i,item["box"]))
                used.add(corner)
            tracks.append(dict(source_s=start+i/30,end_s=start+min(n,i+hop)/30,frame=i,objects=objects))
            prev=objects
    proposal=layout(seen,len(tracks),pixels)
    for row in tracks:
        for item in row["objects"]:
            x,y,w,h=item["box"]
            focus="programme"
            if proposal:
                a,b,c,d=proposal["box"]
                if a<=x+w*.5<a+c and b<=y+h*.5<b+d:focus="camera_candidate"
            item["region"]=focus
    result=dict(status="available",coordinateSystem="normalized 640x360 editing proxy, xywh",hop=hop,
                cameraCandidate=proposal,regionMotion=region_motion(pixels,proposal),observations=tracks,file="scene-index.json",
                models={k:hashlib.sha256((models/k).read_bytes()).hexdigest() for k in ("objects.tflite","face.tflite")})
    (out/"scene-index.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf-8")
    return result
