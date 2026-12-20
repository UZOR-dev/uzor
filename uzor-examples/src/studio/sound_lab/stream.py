"""Measure the shipped studio-voice RPC from a paced file, with no audio device."""
import argparse
import base64
import json
import subprocess as sp
import time
from pathlib import Path
import numpy as np
from fixtures import RATE, read_pcm, write_pcm
from sources import digest, write_json

CLOCK = time.perf_counter
QUIET = dict(creationflags=getattr(sp,"CREATE_NO_WINDOW",0),stdin=sp.DEVNULL)


def run(binaries,out,source):
    out.mkdir(exist_ok=True,parents=True)
    host = binaries/"uzor-studio-dev.exe"
    cli = binaries/"uzor-dev-dev.exe"
    frames = read_pcm(source).astype("<i2")
    n = 5760
    packets = len(frames)//n
    settings = dict(pitch=.6,slope=-3.0,accent=2.0,swing=.25)
    result = []
    data = []
    with (out/"host.log").open("ab") as log:
        proc = sp.Popen([host,"--headless","--dev"],stdout=log,stderr=log,**QUIET)
        def rpc(method,params):
            obj = sp.run([cli,"--app","uzor-studio","--pid",str(proc.pid),method,
                          json.dumps(params,separators=(",",":"))],capture_output=True,timeout=20,**QUIET)
            if not obj.stdout:
                raise RuntimeError(obj.stderr[:180])
            response = json.loads(obj.stdout)
            if not response["ok"]:
                raise RuntimeError(str(response.get("error"))[:180])
            return response["result"]
        try:
            for i in range(50):
                time.sleep(.25)
                if proc.poll() is not None:
                    raise RuntimeError("Host failed to start")
                try:
                    rpc("ping",{})
                    break
                except RuntimeError:
                    if i==49:
                        raise
            dry = base64.b64encode(frames[:n]).decode()
            if rpc("studio-voice",dict(pcm=dry))["pcm"]!=dry:
                raise ValueError("Bypass changed samples")
            epoch = CLOCK()
            for i in range(packets):
                at = epoch+i*n/RATE
                # Start at the first sample, release PCM after the final frame.
                time.sleep(max(0,at+n/RATE-CLOCK()))
                full = CLOCK()
                payload = base64.b64encode(frames[i*n:(i+1)*n]).decode()
                packet = rpc("studio-voice",dict(settings,pcm=payload))
                pcm = base64.b64decode(packet["pcm"],validate=True)
                done = CLOCK()
                if len(pcm)!=4*n:
                    raise ValueError("Packet length mismatch")
                data.append(pcm)
                result.append(dict(sourceSample=i*n,bufferMs=1000*n/RATE,
                                   queueAndWakeMs=1000*(full-at-n/RATE),
                                   processMs=packet["processMicros"]/1000,
                                   rpcMs=1000*(done-full),firstFrameToOutputMs=1000*(done-at)))
        finally:
            if proc.poll() is None:
                proc.terminate()
            proc.wait(timeout=10)
    pcm = np.frombuffer(b"".join(data),"<i2").reshape(-1,2)
    write_pcm(out/"stream.wav",pcm)
    summary = {k:np.round(np.percentile([r[k] for r in result],[50,95,100]),3).tolist()
               for k in result[0] if k!="sourceSample"}
    write_json(out/"timing.json",dict(method="studio-voice",route="paced file -> Dev CLI -> host -> decoded PCM",
        percentiles=[50,95,100],summary=summary,settings=settings,bypassExact=True,packets=result,
        source=str(source),hostSha256=digest(host.read_bytes()),cliSha256=digest(cli.read_bytes()),
        excluded="capture, playback, separation, ASR, host startup",tailFramesOmitted=len(frames)-len(pcm)))
    print(summary)


if __name__=="__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("binaries",type=Path)
    cli.add_argument("out",type=Path)
    cli.add_argument("source",type=Path)
    args = cli.parse_args()
    run(args.binaries,args.out,args.source)
