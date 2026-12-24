"""Replay the neutral Human launch and evidence checks on an isolated worker.

The operator supplies a build pin, never a command. Both programs are fixed
materialized dev binaries. The relay speaks only to its own synthetic lab.
"""
import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess as sp
import threading
import time

SRC = Path(__file__).resolve().parents[4]
BIN = Path(os.environ["UZOR_BIN"]).resolve(strict=True)
LAB = BIN / "uzor-parity-dev.exe"
DEV = BIN / "uzor-dev-dev.exe"
CASE = SRC / "uzor-framework/parity/cases/dialog_capture_reset.json"
FLAGS = dict(creationflags=sp.CREATE_NO_WINDOW, stdin=sp.DEVNULL, stderr=sp.PIPE, stdout=sp.PIPE)


def save(path, result):
    path.write_text(json.dumps(result,indent=2,ensure_ascii=False),encoding="utf-8")

@contextlib.contextmanager
def process(out, extra, env=None):
    out.mkdir(parents=True,exist_ok=True)
    name = "uzor-human"
    clean = {k:v for k,v in os.environ.items() if not k.startswith("UZOR_HUS_")}
    env = dict(clean, XDG_RUNTIME_DIR=str(out),UZOR_BORING_OUT=str(out), **(env or {}))
    exe = BIN/(name+"-dev.exe")
    with sp.Popen([exe,"--dev","--headless",*extra],cwd=out,env=env,**FLAGS) as child:
        def dev(*args, reject=False):
            cmd = [DEV, "--app",name,"--pid", str(child.pid), *args]
            r=sp.run(cmd,env=env,cwd=out,timeout=35,**FLAGS)
            if reject and r.returncode != 0:
                return None
            if r.returncode: raise ValueError(f"{name} {args[0]} {r.returncode} {r.stderr[:300]!r} {r.stdout[:300]!r}")
            res = json.loads(r.stdout)
            if not res["ok"]: raise ValueError(str(res)[:400])
            return res["result"]
        try:
            time.sleep(2.5)
            if not dev("cursor","visible=true")["enabled"]:
                raise RuntimeError("Enable the virtual cursor before input.")
            yield child, dev
        finally:
            if child.poll() is None: child.terminate()
            stdout, stderr=child.communicate(timeout=10)
            (out/f"{child.pid}.stdout.log").write_bytes(stdout)
            (out/f"{child.pid}.stderr.log").write_bytes(stderr)

def command(dev, key, **values):
    return dev("app-command","cmd="+json.dumps(dict(id=key,**values),separators=(",",":")))

def identity(pin_file):
    digest = hashlib.sha256(LAB.read_bytes()).hexdigest()
    pin = json.loads(pin_file.read_text(encoding="utf-8"))
    if pin["build_id"] != digest:
        raise ValueError("Materialized lab changed. Repin the verified build.")
    return pin


