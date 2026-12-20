"""Bounded public Kick replay and file adapters for platform message formats."""
from datetime import datetime, timedelta, timezone
from decimal import Decimal
import json
import re
import urllib.parse
import urllib.request


def stamp(value):
    dt=datetime.fromisoformat(value.replace("Z","+00:00"))
    if dt.tzinfo is None:raise ValueError("use ISO-8601 UTC or an explicit offset")
    return dt.astimezone(timezone.utc)


def chat_rows(payload):
    if isinstance(payload,list):return payload
    if not isinstance(payload,dict):raise ValueError("expected chat messages")
    for key in ("comments","items","messages"):
        if isinstance(payload.get(key),list):return payload[key]
    if "data" in payload:return chat_rows(payload["data"])
    return [payload]


def kick_history(channel,utc,seconds):
    if not str(channel).isdigit() or len(str(channel))>14:raise ValueError("expected numeric Kick chat ID")
    # Replay history is bucketed in five-second UTC intervals. Do not mix
    # a request for a VOD with the most recent messages on a live channel.
    rows=[]
    pages=[]
    start=int(utc.timestamp()//5)*5
    for pos in range(start,start+40,5):
        if pos>=(utc+timedelta(seconds=seconds)).timestamp():break
        moment=datetime.fromtimestamp(pos,timezone.utc).isoformat(timespec="milliseconds").replace("+00:00","Z")
        args=urllib.parse.urlencode(dict(start_time=moment))
        url="https://web.kick.com/api/v1/chat/"+str(channel)+"/history?"+args
        try:
            request=urllib.request.Request(url,headers={"Accept":"application/json","User-Agent":"UzorStudio/1.0"})
            with urllib.request.urlopen(request,timeout=10) as r:
                body=r.read(1024*1024+1)
            if len(body)>1024*1024:raise ValueError("chat page too large")
            batch=chat_rows(json.loads(body))
            if len(batch)>1000:raise ValueError("chat page too long")
            rows.extend(batch)
            pages.append(dict(utc=moment,count=len(batch)))
        except (ValueError,OSError) as exc:
            pages.append(dict(utc=moment,error=type(exc).__name__))
            if len(pages)>=2 and "error" in pages[-2]:break
    return rows,pages


def runs_text(obj):
    if not isinstance(obj,dict):return ""
    return obj.get("simpleText") or "".join(x.get("text","") or (x.get("emoji",{}).get("shortcuts") or [""])[0]
                         for x in obj.get("runs",[]))


def subscription(action,months=None,count=None):
    """Subscription status is its own evidence class. Never infer a cash value."""
    item=dict(subscription=action)
    for k,n in (("months",months),("count",count)):
        if n is not None and str(n).isdigit() and 0<int(n)<=100000:
            item[k]=int(n)
    return item


def subscription_event(row,provider):
    """Read event discriminators. A subscriber badge beside a chat line is not a new subscription."""
    if provider=="kick":
        event=row.get("type") or row.get("event")
        action={"channel.subscription.new":"new","channel.subscription.renewal":"renewal",
                "channel.subscription.gifts":"gift","subscription":"new","resubscription":"renewal",
                "gift_subscription":"gift"}.get(event)
        if not action:return
        data=row.get("data") or row
        who=data.get("gifter") or data.get("subscriber") or data.get("sender") or {}
        people=data.get("giftees") or []
        yield None,data.get("created_at") or row.get("created_at"),data.get("id") or row.get("id"),who.get("username"),data.get("content") or data.get("message"),subscription(action,data.get("months"),len(people))
    elif provider=="twitch":
        if "content_offset_seconds" in row:
            m=row.get("message") or {}
            params=m.get("user_notice_params") or {}
            kind=params.get("msg-id")
            action={"sub":"new","resub":"renewal","subgift":"gift","submysterygift":"gift"}.get(kind)
            if action:
                yield row["content_offset_seconds"],None,row.get("_id"),(row.get("commenter") or {}).get("display_name"),m.get("body"),subscription(action,params.get("msg-param-cumulative-months"),params.get("msg-param-mass-gift-count"))
            return
        meta=row.get("metadata") or {}
        payload=row.get("payload",row)
        evt=payload.get("event",row)
        event=meta.get("subscription_type") or payload.get("subscription",{}).get("type")
        action={"channel.subscribe":"new","channel.subscription.message":"renewal",
                "channel.subscription.gift":"gift"}.get(event)
        if event=="channel.chat.notification":
            action={"sub":"new","resub":"renewal","sub_gift":"gift","community_sub_gift":"gift"}.get(evt.get("notice_type"))
        if not action:return
        if evt.get("is_gift"):action="gift"
        msg=evt.get("message") or ""
        who=evt.get("user_name") or evt.get("chatter_user_name")
        detail=evt.get(evt.get("notice_type")) or evt
        yield None,meta.get("message_timestamp") or row.get("timestamp"),evt.get("message_id") or meta.get("message_id"),who,msg.get("text") if isinstance(msg,dict) else msg,subscription(action,detail.get("cumulative_months"),detail.get("total"))
    elif provider=="youtube":
        sn=row.get("snippet",{})
        action={"newSponsorEvent":"new","memberMilestoneChatEvent":"milestone",
                "membershipGiftingEvent":"gift","giftMembershipReceivedEvent":"received"}.get(sn.get("type"))
        if action:
            detail=sn.get("memberMilestoneChatDetails") or sn.get("membershipGiftingDetails") or {}
            yield None,sn.get("publishedAt"),row.get("id"),row.get("authorDetails",{}).get("displayName"),sn.get("displayMessage") or detail.get("userComment"),subscription(action,detail.get("memberMonth"),detail.get("giftMembershipsCount"))


def unpack(row,provider):
    """Yield source offset, UTC time, id, handle, body and optional contribution."""
    membership=list(subscription_event(row,provider))
    if membership:
        yield from membership
        return
    if provider=="kick":
        author=(row.get("sender") or {}).get("username")
        kind=row.get("type","message")
        if kind not in ("message","reply","kicks.gifted","chat.message.sent"):return
        gift=row.get("gift") or {}
        amount=(gift.get("amount"),"KICKS") if kind=="kicks.gifted" else None
        yield None,row.get("created_at"),row.get("id") or row.get("message_id"),author,row.get("content") or gift.get("message"),amount
    elif provider=="twitch":
        if "content_offset_seconds" in row:
            message=row.get("message") or {}
            bits=message.get("bits_spent")
            yield row["content_offset_seconds"],None,row.get("_id"),(row.get("commenter") or {}).get("display_name"),message.get("body"),(bits,"bits") if bits else None
        else:
            evt=row.get("payload",row).get("event",row)
            bits=(evt.get("cheer") or {}).get("bits") or evt.get("bits")
            body=evt.get("message") or ""
            yield None,row.get("metadata",{}).get("message_timestamp") or row.get("timestamp"),evt.get("message_id") or row.get("metadata",{}).get("message_id"),evt.get("chatter_user_name") or evt.get("user_name"),body.get("text") if isinstance(body,dict) else body,(bits,"bits") if bits else None
    elif provider=="youtube":
        if "replayChatItemAction" in row:
            item=row["replayChatItemAction"]
            for action in item.get("actions",[]):
                root=action.get("addChatItemAction",{}).get("item",{})
                member=root.get("liveChatMembershipItemRenderer")
                if member:
                    yield float(item["videoOffsetTimeMsec"])/1000,None,member.get("id"),runs_text(member.get("authorName")),runs_text(member.get("message")) or runs_text(member.get("headerSubtext")),subscription("membership")
                    continue
                msg=root.get("liveChatTextMessageRenderer") or root.get("liveChatPaidMessageRenderer")
                if not msg:continue
                amount=None
                value=runs_text(msg.get("purchaseAmountText"))
                found=re.fullmatch(r"([A-Z]{3}|[$€£₽])\s*(\d+(?:\.\d+)?)",value)
                if found:amount=(found[2],found[1])
                yield float(item["videoOffsetTimeMsec"])/1000,None,msg.get("id"),runs_text(msg.get("authorName")),runs_text(msg.get("message")),amount
        else:
            sn=row.get("snippet",{})
            gift=sn.get("superChatDetails") or sn.get("superStickerDetails")
            amount=(format(Decimal(str(int(gift["amountMicros"])))/1000000,"f"),gift["currency"]) if gift else None
            yield None,sn.get("publishedAt"),row.get("id"),row.get("authorDetails",{}).get("displayName"),sn.get("displayMessage"),amount
    else:raise ValueError("unsupported platform")


def normalize(batch,provider,start,end,utc):
    import math
    events,seen=[],set()
    skipped=0
    for row in batch:
        try:
            for offset,when,external,name,body,gift in unpack(row,provider):
                if offset is None:
                    if not utc or not when:raise ValueError("absolute chat needs a UTC anchor")
                    offset=round(start+(stamp(when)-utc).total_seconds(),6)
                offset=float(offset)
                if not math.isfinite(offset) or not start<=offset<end:continue
                key=str(external or "")[:128]
                if key and key in seen:continue
                item=dict(source_s=offset,end_s=offset+.001,kind="chat",origin="platform",
                          platform=provider,externalId=key,timing="platform_utc" if when else "platform_offset",
                          author=str(name or "")[:100],text=" ".join(str(body or "").split())[:900])
                if when:item["utc"]=when
                if isinstance(gift,dict):
                    item.update(gift,kind="subscription")
                elif gift:
                    value,currency=map(str,gift)
                    if re.fullmatch(r"[0-9]{1,14}(?:[.][0-9]{1,6})?",value) and currency:
                        item.update(kind="donation",amount=value,currency=currency[:12])
                if not item["text"] and item["kind"]=="chat":continue
                if key:seen.add(key)
                events.append(item)
        except (TypeError,KeyError,AttributeError,ValueError,IndexError,OverflowError):
            skipped+=1
    return sorted(events,key=lambda e:e["source_s"]),skipped


def connect(opts,report,out):
    if not opts.chat_log and not opts.kick_chat:return [],dict(status="not_requested")
    source=report["source"]
    start,end=report["window"]["start_s"],report["window"]["end_s"]
    utc=None
    if opts.window_utc:utc=stamp(opts.window_utc)
    elif source.get("first_segment_utc"):
        utc=stamp(source["first_segment_utc"])+timedelta(seconds=source.get("offset_in_first_s",0))
    provider=opts.chat_provider or source["provider"]
    pages=[]
    if opts.kick_chat:
        if not opts.allow_network or not utc or provider!="kick":raise ValueError("Kick replay needs network permission and a window clock")
        batch,pages=kick_history(opts.kick_chat,utc,end-start)
    else:
        if opts.chat_log.stat().st_size>8*1024**2:raise ValueError("chat log exceeds 8 MiB")
        raw=opts.chat_log.read_text(encoding="utf-8-sig")
        try: batch=chat_rows(json.loads(raw))
        except json.JSONDecodeError:batch=[json.loads(line) for line in raw.splitlines() if line.strip()]
        if len(batch)>20000:raise ValueError("choose a smaller chat interval")
    events,skipped=normalize(batch,provider,start,end,utc)
    state="error" if pages and all("error" in p for p in pages) else "partial" if skipped or any("error" in p for p in pages) else "observed"
    meta=dict(status=state,provider=provider,pages=pages,skipped=skipped,events=len(events),
              windowUtc=utc.isoformat() if utc else None,file="platform.json")
    (out/"platform.json").write_text(json.dumps(dict(meta,items=events),ensure_ascii=False,indent=2),encoding="utf-8")
    return events,meta


def card_parts(screen):
    """Match a rectangular amount badge next to a light nameplate.

    Confirm a green price or yellow membership duration with OCR.
    """
    import numpy as np
    h,w,_=screen.shape
    red,green,blue=screen.astype(np.int16).transpose(2,0,1)
    badge=((green-red>80)&(green-blue>36)&(green>150))|((red>195)&(green>140)&(blue<100)&(red>green))
    def spans(mask):
        edges=np.flatnonzero(np.diff(np.r_[False,mask,False].astype(np.int8)))
        return list(zip(edges[::2].tolist(),edges[1::2].tolist()))
    bands=spans(badge.sum(1)>=max(5,w//48))
    for top,bottom in bands:
        height=bottom-top
        if not h*.10<height<h*.37:continue
        for left,right in spans(badge[top:bottom].sum(0)>height*.46):
            if not .67*height<=right-left<=4.2*height or left<height:continue
            if badge[top:bottom,left:right].mean()<.5:continue
            lit=screen[top:bottom,:left].min(2)>213
            edges=spans(lit.sum(0)>height*.35)
            if not edges:continue
            x,stop=edges[-1]
            if left-stop>height*.2 or not height*1.1<left-x<height*8:continue
            return [x,top,left,right,bottom]
    return None


def tips(out,opts,report,args,origin,run):
    """A two-block tip or subscription overlay with stacked text. Preserve the original pixels."""
    if not opts.tip_box:return [],dict(status="not_requested")
    from face_capture import region
    from stream_events import read_lines
    from PIL import Image
    import numpy as np
    project,video=report["project"],report["video"]
    if not args or project["status"]!="available" or video["status"]!="available":
        return [],dict(status="unavailable")
    grid=next(v for v in report["source"]["streams"] if v["index"]==video["stream"])
    x,y,w,h=region(opts.tip_box)
    left,top=round(x*grid["width"]),round(y*grid["height"])
    width,height=round(w*grid["width"]),round(h*grid["height"])
    if not 96<=width<=900 or not 54<=height<=300:raise ValueError("use a narrow tip area")
    first=project["source_origin_sample"]
    count=(project["project_frames"]+5)//6
    filters=f"fps=30:start_time=0,select=not(mod(n\\,6)),crop={width}:{height}:{left}:{top}:exact=1"
    raw,_=run(["ffmpeg","-v","error","-nostdin","-threads","2","-filter_threads","1","-ss",
               str(max(0.,first/48000-float(origin))),*args,"-map",f'0:{video["stream"]}',"-vf",filters,
               "-fps_mode","passthrough","-frames:v",str(count),"-pix_fmt","rgb24","-f","rawvideo","pipe:1"],timeout=120)
    images=np.frombuffer(raw,np.uint8).reshape((count,height,width,3))
    groups=[]
    for i,im in enumerate(images):
        bounds=card_parts(im)
        if not bounds:continue
        a,b,c,d,e=bounds
        # The card slides vertically. Compare horizontal geometry and ink.
        probe=np.array(Image.fromarray(im[b:e,a:d]).resize((80,20))).astype(np.int16)
        if groups and i-groups[-1][-1][0]<=2 and np.abs(probe-groups[-1][-1][2]).mean()<27:
            groups[-1].append((i,bounds,probe))
        else:groups.append([(i,bounds,probe)])
    folder=out/"Tips"
    folder.mkdir()
    events,observations=[],[]
    # Normalize row aspect before batching the recognizer.
    def normalized(image,w):
        return np.asarray(Image.fromarray(image).resize((w,48),Image.Resampling.BICUBIC))
    captures=[]
    for group in groups:
        if len(group)<3:continue
        frame,bounds,_=group[len(group)//2]
        a,b,c,d,e=bounds
        im=images[frame]
        dy=max(1,(e-b)//12)
        name=normalized(im[b+dy:e-dy,a:c],208)
        cost=im[b+dy:e-dy,c:d]
        ink=np.where(cost[:,:,1:2]>105,255,0).astype(np.uint8)
        yellow=float((cost[:,:,0]>190).mean())>.40
        price=normalized(np.repeat(ink,3,axis=2),162 if yellow else 64)
        start=e+round((e-b)*.19)
        step=(e-b)*.60
        body=[normalized(im[round(start+j*step):round(start+(j+1)*step)],1104)
              for j in range(4) if round(start+(j+1)*step)<=height]
        captures.append((group,frame,bounds,name,price,body,yellow))
    names=read_lines([v[3] for v in captures],opts.ocr_model)
    costs={j:iter(read_lines([v[4] for v in captures if v[6]==j],opts.ocr_model)) for j in (True,False)}
    bodies=iter(read_lines([line for v in captures for line in v[5]],opts.ocr_model))
    for (group,frame,bounds,_,_,lines,yellow),(name,nc) in zip(captures,names):
        amount,ac=next(costs[yellow])
        body=[next(bodies) for _ in lines]
        ix=group[0][0]
        where=folder/f"{ix:03}.png"
        Image.fromarray(images[frame]).save(where)
        evidence=dict(raw=amount,name=name,score=ac,nameScore=nc,body=body,bounds=bounds,
                      index=ix,proof=where.relative_to(out).as_posix(),proofFrame=frame*6)
        observations.append(evidence)
        price=re.fullmatch(r"([$€£₽S])\s*(\d{1,6}(?:[.,]\d{1,2})?)",amount)
        if not name or min(ac,nc)<.6:continue
        if yellow:
            months=re.fullmatch(r"([1-9]\d{0,2})\s*(?:MONTHS?|MOS?|МЕС(?:ЯЦ(?:А|ЕВ)?)?\.?)",amount,re.I)
            if months:
                events.append(dict(kind="subscription",origin="ocr",review="pending",
                    timing="first_visible" if ix else "already_visible",subscription="duration",months=int(months[1]),
                    source_s=first/48000+ix*.2,end_s=min(first/48000+(group[-1][0]+1)*.2,report["window"]["end_s"]),
                    author=name,text=" ".join(line for line,conf in body if conf>=.7 and len(line)>2),**evidence))
            continue
        if not price:continue
        # OCR often reads '$' as 'S'. Keep that ambiguity visible.
        note=" ".join(line for line,conf in body if conf>=.7 and len(line)>2)
        events.append(dict(kind="donation",origin="ocr",review="pending",timing="first_visible" if ix else "already_visible",
                      source_s=first/48000+ix*.2,end_s=min(first/48000+(group[-1][0]+1)*.2,report["window"]["end_s"]),
                      currency="$" if price[1]=="S" else price[1],ambiguousSymbol=price[1]=="S",
                      amount=price[2].replace(",","."),author=name,text=note,**evidence))
    # A slide or a one-frame occlusion can split a single notification.
    from difflib import SequenceMatcher
    clean=lambda s:"".join(c for c in s.casefold() if c.isalnum())
    merged=[]
    for e in events:
        prior=merged[-1] if merged else None
        if (prior and e["source_s"]-prior["end_s"]<.45 and
                all(e.get(k)==prior.get(k) for k in ("kind","amount","currency","months")) and
                clean(e["author"])==clean(prior["author"]) and
                SequenceMatcher(None,clean(e["text"]),clean(prior["text"])).ratio()>.72):
            prior["end_s"]=e["end_s"]
            if e["text"] and max(v[1] for v in e["body"])>max((v[1] for v in prior["body"]),default=0):
                for key in ("text","proof","proofFrame","body"):prior[key]=e[key]
        else:
            merged.append(e)
    events=merged
    (folder/"lines.json").write_text(json.dumps(observations,ensure_ascii=False,indent=2),encoding="utf-8")
    return events,dict(status="observed",frames=count,candidates=len(events),clock="5 Hz",crop=[left,top,width,height],
                       lines="Tips/lines.json")
