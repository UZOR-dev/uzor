"""Join test coverage and provenance after native replay."""
from pathlib import Path
import argparse
from fixtures import load
from sources import write_json,digest
from isolation import MODELS


def assemble(root,out):
    base=root/"Cycle01"
    models={}
    for key,(repo,rev,name,sha,license_tag) in MODELS.items():
        models[key]=dict(repository="https://huggingface.co/"+repo,revision=rev,sha256=sha,cardLicense=license_tag,
                        local=str(root/"Models"/name),usage="offline evaluation, weights excluded from Git")
    write_json(out/"models.json",models)
    result=dict(schema="uzor.sound.workbench.v2",rate=48000,span="[a,b)",projects={},
                reference=str(base/"Reference/truth.json"),baseline=str(base/"metrics.json"),
                learnedProfiles="gestures.json",modelCards="models.json",ablation="ablation.json",
                words="words.json",speechTransfer="Checks/Speech/measurements.json")
    for folder in ["with","without","Probe","VoicesStudy","Speech"]:
        directory=out/folder
        meta=load(directory/"score.json")
        d=meta["soundDesk"]
        original=Path(d["provenance"]["original"])
        if digest(original.read_bytes())!=d["provenance"]["sha256"]:
            raise ValueError("Source changed "+folder)
        tracks=[{k:v for k,v in row.items() if k in ["id","method","type","voice","probability","sha256","active","file"]} for row in d["layers"]]
        for row in tracks:
            row["file"]=folder+"/"+row["file"]
            if digest((out/row["file"]).read_bytes())!=row["sha256"]:
                raise ValueError("Changed layer "+row["id"])
        first=meta["review"]["origin"]
        project=dict(score=folder+"/score.json",original=str(original),sourceSample=first,
                     endSample=first+meta["durationSamples"],provenance=d["provenance"],layers=tracks)
        if "bank" in meta:
            project["bank"]=[{k:r[k] for k in ["id","sha256","source"]} for r in meta["bank"]]
        if (directory/"map.json").exists():
            project["analysis"]=folder+"/map.json"
        if (directory/"metrics.json").exists():
            project["metrics"]=folder+"/metrics.json"
        proof=out/"Checks"/folder/"proof.json"
        if proof.exists():
            project["proof"]=str(proof.relative_to(out))
            project["renders"]=[dict(file=str(p.relative_to(out)),sha256=digest(p.read_bytes()))
                                for p in (out/"Checks"/folder).glob("*.wav")]
        result["projects"][folder]=project
    result["checks"]=[p for p in ["Checks/reload.json","Checks/English/measurements.json","Checks/loop.json"]
                      if (out/p).is_file()]
    write_json(out/"index.json",result)


if __name__=="__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root",type=Path)
    cli.add_argument("out",type=Path)
    args=cli.parse_args()
    assemble(args.root,args.out)