class LabRelay:
    def __init__(self, path, pin_file):
        self.path = path
        self.pin = identity(pin_file)
        self.socket = socket.socket()
        self.socket.bind(("127.0.0.1",0))
        self.socket.listen(4)
        self.socket.settimeout(0.5)
        self.port = self.socket.getsockname()[1]
        self.stop = threading.Event()
        self.history = []
        self.revision = self.pin["revision"]
        self.delay = 0
        self.workers = []
        self.server = threading.Thread(target=self.serve,daemon=True)
        self.server.start()

    def serve(self):
        while not self.stop.is_set():
            try:
                wire,_ = self.socket.accept()
            except TimeoutError:
                continue
            except OSError:
                break
            worker = threading.Thread(target=self.handle,args=(wire,),daemon=True)
            self.workers.append(worker)
            worker.start()

    def handle(self,wire):
        if hashlib.sha256(LAB.read_bytes()).hexdigest() != self.pin['build_id']:
            wire.close()
            return
        with wire, wire.makefile("rb") as stream, sp.Popen([LAB, "--stdio"], stdin=sp.PIPE,stdout=sp.PIPE,
              stderr=sp.PIPE,creationflags=sp.CREATE_NO_WINDOW,cwd=self.path) as lab:
            try:
                for raw in stream:
                    req=json.loads(raw)
                    op=req["op"]
                    self.history.append(dict(pid=lab.pid,op=op,side=req.get("side"),method=req.get("step",{}).get("method")))
                    if op=="hello":
                        if self.delay:
                            time.sleep(self.delay)
                            self.delay=0
                        r={"version":1,"capabilities":{"v1":True,"targets":True,"effects":"record-only"}}
                    else:
                        if op not in ("load","reset","replay","step","input","inspect"):
                            raise ValueError("unapproved operation")
                        if op=="load":
                            expected=json.loads(CASE.read_text())
                            expected["viewport"]=req["case"]["viewport"]
                            if expected!=req["case"]:
                                raise ValueError("unapproved fixture")
                        lab.stdin.write(raw)
                        lab.stdin.flush()
                        r=json.loads(lab.stdout.readline())
                        if "images" in r:r["images"]={"b":r["images"]["b"]}
                    r.update(ready=True,identity=dict(self.pin,revision=self.revision),process_id=lab.pid,
                             synthetic=True,effects_mode="record-only",input_source="uzor-dev")
                    wire.sendall(json.dumps(r,separators=(",",":")).encode()+b"\n")
            except (ConnectionError,OSError):
                pass
            finally:
                lab.stdin.close()
                lab.wait(timeout=10)

    def close(self):
        self.stop.set()
        self.socket.close()
        self.server.join(timeout=3)
        for t in self.workers:t.join(timeout=10)

    def env(self):
        selection=dict(slot="mirage",side="b",identity=self.pin,case=json.loads(CASE.read_text()))
        return {"UZOR_HUS_GUEST":json.dumps(selection,separators=(",",":")),"UZOR_HUS_PORT":str(self.port)}


def act(dev, target, **kw):
    return command(dev,"hs/"+target,revision=dev("state")["revision"],**kw)


def point(dev, rect):
    left, top, width, height=rect
    for phase in ("moved","down","up"):
        ev=dict(kind="pointer",phase=phase,x=left+width/2,y=top+height/2)
        dev("input","events="+json.dumps([ev],separators=(",",":")))


def wait_frame(dev):
    # A Dev read never advances guest time. Wait for the worker's published reply.
    end=time.monotonic()+65
    while True:
        r=dev("hs-guest")
        if r["failed"] or r["peer"].get("ready") and r["pending"]==0: return r
        if time.monotonic()>end:raise TimeoutError(str(r)[:500])
        time.sleep(.15)


