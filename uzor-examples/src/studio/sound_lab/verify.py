"""Exercise the native sound desk with a process-bound Uzor Dev client. No system input."""
import argparse
import base64
import json
from pathlib import Path
import subprocess as sp
import time

import numpy as np
from fixtures import read_pcm, write_pcm, load
from sources import write_json, digest

QUIET = dict(creationflags=getattr(sp,"CREATE_NO_WINDOW",0),stdin=sp.DEVNULL)


def verify(host,cli,project,target):
    target.mkdir(exist_ok=True,parents=True)
    take=target/("take-"+str(time.time_ns()))
    logfile=target/"studio.log"
    actions=[]
    print("Host",project.name,take.name,flush=True)
    with logfile.open("ab") as log:
        proc=sp.Popen([host,"--project",project,"--headless","--dev","--take",take],stdout=log,stderr=log,**QUIET)
        def rpc(method,params=None):
            obj=sp.run([cli,"--app","uzor-studio","--pid",str(proc.pid),method,
                        json.dumps(params or {},separators=(",",":"))],capture_output=True,timeout=80,**QUIET)
            if not obj.stdout:
                raise RuntimeError(obj.stderr[:240])
            reply=json.loads(obj.stdout)
            if not reply["ok"]:
                raise RuntimeError(str(reply.get("error"))[:240])
            return reply["result"]
        def sound(kind):
            return rpc("studio-sound",dict(kind=kind))
        def capture(name):
            r=rpc("studio-frame",dict(feed="desk/sound",format="png"))
            (target/(name+".png")).write_bytes(base64.b64decode(r["base64"],validate=True))
        def change(ident,value=None,fail=None):
            nonlocal rev
            cmd=dict(id="studio/"+ident,feed="desk/sound",revision=rev)
            if value is not None:
                cmd.update(value=value)
            if fail=="stale":
                cmd["revision"]=max(0,rev-1)
            try:
                reply=rpc("app-command",dict(cmd=cmd))
            except RuntimeError as err:
                if fail is None and "timeout" in str(err):
                    # An export may have committed while the client timed out.
                    # Never send the mutation twice. Only this process edits the take.
                    for attempt in range(4):
                        try:
                            reply=sound("state")
                            break
                        except RuntimeError as follow:
                            if "timeout" not in str(follow) or attempt==3:
                                raise
                else:
                    if fail is None or fail not in str(err):
                        raise
                    assert sound("state")["revision"]==rev
                    actions.append(dict(cmd=cmd,rejected=str(err)))
                    return
            assert not fail,fail
            if rev+1!=reply.get("revision"):
                raise RuntimeError(str(reply)[:500])
            rev=reply["revision"]
            actions.append(dict(cmd=cmd,revision=rev))
        def save(key,ref=None):
            change("save")
            path=take/f"{rev:05d}.wav"
            pcm=read_pcm(path)
            assert pcm.shape==dry.shape
            if ref is not None:
                err=int(abs(pcm-ref).max())
                assert err==0,(key,"PCM error",err)
            write_pcm(target/(key+".wav"),pcm)
            print(key,len(pcm),sound("state")["meter"],flush=True)
            return pcm
        try:
            for i in range(100):
                time.sleep(.25)
                if proc.poll() is not None:
                    raise RuntimeError(logfile.read_text(encoding="utf-8",errors="replace")[-500:])
                try:
                    rpc("ping")
                    break
                except RuntimeError:
                    if i==99:
                        raise
            cursor=rpc("cursor",dict(visible=True))
            print("Virtual cursor",str(cursor)[:200],flush=True)
            assert cursor["enabled"] is True
            controls=rpc("studio-controls",dict(feed="desk/sound"))
            names=[a["id"] for a in controls["controls"]]
            assert len(set(names))==len(names)
            write_json(target/"controls.json",controls)
            print("Controls",controls["total"],names[:10],flush=True)
            state=sound("state")
            rev=state["revision"]
            write_json(target/"initial.json",state)
            dry=read_pcm(project/"original.wav")
            assert state["endSample"]-state["sourceSample"]==len(dry)
            assert len(base64.b64decode(sound("spectrum")["spectrum"]["bytes"]))==192*24
            capture("desk")
            save("neutral",dry)
            change("sound/layer/0/gain",1.3,"outside")
            change("sound/bypass",True,"stale")
            change("sound/seek",.4)
            assert sound("state")["playhead"]==state["sourceSample"]+int(.4*len(dry))
            if project.name=="with":
                # Address the live window target by semantic ID through the virtual cursor.
                rpc("click",dict(id="studio/sound/layer/1/select"))
                state=sound("state")
                assert state["selected"]==1,state["selected"]
                rev=state["revision"]
                rpc("drag",dict(id="studio/sound/layer/1/pan",dx=9,dy=0,steps=4))
                state=sound("state")
                assert state["layers"][1]["settings"]["pan"]>.5
                rev=state["revision"]
                change("sound/layer/1/pan",.5)
                change("sound/layer/1/solo",True)
                save("solo",read_pcm(project/"speaker_2.wav"))
                change("sound/layer/1/solo",False)
                change("sound/layer/3/mute",True)
                save("no_chime",dry-read_pcm(project/"alert.wav"))
                change("sound/layer/2/gain",.5)
                change("sound/layer/1/pan",.67)
                change("sound/layer/0/pan",.33)
                change("sound/region/0")
                selected=rpc("studio-controls",dict(feed="desk/sound"))["timeline"]["selection"]
                assert selected["samples"]==state["regions"][0]["samples"]
                change("sound/layer/1/intonation",.55)
                change("sound/profile/intonation/1")
                change("sound/layer/1/rhythm",.6)
                change("sound/profile/rhythm/2")
                change("sound/layer/1/accent",.4)
                capture("mix")
                mixed=save("recomposed")
                assert not np.array_equal(dry,mixed)
                change("sound/bypass",True)
                save("bypass",dry)
                change("sound/reset")
                save("reset",dry)
                catalog=sound("catalog")["items"]
                if catalog:
                    change("sound/layer/3/select")
                    choice=next((j for j,c in enumerate(catalog) if c["id"]=="knock"),0)
                    change("sound/event/replace/"+str(choice))
                    changed=save("replacement")
                    state=sound("state")
                    assert state["layers"][3]["settings"]["replace"]==catalog[choice]["id"]
                    mask=np.zeros(len(dry),bool)
                    for a,b in state["layers"][3]["eventWindows"]:
                        mask[a:b]=True
                    assert np.array_equal(dry[~mask],changed[~mask]) and np.any(dry[mask]!=changed[mask])
                    capture("event")
                    change("sound/event/original")
                    save("restore_event",dry)
            elif project.name=="Speech":
                change("sound/word/1")
                selected=rpc("studio-controls",dict(feed="desk/sound"))["timeline"]["selection"]
                assert selected["samples"]==sound("curve")["words"][1]["source_samples"]
                change("sound/group/1")
                change("sound/layer/0/pitch",.75)
                partial=save("phrase")
                groups=sound("curve")["groups"]
                a,b=groups[1]["sourceSample"],groups[1]["endSample"]
                assert np.array_equal(partial[:a],dry[:a]) and np.array_equal(partial[b:],dry[b:])
                assert np.any(partial[a:b]!=dry[a:b])
                change("sound/group/revert")
                change("sound/group/all")
                save("undo_phrase",dry)
                change("sound/profile/rhythm/3")
                change("sound/layer/0/rhythm",.68)
                timed=save("timing")
                change("sound/profile/intonation/1")
                change("sound/layer/0/intonation",.72)
                change("sound/profile/accent/2")
                change("sound/layer/0/accent",.60)
                change("sound/layer/0/slope",.70)
                change("sound/point/7",.72)
                wet=save("gesture")
                capture("shape")
                curve=sound("curve")
                write_json(target/"curve.json",curve)
                mask=np.zeros(len(dry),bool)
                for g in curve["groups"]:
                    a,b=g["sourceSample"],g["endSample"]
                    mask[a+1:b-1]=True
                    pts=[p[1] for p in g["nuclei"]]
                    assert sorted(pts)==pts and all(a<=i<b for i in pts)
                assert np.array_equal(wet[~mask],dry[~mask])
                assert np.array_equal(timed[~mask],dry[~mask])
                assert np.any(wet!=timed) and np.any(timed!=dry)
                change("sound/layer/0/formant",.8)
                morphed=save("timbre")
                assert np.any(morphed!=wet) and np.array_equal(morphed[~mask],dry[~mask])
                change("sound/bypass",True)
                save("bypass",dry)
            write_json(target/"proof.json",dict(version=digest(host.read_bytes()),take=str(take),
                    commands=actions,final=sound("state"),cursor=cursor,controls=len(names)))
            print("PASS",project.name,flush=True)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=120)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("host",type=Path)
    cli.add_argument("dev",type=Path)
    cli.add_argument("project",type=Path)
    cli.add_argument("out",type=Path)
    args=cli.parse_args()
    verify(args.host,args.dev,args.project,args.out)
