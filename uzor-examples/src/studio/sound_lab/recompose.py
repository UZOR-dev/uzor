"""Replay the separation benchmark using the existing immutable control recordings."""
import argparse
from pathlib import Path
import numpy as np

from fixtures import load,read_pcm
from sources import write_json
from isolation import Isolator, highpass, vocals
from layers import analyze
from metrics import score, sisdr
from delivery import wer
from speech import recognize
from learn import train
from desk import projects


def replay(root,out):
    base=root/"Cycle01"
    out.mkdir(parents=True,exist_ok=False)
    train(root,out/"gestures.json")
    net=Isolator(root/"Models")
    for case in ["with","without","Probe","VoicesStudy"]:
        idx=load(base/case/"map.json")
        info=idx["provenance"]
        if case in ["with","without"]:
            info=dict(info,sources=str(base/"Reference/truth.json"))
        analyze(Path(idx["original"]),out/case,idx["sourceSample"],load(base/"Train/chime.json"),
                root.parent/"InspectPeople/Models",net,info)
        if case not in ["with","without"]:
            continue
        keys=["A","B","music","noise"]+(["alert"] if case=="with" else [])
        refs={k:read_pcm(base/"Reference"/(k+".wav")).astype(float) for k in keys}
        mix=read_pcm(idx["original"]).astype(float)
        if not np.array_equal(sum(refs.values()),mix):
            raise ValueError("Reference PCM mismatch")
        write_json(out/case/"metrics.json",score(out/case,refs,mix))
    def pcm(k):
        return read_pcm(base/"Reference"/(k+".wav"))/32768.
    mix=highpass(pcm("without"))
    voice=vocals(net.model("hd"),mix)
    bed=mix-voice
    result={k:[sisdr(ref,mix),sisdr(ref,est)] for k,ref,est in
            [("speech",highpass(pcm("A")+pcm("B")),voice),("bed",highpass(pcm("music")),bed)]}
    write_json(out/"ablation.json",result)
    report={}
    for key,f in [("A","speaker_1"),("B","speaker_2")]:
        ref=load(base/"Speech/word-check.json")[key]["reference"]
        result=recognize((0,read_pcm(out/"with"/(f+".wav"))),root.parent/"InspectEvents/Ops/small.en","en",None)
        write_json(out/"with"/(f+".json"),result)
        report[key]=wer(ref,result)
    write_json(out/"words.json",report)
    projects(root,out)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("out",type=Path)
    args=cli.parse_args()
    replay(args.root,args.out)