def proof(path, pin_file):
    path.mkdir(parents=True)
    with contextlib.closing(LabRelay(path, pin_file)) as relay:
        relay.delay=4
        try:
            with process(path,[],relay.env()) as (host,d):
                assert d("state")["app"]=="home"
                act(d,"launch/mirage")
                initial=d("hs-guest")
                save(path/"warming.json",initial)
                assert not initial["peer"]["ready"] and not initial["items"]
                def snap(name, ready=True):
                    r=wait_frame(d)
                    save(path/(name+".json"),r)
                    if ready:
                        assert r["kind"]=="native" and r["identity"]==relay.pin, (name,str(r)[:600])
                        assert r["peer"]["ready"] and r["freshness"]=="pin-matched"
                        assert r["renderer"]=="urx-cpu" and not r["demo"]
                        assert r["peer"]["frame"]["process_id"]!=host.pid
                        assert any(t["id"]=="save" for t in r["items"])
                    else:
                        assert r["failed"] and not r["items"] and r["identity"] is None
                    print(name,r["logicalSize"],r["peer"].get("frame",{}).get("seq"),r["peer"].get("reason"))
                    return r
                def run(action,**values):
                    act(d,"guest-control",action=action,**values)
                    return snap(action)
                cold=snap("desktop")
                assert cold["peer"]["frame"]["t_ms"]==0
                assert d("hs-guest")["peer"]["frame"]==cold["peer"]["frame"]
                d("screenshot","source=offscreen","-o",str(path/"desktop.png"))
                assert d("hs-vision")["guest"]["identity"]==relay.pin
                d("key","key=F9")
                take_dir=Path(d("state")["capture"]["output"])
                assert take_dir.parent==path and d("state")["capture"]["active"]
                d("key","key=F10")
                point(d,next(t["rect"] for t in cold["items"] if t["id"]=="save"))
                clicked=snap("save")["peer"]["frame"]["observation"]
                assert clicked["effects"]["counts"]["save"]==1 and clicked["route"]["target"]=="save"
                d("key","key=F10")
                d("key","key=F9")
                assert (take_dir/"take.json").is_file()
                take=d("hs-take")
                save(path/"tagged-take.json",take)
                assert len(take["images"])>=2
                for f in take["images"]:
                    frame=take_dir/f["file"]
                    assert frame.is_file() and not f["guest_error"]
                    tag=json.loads(frame.with_suffix(".guest.json").read_text())
                    assert tag["guest"]==f["guest"] and tag["file"]==f["file"]
                    assert f["guest"]["identity"]==relay.pin
                assert take["images"][0]["guest"]["peer"]["frame"]["seq"]==0
                assert take["images"][-1]["guest"]["peer"]["frame"]['seq']==3
                d("key","key=F10")
                shot=d("hs-take")["snapshot"]
                save(path/"snapshot.json",shot)
                assert not shot["error"] and shot["guest"]["identity"]==relay.pin
                assert json.loads(Path(shot["path"]).with_suffix(".guest.json").read_text())["guest"]==shot["guest"]
                assert run("blur")["peer"]["frame"]["observation"]["interaction"]["focus"] is None
                run("focus")
                assert run("advance",dt_ms=37)["peer"]["frame"]["t_ms"]==37
                assert run("reset")["peer"]["frame"]["seq"]==0
                assert run("step")["peer"]["frame"]["position"]==1
                assert run("replay")["peer"]["frame"]["position"]==8
                renewed=run("reconnect")
                assert renewed["peer"]["frame"]["process_id"]!=cold["peer"]["frame"]["process_id"]
                compact=run("resize",width=640,height=440)
                assert compact["logicalSize"]==[640,440] and compact["peer"]["frame"]["seq"]==0
                assert compact["peer"]["frame"]["process_id"]!=renewed["peer"]["frame"]["process_id"]
                point(d,next(t["rect"] for t in compact["items"] if t["id"]=="save"))
                assert snap("compact-save")["peer"]["frame"]["observation"]["effects"]["counts"]["save"]==1
                d("screenshot","source=offscreen","-o",str(path/"compact.png"))
                act(d,"launch/device")
                act(d,"device/phone")
                act(d,"launch/mirage")
                phone=snap("phone")
                assert phone["logicalSize"][0]<phone["logicalSize"][1]
                point(d,next(t["rect"] for t in phone["items"] if t["id"]=="save"))
                assert snap("phone-save")["peer"]["frame"]["observation"]["effects"]["counts"]["save"]==1
                d("screenshot","source=offscreen","-o",str(path/"phone.png"))
                relay.revision="changed-build"
                time.sleep(2.6)
                snap("stale",False)
                d("screenshot","source=offscreen","-o",str(path/"stale.png"))
                relay.revision=relay.pin["revision"]
                act(d,"guest-control",action="reconnect")
                snap("fresh")
        finally:
            save(path/"wire.json",relay.history)
        env=relay.env()
    with process(path,["--app","mirage"],env) as (_,d):
        r=wait_frame(d)
        save(path/"absent.json",r)
        assert r["failed"] and not r["items"] and not r["peer"]["ready"]
    with process(path,["--app","mirage"]) as (_,d):
        r=d("hs-guest")
        save(path/"unselected.json",r)
        assert r["failed"] and not r["items"] and r["kind"]=="unavailable"
    print("verified Human startup, cold load, native actions, replacement, stale, absent, unselected")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run without -O to keep the evidence assertions.")
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--pin", type=Path, required=True)
    args = parser.parse_args()
    proof(args.out.resolve(), args.pin.resolve())
